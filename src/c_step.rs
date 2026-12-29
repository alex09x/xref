/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Per-instruction pseudo-C statement lifting, SSA web assignment/inlining, and call/branch lowering.

use std::collections::HashMap;
use std::fmt::Write;
use std::ops::Range;

use iced_x86::{ConditionCode, FlowControl, Instruction, Mnemonic, OpKind, Register};

use crate::callee_meta::is_target_noreturn;
use crate::calls::call_expr_abi;
use crate::cfg::{Block, Term};
use crate::expr::{Flags, MOVES, State, cond_expr, neg_cond_expr, op_expr, stack_name};
use crate::image::Image;
use crate::listing::{is_call, is_conditional_tail_call};
use crate::locations::Location;
use crate::runtime::RuntimeMap;
use crate::scan::branch_target;
use crate::simplify::simplify_ternary;
use crate::slice_parse::MarkKind;
use crate::ssa_cfg::gpr_idx;

mod assign;
mod moves;
mod notes;
use crate::ssa_webs::SsaCfg;
use crate::tables::Table;
use crate::type_facts::ReturnKind;
pub use assign::assign;
use moves::{step_move, step_stack};
use notes::{push_callee_note, push_dispatch_note, tail_call};

pub struct FnCtx<'a> {
    pub image: &'a Image,
    pub locations: &'a [Location],
    pub runtime: &'a RuntimeMap,
    pub tables: &'a [Table],
    pub function: &'a Range<u64>,
    pub ssa: &'a SsaCfg,
    pub ret_kind: ReturnKind,
    pub partial_slice: bool,
    pub mark_ip: Option<u64>,
    pub mark_targets: Option<&'a HashMap<u64, MarkKind>>,
    /// Scalar float type also left in xmm0 when the integer result was preferred.
    pub xmm0_note: Option<&'static str>,
    /// Set for a function that writes xmm registers or has a float ABI: xmm values live at a block
    /// end are carried in their homes.
    pub xmm_live: Option<&'a crate::xmm_live::XmmLive>,
    /// Indirect calls through constant records (vtables) and their possible targets.
    pub dispatches: &'a [crate::vtables::Dispatch],
    /// The names of single-precision parameters.
    pub singles: Vec<String>,
    /// Inlined chrono `timestamp_millis` sequences, named after their result.
    pub chrono: &'a crate::chrono_ms::Chrono,
    /// The types that the variables are declared with.
    pub types: crate::c_types::Types,
    /// In a Free Pascal or Delphi program: whether a call through a table passes the object that has it.
    pub slot_calls: HashMap<u64, crate::pascal::receiver::Receiver>,
    /// The same by the text of the call, for the notes behind it.
    pub receivers: std::cell::RefCell<crate::pascal::c_names::Receivers>,
}

impl FnCtx<'_> {
    pub fn op(&self, state: &mut State, instruction: &Instruction, idx: u32) -> String {
        if instruction.op_kind(idx) == OpKind::Memory
            && !self.ssa.stack.numbers.is_empty()
            && let Some(part) = crate::stack_numbers::part(&self.ssa.stack, instruction)
        {
            return part;
        }
        let text = op_expr(self.image, self.locations, state, instruction, idx);
        let text = crate::carry_alu::subscript(self, text);
        if instruction.op_kind(idx) == OpKind::Register && crate::widths::is_high(instruction.op_register(idx)) {
            // `ah` is the second byte of `rax`.
            let whole = self.types.as_number(&text, false, 32);
            return format!("(u8)({} >> 8)", crate::simplify::grouped(&whole));
        }
        // `mov eax, 0xfffffff5` and `al` is 0xf5.
        if instruction.op_kind(idx) == OpKind::Register
            && let bits @ (8 | 16) = instruction.op_register(idx).size() * 8
            && let Some(number) = crate::c_types::number(&text).filter(|number| number >> bits != 0)
        {
            return crate::expr::num(number & ((1 << bits) - 1));
        }
        let memory = instruction.op_kind(idx) == OpKind::Memory;
        if let Some(at) = state.cur_norm_sp.filter(|at| memory && self.ssa.stack.split.contains(at))
            && instruction.memory_size().size() == 16
            && instruction.memory_index() == Register::None
        {
            return crate::wide_slots::load(&self.types, state, at);
        }
        let address = memory.then(|| crate::float_alu::address::known(self, state, instruction)).flatten();
        let text = crate::float_alu::lift_operand(self.image, instruction, idx, text, address);
        // A register that was put aside, where other code keeps an integer or a shorter number.
        if memory
            && idx > 0
            && instruction.memory_size().size() == 16
            && let Some(Some(ty)) = state.cur_norm_sp.and_then(|at| self.ssa.stack.aside.get(&at))
        {
            return crate::float_alu::from_bits(self, text, ty);
        }
        if memory && idx > 0 { crate::float_alu::slot_number(self, instruction, text) } else { text }
    }

    /// The operand `idx` for an instruction whose result depends on where the operand ends: `edi` is the
    /// low half of a variable that can have more (#523). A sum does not need the cast, its low bits come
    /// from low bits.
    pub fn exact_op(&self, state: &mut State, instruction: &Instruction, idx: u32) -> String {
        let text = self.op(state, instruction, idx);
        let register = instruction.op_register(idx);
        // A stack slot can have more than the instruction reads of it.
        let memory = instruction.op_kind(idx) == OpKind::Memory;
        let part = memory
            || instruction.op_kind(idx) == OpKind::Register && register.is_gpr() && !crate::widths::is_high(register);
        let size = if memory { instruction.memory_size().size() } else { register.size() };
        let bits = u8::try_from(size * 8).unwrap_or(64);
        if part && self.types.is_wide(&text, bits) { crate::c_types::fit(&text, bits) } else { text }
    }

    pub fn mark_kind(&self, instruction: &Instruction) -> Option<MarkKind> {
        let ip = instruction.ip();
        self.mark_targets.and_then(|targets| targets.get(&ip).copied()).or_else(|| {
            self.mark_ip.is_some_and(|mip| ip <= mip && mip < instruction.next_ip()).then_some(MarkKind::Exact)
        })
    }

    pub fn is_marked(&self, instruction: &Instruction) -> bool {
        self.mark_kind(instruction).is_some()
    }
}

fn sync_insn_reads(ssa: &SsaCfg, state: &mut State, ins_idx: usize, ip: u64) {
    state.cur_norm_sp = ssa.stack.norm_by_ip.get(&ip).copied();
    state.cur_arg = ssa.stack.arg_by_ip.get(&ip).copied();
    state.cur_indexed = ssa.stack.indexed_by_ip.get(&ip).copied();
    match ssa.stack.rsp_by_ip.get(&ip) {
        Some(&norm) => state.regs.insert(Register::RSP, format!("&{}", stack_name(norm))),
        None if state.regs.get(&Register::RSP).is_some_and(|text| text.starts_with('&')) => {
            state.regs.remove(&Register::RSP)
        }
        None => None,
    };
    state.call_floats = Some(ssa.call_floats.get(&ip).copied().unwrap_or_default());
    let meta = &ssa.metas[ins_idx];
    state.read_webs.clear();
    state.read_webs.extend_from_slice(&meta.read_webs[..usize::from(meta.read_cnt)]);
    for &(reg, wid) in &meta.read_webs[..usize::from(meta.read_cnt)] {
        let val = state.inline_regs.remove(&reg).unwrap_or_else(|| ssa.webs[wid].name.clone());
        state.regs.insert(reg, val);
    }
}

pub fn flush_non_gpr_dirty(state: &mut State, lines: &mut Vec<String>) {
    for reg in std::mem::take(&mut state.dirty) {
        if gpr_idx(reg).is_none() {
            let (name, val) = (state.home(reg), state.reg(reg));
            if val != name {
                lines.push(format!("{name} = {val};"));
            }
            state.regs.insert(reg, name);
        }
    }
}

/// Flushes at the end of a block whose last instruction is `ip` (`None`: nothing is read after it).
pub fn flush_block_end(ctx: &FnCtx<'_>, state: &mut State, ip: Option<u64>, lines: &mut Vec<String>) {
    match ctx.xmm_live {
        Some(live) => live.flush(state, ip.map_or(0, |ip| live.after(ip)), ip.unwrap_or(0), lines),
        None => flush_non_gpr_dirty(state, lines),
    }
    if let (Some(stack), Some(ip)) = (&ctx.ssa.fpu, ip) {
        crate::fpu::flush(stack, state, ip, lines);
    }
}

/// `ret` as a `return` statement.
fn step_return(ctx: &FnCtx<'_>, state: &mut State, block: &mut Block) {
    // Read xmm0 before the flush so a float result returns its expression, not `zmm0`.
    let float_ret = matches!(ctx.ret_kind, ReturnKind::Float(_));
    let xmm0 = (float_ret || ctx.xmm0_note.is_some()).then(|| state.reg(Register::ZMM0));
    flush_block_end(ctx, state, None, &mut block.stmts);
    let mut ret = match ctx.ret_kind {
        ReturnKind::VoidUnused => "return; /* callers ignore rax */".to_owned(),
        ReturnKind::Void => "return;".to_owned(),
        ReturnKind::Pair => format!("return ({}, {});", state.reg(Register::RAX), state.reg(Register::RDX)),
        // The type of the function cuts the value itself.
        ReturnKind::Single("u32" | "i32") => {
            format!("return {};", crate::c_types::stored(&state.reg(Register::RAX), 32))
        }
        ReturnKind::Single(ty) => {
            let value = state.reg(Register::RAX);
            // `eax` has zeros above it, and an `i32` below 0 would go on with its sign.
            let long = matches!(ty, "unk64" | "u64" | "i64" | "usize");
            let short = long && ctx.types.declared_type(&value) == Some("i32");
            if short { format!("return (u32){value};") } else { format!("return {value};") }
        }
        ReturnKind::NoReturn => format!("return {};", state.reg(Register::RAX)),
        ReturnKind::Float(_) => format!("return {};", xmm0.clone().unwrap_or_default()),
        ReturnKind::Extended => format!("return {};", crate::fpu::lift::peek(state, 0)),
    };
    if let (Some(ty), Some(value), false) = (ctx.xmm0_note, xmm0, float_ret) {
        let _ = write!(ret, " /* xmm0 = {value} ({ty}) */");
    }
    block.term = Term::Return(ret);
}

#[allow(clippy::too_many_lines)] // One arm for each way that the code goes on.
fn step_flow(ctx: &FnCtx<'_>, state: &mut State, instruction: &Instruction, ins_idx: usize, block: &mut Block) -> bool {
    match instruction.flow_control() {
        FlowControl::Return => step_return(ctx, state, block),
        FlowControl::Interrupt | FlowControl::Exception => {
            if !matches!(&block.term, Term::Return(s) if !s.is_empty()) {
                flush_block_end(ctx, state, None, &mut block.stmts);
                block.term = Term::Return("unreachable();".to_owned());
            }
        }
        FlowControl::Call | FlowControl::IndirectCall => {
            let meta = &ctx.ssa.metas[ins_idx];
            let regs = notes::limited(ctx, instruction, crate::outgoing::registers(state, &meta.call_arg_regs));
            crate::outgoing::keep_pushed(ctx, state, instruction);
            state.stack_args = crate::outgoing::args(ctx, state, instruction, (regs.len(), meta.call_arg_regs.len()));
            let stack_args = state.stack_args.len();
            if let Some(stack) = &ctx.ssa.fpu {
                let values = stack.arguments(instruction.ip(), state);
                state.stack_args.extend(values);
            }
            state.call = ctx.ssa.stack.passed.call(instruction.ip());
            notes::cut_signed(ctx, state, instruction, regs);
            let (target, call, float_ret) =
                call_expr_abi(ctx.image, ctx.locations, ctx.runtime, state, instruction, Some(regs));
            push_callee_note(ctx, state, target, &mut block.stmts);
            push_dispatch_note(ctx, instruction, target, &mut block.stmts);
            notes::keep_receiver(ctx, instruction, &call);
            state.clear_scratch();
            crate::outgoing::called(ctx, state, instruction, stack_args);
            state.clobber_xmm(ctx.xmm_live.map_or(u16::MAX, |live| live.clobbers(instruction.ip())));
            if !ctx.partial_slice && target.is_some_and(|t| is_target_noreturn(ctx.image, ctx.runtime, t)) {
                flush_block_end(ctx, state, None, &mut block.stmts);
                block.term = Term::Return(format!("{call};"));
            } else if ctx.ssa.fpu.as_ref().is_some_and(|stack| stack.has_result(instruction.ip())) {
                let name = format!("fp_{:x}", instruction.ip());
                block.stmts.push(format!("{} {name} = {call};", crate::fpu::F80));
                state.x87.push(name);
            } else if let Some(ty) = float_ret {
                // The callee returns a scalar float in xmm0: name it like a lifted float result.
                let name = format!("fp_{:x}", instruction.ip());
                block.stmts.push(format!("{ty} {name} = {call};"));
                if ty == crate::sig::xmm::F32 {
                    state.singles.insert(name.clone());
                }
                state.set_reg(Register::ZMM0, name);
                let _ = state.reg(Register::ZMM0);
            } else if meta.can_inline && !ctx.is_marked(instruction) && call.len() <= 56 {
                // A call in an expression has the type of the function, and so has a name for it.
                let short = crate::abi::ptr() == 4 || ctx.types.is_short_call(&call);
                let ty = if short { "u32" } else { "unk64" };
                let pending = crate::inlined_calls::Pending::new(&call, block.stmts.len(), instruction.ip(), ty);
                state.pending_calls.push(pending);
                state.inline_regs.insert(Register::RAX, call);
            } else if meta.call_ret_used.1 {
                let wa = meta.def_web.map_or("rax", |w| ctx.ssa.webs[w].name.as_str());
                let wd = meta.rdx_def_web.map_or("rdx", |w| ctx.ssa.webs[w].name.as_str());
                block.stmts.push(format!("({wa}, {wd}) = {call};"));
            } else if meta.call_ret_used.0 || ctx.partial_slice {
                let wa = meta.def_web.map_or("rax", |w| ctx.ssa.webs[w].name.as_str());
                block.stmts.push(format!("{wa} = {call};"));
            } else {
                block.stmts.push(format!("{call};"));
            }
        }
        FlowControl::ConditionalBranch => {
            let cc = instruction.condition_code();
            // Flush first: carrying xmm values may rename what the pending flags read.
            flush_block_end(ctx, state, Some(instruction.ip()), &mut block.stmts);
            let (mut cond, neg) = (cond_expr(cc, state.flags.as_ref()), neg_cond_expr(cc, state.flags.as_ref()));
            if is_conditional_tail_call(instruction, ctx.function) {
                let mut lines = Vec::new();
                // The way that does not jump goes on with every register and argument as it was.
                let kept = (state.regs.clone(), state.pushed.clone(), state.outgoing.clone(), state.stores.clone());
                let call = tail_call(ctx, state, instruction, ins_idx, &mut lines);
                (state.regs, state.pushed, state.outgoing, state.stores) = kept;
                if ctx.ret_kind.is_void() {
                    lines.extend([format!("{call};"), "return;".to_owned()]);
                } else {
                    lines.push(format!("return {call};"));
                }
                crate::inlined_calls::name_in(state, block, instruction.ip(), &mut cond, &mut lines);
                block.stmts.extend(crate::cfg::wrap_if(&cond, &lines, None));
                return true;
            }
            block.term = Term::Cond { cond, neg, target: instruction.near_branch_target() };
        }
        FlowControl::UnconditionalBranch | FlowControl::IndirectBranch => {
            if let Some(table) = ctx.tables.iter().find(|t| t.jumps_at(instruction.ip())) {
                let fallback = ctx.op(state, instruction, 0);
                let idx = state.switch_idx.take().unwrap_or(fallback);
                flush_block_end(ctx, state, Some(instruction.ip()), &mut block.stmts);
                block.term = Term::Switch { idx, base: table.base, arms: table.arms.clone() };
            } else if is_call(instruction, ctx.function) || instruction.flow_control() == FlowControl::IndirectBranch {
                let call = tail_call(ctx, state, instruction, ins_idx, &mut block.stmts);
                flush_block_end(ctx, state, Some(instruction.ip()), &mut block.stmts);
                if ctx.ret_kind.is_void() {
                    block.stmts.push(format!("{call};"));
                    block.term = Term::Return("return;".to_owned());
                } else {
                    block.term = Term::Return(format!("return {call};"));
                }
            } else if let Some(target) = branch_target(instruction) {
                flush_block_end(ctx, state, Some(instruction.ip()), &mut block.stmts);
                block.term = Term::Jump(target);
            }
        }
        _ => return false,
    }
    true
}

pub fn step(ctx: &FnCtx<'_>, state: &mut State, instruction: &Instruction, ins_idx: usize, block: &mut Block) {
    sync_insn_reads(ctx.ssa, state, ins_idx, instruction.ip());
    // After the reads are synced: an input of an inlined chrono `timestamp_millis` reads its
    // current value.
    let note = if ctx.chrono.found.is_empty() { None } else { crate::chrono_ms::before(ctx, state, instruction) };
    crate::inlined_calls::settle(ctx, state, instruction, ins_idx, block);
    let from = block.stmts.len();
    crate::outgoing::overwrite(ctx, state, instruction);
    crate::outgoing::keep_passed(ctx, state, instruction, ins_idx, &mut block.stmts);
    let index = state.switch_idx.clone();
    step_instruction(ctx, state, instruction, ins_idx, block);
    if state.switch_idx == index {
        crate::outgoing::keep_index(ctx, state, instruction, (from, &mut block.stmts));
    }
    let meta = &ctx.ssa.metas[ins_idx];
    for web in [meta.def_web, meta.rdx_def_web].into_iter().flatten() {
        crate::outgoing::assigned(state, &ctx.ssa.webs[web].name);
    }
    if !crate::bit_ops::sets_known_flags(instruction) {
        state.flags = None;
    }
    if !crate::bit_ops::changes_flags(instruction) && instruction.flow_control() == FlowControl::Next {
        crate::kept_flags::keep(ctx, state, instruction, ins_idx, from, block);
    }
    crate::inlined_calls::order(state, block, from);
    crate::inlined_calls::keep(ctx.ssa, ins_idx, state, block);
    block.stmts.extend(note);
}

/// The operand `operand` of a test: the constant when the register holds one and the code compares it with
/// itself or with another constant (#520).
fn tested(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, operand: u32) -> String {
    let text = ctx.exact_op(state, ins, operand);
    let other = 1 - operand;
    let register = ins.op_register(operand);
    let fixed = ins.op_kind(operand) == OpKind::Register
        && match ins.op_kind(other) {
            OpKind::Register => ins.op_register(other) == register,
            kind => kind != OpKind::Memory,
        };
    let known = if fixed { state.saved(&state.const_saved, register) } else { None };
    known.filter(|value| value == "0").unwrap_or(text)
}

/// The way of an entry from a jump table to the jump: the index is kept for the `switch`, and nothing is left to do.
/// clang reads the entry in front of a loop when the index does not change in it. Then the variable of the register has
/// the index over the end of the block (#617).
fn step_table(
    ctx: &FnCtx<'_>,
    state: &mut State,
    instruction: &Instruction,
    ins_idx: usize,
    lines: &mut Vec<String>,
) -> bool {
    let meta = &ctx.ssa.metas[ins_idx];
    let leave = |state: &mut State, lines: &mut Vec<String>| {
        let Some(web) = meta.def_web.filter(|_| instruction.op0_kind() == OpKind::Register) else { return };
        let register = instruction.op0_register().full_register();
        let mut own = ctx
            .tables
            .iter()
            .filter(|table| table.loads_at(instruction.ip()) || table.carriers.contains(&instruction.ip()));
        // The jump of the same block takes the index as it is.
        let block = |ip: &u64| ctx.ssa.ip_to_idx.get(ip).map(|&at| ctx.ssa.metas[at].block);
        if own.any(|table| table.jump.as_ref().and_then(block).is_some_and(|block| block != meta.block))
            && let Some(index) = state.switch_idx.take()
        {
            let name = &ctx.ssa.webs[web].name;
            if index != *name {
                lines.push(format!("{name} = {index};"));
            }
            state.inline_regs.remove(&register);
            state.set_reg(register, name.clone());
            state.switch_idx = Some(name.clone());
        }
    };
    if ctx.tables.iter().any(|table| table.carriers.contains(&instruction.ip())) {
        if state.switch_idx.is_none() {
            // The load stands in another block.
            let loaded = |register: Register| {
                let web = meta.web_of_read(register)?;
                let entry = |&at: &usize| {
                    let ip = ctx.ssa.insns[at].ip();
                    ctx.tables.iter().any(|table| table.loads_at(ip) || table.carriers.contains(&ip))
                };
                ctx.ssa.webs[web].defs.iter().all(entry).then(|| ctx.ssa.webs[web].name.clone())
            };
            let operands = [instruction.op0_register(), instruction.op1_register(), instruction.memory_base()];
            state.switch_idx = operands.into_iter().chain([instruction.memory_index()]).find_map(loaded);
        }
        if instruction.mnemonic() == Mnemonic::Mov && instruction.op1_kind() == OpKind::Memory {
            // The place on the stack has the index, as the store below leaves it.
            state.switch_idx = Some(ctx.op(state, instruction, 1));
        } else if instruction.op0_kind() == OpKind::Memory
            && let Some(index) = state.switch_idx.take()
        {
            let place = ctx.op(state, instruction, 0);
            lines.push(format!("{place} = {index};"));
        }
        leave(state, lines);
        return true;
    }
    let Some(table) = ctx.tables.iter().find(|t| t.loads_at(instruction.ip())) else { return false };
    state.switch_idx = Some(if let Some((register, by)) = table.multiplied {
        let scaled = state.reg(register);
        let plain = crate::brackets::trim_parens(&scaled);
        let index =
            plain.strip_suffix(&format!(" << {}", by.ilog2())).or_else(|| plain.strip_suffix(&format!(" * {by}")));
        index.map_or_else(|| format!("({scaled} / {by})"), str::to_owned)
    } else {
        let _ = state.reg(instruction.memory_base());
        state.reg(instruction.memory_index())
    });
    // `jmp [rax*8+T]` dispatches and jumps in one instruction.
    if instruction.flow_control() == FlowControl::IndirectBranch {
        return false;
    }
    leave(state, lines);
    true
}

/// `or edx, -1` sets all bits.
fn sets_all_bits(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, ins_idx: usize, block: &mut Block) -> bool {
    if ins.mnemonic() != Mnemonic::Or || crate::sig::sets_anew(ins).is_none() {
        return false;
    }
    let bits = u8::try_from(ins.op0_register().size() * 8).unwrap_or(64);
    let ones = crate::expr::num(u64::MAX >> (64 - bits));
    let _ = assign(ctx, state, ins, ins_idx, ones.clone(), &mut block.stmts);
    state.flags = Some(Flags::test_width(ones, bits));
    true
}

fn step_instruction(ctx: &FnCtx<'_>, state: &mut State, instruction: &Instruction, ins_idx: usize, block: &mut Block) {
    if step_stack(ctx, state, instruction, &mut block.stmts) {
        return;
    }
    let mnemonic = instruction.mnemonic();
    if step_table(ctx, state, instruction, ins_idx, &mut block.stmts) {
        return;
    }
    if step_flow(ctx, state, instruction, ins_idx, block) {
        return;
    }
    if crate::float_alu::step_u64_conversion_idiom(ctx, state, instruction, ins_idx, block) {
        return;
    }
    if crate::float_alu::step(ctx, state, instruction, ins_idx, block) {
        return;
    }
    // Float compares (`ucomisd`, `vucomiss`, ...) set float flags in `float_alu`.
    if mnemonic == Mnemonic::Cmp {
        let bits = u8::try_from(crate::wide_alu::op_byte_width(instruction) * 8).unwrap_or(64);
        let (lhs, rhs) = (tested(ctx, state, instruction, 0), ctx.exact_op(state, instruction, 1));
        let (lhs, mut rhs) = ctx.types.sides(&lhs, &rhs, u32::from(bits));
        let (mut signed, mut cuts) = (ctx.types.signed(&lhs, &rhs, bits), false);
        // The constant of `cmp si, 0xffff` is -1 only for a variable that can be below 0 (#544).
        if let Some(value) = crate::carry_cond::parse_const_u64(&rhs, bits).filter(|_| bits < 64) {
            if bits < 32 {
                signed = (false, false);
                // `movsx si, sil; cmp si, 0xff; ja` compares 16 bits without a sign (#582).
                cuts = ctx.types.is_negative(&lhs);
            }
            // One of 32 bits has no upper half.
            if bits < 32 && !ctx.types.is_negative(&lhs) || bits == 32 && !rhs.starts_with('-') {
                rhs = crate::expr::num(value);
            }
        }
        state.flags = Some(Flags { signed, cuts, ..Flags::from_cmp_width(mnemonic, lhs, rhs, bits) });
        return;
    }
    if mnemonic == Mnemonic::Test {
        let bits = u8::try_from(crate::wide_alu::op_byte_width(instruction) * 8).unwrap_or(64);
        let (lhs, rhs) = (tested(ctx, state, instruction, 0), tested(ctx, state, instruction, 1));
        // `test al, 1`: the constant takes the bits it needs.
        let masked = instruction.op1_kind() != OpKind::Register && !rhs.starts_with('-');
        let lhs = if masked { crate::c_types::stored(&lhs, usize::from(bits)).to_owned() } else { lhs };
        let tested = if lhs == rhs { lhs } else { format!("({lhs} & {rhs})") };
        state.flags = Some(Flags::test_width(tested, bits));
        return;
    }
    if instruction.condition_code() != ConditionCode::None {
        let cond = cond_expr(instruction.condition_code(), state.flags.as_ref());
        let opposite = neg_cond_expr(instruction.condition_code(), state.flags.as_ref());
        let expr = if instruction.op_count() == 1 {
            cond
        } else {
            let (prev, mut src) = (ctx.op(state, instruction, 0), ctx.op(state, instruction, 1));
            if instruction.op1_kind() == OpKind::Register
                && let Some(c) = state.saved(&state.const_saved, instruction.op1_register())
            {
                src = c;
            }
            let bits = u32::try_from(crate::wide_alu::op_byte_width(instruction) * 8).unwrap_or(64);
            let (src, prev) = ctx.types.arms(&src, &prev, bits);
            simplify_ternary((&cond, &opposite), &src, &prev)
        };
        let _ = assign(ctx, state, instruction, ins_idx, expr, &mut block.stmts);
        return;
    }
    if sets_all_bits(ctx, state, instruction, ins_idx, block) {
        return;
    }
    let dst_reg = (instruction.op0_kind() == OpKind::Register).then(|| instruction.op0_register().full_register());
    let zeroing = (matches!(mnemonic, Mnemonic::Xor | Mnemonic::Sub | Mnemonic::Xorps | Mnemonic::Xorpd | Mnemonic::Pxor)
        && dst_reg.is_some()
        && instruction.op1_kind() == OpKind::Register
        && instruction.op0_register() == instruction.op1_register())
        // `vxorps x, y, y`: the VEX form zeroes `x` from two equal sources.
        || (instruction.op_count() == 3 && crate::sig::xmm::xmm_zero_idiom(instruction).is_some());
    if zeroing {
        let _ = assign(ctx, state, instruction, ins_idx, "0".to_owned(), &mut block.stmts);
        // SSE/VEX xors leave RFLAGS alone: a `vxorps` between `test` and `je` keeps the test.
        if matches!(mnemonic, Mnemonic::Xor | Mnemonic::Sub) {
            state.flags = Some(Flags::test("0".to_owned()));
        }
        return;
    }
    // A `ymm`/`zmm` move (`vmovdqu ymm0, [rsi]`) copies 32 or 64 bytes; no C type here holds it.
    let wide = (0..instruction.op_count()).any(|i| match instruction.op_kind(i) {
        OpKind::Register => instruction.op_register(i).size() > 16,
        OpKind::Memory => instruction.memory_size().size() > 16,
        _ => false,
    });
    // `movsd` is the SSE move and the string move of 4 bytes (#485).
    if MOVES.contains(&mnemonic) && !wide && !instruction.is_string_instruction() {
        step_move(ctx, state, instruction, ins_idx, dst_reg, block);
        return;
    }
    if crate::bit_ops::step(ctx, state, instruction, ins_idx, block)
        || crate::wide_alu::step_wide_or_carry(ctx, state, instruction, ins_idx, block)
        || crate::carry_alu::step_bin(ctx, state, instruction, ins_idx, block)
        || crate::carry_alu::step_unary(ctx, state, instruction, ins_idx, block)
    {
        return;
    }
    if !crate::string_ops::step(ctx, state, instruction, ins_idx, block) {
        crate::bit_ops::comment(ctx, state, instruction, block);
        crate::string_ops::name_results(ctx, state, instruction, ins_idx, block);
    }
}
