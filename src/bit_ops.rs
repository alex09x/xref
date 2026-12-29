/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Instructions that test or count bits, and a locked compare and exchange, as pseudo-C with the
//! flags they set. Starting with v0.14.6 a condition after one of them reads what it tested, and
//! after an instruction that stays a comment no older flags are read (#453, #473).

use iced_x86::{ConditionCode, Instruction, Mnemonic, OpKind, Register, RflagsBits};

use crate::c_step::{FnCtx, assign};
use crate::carry_alu::{bin_flag_needs, is_dirty};
use crate::cfg::Block;
use crate::expr::{FlagOp, Flags, State, cond_expr, mem_expr, num, reg_name};
use crate::idents::has_ident;
use crate::inlined_calls::flag_reads;
use crate::simplify::grouped;
use crate::wide_alu::op_byte_width;

/// The flags a condition can read. The x87 instructions change other bits that iced counts too.
pub const STATUS: u32 =
    RflagsBits::OF | RflagsBits::SF | RflagsBits::ZF | RflagsBits::AF | RflagsBits::CF | RflagsBits::PF;

pub fn reads_flags(ins: &Instruction) -> bool {
    ins.rflags_read() & STATUS != 0
}

pub fn changes_flags(ins: &Instruction) -> bool {
    ins.rflags_modified() & STATUS != 0
}

/// Whether `state.flags` says what `ins` left in the flags: everything the lifter computes flags for,
/// and what does not change them. After any other instruction the older flags are gone.
pub fn sets_known_flags(ins: &Instruction) -> bool {
    use Mnemonic as M;
    !changes_flags(ins)
        || matches!(
            ins.mnemonic(),
            M::Cmp | M::Test | M::Add | M::Sub | M::And | M::Or | M::Xor | M::Shl | M::Shr | M::Sar | M::Imul | M::Mul
        )
        || matches!(ins.mnemonic(), M::Adc | M::Sbb | M::Inc | M::Dec | M::Neg | M::Popcnt | M::Div | M::Idiv)
        || matches!(
            ins.mnemonic(),
            M::Xadd
                | M::Rol
                | M::Ror
                | M::Tzcnt
                | M::Lzcnt
                | M::Bt
                | M::Bts
                | M::Btr
                | M::Btc
                | M::Bsf
                | M::Bsr
                | M::Cmpxchg
                | M::Stc
                | M::Clc
        )
        || crate::float_alu::sets_flags(ins.mnemonic())
}

pub fn step(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, ins_idx: usize, block: &mut Block) -> bool {
    match ins.mnemonic() {
        Mnemonic::Bt | Mnemonic::Bts | Mnemonic::Btr | Mnemonic::Btc => bit_test(ctx, state, ins, ins_idx, block),
        Mnemonic::Tzcnt | Mnemonic::Lzcnt | Mnemonic::Bsf | Mnemonic::Bsr => count(ctx, state, ins, ins_idx, block),
        Mnemonic::Cmpxchg => exchange(ctx, state, ins, ins_idx, block),
        Mnemonic::Rol | Mnemonic::Ror => rotate(ctx, state, ins, ins_idx, block),
        Mnemonic::Shld | Mnemonic::Shrd => double_shift(ctx, state, ins, ins_idx, block),
        Mnemonic::Xadd | Mnemonic::Xchg => {
            swap(ctx, state, ins, ins_idx, block) || old_value(ctx, state, ins, ins_idx, block)
        }
        Mnemonic::Stc | Mnemonic::Clc => {
            // The other flags stay: `test edx, edx; stc; je`.
            let known = if ins.mnemonic() == Mnemonic::Stc { ("1", "0") } else { ("0", "1") };
            state.flags = Some(match state.flags.take() {
                // `ja` and `jbe` read the carry flag together with a result compared with 0.
                Some(flags) if flags.op != FlagOp::Known && flags.rhs == "0" => {
                    Flags { carry: Some(known.0.to_owned()), ..flags }
                }
                flags => {
                    let zero = |cc| cond_expr(cc, flags.as_ref());
                    let zero = flags.is_some().then(|| (zero(ConditionCode::e), zero(ConditionCode::ne)));
                    Flags::known(Some((known.0.to_owned(), known.1.to_owned())), zero)
                }
            });
            false
        }
        _ => false,
    }
}

/// The value of `text` before this instruction writes it, under a name of its own when `text` reads
/// the variable `written`.
fn before(ins: &Instruction, text: String, written: Option<&str>, name: &str, block: &mut Block) -> String {
    if !written.is_some_and(|written| has_ident(&text, written)) {
        return text;
    }
    let kept = format!("{name}_{:x}", ins.ip());
    block.stmts.push(format!("u64 {kept} = {text};"));
    kept
}

fn kept_bit(ins: &Instruction, bit: &str, block: &mut Block) -> String {
    let kept = format!("bit_{:x}", ins.ip());
    block.stmts.push(format!("u8 {kept} = {bit};"));
    kept
}

/// Whether an instruction of the same block reads the flags that `ins_idx` leaves.
fn is_read_here(ctx: &FnCtx<'_>, ins_idx: usize) -> bool {
    let block = ctx.ssa.metas[ins_idx].block;
    let later = ctx.ssa.insns.iter().zip(&ctx.ssa.metas).skip(ins_idx + 1).take_while(|(_, meta)| meta.block == block);
    later.map(|(ins, _)| ins).find(|ins| reads_flags(ins) || changes_flags(ins)).is_some_and(reads_flags)
}

fn defined<'a>(ctx: &'a FnCtx<'_>, ins_idx: usize) -> Option<&'a str> {
    ctx.ssa.metas[ins_idx].def_web.map(|web| ctx.ssa.webs[web].name.as_str())
}

/// `bt x, i` as `(x >> i) & 1` in the carry flag; `bts`, `btr` and `btc` also set, clear or flip it.
fn bit_test(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, ins_idx: usize, block: &mut Block) -> bool {
    let bits = u64::try_from(op_byte_width(ins) * 8).unwrap_or(64);
    let by_register = ins.op1_kind() == OpKind::Register;
    // With a register the bit can be in another word of memory.
    if ins.has_lock_prefix() || (by_register && ins.op0_kind() == OpKind::Memory) {
        return false;
    }
    let value = ctx.op(state, ins, 0);
    let value = if crate::carry_alu::is_pointer(ctx, &value) { crate::carry_alu::as_address(&value) } else { value };
    let place = if by_register {
        let index = ctx.op(state, ins, 1);
        index.parse::<u64>().map_or_else(|_| format!("({} & {})", grouped(&index), bits - 1), |n| num(n % bits))
    } else {
        num(ins.immediate(1) % bits)
    };
    let shifted = if place == "0" { value.clone() } else { format!("({} >> {place})", grouped(&value)) };
    let mut bit = format!("({} & 1)", grouped(&shifted));
    let mask = place
        .parse::<u32>()
        .map_or_else(|_| format!("({}1 << {place})", if bits == 64 { "(u64)" } else { "" }), |n| num(1 << n));
    let changed = match ins.mnemonic() {
        Mnemonic::Bts => format!("({} | {mask})", grouped(&value)),
        Mnemonic::Btr => format!("({} & ~{mask})", grouped(&value)),
        Mnemonic::Btc => format!("({} ^ {mask})", grouped(&value)),
        _ => {
            // What the bit is computed from may change before a condition reads it: a variable, or
            // memory. In the same block one condition reads it as it is when nothing does.
            let (_, _, _, changed, stores) = bin_flag_needs(ctx, ins_idx, false);
            let moves = is_dirty(&bit, &changed, stores) || (stores && ins.op0_kind() == OpKind::Memory);
            if moves || !is_read_here(ctx, ins_idx) || flag_reads(ctx.ssa, ins_idx) > 1 {
                bit = kept_bit(ins, &bit, block);
            }
            state.flags = Some(Flags::known(Some((format!("{bit} != 0"), format!("{bit} == 0"))), None));
            return true;
        }
    };
    if bin_flag_needs(ctx, ins_idx, false).0 {
        bit = kept_bit(ins, &bit, block);
    }
    let _ = assign(ctx, state, ins, ins_idx, changed, &mut block.stmts);
    state.flags = Some(Flags::known(Some((format!("{bit} != 0"), format!("{bit} == 0"))), None));
    true
}

/// `shld` and `shrd` by a constant: bits of the second value come in where those of the first have gone.
fn double_shift(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, ins_idx: usize, block: &mut Block) -> bool {
    let bits = u8::try_from(op_byte_width(ins) * 8).unwrap_or(64);
    let count = u64::from(bits.max(32));
    let Ok(places) = ins.try_immediate(2).map(|places| places % count) else { return false };
    if places == 0 || places >= u64::from(bits) || ins.op2_kind() == OpKind::Register {
        return false;
    }
    let values = [0, 1].map(|operand| ctx.types.as_number(&ctx.exact_op(state, ins, operand), false, bits));
    let up = ins.mnemonic() == Mnemonic::Shld;
    let part = |value: &str, up: bool, places: u64| {
        if up {
            return ctx.types.computed_in(&format!("({} << {places})", grouped(value)), u32::from(bits));
        }
        let places = places.to_string();
        format!("({} >> {places})", grouped(&ctx.types.moved_down(value, false, bits, &places)))
    };
    let text = format!("({} | {})", part(&values[0], up, places), part(&values[1], !up, u64::from(bits) - places));
    let text = if bits < 32 { crate::c_types::fit(&text, bits) } else { text };
    let _ = assign(ctx, state, ins, ins_idx, text, &mut block.stmts);
    true
}

/// `rol` and `ror` by a constant: what leaves the value on one side comes in on the other.
fn rotate(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, ins_idx: usize, block: &mut Block) -> bool {
    let bits = u8::try_from(op_byte_width(ins) * 8).unwrap_or(64);
    let places = ins.try_immediate(1).map(|places| places % u64::from(bits)).ok();
    if places == Some(0) {
        return false;
    }
    let written = defined(ctx, ins_idx).map(str::to_owned);
    // The zero flag stays from before.
    let zero = state.flags.take().and_then(|flags| {
        let zero = (cond_expr(ConditionCode::e, Some(&flags)), cond_expr(ConditionCode::ne, Some(&flags)));
        let changed = written.as_ref().is_none_or(|name| has_ident(&zero.0, name));
        (!changed && ins.op0_kind() != OpKind::Memory).then_some(zero)
    });
    state.flags = zero.clone().map(|zero| Flags::known(None, Some(zero)));
    let up = ins.mnemonic() == Mnemonic::Rol;
    let value = ctx.exact_op(state, ins, 0);
    let mut value = grouped(&ctx.types.as_number(&value, false, bits));
    if crate::cond::has_call(&value) {
        // The expression has the value twice, and the call runs once.
        let kept = format!("old_{:x}", ins.ip());
        block.stmts.push(format!("u{bits} {kept} = {};", crate::brackets::trim_parens(&value)));
        value = kept;
    }
    let (first, second) = if let Some(places) = places {
        (places.to_string(), (u64::from(bits) - places).to_string())
    } else if bits >= 32 {
        // The processor takes the count modulo the width.
        let mut by = grouped(&ctx.op(state, ins, 1));
        if crate::cond::has_call(&by) {
            let kept = format!("count_{:x}", ins.ip());
            block.stmts.push(format!("u8 {kept} = {};", crate::brackets::trim_parens(&by)));
            by = kept;
        }
        let last = bits - 1;
        (format!("({by} & {last})"), format!("({} & {last})", crate::brackets::negate(&by)))
    } else {
        return false;
    };
    let (left, right) = if up { (first, second) } else { (second, first) };
    let raised = format!("({value} << {left})");
    let raised = ctx.types.computed_in(&raised, u32::from(bits));
    let lowered = grouped(&ctx.types.moved_down(&value, false, bits, &right));
    let text = format!("({raised} | ({lowered} >> {right}))");
    // Bytes and words turn in an `int`.
    let text = if bits < 32 { crate::c_types::fit(&text, bits) } else { text };
    let set = assign(ctx, state, ins, ins_idx, text, &mut block.stmts);
    // The carry flag is the bit that has come in last: the lowest one of `rol`, the highest one of `ror`.
    let (_, _, _, changed, stores) = bin_flag_needs(ctx, ins_idx, false);
    // A count that is 0 leaves the flags alone.
    let carry = set.filter(|_| places.is_some() && ins.op0_kind() == OpKind::Register).map(|name| {
        let last = if ins.mnemonic() == Mnemonic::Rol { 0 } else { bits - 1 };
        let bit = if last == 0 { format!("({name} & 1)") } else { format!("(((u{bits}){name} >> {last}) & 1)") };
        let bit = if is_dirty(&bit, &changed, stores) { kept_bit(ins, &bit, block) } else { bit };
        (format!("{bit} != 0"), format!("{bit} == 0"))
    });
    if carry.is_some() || zero.is_some() {
        state.flags = Some(Flags::known(carry, zero));
    }
    true
}

/// `tzcnt` and `lzcnt` give the width for 0 and say so in the carry flag, `bsf` and `bsr` leave the
/// result undefined for 0 and say so in the zero flag.
fn count(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, ins_idx: usize, block: &mut Block) -> bool {
    let bits = op_byte_width(ins) * 8;
    if bits == 16 && ins.mnemonic() == Mnemonic::Bsr {
        return false;
    }
    let value = ctx.op(state, ins, 1);
    let value = if bits == 16 { format!("(u16){}", grouped(&value)) } else { value };
    let counts = matches!(ins.mnemonic(), Mnemonic::Tzcnt | Mnemonic::Lzcnt);
    // The flags say whether the operand was 0; it may change before a condition reads them.
    let (_, _, _, changed, stores) = bin_flag_needs(ctx, ins_idx, false);
    let read = flag_reads(ctx.ssa, ins_idx) > 0;
    let moves = is_dirty(&value, &changed, stores) || (stores && ins.op1_kind() == OpKind::Memory);
    let tested = if read && moves {
        let kept = format!("src_{:x}", ins.ip());
        block.stmts.push(format!("u64 {kept} = {value};"));
        kept
    } else if read {
        before(ins, value, defined(ctx, ins_idx), "src", block)
    } else {
        value
    };
    let long = if bits == 64 { "ll" } else { "" };
    let result = match ins.mnemonic() {
        Mnemonic::Tzcnt => format!("tzcnt{bits}({tested})"),
        Mnemonic::Lzcnt => format!("lzcnt{bits}({tested})"),
        Mnemonic::Bsf => format!("__builtin_ctz{long}({tested})"),
        _ => format!("({} - __builtin_clz{long}({tested}))", bits - 1),
    };
    let emitted = assign(ctx, state, ins, ins_idx, result.clone(), &mut block.stmts).unwrap_or(result);
    // A 16-bit result leaves the rest of the register, which the flags do not look at.
    let emitted = if bits == 16 { format!("(u16){emitted}") } else { emitted };
    let is_zero = |text: &str| Some((format!("{} == 0", grouped(text)), format!("{} != 0", grouped(text))));
    state.flags = Some(if counts {
        Flags::known(is_zero(&tested), is_zero(&emitted))
    } else {
        Flags::known(None, is_zero(&tested))
    });
    true
}

/// `lock cmpxchg [p], new` as the compare and swap it is: the zero flag says whether it was made.
fn exchange(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, ins_idx: usize, block: &mut Block) -> bool {
    let width = op_byte_width(ins);
    if !ins.has_lock_prefix() || ins.op0_kind() != OpKind::Memory || !matches!(width, 4 | 8) {
        return false;
    }
    let target = mem_expr(ctx.image, ctx.locations, state, ins);
    let place = target.strip_prefix('*').map_or_else(|| format!("&{target}"), str::to_owned);
    let (expected, new) = (state.reg(Register::RAX), ctx.op(state, ins, 1));
    let meta = &ctx.ssa.metas[ins_idx];
    let old = meta.def_web.map(|web| &ctx.ssa.webs[web]).filter(|web| web.total_reads > 0);
    let (set, clear) = if let Some(old) = old {
        // The value found there is read later.
        let compared = before(ins, expected, Some(&old.name), "expected", block);
        block.stmts.push(format!("{} = __sync_val_compare_and_swap({place}, {compared}, {new});", old.name));
        state.inline_regs.remove(&Register::RAX);
        state.regs.insert(Register::RAX, old.name.clone());
        // The instruction compares as many bits as it writes.
        let compared = if width == 4 { format!("(u32){}", grouped(&compared)) } else { grouped(&compared) };
        (format!("{} == {compared}", old.name), format!("{} != {compared}", old.name))
    } else {
        let done = format!("swapped_{:x}", ins.ip());
        block.stmts.push(format!("u8 {done} = __sync_bool_compare_and_swap({place}, {expected}, {new});"));
        (done.clone(), format!("!{done}"))
    };
    state.flags = Some(Flags::known(None, Some((set, clear))));
    true
}

/// `xchg rdi, rsi`: each register gets what the other one had (#579).
fn swap(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, ins_idx: usize, block: &mut Block) -> bool {
    let registers = [0, 1].map(|operand| ins.op_register(operand));
    let whole = registers.iter().all(|register| register.is_gpr32() || register.is_gpr64());
    if ins.mnemonic() != Mnemonic::Xchg || !whole {
        return false;
    }
    let [one, other] = [0, 1].map(|operand| ctx.exact_op(state, ins, operand));
    let values = [(registers[0], other), (registers[1], one)].map(|(register, text)| (register.full_register(), text));
    crate::string_ops::leave(ctx, state, ins, ins_idx, values.into(), block);
    true
}

/// `lock xadd [p], r` and `xchg [p], r`, which give `r` the value that was in memory (#492).
fn old_value(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, ins_idx: usize, block: &mut Block) -> bool {
    let adds = ins.mnemonic() == Mnemonic::Xadd;
    if ins.op0_kind() != OpKind::Memory || ins.op1_kind() != OpKind::Register || (adds && !ins.has_lock_prefix()) {
        return false;
    }
    let meta = &ctx.ssa.metas[ins_idx];
    if meta.partial_merge.is_some() {
        return false;
    }
    let target = mem_expr(ctx.image, ctx.locations, state, ins);
    let place = target.strip_prefix('*').map_or_else(|| format!("&{target}"), str::to_owned);
    let bits = op_byte_width(ins) * 8;
    let value = ctx.op(state, ins, 1);
    // -1 in 32 bits is 0xffffffff.
    let value = match crate::carry_cond::parse_const_u64(&value, 64) {
        Some(number) if adds && bits == 32 => {
            num(i64::from(u32::try_from(number & 0xffff_ffff).unwrap_or(0).cast_signed()).cast_unsigned())
        }
        _ => value,
    };
    let call = if adds {
        format!("__sync_fetch_and_add({place}, {value})")
    } else {
        format!("__atomic_exchange_n({place}, {value}, __ATOMIC_SEQ_CST)")
    };
    let full = ins.op1_register().full_register();
    state.inline_regs.remove(&full);
    state.rodata_ptrs.remove(&full);
    let old = meta.def_web.map(|web| &ctx.ssa.webs[web]).filter(|web| web.total_reads > 0);
    let name = if let Some(old) = old {
        old.name.clone()
    } else if adds && flag_reads(ctx.ssa, ins_idx) > 0 {
        format!("old_{:x}", ins.ip())
    } else {
        block.stmts.push(format!("{call};"));
        return true;
    };
    // The value goes into the variable that it is replaced by.
    let added = before(ins, value, adds.then_some(name.as_str()), "added", block);
    let call = if adds { format!("__sync_fetch_and_add({place}, {added})") } else { call };
    let declared = if old.is_some() { String::new() } else { format!("u{bits} ") };
    block.stmts.push(format!("{declared}{name} = {call};"));
    if old.is_some() {
        state.regs.insert(full, name.clone());
    }
    if adds {
        let width = u8::try_from(bits).unwrap_or(64);
        let sum = crate::simplify::simplify_linear(&format!("({name} + {added})")).replace(" + -", " - ");
        state.flags = Some(Flags::arith_width(FlagOp::Add(width), width, sum, name, added));
    }
    true
}

/// Gives each call whose result the instruction reads a statement of its own: a comment runs nothing.
pub fn name_calls(ctx: &FnCtx<'_>, state: &mut State, block: &mut Block) {
    for (reg, web) in state.read_webs.clone() {
        let name = &ctx.ssa.webs[web].name;
        let call = state.regs.get(&reg).filter(|value| crate::cond::has_call(value) && *value != name).cloned();
        if let Some(call) = call {
            block.stmts.push(format!("{name} = {call};"));
            state.regs.insert(reg, name.clone());
        }
    }
}

/// An instruction with no pseudo-C of its own as a comment, with what the registers it reads hold.
pub fn comment(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, block: &mut Block) {
    name_calls(ctx, state, block);
    let (numbers, written) = crate::sig::xmm::xmm_rw(&mut iced_x86::InstructionInfoFactory::new(), ins);
    let simd = |mask: u16| (0..16).filter(move |index| mask & (1 << index) != 0).map(crate::sig::xmm::zmm);
    let shown: Vec<String> = state
        .read_webs
        .iter()
        .map(|&(reg, _)| reg)
        .chain(simd(numbers))
        .filter_map(|reg| Some((reg, state.regs.get(&reg)?.clone())))
        .filter(|(reg, value)| *reg != Register::RSP && *value != reg_name(*reg))
        .map(|(reg, value)| format!("{} = {value}", reg_name(reg)))
        .collect();
    // What it left in the flags is not known, also for a form of an instruction lifted elsewhere.
    if changes_flags(ins) && !matches!(ins.mnemonic(), Mnemonic::Stc | Mnemonic::Clc) {
        state.flags = None;
    }
    let values = if shown.is_empty() { String::new() } else { format!("; {}", shown.join(", ")) };
    block.stmts.push(format!("/* {}{values} */", crate::scan::format(ins)));
    // The value from before is not what the instruction left (#567).
    for register in simd(written) {
        state.set_reg(register, reg_name(register));
    }
}

/// Whether `ins` is a shift by the constant 0, which changes neither the value nor the flags.
pub fn shifts_by_zero(ins: &Instruction) -> bool {
    matches!(ins.mnemonic(), Mnemonic::Shl | Mnemonic::Shr | Mnemonic::Sar)
        && ins.op1_kind() != OpKind::Register
        && ins.immediate(1) & if op_byte_width(ins) == 8 { 63 } else { 31 } == 0
}

/// The carry flag after a shift: the last bit that went out of `value`, kept before the shift writes
/// it.
pub fn shifted_out(ins: &Instruction, value: &str, bits: u64, lines: &mut Vec<String>) -> String {
    if ins.op1_kind() == OpKind::Register {
        return "cc_b".to_owned();
    }
    let by = ins.immediate(1) % if bits == 64 { 64 } else { 32 };
    let place = if ins.mnemonic() == Mnemonic::Shl { bits.checked_sub(by) } else { by.checked_sub(1) };
    let Some(place) = place.filter(|&place| by > 0 && place < bits) else { return "cc_b".to_owned() };
    let kept = format!("bit_{:x}", ins.ip());
    let shifted = if place == 0 { value.to_owned() } else { format!("({} >> {place})", grouped(value)) };
    lines.push(format!("u8 {kept} = ({} & 1);", grouped(&shifted)));
    format!("{kept} != 0")
}
