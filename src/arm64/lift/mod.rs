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
mod arith;
mod compare;
mod crossing;
mod floats;
mod insn;
mod passed;
mod render;
mod report;
mod results;
mod saves;
mod signature;
mod state;
mod summary;
mod types;
mod upper;
mod vars;
mod vectors;

use signature::{Returned, Signature};

pub use render::c;
pub use signature::SignatureCache;
pub use summary::{card, slice};

pub use report::{callargs, text};

use std::collections::BTreeSet;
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
    /// The argument registers of a call whose callee is not known, counted from `x0`.
    passes: usize,
    /// The argument registers that the callee reads in whole, not only `w0`.
    whole: Regs,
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
    returned: Returned,
    /// How many low bits of `x0` it can set when it returns.
    result_bits: u8,
}

/// Decode a function; `callee` gives what a direct call passes and gets back.
fn decode_function(image: &Image, range: Range<u64>, callee: &dyn Fn(u64) -> Option<Signature>) -> Option<Function> {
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
            let mut whole = 0;
            match kind {
                // A call reads what its callee takes; through a register, only the register.
                super::decode::Kind::Call(target) => {
                    (reads, whole) = callee(target).map_or((0, 0), |known| (known.reads(), known.whole));
                }
                super::decode::Kind::IndirectCall(register) => reads = access::gpr(u16::from(register)),
                // A jump to another function hands its arguments on.
                super::decode::Kind::Jump(target) if !range.contains(&target) => {
                    (reads, whole) = callee(target).map_or((0, 0), |known| (known.reads(), known.whole));
                }
                _ => {}
            }
            Line { pc, word: word_value, instruction, kind, reads, writes, passes: 0, whole }
        })
        .collect();
    let mut lines = lines;
    let blocks = split(&lines, &range);
    let number = signature::float_result(&lines, &blocks, &range, callee);
    let gives = |line: &Line| match line.kind {
        super::decode::Kind::Jump(target) if !range.contains(&target) => {
            callee(target).is_some_and(|known| known.returned == Returned::Integer)
        }
        _ => line.writes & access::gpr(0) != 0 && !is_call(line),
    };
    let integer = lines.iter().any(gives);
    let returned = match number {
        Some(ty) => Returned::Float(ty),
        None if integer => Returned::Integer,
        None => Returned::Nothing,
    };
    let result = match returned {
        Returned::Nothing => 0,
        Returned::Integer => access::gpr(0),
        Returned::Float(_) => access::simd(0),
    };
    // A return hands the result back.
    for line in lines.iter_mut().filter(|line| line.kind == super::decode::Kind::Return) {
        line.reads |= result;
    }
    let result_bits = results::bits(&lines, &blocks, &range, callee);
    passed::note(image, &mut lines, &blocks, &range);
    let (live_in, live_out) = liveness(&lines, &blocks, &range);
    let frame = frame(&lines);
    let bookkeeping = saves::bookkeeping(&lines, &blocks, &range, &frame);
    Some(Function { range, lines, blocks, live_in, live_out, frame, bookkeeping, returned, result_bits })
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
    /// The parameters that their register takes longer values than.
    apart: Regs,
    returned: Returned,
    calls: Vec<(u64, u64, Vec<String>)>,
}

/// What pseudo-C calls the function or import at `target`, and what it takes and gives back when its code is
/// known.
fn callee_at(image: &Image, target: u64) -> (String, Option<Signature>) {
    // An import's parameters are unknown: the argument registers set before the call say.
    if let Some(import) = super::listing::stub_import(image, target) {
        return (crate::names::import_c(import), None);
    }
    (crate::names::c_name(image, target), signature::of(image, target))
}

/// The data or code at `address` as pseudo-C names it.
fn constant_at(image: &Image, address: u64) -> String {
    if image.function_at(address).is_some_and(|f| f.start == address) {
        return crate::names::c_name(image, address);
    }
    match image.rodata_preview(address) {
        Some((text, true)) => format!("{text:?}"),
        _ => format!("{address:#x}"),
    }
}

#[allow(clippy::too_many_lines)] // One pass over the lines with what it needs to know of each.
fn lift_function(image: &Image, function: &Function) -> Lifted {
    // `x0` to `x7`, and `x8` when it brings where a returned object goes.
    let parameters = function.live_in.first().copied().unwrap_or(0) & 0x1ff;
    // A parameter register whose new values never leave the block writing them still holds the
    // parameter wherever a block reads it first: it is `arg_N` throughout.
    let handed_on = function.blocks.iter().enumerate().fold(0, |set, (index, range)| {
        let written = function.lines[range.clone()].iter().fold(0, |set, line| set | line.writes);
        set | (written & function.live_out[index])
    });
    let arguments = parameters & !handed_on;
    let returned = function.returned;
    let callee = |target: u64| callee_at(image, target);
    let constant = |address: u64| constant_at(image, address);
    let facts = types::Facts::of(function);
    let entering = function.live_in.first().copied().unwrap_or(0) & (parameters | 0xff << 32);
    let apart = facts.apart(entering) & handed_on;
    let types = std::rc::Rc::new(results::typed(
        facts.declared((parameters & handed_on | entering & 0xff << 32) & !apart),
        function,
        &callee,
    ));
    let next = |block| successors(&function.lines, &function.blocks, block, &function.range);
    let short = upper::clear(&function.lines, &function.blocks, &next);
    let vectors = vectors::on_entry(&function.lines, &function.blocks, &next);
    let mut crossing = crossing::Crossing::new(&function.lines, &function.blocks, &next);
    let mut blocks: Vec<Option<Block>> = function.blocks.iter().map(|_| None).collect();
    let mut calls = Vec::new();
    for index in crossing.order() {
        let (range, behind_block) = (&function.blocks[index], crossing.codes[index]);
        let mut state = State::new(arguments);
        state.types = std::rc::Rc::clone(&types);
        for register in (0..31).filter(|register| short[index] & (1 << register) != 0) {
            state.limit(register, 32);
        }
        state.with_vectors(vectors[index], facts.shared_simd());
        if index == 0 {
            state.enter(parameters & !arguments, apart);
        }
        let after = live_after(&function.lines, range, function.live_out[index]);
        let start = function.lines.get(range.start).map_or(function.range.start, |line| line.pc);
        crossing.enter((index, start), &mut state, &mut blocks);
        let codes = flag_codes(&function.lines[range.clone()], behind_block);
        let mut term = Term::Fall;
        for (offset, line) in function.lines[range.clone()].iter().enumerate() {
            let Some(instruction) = &line.instruction else {
                state.emit(format!("/* .word at {:#x} */", line.pc));
                continue;
            };
            (state.flag_codes, state.pc, state.live) = (codes[offset].0, line.pc, after[offset]);
            let address = match line.kind {
                super::decode::Kind::Adr { target, .. } | super::decode::Kind::Literal { target, .. } => Some(target),
                super::decode::Kind::Adrp { page, .. } => Some(page),
                _ => None,
            };
            // Nothing reads the others any more.
            state.clobber(!(line.reads | after[offset] & !line.writes));
            let (sp, fp) = function.frame[range.start + offset];
            let fact = super::flow::Fact { ip: line.pc, word: line.word, kind: line.kind, memory: address, via: None };
            let text = || super::text::format(&fact);
            let result = match line.kind {
                super::decode::Kind::Call(target) => callee(target).1.map(|known| known.returned),
                _ => None,
            };
            let result = if let Some(Returned::Float(_)) = result { access::simd(0) } else { access::gpr(0) };
            let at = range.start + offset;
            let fold_result =
                is_call(line) && results::used_once((&function.lines, result), at, range.end, function.live_out[index]);
            let context = Context {
                kind: line.kind,
                bookkeeping: function.bookkeeping[range.start + offset],
                fold_result,
                pc: line.pc,
                address,
                sp,
                fp,
                flag_codes: codes[offset].1,
                live_out: function.live_out[index],
                live_after: after[offset],
                returned,
                returns_half: matches!(facts.return_ty(), "u32" | "i32"),
                passes: line.passes,
                callee: &callee,
                constant: &constant,
                literal: &|address, ty| floats::literal(image, address, ty),
                function: &function.range,
                text: &text,
            };
            if matches!(instruction.opcode, Opcode::BL) {
                let target = if let super::decode::Kind::Call(target) = line.kind { target } else { 0 };
                let count = callee(target).1.map_or(line.passes, |known| known.integers);
                let passed = (0..count).map(|r| state::trim(&state.read(r).text).to_owned()).collect();
                calls.push((line.pc, target, passed));
            }
            let behind = &function.lines[at + 1..range.end];
            if !results::has_operands_once(instruction, behind) {
                state.keep_calls(line.reads);
            }
            state.vector = vectors::leaves_vector(instruction);
            if behind_block != 0 && at + 1 == range.end {
                state.keep_flags_for_others(function.live_out[index]);
            }
            let flow = lift(&mut state, instruction, &context);
            // A call result read by this line is used up; one the line itself produced is not.
            state.consume(line.reads & !line.writes);
            state.keep_calls(results::read_again(&function.lines, at, range.end, function.live_out[index]));
            match flow {
                Flow::Next => {}
                Flow::Jump(target) => term = Term::Jump(target),
                Flow::Cond { cond, neg, target } => term = Term::Cond { cond, neg, target },
                Flow::Return(statement) => term = Term::Return(statement),
            }
        }
        // The branch has read the flags.
        state.flag_codes = behind_block;
        if behind_block != 0 {
            state.keep_flags_for_others(function.live_out[index]);
        }
        state.finish(function.live_out[index], 0);
        crossing.leave(index, &state);
        blocks[index] = Some(Block { start, stmts: state.statements, term });
    }
    calls.sort_by_key(|&(pc, ..)| pc);
    let mut blocks: Vec<Block> = blocks.into_iter().flatten().collect();
    // The first block names a parameter `arg_1`, and the others the variable that it is `x1`. What joins the blocks
    // looks for a name.
    for register in (0..=state::SRET).filter(|register| parameters & !arguments & !apart & (1 << register) != 0) {
        let (parameter, variable) = (state::parameter_name(register), format!("x{register}"));
        for text in blocks.iter_mut().flat_map(Block::texts) {
            *text = crate::idents::replace_ident(text, &parameter, &variable);
        }
    }
    Lifted { blocks, parameters, apart, returned, calls }
}

/// For each line of a block, the condition codes that it and those behind it read before the flags are set
/// anew, and those that only the lines behind it read. A line that sets them counts what comes behind it. `behind` are
/// those that other blocks read.
fn flag_codes(lines: &[Line], mut behind: u16) -> Vec<(u16, u16)> {
    let mut codes = vec![(0, 0); lines.len()];
    for (index, line) in lines.iter().enumerate().rev() {
        let Some(instruction) = &line.instruction else { continue };
        let read = compare::codes_read(instruction);
        codes[index] = (behind | read, behind);
        behind = if compare::sets_flags(instruction.opcode) { read } else { behind | read };
    }
    codes
}

/// `xref args TARGET` on arm64 code: the argument values at each direct call of the function.
pub fn args(image: &Image, spec: &str, out: &mut dyn Write) -> Res {
    let target = crate::cli::hex_address(spec)
        .or_else(|| image.symbols.iter().find(|(_, name)| name == spec).map(|(at, _)| *at))
        .ok_or_else(|| format!("{spec}: give an address or a function name"))?;
    let target = image.function_at(target).map_or(target, |f| f.start);
    let mut sites = 0;
    for range in &image.functions {
        let callee = |target| signature::of(image, target);
        let Some(function) = decode_function(image, range.clone(), &callee) else { continue };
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
