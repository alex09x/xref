/*
 * XRef — string instructions and the registers they leave behind (#527)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `movs`, `stos`, `scas`, `cmps` and `lods` move `rdi` and `rsi` past what they have read or written, and
//! a repeated one counts `rcx` down. The instruction itself stays a comment, and the registers that the code
//! reads afterwards get their values. After `repne scasb` or `repe cmpsb` the count depends on the memory:
//! the variable says which instruction set it, or `strlen` when the code looks for the end of a text.

use iced_x86::{FlowControl, Instruction, Mnemonic, OpKind, Register};

use crate::c_step::FnCtx;
use crate::cfg::Block;
use crate::cond::has_call;
use crate::expr::{State, reg_name};
use crate::idents::has_ident;
use crate::simplify::{addend, grouped, simplify_linear};

/// What an instruction does with the registers of its operands.
struct Form {
    /// The bytes of one element.
    size: i64,
    /// Whether `rsi` and `rdi` move.
    source: bool,
    target: bool,
    /// A repeated one ends early on what it finds.
    searches: bool,
}

fn form(ins: &Instruction) -> Option<Form> {
    use Mnemonic as M;
    let size = match ins.mnemonic() {
        M::Movsb | M::Stosb | M::Scasb | M::Cmpsb | M::Lodsb => 1,
        M::Movsw | M::Stosw | M::Scasw | M::Cmpsw | M::Lodsw => 2,
        M::Movsd | M::Stosd | M::Scasd | M::Cmpsd | M::Lodsd => 4,
        M::Movsq | M::Stosq | M::Scasq | M::Cmpsq | M::Lodsq => 8,
        _ => return None,
    };
    // `addr32 rep movsb` takes the low halves of the registers.
    let kinds = || (0..ins.op_count()).map(|operand| ins.op_kind(operand));
    let low = |kind| matches!(kind, OpKind::MemoryESEDI | OpKind::MemorySegESI) && crate::abi::ptr() == 8;
    if kinds().any(|kind| low(kind) || matches!(kind, OpKind::MemoryESDI | OpKind::MemorySegSI)) {
        return None;
    }
    let is = |names: [M; 4]| names.contains(&ins.mnemonic());
    let (moves, compares) =
        (is([M::Movsb, M::Movsw, M::Movsd, M::Movsq]), is([M::Cmpsb, M::Cmpsw, M::Cmpsd, M::Cmpsq]));
    let loads = is([M::Lodsb, M::Lodsw, M::Lodsd, M::Lodsq]);
    let scans = is([M::Scasb, M::Scasw, M::Scasd, M::Scasq]);
    ins.is_string_instruction().then_some(Form {
        size,
        source: moves || compares || loads,
        target: !loads,
        searches: compares || scans,
    })
}

/// The variable that holds `register` after the instruction, when the code reads it.
fn left(ctx: &FnCtx<'_>, register: Register, ins_idx: usize) -> Option<usize> {
    let keep_all = ctx.partial_slice || ctx.is_marked(&ctx.ssa.insns[ins_idx]);
    let mut webs = ctx.ssa.webs.iter().enumerate();
    let found = webs.find(|(_, web)| web.reg == register && web.defs.contains(&ins_idx));
    found.filter(|(_, web)| web.total_reads > 0 || keep_all).map(|(index, _)| index)
}

/// Whether the one reader of the variable `web` can have `text` in its place.
fn stands_in(ctx: &FnCtx<'_>, web: usize, ins_idx: usize, text: &str) -> bool {
    let found = &ctx.ssa.webs[web];
    if found.defs.len() != 1 || found.total_reads != 1 || found.init_from_arg.is_some() || ctx.partial_slice {
        return false;
    }
    let block = ctx.ssa.metas[ins_idx].block;
    let behind = || (ins_idx + 1..ctx.ssa.insns.len()).take_while(|&at| ctx.ssa.metas[at].block == block);
    let reader = behind().find(|&at| ctx.ssa.metas[at].web_of_read(found.reg) == Some(web));
    let Some(reader_at) = reader else { return false };
    // A call forgets the texts of the registers, also of one that the callee leaves alone.
    let calls = |at: usize| ctx.ssa.insns[at].flow_control() != iced_x86::FlowControl::Next;
    if (ins_idx + 1..reader_at).any(calls) {
        return false;
    }
    let reader = &ctx.ssa.insns[reader_at];
    if matches!(reader.mnemonic(), Mnemonic::Cmp | Mnemonic::Test) || reader.is_string_instruction() {
        return false;
    }
    // What the text names keeps its value.
    let mut named = ctx.ssa.webs.iter().filter(|web| has_ident(text, &web.name));
    if named.any(|web| web.defs.len() > usize::from(web.is_param.is_none())) {
        return false;
    }
    // An argument or a slot on the stack is memory, too, and the code can store something else there.
    let on_stack = |name: &str| {
        let place = name.starts_with("slot_") || name.starts_with("arg_");
        place && !ctx.ssa.webs.iter().any(|web| web.name == name)
    };
    let mut words = text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'));
    let reads_memory = text.contains(['*', '[']) || has_call(text) || words.any(on_stack);
    let changes = |at: usize| {
        let ins = &ctx.ssa.insns[at];
        matches!(ins.flow_control(), FlowControl::Call | FlowControl::IndirectCall)
            || ins.op0_kind() == iced_x86::OpKind::Memory
            || ins.is_string_instruction()
    };
    !reads_memory || !behind().any(changes)
}

/// `values` for the registers after the instruction, each when the code reads it. `rcx` comes last: the
/// others are computed with the count from before.
pub fn leave(
    ctx: &FnCtx<'_>,
    state: &mut State,
    ins: &Instruction,
    ins_idx: usize,
    values: Vec<(Register, String)>,
    block: &mut Block,
) {
    let mut named: Vec<(Register, String, String)> = Vec::new();
    for (register, text) in values {
        state.rodata_ptrs.remove(&register);
        let Some(web) = left(ctx, register, ins_idx) else { continue };
        if stands_in(ctx, web, ins_idx, &text) {
            state.inline_regs.insert(register, text);
        } else {
            named.push((register, ctx.ssa.webs[web].name.clone(), text));
        }
    }
    // A value that is computed with a variable set before it is kept first.
    for index in 1..named.len() {
        let (before, behind) = named.split_at_mut(index);
        let (register, _, text) = &mut behind[0];
        if before.iter().any(|(_, name, _)| has_ident(text, name)) {
            let kept = format!("{}_{:x}", reg_name(*register), ins.ip());
            block.stmts.push(format!("u64 {kept} = {text};"));
            *text = kept;
        }
    }
    for (register, name, text) in named {
        if name != text {
            block.stmts.push(format!("{name} = {text};"));
        }
        state.regs.insert(register, name);
    }
}

/// What `lods` puts into `rax`: the element at `rsi`, over the rest of the register for a small one.
fn loaded(ctx: &FnCtx<'_>, state: &State, (ins, ins_idx): (&Instruction, usize), size: i64) -> Option<String> {
    let from = state.regs.get(&Register::RSI)?;
    let value = format!("*(u{} *)({from})", size * 8);
    let web = left(ctx, Register::RAX, ins_idx)?;
    let kept = ctx.ssa.metas[ins_idx].partial_merge.filter(|_| ins.op0_register().size() < 4);
    let name = &ctx.ssa.webs[web].name;
    Some(kept.map_or_else(|| value.clone(), |bits| format!("(({name} & ~{:#x}) | {value})", (1u32 << bits) - 1)))
}

pub fn step(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, ins_idx: usize, block: &mut Block) -> bool {
    let Some(form) = form(ins) else { return false };
    let repeated = ins.has_rep_prefix() || ins.has_repne_prefix();
    // With the direction flag set the registers go down.
    let forward = !ctx.ssa.insns.iter().any(|ins| ins.mnemonic() == Mnemonic::Std);
    let [target, source, count] = [Register::RDI, Register::RSI, Register::RCX];
    crate::bit_ops::name_calls(ctx, state, block);
    let value =
        |state: &State, register: Register| state.regs.get(&register).cloned().unwrap_or_else(|| reg_name(register));
    let constant = |state: &State, register: Register| crate::carry_cond::parse_const_u64(&value(state, register), 64);
    // Windows counts its texts of 16-bit characters the same way.
    let length = match ins.mnemonic() {
        Mnemonic::Scasb => Some("strlen"),
        Mnemonic::Scasw if crate::abi::shadow() > 0 => Some("wcslen"),
        _ => None,
    };
    if let Some(function) = length.filter(|_| ins.has_repne_prefix() && forward)
        && constant(state, Register::RAX) == Some(0)
        && constant(state, count) == Some(u64::MAX)
        && [target, count].into_iter().any(|register| left(ctx, register, ins_idx).is_some())
    {
        let text = value(state, target);
        let both = [target, count].into_iter().all(|register| left(ctx, register, ins_idx).is_some());
        let length = if both {
            let name = format!("len_{:x}", ins.ip());
            block.stmts.push(format!("u64 {name} = {function}({text});"));
            name
        } else {
            format!("{function}({text})")
        };
        state.flags = None;
        let behind = simplify_linear(&format!("({} + ({length} + 1) * {})", addend(&text), form.size));
        leave(ctx, state, ins, ins_idx, vec![(target, behind), (count, format!("(-2 - {length})"))], block);
        return true;
    }
    crate::bit_ops::comment(ctx, state, ins, block);
    let mut moved = Vec::new();
    if !form.target {
        moved.push((
            Register::RAX,
            loaded(ctx, state, (ins, ins_idx), form.size).filter(|_| !repeated).unwrap_or_default(),
        ));
    }
    for (register, _) in [(target, form.target), (source, form.source)].into_iter().filter(|(_, goes)| *goes) {
        let step =
            if repeated { format!("{} * {}", grouped(&value(state, count)), form.size) } else { form.size.to_string() };
        if forward && !(repeated && form.searches) {
            moved.push((register, simplify_linear(&format!("({} + {step})", addend(&value(state, register))))));
        } else {
            moved.push((register, String::new()));
        }
    }
    if repeated {
        moved.push((count, if form.searches { String::new() } else { "0".to_owned() }));
    }
    let (known, unknown): (Vec<_>, Vec<_>) = moved.into_iter().partition(|(_, text)| !text.is_empty());
    leave(ctx, state, ins, ins_idx, known, block);
    let what = crate::scan::format(ins);
    let what = what.split(" [").next().unwrap_or_default();
    for (register, _) in unknown {
        name_result(ctx, state, (register, ins_idx), what, block);
    }
    true
}

/// `v_1 = eax; /* after cpuid */`: the variable of `register` has what an instruction left there that is only
/// a comment in the listing.
fn name_result(
    ctx: &FnCtx<'_>,
    state: &mut State,
    (register, ins_idx): (Register, usize),
    what: &str,
    block: &mut Block,
) {
    state.rodata_ptrs.remove(&register);
    let Some(web) = left(ctx, register, ins_idx) else { return };
    let name = ctx.ssa.webs[web].name.clone();
    block.stmts.push(format!("{name} = {}; /* after {what} */", reg_name(register)));
    state.inline_regs.remove(&register);
    state.regs.insert(register, name);
}

/// Names the general registers that `ins`, a comment in the listing, has changed (#579).
pub fn name_results(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, ins_idx: usize, block: &mut Block) {
    let what = format!("{:?}", ins.mnemonic()).to_ascii_lowercase();
    let webs = ctx.ssa.webs.iter().filter(|web| web.defs.contains(&ins_idx));
    let mut registers: Vec<Register> = webs.map(|web| web.reg).collect();
    registers.sort_unstable();
    registers.dedup();
    for register in registers {
        name_result(ctx, state, (register, ins_idx), &what, block);
    }
}
