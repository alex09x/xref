/*
 * XRef — AArch64 pseudo-C: `c` and `args` on arm64 code (#347)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A function's instructions split into basic blocks; liveness over the blocks says which
//! registers each block hands on and which argument registers the function reads (its
//! parameters, under AAPCS64 `x0` to `x7`). Each block is lifted into statements
//! (`state`, `insn`) and the blocks are structured into `if`, loops and `switch` by the same
//! structuring the x86-64 pseudo-C uses (`crate::cfg`).

mod access;
mod insn;
mod report;
mod state;
mod summary;

pub use summary::{card, slice};

pub use report::{callargs, text};

use std::collections::{BTreeSet, HashMap};
use std::io::Write;
use std::ops::Range;

use yaxpeax_arch::{Decoder, U8Reader};
use yaxpeax_arm::armv8::a64::{InstDecoder, Instruction, Opcode, Operand};

use crate::cfg::{Block, Term};
use crate::commands::Res;
use crate::image::Image;
use access::{Regs, access};
use insn::{Context, Flow, lift};
use state::State;

/// One decoded instruction of the function.
struct Line {
    pc: u64,
    word: u32,
    instruction: Option<Instruction>,
    kind: super::decode::Kind,
    reads: Regs,
    writes: Regs,
}

/// The function's instructions, blocks, liveness and frame.
struct Function {
    range: Range<u64>,
    lines: Vec<Line>,
    /// Each block's first and one-past-last line.
    blocks: Vec<Range<usize>>,
    live_in: Vec<Regs>,
    live_out: Vec<Regs>,
    /// The stack and frame pointer offsets before each line.
    frame: Vec<(Option<i64>, Option<i64>)>,
    /// The lines that save or restore the frame.
    bookkeeping: Vec<bool>,
    /// Whether the function returns a value in `x0`: something other than a call writes it.
    returns: bool,
}

/// Decode a function; `call_reads` gives the argument registers a direct call passes (its
/// callee's parameters).
fn decode_function(image: &Image, range: Range<u64>, call_reads: &dyn Fn(u64) -> Regs) -> Option<Function> {
    let bytes = image.read(range.start, usize::try_from(range.end - range.start).ok()?)?;
    let lines: Vec<Line> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .map(|(index, word)| {
            let pc = range.start + 4 * index as u64;
            let word_value = u32::from_le_bytes(*word);
            let instruction = InstDecoder::default().decode(&mut U8Reader::new(word)).ok();
            let kind = super::decode::decode(word_value, pc);
            let (mut reads, writes) = instruction.as_ref().map_or((0, 0), access);
            match kind {
                // A call reads what its callee takes; through a register, only the register.
                super::decode::Kind::Call(target) => reads = call_reads(target),
                super::decode::Kind::IndirectCall(register) => reads = access::gpr(u16::from(register)),
                _ => {}
            }
            Line { pc, word: word_value, instruction, kind, reads, writes }
        })
        .collect();
    let mut lines = lines;
    let returns = lines.iter().any(|line| line.writes & access::gpr(0) != 0 && !is_call(line));
    if returns {
        // A return hands `x0` back.
        for line in lines.iter_mut().filter(|line| line.kind == super::decode::Kind::Return) {
            line.reads |= access::gpr(0);
        }
    }
    let blocks = split(&lines, &range);
    let (live_in, live_out) = liveness(&lines, &blocks, &range);
    let frame = frame(&lines);
    let bookkeeping = bookkeeping(&lines);
    Some(Function { range, lines, blocks, live_in, live_out, frame, bookkeeping, returns })
}

/// The lines that save the callee-saved registers, the frame pointer and the link register in
/// the prologue (before the first call or branch, while the register still holds what the caller
/// left), and those restoring them right before a return.
fn bookkeeping(lines: &[Line]) -> Vec<bool> {
    let mut marks = vec![false; lines.len()];
    let mut written: Regs = 0;
    for (index, line) in lines.iter().enumerate() {
        let Some(instruction) = &line.instruction else { break };
        if is_call(line) || !matches!(line.kind, super::decode::Kind::Other { .. } | super::decode::Kind::Memory { .. })
        {
            break;
        }
        let saves = access::is_store(instruction.opcode) && insn::frame_bookkeeping(instruction);
        marks[index] = saves && line.reads & written & !access::gpr(29) == 0;
        written |= line.writes;
    }
    // Saving or restoring only the frame pointer and the link register is frame bookkeeping
    // wherever it is (a frame set up on one path only).
    let frame_pair = access::gpr(29) | access::gpr(30);
    for (index, line) in lines.iter().enumerate() {
        let Some(instruction) = &line.instruction else { continue };
        let touched = if access::is_store(instruction.opcode) { line.reads } else { line.writes };
        let memory = access::is_store(instruction.opcode)
            || access::is_pair_load(instruction.opcode)
            || instruction.opcode == Opcode::LDR;
        if memory && insn::frame_bookkeeping(instruction) && touched & !frame_pair & !access::gpr(31) == 0 {
            marks[index] = true;
        }
    }
    for (index, line) in lines.iter().enumerate().filter(|(_, line)| line.kind == super::decode::Kind::Return) {
        for back in (0..index).rev() {
            let Some(instruction) = &lines[back].instruction else { break };
            let restores = (access::is_pair_load(instruction.opcode) || instruction.opcode == Opcode::LDR)
                && insn::frame_bookkeeping(instruction);
            let adjusts = matches!(instruction.opcode, Opcode::ADD | Opcode::HINT)
                && matches!(instruction.operands[0], Operand::RegisterOrSP(_, 31) | Operand::Nothing);
            if !(restores || adjusts) {
                break;
            }
            marks[back] = restores;
        }
        let _ = line;
    }
    marks
}

/// Whether a line is a call.
const fn is_call(line: &Line) -> bool {
    matches!(line.kind, super::decode::Kind::Call(_) | super::decode::Kind::IndirectCall(_))
}

/// The basic blocks: they start at the function, at branch targets and after branches.
fn split(lines: &[Line], range: &Range<u64>) -> Vec<Range<usize>> {
    use super::decode::Kind;
    let mut leaders = BTreeSet::from([range.start]);
    for line in lines {
        match line.kind {
            Kind::Jump(target) | Kind::CondJump(target) => {
                if range.contains(&target) {
                    leaders.insert(target);
                }
                leaders.insert(line.pc + 4);
            }
            Kind::Return | Kind::IndirectJump(_) => {
                leaders.insert(line.pc + 4);
            }
            _ => {}
        }
    }
    let starts: Vec<usize> =
        leaders.into_iter().filter(|pc| range.contains(pc)).map(|pc| ((pc - range.start) / 4) as usize).collect();
    starts
        .iter()
        .enumerate()
        .map(|(index, &start)| start..starts.get(index + 1).copied().unwrap_or(lines.len()))
        .collect()
}

/// The blocks a block hands control to.
fn successors(lines: &[Line], blocks: &[Range<usize>], index: usize, range: &Range<u64>) -> Vec<usize> {
    use super::decode::Kind;
    let block = &blocks[index];
    let Some(last) = lines.get(block.end.wrapping_sub(1)) else { return Vec::new() };
    let block_of = |pc: u64| blocks.iter().position(|b| lines.get(b.start).is_some_and(|line| line.pc == pc));
    let next = (index + 1 < blocks.len()).then_some(index + 1);
    match last.kind {
        Kind::Jump(target) if range.contains(&target) => block_of(target).into_iter().collect(),
        Kind::CondJump(target) => block_of(target).into_iter().chain(next).collect(),
        Kind::Jump(_) | Kind::Return | Kind::IndirectJump(_) => Vec::new(),
        _ => next.into_iter().collect(),
    }
}

/// Which registers are live into and out of each block.
fn liveness(lines: &[Line], blocks: &[Range<usize>], range: &Range<u64>) -> (Vec<Regs>, Vec<Regs>) {
    let (mut uses, mut defs) = (vec![0; blocks.len()], vec![0; blocks.len()]);
    for (index, block) in blocks.iter().enumerate() {
        for line in &lines[block.clone()] {
            uses[index] |= line.reads & !defs[index];
            defs[index] |= line.writes;
        }
    }
    let succ: Vec<Vec<usize>> = (0..blocks.len()).map(|index| successors(lines, blocks, index, range)).collect();
    let (mut live_in, mut live_out) = (vec![0; blocks.len()], vec![0; blocks.len()]);
    for _ in 0..64 {
        let mut changed = false;
        for index in (0..blocks.len()).rev() {
            let out = succ[index].iter().fold(0, |set, &s| set | live_in[s]);
            let input = uses[index] | (out & !defs[index]);
            changed |= out != live_out[index] || input != live_in[index];
            (live_out[index], live_in[index]) = (out, input);
        }
        if !changed {
            break;
        }
    }
    (live_in, live_out)
}

/// The stack and frame pointer offsets from the entry stack pointer before each line, read in
/// address order through the prologue's adjustments.
fn frame(lines: &[Line]) -> Vec<(Option<i64>, Option<i64>)> {
    let (mut sp, mut fp) = (Some(0_i64), None);
    lines
        .iter()
        .map(|line| {
            let before = (sp, fp);
            if let Some(instruction) = &line.instruction {
                let ops = &instruction.operands;
                for operand in ops {
                    match *operand {
                        Operand::RegPreIndex(31, offset, true) | Operand::RegPostIndex(31, offset) => {
                            sp = sp.map(|sp| sp + i64::from(offset));
                        }
                        _ => {}
                    }
                }
                let immediate = match ops[2] {
                    Operand::Immediate(value) => Some(i64::from(value)),
                    Operand::ImmShift(value, shift) => Some(i64::from(value) << shift),
                    _ => None,
                };
                match (instruction.opcode, ops[0], ops[1], immediate) {
                    (Opcode::SUB, Operand::RegisterOrSP(_, 31), Operand::RegisterOrSP(_, 31), Some(n)) => {
                        sp = sp.map(|sp| sp - n);
                    }
                    (Opcode::ADD, Operand::RegisterOrSP(_, 31), Operand::RegisterOrSP(_, 31), Some(n)) => {
                        sp = sp.map(|sp| sp + n);
                    }
                    (Opcode::ADD, Operand::RegisterOrSP(_, 29), Operand::RegisterOrSP(_, 31), Some(n)) => {
                        fp = sp.map(|sp| sp + n);
                    }
                    _ => {}
                }
            }
            before
        })
        .collect()
}

/// The registers live after each line of a block.
fn live_after(lines: &[Line], block: &Range<usize>, out: Regs) -> Vec<Regs> {
    let mut live = out;
    let mut after = vec![0; block.len()];
    for (offset, line) in lines[block.clone()].iter().enumerate().rev() {
        after[offset] = live;
        live = line.reads | (live & !line.writes);
    }
    after
}

/// What lifting a function gives: its blocks, parameters, whether it returns a value, and the
/// arguments of each call it makes.
struct Lifted {
    blocks: Vec<Block>,
    parameters: Regs,
    returns: bool,
    calls: Vec<(u64, u64, Vec<String>)>,
}

/// How deep `arity` follows calls into callees.
const ARITY_DEPTH: usize = 4;

/// The parameter count of the function at `start`: the argument registers it reads first,
/// counting those its own calls pass on (a few calls deep).
fn arity(image: &Image, start: u64, cache: &mut HashMap<u64, usize>) -> Option<usize> {
    arity_at(image, start, cache, 0)
}

fn arity_at(image: &Image, start: u64, cache: &mut HashMap<u64, usize>, depth: usize) -> Option<usize> {
    if let Some(&count) = cache.get(&start) {
        return Some(count);
    }
    let function = image.function_at(start).filter(|f| f.start == start)?;
    // A recursive call reads nothing while the function's own count is worked out.
    cache.insert(start, 0);
    let nested = std::cell::RefCell::new(std::mem::take(cache));
    let reads = |target: u64| -> Regs {
        if depth >= ARITY_DEPTH {
            return 0;
        }
        arity_at(image, target, &mut nested.borrow_mut(), depth + 1).map_or(0, |count| (1 << count) - 1)
    };
    let decoded = decode_function(image, function, &reads);
    *cache = nested.into_inner();
    let decoded = decoded?;
    let parameters = decoded.live_in.first().copied().unwrap_or(0) & 0xff;
    let count = (64 - parameters.leading_zeros()) as usize;
    cache.insert(start, count);
    Some(count)
}

fn lift_function(image: &Image, function: &Function) -> Lifted {
    let parameters = function.live_in.first().copied().unwrap_or(0) & 0xff;
    // A parameter register whose new values never leave the block writing them still holds the
    // parameter wherever a block reads it first: it is `arg_N` throughout.
    let handed_on = function.blocks.iter().enumerate().fold(0, |set, (index, range)| {
        let written = function.lines[range.clone()].iter().fold(0, |set, line| set | line.writes);
        set | (written & function.live_out[index])
    });
    let arguments = parameters & !handed_on;
    let returns = function.returns;
    let cache = std::cell::RefCell::new(HashMap::new());
    let callee = |target: u64| -> (String, usize) {
        let name = super::listing::stub_import(image, target)
            .map_or_else(|| crate::names::c_name(image, target), str::to_owned);
        // An import's parameters are unknown: the argument registers set before the call say.
        let count = arity(image, target, &mut cache.borrow_mut()).unwrap_or(usize::MAX);
        (name, count)
    };
    let constant = |address: u64| -> String {
        if image.function_at(address).is_some_and(|f| f.start == address) {
            return crate::names::c_name(image, address);
        }
        match image.rodata_preview(address) {
            Some((text, true)) => format!("{text:?}"),
            _ => format!("{address:#x}"),
        }
    };
    let mut blocks = Vec::new();
    let mut calls = Vec::new();
    for (index, range) in function.blocks.iter().enumerate() {
        let mut state = State::new(arguments);
        if index == 0 {
            state.enter(parameters & !arguments);
        }
        let after = live_after(&function.lines, range, function.live_out[index]);
        let mut term = Term::Fall;
        for (offset, line) in function.lines[range.clone()].iter().enumerate() {
            let Some(instruction) = &line.instruction else {
                state.emit(format!("/* .word at {:#x} */", line.pc));
                continue;
            };
            let address = match line.kind {
                super::decode::Kind::Adr { target, .. } | super::decode::Kind::Literal { target, .. } => Some(target),
                super::decode::Kind::Adrp { page, .. } => Some(page),
                _ => None,
            };
            let (sp, fp) = function.frame[range.start + offset];
            let fact = super::flow::Fact { ip: line.pc, word: line.word, kind: line.kind, memory: address, via: None };
            let text = || super::text::format(&fact);
            let fold_result = is_call(line)
                && result_used_once(&function.lines, range.start + offset, range.end, function.live_out[index]);
            let context = Context {
                kind: line.kind,
                bookkeeping: function.bookkeeping[range.start + offset],
                fold_result,
                pc: line.pc,
                address,
                sp,
                fp,
                live_after: after[offset],
                returns,
                callee: &callee,
                constant: &constant,
                function: &function.range,
                text: &text,
            };
            if matches!(instruction.opcode, Opcode::BL) {
                let target = match line.kind {
                    super::decode::Kind::Call(target) => target,
                    _ => 0,
                };
                let count = match callee(target).1 {
                    usize::MAX => state.pending_arguments(),
                    count => count.min(8),
                };
                calls.push((
                    line.pc,
                    target,
                    (0..count).map(|r| state::trim(&state.read(r).text).to_owned()).collect(),
                ));
            }
            let flow = lift(&mut state, instruction, &context);
            // A call result read by this line is used up; one the line itself produced is not.
            state.consume(line.reads & !line.writes);
            match flow {
                Flow::Next => {}
                Flow::Jump(target) => term = Term::Jump(target),
                Flow::Cond { cond, target } => term = Term::Cond { neg: negate(&cond), cond, target },
                Flow::Return(statement) => term = Term::Return(statement),
            }
        }
        state.finish(function.live_out[index]);
        let start = function.lines.get(range.start).map_or(function.range.start, |line| line.pc);
        blocks.push(Block { start, stmts: state.statements, term });
    }
    Lifted { blocks, parameters, returns, calls }
}

/// Whether the `x0` a call returns at line `at` is read exactly once before the block ends or
/// `x0` changes, with no store or call in between, and is not handed on: it can then be the
/// call itself in the expression reading it.
fn result_used_once(lines: &[Line], at: usize, end: usize, live_out: Regs) -> bool {
    let x0 = access::gpr(0);
    for line in &lines[at + 1..end] {
        let effect = is_call(line) || line.instruction.as_ref().is_some_and(|i| access::is_store(i.opcode));
        if line.reads & x0 != 0 {
            // Read by one source operand (the first operand is the destination).
            let reads_once = line.instruction.as_ref().is_some_and(|i| {
                i.operands[1..]
                    .iter()
                    .filter(|operand| matches!(operand, Operand::Register(_, 0) | Operand::RegShift(_, _, _, 0)))
                    .count()
                    <= 1
            });
            let consumed = line.writes & x0 != 0 || live_out & x0 == 0 || line.kind == super::decode::Kind::Return;
            return !effect && reads_once && consumed;
        }
        if effect || line.writes & x0 != 0 {
            return false;
        }
    }
    false
}

/// The opposite of a condition: a comparison turned around, else `!(…)`.
fn negate(cond: &str) -> String {
    let operators =
        [(" == ", " != "), (" != ", " == "), (" >= ", " < "), (" <= ", " > "), (" < ", " >= "), (" > ", " <= ")];
    for (op, opposite) in operators {
        if cond.matches(op).count() == 1 && !cond.contains(" ? ") && !cond.contains("&&") && !cond.contains("||") {
            return cond.replacen(op, opposite, 1);
        }
    }
    format!("!({cond})")
}

/// The argument registers a direct call to `target` passes, by the callee's parameters.
fn call_reads(image: &Image, cache: &std::cell::RefCell<HashMap<u64, usize>>, target: u64) -> Regs {
    arity(image, target, &mut cache.borrow_mut()).map_or(0, |count| (1 << count) - 1)
}

/// `xref c ADDR` on arm64 code.
pub fn c(image: &Image, va: u64, out: &mut dyn Write) -> Res {
    let range = image.function_at(va).ok_or_else(|| format!("{va:#x}: no function holds this address"))?;
    let cache = std::cell::RefCell::new(HashMap::new());
    let function = decode_function(image, range.clone(), &|target| call_reads(image, &cache, target))
        .ok_or("the function's bytes do not read")?;
    let lifted = lift_function(image, &function);
    let name = crate::names::c_name(image, range.start);
    let count = (64 - lifted.parameters.leading_zeros()) as usize;
    let params: Vec<String> = (0..count).map(|index| format!("u64 arg_{index}")).collect();
    writeln!(out, "/*")?;
    writeln!(
        out,
        " * {name} — {:#x}..{:#x} ({} bytes; arm64, AAPCS64)",
        range.start,
        range.end,
        range.end - range.start
    )?;
    if count > 0 {
        writeln!(out, " *   params: {}", (0..count).map(|i| format!("arg_{i} (x{i})")).collect::<Vec<_>>().join(", "))?;
    }
    writeln!(out, " *   return: {}", if lifted.returns { "x0" } else { "void" })?;
    writeln!(out, " */")?;
    writeln!(out, "{} {name}({}) {{", if lifted.returns { "u64" } else { "void" }, params.join(", "))?;
    for line in crate::cfg::structure(lifted.blocks) {
        writeln!(out, "{line}")?;
    }
    writeln!(out, "}}")?;
    Ok(())
}

/// `xref args TARGET` on arm64 code: the argument values at each direct call of the function.
pub fn args(image: &Image, spec: &str, out: &mut dyn Write) -> Res {
    let target = crate::cli::hex_address(spec)
        .or_else(|| image.symbols.iter().find(|(_, name)| name == spec).map(|(at, _)| *at))
        .ok_or_else(|| format!("{spec}: give an address or a function name"))?;
    let target = image.function_at(target).map_or(target, |f| f.start);
    let cache = std::cell::RefCell::new(HashMap::new());
    let mut sites = 0;
    for range in &image.functions {
        let reads = |target| call_reads(image, &cache, target);
        let Some(function) = decode_function(image, range.clone(), &reads) else { continue };
        let calls_target = function.lines.iter().any(|line| line.kind == super::decode::Kind::Call(target));
        if !calls_target {
            continue;
        }
        for (pc, callee, arguments) in lift_function(image, &function).calls {
            if callee != target {
                continue;
            }
            let shown: Vec<String> =
                arguments.iter().enumerate().map(|(index, value)| format!("x{index}={value}")).collect();
            writeln!(out, "{pc:#x}  in {:#x}..{:#x}  {}", range.start, range.end, shown.join("  "))?;
            sites += 1;
        }
    }
    writeln!(out, "{sites} call sites")?;
    Ok(())
}
