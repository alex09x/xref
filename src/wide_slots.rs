/*
 * XRef — moves of 16 bytes to and from the stack
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `movups xmm0, [rdi]; movups [rsp], xmm0` copies two fields of a structure at once, and the code behind it
//! reads each of them on its own. Such a move is two of 8 bytes in pseudo-C. A number that the compiler puts
//! aside with all of its register is still a number (#568).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;

use iced_x86::{FlowControl, Instruction, Mnemonic, OpKind, Register};

use crate::brackets::trim_parens;
use crate::c_step::FnCtx;
use crate::c_types::Types;
use crate::expr::{State, stack_name};
use crate::image::Image;
use crate::sig::xmm::{F64, FloatParam, reg_operand, xmm_index};
use crate::ssa_webs::SsaCfg;
use crate::stack_frame::StackSlot;

/// The accesses of 8 and 16 bytes in [`StackSlot::widths_mask`].
const HALF: u8 = 0x08;
const WHOLE: u8 = 0x10;

/// The places among `moves` of 16 bytes that hold two values of 8 bytes: the code takes one of the halves, or
/// another move of 16 bytes begins in the middle. `slots` get both halves.
pub fn split(slots: &mut BTreeMap<i64, StackSlot>, moves: &BTreeSet<i64>) -> BTreeSet<i64> {
    let mut found = BTreeSet::new();
    loop {
        let halves = |at: i64, slots: &BTreeMap<i64, StackSlot>| {
            let fits = |at: i64| slots.get(&at).is_none_or(|slot| slot.widths_mask & !(HALF | WHOLE) == 0);
            let parted =
                slots.contains_key(&(at + 8)) || slots.get(&at).is_some_and(|slot| slot.widths_mask & HALF != 0);
            parted && fits(at) && fits(at + 8)
        };
        let Some(&at) = moves.iter().find(|&&at| !found.contains(&at) && halves(at, slots)) else { return found };
        for half in [at, at + 8] {
            let slot = slots.entry(half).or_insert_with(|| StackSlot::at(half));
            if half != at && !moves.contains(&half) {
                slot.writes += 1;
            }
            slot.widths_mask = slot.widths_mask & !WHOLE | HALF;
            slot.max_width = 8;
        }
        found.insert(at);
    }
}

/// The type of the number in the `xmm` register `index` at `insns[at]`: that of the instruction before it that
/// has set it, or of the parameter that it is.
fn number_in(
    image: &Image,
    insns: &[Instruction],
    at: usize,
    index: u8,
    params: &[FloatParam],
) -> Option<&'static str> {
    let register = crate::sig::xmm::zmm(index);
    let sets = |ins: &&Instruction| {
        ins.op0_kind() == OpKind::Register && ins.op0_register().full_register() == register && ins.op_count() > 1
    };
    let calls = |ins: &Instruction| matches!(ins.flow_control(), FlowControl::Call | FlowControl::IndirectCall);
    let Some(set_at) = insns[..at].iter().rposition(|ins| sets(&ins) || calls(ins)) else {
        return params.iter().find(|param| param.index == index).map(|param| param.ty);
    };
    let set = &insns[set_at];
    if calls(set) {
        // The result of the call.
        let target = crate::graph::call_target(image, set).filter(|_| index == 0)?;
        return crate::sig::callee_float_abi(image, target).1;
    }
    if set.is_string_instruction() || is_whole_move(set) {
        return None;
    }
    if crate::sig::xmm::xmm_zero_idiom(set).is_some() {
        // 0.0 of the type that the register has otherwise.
        return number_in(image, insns, set_at, index, params);
    }
    if crate::sig::xmm::is_reg_copy(set) {
        return number_in(image, insns, set_at, reg_operand(set, 1)?, params);
    }
    crate::float_alu::masked_type(image, insns, set_at).or_else(|| crate::sig::xmm::result_width(set.mnemonic()))
}

/// Whether `ins` stores the lower 8 bytes of a register, a number or anything else.
pub fn stores_half(ins: &Instruction) -> bool {
    use Mnemonic as M;
    let moves = matches!(ins.mnemonic(), M::Movlps | M::Movlpd | M::Vmovlps | M::Vmovlpd | M::Movq | M::Vmovq);
    moves && ins.op0_kind() == OpKind::Memory && reg_operand(ins, 1).is_some()
}

/// Whether `ins` moves 16 bytes between a register and memory.
fn is_whole_move(ins: &Instruction) -> bool {
    use Mnemonic as M;
    let moves = matches!(
        ins.mnemonic(),
        M::Movaps
            | M::Movapd
            | M::Movups
            | M::Movupd
            | M::Movdqa
            | M::Movdqu
            | M::Vmovaps
            | M::Vmovapd
            | M::Vmovups
            | M::Vmovupd
            | M::Vmovdqa
            | M::Vmovdqu
    );
    moves && (0..ins.op_count()).any(|operand| ins.op_kind(operand) == OpKind::Memory) && ins.memory_size().size() == 16
}

/// The slots where all moves of 16 bytes put a number aside, with its type when all have the same.
pub fn put_aside(
    image: &Image,
    insns: &[Instruction],
    places: &HashMap<u64, i64>,
    params: &[FloatParam],
) -> BTreeMap<i64, Option<&'static str>> {
    let mut numbers: BTreeMap<i64, Option<&'static str>> = BTreeMap::new();
    let mut others = BTreeSet::new();
    for (index, ins) in insns.iter().enumerate().filter(|(_, ins)| is_whole_move(ins)) {
        let Some(&at) = places.get(&ins.ip()).filter(|_| ins.op0_kind() == OpKind::Memory) else { continue };
        let number = reg_operand(ins, 1).and_then(|register| number_in(image, insns, index, register, params));
        if number.is_some() {
            let known = numbers.entry(at).or_insert(number);
            *known = known.filter(|&known| Some(known) == number);
        } else {
            others.insert(at);
        }
    }
    numbers.retain(|at, _| !others.contains(at));
    numbers
}

/// The stack slots that only instructions for numbers in floating point read and write, with the type of the
/// numbers (#565).
pub fn numbers(
    image: &Image,
    ssa: &SsaCfg,
    params: &[FloatParam],
) -> impl Iterator<Item = (i64, &'static str)> + use<> {
    let mut found: HashMap<i64, Option<&'static str>> = HashMap::new();
    for (index, ins) in ssa.insns.iter().enumerate() {
        let Some(&at) = ssa.stack.norm_by_ip.get(&ins.ip()) else { continue };
        if ssa.stack.numbers.contains_key(&at) {
            continue;
        }
        // 0 has the same bits in every type.
        if ins.mnemonic() == Mnemonic::Mov && crate::scan::immediates(ins).next() == Some(0) {
            continue;
        }
        let ty = if is_whole_move(ins) {
            // Both halves of a structure take the type of their other uses.
            if ins.op0_kind() == OpKind::Register || ssa.stack.split.contains(&at) {
                continue;
            }
            reg_operand(ins, 1).and_then(|register| number_in(image, &ssa.insns, index, register, params))
        } else if stores_half(ins) {
            reg_operand(ins, 1).and_then(|register| number_in(image, &ssa.insns, index, register, params))
        } else {
            let ty = crate::float_alu::memory_number(ins)
                .or_else(|| crate::float_alu::masked_type(image, &ssa.insns, index));
            // `orps xmm5, [rsp+0x10]` joins the parts of a choice, whatever type they have.
            if ty.is_none() && crate::float_alu::joins(ins.mnemonic()) {
                continue;
            }
            ty
        };
        let entry = found.entry(at).or_insert(ty);
        *entry = entry.filter(|&known| Some(known) == ty);
    }
    let whole: Vec<_> = ssa.stack.numbers.iter().map(|(&at, &ty)| (at, ty)).collect();
    found.into_iter().filter_map(|(at, ty)| Some((at, ty?))).chain(whole)
}

/// `address` as the address 8 bytes further on; `number` writes an offset.
fn next(address: &str, number: &dyn Fn(u64) -> String) -> String {
    let fixed = |digits: &str| {
        digits.strip_prefix("0x").map_or_else(|| digits.parse::<u64>().ok(), |hex| u64::from_str_radix(hex, 16).ok())
    };
    match address.rsplit_once(" + ").and_then(|(base, digits)| Some((base, fixed(digits)?))) {
        Some((base, offset)) => format!("{base} + {}", number(offset + 8)),
        None => fixed(address).map_or_else(|| format!("{address} + {}", number(8)), |address| number(address + 8)),
    }
}

/// The two lines that store the 16 bytes `value` at the split place `at`.
pub fn store(types: &Types, at: i64, value: &str) -> [String; 2] {
    stored(types, &[at, at + 8].map(stack_name), &halves(value, &crate::expr::num))
}

/// The lines that give two slots the halves of 16 bytes.
pub fn stored(types: &Types, names: &[String; 2], halves: &[String; 2]) -> [String; 2] {
    [0, 1].map(|half: usize| {
        let name = &names[half];
        let number = types.declared_type(name) == Some(F64);
        let text = &halves[half];
        let text = match text.strip_prefix("*(u64 *)").filter(|_| number) {
            Some(address) => format!("*(f64 *){address}"),
            None if number && text != "0" => format!("f64_from_bits({text})"),
            None => text.clone(),
        };
        format!("{name} = {text};")
    })
}

/// The lower and the upper 8 bytes of `value`.
pub fn halves(value: &str, number: &dyn Fn(u64) -> String) -> [String; 2] {
    if value == "0" {
        return ["0".to_owned(), "0".to_owned()];
    }
    if let Some(address) = value.strip_prefix("*(u128 *)") {
        let address = trim_parens(address);
        return [address.to_owned(), next(address, number)].map(|address| format!("*(u64 *)({address})"));
    }
    if let Some((upper, lower)) =
        trim_parens(value).strip_prefix("(u128)").and_then(|text| text.split_once(" << 64 | "))
    {
        return [lower.to_owned(), upper.to_owned()];
    }
    let value = if crate::brackets::is_one(value) { value.to_owned() } else { format!("({value})") };
    [format!("(u64){value}"), format!("(u64)({value} >> 64)")]
}

/// The two lines that store the 16 bytes `value` at the place `target` in memory, when `value` is made of two
/// slots.
pub fn store_pair(target: &str, value: &str, number: &dyn Fn(u64) -> String) -> Option<[String; 2]> {
    let address = target.strip_prefix("*(u128 *)").filter(|_| value.starts_with("((u128)"))?;
    let [lower, upper] = halves(value, number);
    let address = trim_parens(address);
    Some([format!("*(u64 *)({address}) = {lower};"), format!("*(u64 *)({}) = {upper};", next(address, number))])
}

/// The 16 bytes at the split place `at`.
pub fn load(types: &Types, state: &State, at: i64) -> String {
    joined(types, [at, at + 8].map(|at| state.stack.get(&at).cloned().unwrap_or_else(|| stack_name(at))))
}

/// The 16 bytes that two slots have.
pub fn joined(types: &Types, names: [String; 2]) -> String {
    let [lower, upper] =
        names.map(|name| if types.declared_type(&name) == Some(F64) { format!("f64_bits({name})") } else { name });
    format!("((u128){upper} << 64 | {lower})")
}

/// Before `ins` stores to the bytes `stored` of the slot `name`: the `xmm` registers and the flags that a later
/// instruction reads get its old content, and so do the arguments of the next calls.
pub fn keep_old(
    ctx: &FnCtx<'_>,
    state: &mut State,
    ins: &Instruction,
    (name, stored): (&str, Range<i64>),
    lines: &mut Vec<String>,
) {
    let ty = ctx.types.declared_type(name).unwrap_or_default();
    let together = crate::stack_numbers::parts::are_all(state, name, ty);
    if !together {
        crate::stack_numbers::parts::keep(state, ins, name, &stored, lines);
    }
    let reads = |text: &str| crate::idents::has_ident(text, name);
    let live = ctx.xmm_live.map_or(0, |live| live.after(ins.ip()));
    let later = |register: Register| xmm_index(register).is_some_and(|index| live & (1 << index) != 0);
    let texts = state.regs.iter().filter(|&(&register, text)| later(register) && reads(text));
    let registers: Vec<Register> = texts.map(|(&register, _)| register).collect();
    let flags = state.flags.as_ref().is_some_and(|flags| reads(&flags.lhs) || reads(&flags.rhs));
    let behind = ctx.ssa.ip_to_idx.get(&ins.ip()).map_or(0, |index| index + 1);
    let flags = flags
        && ctx.ssa.insns[behind..]
            .iter()
            .find(|next| next.rflags_read() | next.rflags_modified() != 0)
            .is_some_and(|next| next.rflags_read() != 0);
    let whole = |text: &str| if together { reads(text) } else { crate::stack_numbers::parts::reads_whole(text, name) };
    let passed = state.passed().any(|text| whole(text));
    let needed = flags || passed || !registers.is_empty();
    let Some(ty) = ctx.types.declared_type(name).filter(|_| needed) else { return };
    // A move of 16 bytes can change two slots.
    let first = format!("old_{:x}", ins.ip());
    let taken = lines.iter().any(|line| line.contains(&format!("{first} = ")));
    let old = if taken { format!("{first}_8") } else { first };
    lines.push(format!("{ty} {old} = {name};"));
    if ty == "f32" {
        state.singles.insert(old.clone());
    }
    if ty.starts_with('f') {
        std::rc::Rc::make_mut(&mut state.numbers).insert(old.clone(), ty);
    }
    for text in state.passed().filter(|text| whole(text)) {
        *text = crate::idents::replace_ident(text, name, &old);
    }
    for register in registers {
        if let Some(text) = state.regs.get_mut(&register) {
            *text = crate::idents::replace_ident(text, name, &old);
        }
    }
    if let Some(kept) = state.flags.as_mut().filter(|_| flags) {
        for text in [&mut kept.lhs, &mut kept.rhs] {
            *text = crate::idents::replace_ident(text, name, &old);
        }
    }
}

/// Whether `text`, which `ins` stores with 16 bytes, is one number.
pub fn is_number(text: &str, ins: &Instruction) -> bool {
    let named = text.starts_with("fp_") || text.starts_with("arg_f") || text.contains('.');
    named && ins.op1_kind() == OpKind::Register && xmm_index(ins.op1_register()).is_some()
}

#[cfg(test)]
mod tests {
    use super::{HALF, WHOLE, halves, split, store_pair};
    use crate::stack_frame::StackSlot;
    use std::collections::{BTreeMap, BTreeSet};

    fn slots(places: &[(i64, u8)]) -> BTreeMap<i64, StackSlot> {
        let slot = |&(offset, widths_mask)| {
            let mut slot = StackSlot::at(offset);
            slot.widths_mask = widths_mask;
            (offset, slot)
        };
        places.iter().map(slot).collect()
    }

    #[test]
    fn a_move_is_split_where_a_half_is_used() {
        let mut both = slots(&[(0, WHOLE), (8, HALF), (16, WHOLE)]);
        assert_eq!(split(&mut both, &BTreeSet::from([0, 16])), BTreeSet::from([0]));
        assert_eq!(both.get(&0).map(|slot| slot.max_width), Some(8));
        // The second one begins in the middle of the first one.
        let mut overlapping = slots(&[(0, WHOLE), (8, WHOLE)]);
        assert_eq!(split(&mut overlapping, &BTreeSet::from([0, 8])), BTreeSet::from([0, 8]));
        assert!(overlapping.contains_key(&16));
        // Fields of 4 bytes do not make two halves.
        let mut small = slots(&[(0, WHOLE), (8, HALF | 4)]);
        assert!(split(&mut small, &BTreeSet::from([0])).is_empty());
    }

    #[test]
    fn sixteen_bytes_have_two_halves() {
        let halves = |value| halves(value, &|number| number.to_string());
        assert_eq!(halves("*(u128 *)(arg_0)"), ["*(u64 *)(arg_0)", "*(u64 *)(arg_0 + 8)"]);
        assert_eq!(halves("*(u128 *)(arg_0 + 16)"), ["*(u64 *)(arg_0 + 16)", "*(u64 *)(arg_0 + 24)"]);
        assert_eq!(halves("((u128)slot_8 << 64 | slot_0)"), ["slot_0", "slot_8"]);
        assert_eq!(halves("zmm0"), ["(u64)zmm0", "(u64)(zmm0 >> 64)"]);
        let stored = store_pair("*(u128 *)(arg_0 + 16)", "((u128)slot_8 << 64 | slot_0)", &|number| number.to_string());
        let lines = ["*(u64 *)(arg_0 + 16) = slot_0;", "*(u64 *)(arg_0 + 24) = slot_8;"].map(str::to_owned);
        assert_eq!(stored, Some(lines));
    }
}
