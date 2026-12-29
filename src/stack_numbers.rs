/*
 * XRef — numbers in floating point that code moves in parts
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! No general register holds a `long double`, nor a `double` in 32-bit code. A compiler copies one in parts,
//! `mov rax, [rsp+0x20]; mov edx, [rsp+0x28]`, passes one with two pushes, and writes a constant to the stack as
//! two integers. The place on the stack is the number then, and the parts are bytes of it.

use std::collections::{BTreeMap, HashMap, HashSet};

use iced_x86::{FlowControl, Instruction, MemorySize, Mnemonic, OpKind, Register};

use crate::c_step::FnCtx;
use crate::expr::{State, access_type, stack_name};
use crate::fpu::F80;
use crate::fpu::lift::memory_type;
use crate::sig::xmm::{F32, F64};
use crate::stack_frame::StackFrame;

/// A whole number of 64 bits that `fild` and `fistp` move in 32-bit code.
const I64: &str = "i64";

/// How many bytes a number of the type `ty` has.
fn bytes(ty: &str) -> i64 {
    match ty {
        F80 => 10,
        "u16" => 2,
        "u32" => 4,
        _ => 8,
    }
}

/// Whether `ty` is the type of a whole number that general registers move, with a part of its own somewhere.
fn is_whole(ty: &str) -> bool {
    matches!(ty, "u16" | "u32" | "u64")
}

/// The slots that hold a number and that the code also reads or writes in parts, with the type of the number.
pub fn find(insns: &[Instruction], places: &HashMap<u64, i64>) -> BTreeMap<i64, &'static str> {
    let mut sizes: BTreeMap<i64, Vec<MemorySize>> = BTreeMap::new();
    for ins in insns.iter().filter(|ins| ins.mnemonic() != Mnemonic::Lea) {
        if let Some(&at) = places.get(&ins.ip()) {
            sizes.entry(at).or_default().push(ins.memory_size());
        }
    }
    let double = |size: &MemorySize| *size == MemorySize::Float64;
    let long = |size: &MemorySize| *size == MemorySize::Float80;
    let number = |(&at, own): (&i64, &Vec<MemorySize>)| {
        if own.iter().any(long) {
            let mut parts = sizes.range(at + 1..at + bytes(F80));
            let parted = parts.next().is_some() || !own.iter().all(long);
            return parted.then_some((at, F80));
        }
        // In 64-bit code 8 bytes have the size of a register.
        let high = sizes.get(&(at + 4)).filter(|_| crate::abi::ptr() == 4)?;
        let small = |size: &MemorySize| size.size() <= 4;
        let eight = |size: &MemorySize| double(size) || *size == MemorySize::Int64;
        let parted = high.iter().all(small) && own.iter().all(|size| eight(size) || small(size));
        let ty = if own.iter().any(double) { F64 } else { I64 };
        (parted && own.iter().any(eight)).then_some((at, ty))
    };
    let mut found: BTreeMap<i64, &'static str> = sizes.iter().filter_map(number).collect();
    // `movzx eax, word ptr [rbp-6]` reads the upper half of the 4 bytes at `rbp-8`.
    let mut end = i64::MIN;
    for (&at, own) in &sizes {
        let most = own.iter().map(|size| size.size()).max().unwrap_or(0);
        let last = at + i64::try_from(most).unwrap_or(0);
        let inside = |(&part, sizes): (&i64, &Vec<MemorySize>)| {
            sizes.iter().all(|size| size.size() > 0 && part + i64::try_from(size.size()).unwrap_or(0) <= last)
        };
        let mut parts = sizes.range(at + 1..last.max(at + 1)).peekable();
        let ty = match most {
            2 => "u16",
            4 => "u32",
            8 if crate::abi::ptr() == 8 => "u64",
            _ => continue,
        };
        let known = found.range(..last).next_back().is_some_and(|(&start, ty)| at < start + bytes(ty));
        let whole = own.iter().any(|size| size.size() == most && access_is_whole(*size));
        if at >= end && !known && whole && parts.peek().is_some() && parts.all(inside) {
            found.insert(at, ty);
            end = last;
        }
    }
    found
}

/// Whether a general register moves an operand of `size` bytes: no number in floating point, and no lanes.
fn access_is_whole(size: MemorySize) -> bool {
    let general = [
        MemorySize::UInt16,
        MemorySize::UInt32,
        MemorySize::UInt64,
        MemorySize::Int16,
        MemorySize::Int32,
        MemorySize::Int64,
    ];
    general.contains(&size)
}

/// The arguments that the code copies in parts to a place where it reads a number: `loads` are the instructions
/// that load a place of the stack, and which.
pub fn copied(insns: &[Instruction], loads: &[(usize, usize)]) -> Vec<(usize, &'static str)> {
    const NEAR: usize = 6;
    let place = |ins: &Instruction| (ins.memory_base(), ins.memory_index(), crate::stack_pointer::displacement(ins));
    let moves = |ins: &Instruction| ins.mnemonic() == Mnemonic::Mov && ins.op_count() == 2;
    let store = |&(at, argument): &(usize, usize)| {
        let register = insns[at].op0_register();
        let behind = &insns[at + 1..insns.len().min(at + 1 + NEAR)];
        let stores =
            |ins: &Instruction| moves(ins) && ins.op0_kind() == OpKind::Memory && ins.op1_register() == register;
        // Another value in the register, or another way to the store, ends the copy.
        let ends = |ins: &Instruction| {
            let writes = ins.op0_kind() == OpKind::Register
                && ins.op0_register().full_register() == register.full_register()
                && !matches!(ins.mnemonic(), Mnemonic::Cmp | Mnemonic::Test);
            writes || ins.flow_control() != FlowControl::Next || ins.stack_pointer_increment() != 0
        };
        let store = behind.iter().take_while(|ins| !ends(ins)).find(|ins| stores(ins)).filter(|_| moves(&insns[at]))?;
        Some((argument, place(store)))
    };
    let stores: HashMap<usize, _> = loads.iter().filter_map(store).collect();
    let copied = |(&argument, &(base, index, start)): (&usize, &(Register, Register, i64))| {
        let number = |ty: &&str| {
            let part = |part: usize| {
                let inside = i64::try_from(part).unwrap_or(0) * crate::abi::ptr();
                stores.get(&(argument + part)) == Some(&(base, index, start + inside))
            };
            let reads =
                |ins: &Instruction| memory_type(ins.memory_size()) == Some(ty) && place(ins) == (base, index, start);
            crate::stack_args::places(ty) > 1 && (1..crate::stack_args::places(ty)).all(part) && insns.iter().any(reads)
        };
        [F80, F64].into_iter().find(number).map(|ty| (argument, ty))
    };
    let mut found: Vec<(usize, &'static str)> = stores.iter().filter_map(copied).collect();
    found.sort_unstable();
    found
}

/// Two lines or three that copy a number in parts, as one: `slot_10 = arg_0;`. `ty` tells the type of a name.
pub fn join_copies(lines: &mut Vec<String>, ty: &dyn Fn(&str) -> Option<&'static str>) {
    let unit = if crate::abi::ptr() == 4 { "u32" } else { "u64" };
    let mut at = 0;
    while at < lines.len() {
        let line = lines[at].trim_start();
        let indent = lines[at].len() - line.len();
        let start = format!("*({unit} *)&");
        let names = line.strip_suffix(';').and_then(|line| line.split_once(" = "));
        let names = names.and_then(|(to, from)| Some((to.strip_prefix(&start)?, from.strip_prefix(&start)?)));
        let whole = names.and_then(|(to, from)| ty(to).filter(|_| ty(to) == ty(from)).map(|ty| (to, from, ty)));
        if let Some((to, from, ty)) = whole {
            let count = crate::stack_args::places(ty);
            let part = |part: usize| {
                let inside = i64::try_from(part).unwrap_or(0) * crate::abi::ptr();
                format!("{} = {};", part_of(to, inside, unit), part_of(from, inside, unit))
            };
            if count > 1
                && (1..count).all(|next| lines.get(at + next).is_some_and(|line| line.trim_start() == part(next)))
            {
                let joined = format!("{}{to} = {from};", &lines[at][..indent]);
                lines.splice(at..at + count, [joined]);
            }
        }
        at += 1;
    }
}

/// `size` bytes at the distance `inside` from the start of the number `name`, with the type `ty`.
pub fn part_of(name: &str, inside: i64, ty: &str) -> String {
    if inside == 0 { format!("*({ty} *)&{name}") } else { format!("*({ty} *)((u8 *)&{name} + {inside})") }
}

/// The number that `ins` reads or writes a part of, and where in it.
fn place(stack: &StackFrame, ins: &Instruction) -> Option<(i64, i64)> {
    let at = *stack.norm_by_ip.get(&ins.ip())?;
    let (&start, ty) = stack.numbers.range(..=at).next_back()?;
    // What goes on behind the number is another use of the place: the arguments of two calls, for example.
    let size = i64::try_from(ins.memory_size().size()).unwrap_or(0);
    let end = at + size;
    if is_whole(ty) && ins.mnemonic() == Mnemonic::Lea {
        return (at > start && at < start + bytes(ty)).then_some((start, at - start));
    }
    if is_whole(ty) {
        let loads = ins.op0_kind() != OpKind::Memory || matches!(ins.mnemonic(), Mnemonic::Cmp | Mnemonic::Test);
        let whole = at == start && (loads || size >= bytes(ty));
        return (!whole && size > 0 && at < start + bytes(ty) && end <= start + bytes(ty))
            .then_some((start, at - start));
    }
    let whole = at == start && (memory_type(ins.memory_size()) == Some(ty) || ins.mnemonic() == Mnemonic::Lea);
    let room = crate::abi::ptr() * i64::try_from(crate::stack_args::places(ty)).unwrap_or(1);
    let inside = at < start + bytes(ty) && (end <= start + room.max(8) || ins.mnemonic() == Mnemonic::Lea);
    (inside && !whole).then_some((start, at - start))
}

/// Where the number starts that `ins` reads or writes a part of.
pub fn start(stack: &StackFrame, ins: &Instruction) -> Option<i64> {
    place(stack, ins).map(|(start, _)| start)
}

/// The part of a number that `ins` reads or writes.
pub fn part(stack: &StackFrame, ins: &Instruction) -> Option<String> {
    let (start, inside) = place(stack, ins)?;
    if ins.mnemonic() == Mnemonic::Lea {
        return Some(format!("((u8 *)&{} + {inside})", stack_name(start)));
    }
    let ty = memory_type(ins.memory_size()).filter(|ty| ty.starts_with('f')).unwrap_or_else(|| access_type(ins));
    Some(part_of(&stack_name(start), inside, ty))
}

/// How far the stores of the two halves of a constant stand from each other.
const NEAR: usize = 3;

/// The lines for the store `ins` of `value` into a part: nothing for the first half of a constant, whose line
/// the second one has.
pub fn store(ctx: &FnCtx<'_>, ins: &Instruction, ins_idx: usize, value: &str) -> Option<Vec<String>> {
    let stack = &ctx.ssa.stack;
    let (start, inside) = place(stack, ins)?;
    let constant = |ins: &Instruction| {
        let moves = ins.mnemonic() == Mnemonic::Mov && ins.op0_kind() == OpKind::Memory;
        moves.then(|| crate::scan::immediates(ins).next()).flatten().map(|bits| bits & 0xffff_ffff)
    };
    let half = |ins: &Instruction, inside: i64| matches!(inside, 0 | 4) && ins.memory_size().size() == 4;
    let other = |ins: &&Instruction| {
        place(stack, ins).is_some_and(|(at, other)| at == start && other != inside && half(ins, other))
    };
    let insns = &ctx.ssa.insns;
    let block = |index: usize| ctx.ssa.metas[index].block;
    let near = |index: &usize| block(*index) == block(ins_idx) && constant(&insns[*index]).is_some();
    if let Some(bits) = constant(ins).filter(|_| half(ins, inside) && stack.numbers.get(&start) == Some(&F64)) {
        let behind = (ins_idx + 1..insns.len().min(ins_idx + 1 + NEAR)).take_while(near);
        if behind.map(|index| &insns[index]).any(|ins| other(&ins)) {
            return Some(Vec::new());
        }
        let before = (ins_idx.saturating_sub(NEAR)..ins_idx).rev().take_while(near).map(|index| &insns[index]);
        if let Some(first) = before.into_iter().find(other).and_then(constant) {
            let bits = if inside > 0 { bits << 32 | first } else { first << 32 | bits };
            return Some(vec![format!("{} = {};", stack_name(start), crate::float_alu::double_literal(bits))]);
        }
    }
    Some(vec![format!("{} = {value};", part(stack, ins)?)])
}

/// `push 0; mov dword ptr [rsp+4], 0x80000000` pushes 8 bytes: no push takes a constant of 64 bits. Whether `ins`
/// is such a store of `value` into one of the pushed constants, which then has both halves.
pub fn patch_pushed(state: &mut State, ins: &Instruction, value: &str) -> bool {
    let stores = ins.op0_kind() == OpKind::Memory
        && ins.memory_base() == Register::RSP
        && ins.memory_index() == Register::None
        && ins.memory_size().size() == 4;
    if !stores || state.pushed.is_empty() {
        return false;
    }
    let at = crate::stack_pointer::displacement(ins);
    let place = usize::try_from(at / 8).ok().filter(|_| at % 8 == 4);
    let pushed =
        place.and_then(|place| state.pushed.len().checked_sub(place + 1)).and_then(|at| state.pushed.get_mut(at));
    let Some((pushed, high)) = pushed.zip(crate::carry_cond::parse_const_u64(value, 32)) else { return false };
    let Some(low) = crate::carry_cond::parse_const_u64(pushed, 64) else { return false };
    *pushed = crate::expr::num(high << 32 | low & 0xffff_ffff);
    true
}

/// `text`, which the code has put on the stack with a general register or as a constant, as bits.
fn bits(text: &str) -> Option<u64> {
    let bits = u8::try_from(crate::abi::ptr() * 8).unwrap_or(64);
    crate::carry_cond::parse_const_u64(text, bits)
}

/// Whether `text` names an integer: a number in floating point has other names.
fn is_integer(text: &str, numbers: &HashSet<String>) -> bool {
    let variable =
        text.starts_with("slot_") || text.starts_with("old_") || text.starts_with("arg_") && !text.starts_with("arg_f");
    variable && !numbers.contains(text)
        || bits(text).is_some()
        || text.starts_with("v_")
        || text.starts_with("*(u32 *)")
        || text.starts_with("*(u64 *)")
}

/// An address as the pointer in it and the distance from there.
fn distance(address: &str) -> (&str, u64) {
    let parts =
        address.rsplit_once(" + ").and_then(|(base, at)| Some((base, crate::carry_cond::parse_const_u64(at, 64)?)));
    parts.unwrap_or((address, 0))
}

/// The number of the type `ty` that the values in `places` of the stack make, when the code has moved its bits.
fn joined(ty: &str, places: &[String], numbers: &HashSet<String>) -> Option<String> {
    if places.is_empty() || !places.iter().all(|text| is_integer(text, numbers)) {
        return None;
    }
    // The parts of one number.
    let unit = if crate::abi::ptr() == 4 { "u32" } else { "u64" };
    if places.len() > 1
        && let Some(name) = places[0].strip_prefix(&format!("*({unit} *)&"))
        && places
            .iter()
            .zip((0..).step_by(usize::try_from(crate::abi::ptr()).unwrap_or(8)))
            .all(|(text, inside)| *text == part_of(name, inside, unit))
    {
        return Some(name.to_owned());
    }
    // The parts of one number behind a pointer.
    let load = format!("*({unit} *)");
    let loads = places.iter().map(|text| Some(distance(crate::brackets::trim_parens(text.strip_prefix(&load)?))));
    let addresses: Option<Vec<(&str, u64)>> = loads.collect();
    if let Some(&[(base, first), ref rest @ ..]) = addresses.as_deref()
        && !rest.is_empty()
        && rest.iter().zip(1..).all(|(&(other, at), part)| other == base && at == first + part * crate::abi::ptr_u64())
    {
        return places[0].strip_prefix(&load).map(|address| format!("*({ty} *){address}"));
    }
    let known: Option<Vec<u64>> = places.iter().map(|text| bits(text)).collect();
    match (ty, known.as_deref(), places) {
        (F32, Some(&[bits]), _) => Some(crate::float_alu::float_literal(u32::try_from(bits).ok()?)),
        (F32, None, [text]) => {
            let load = text.strip_prefix("*(u32 *)");
            Some(load.map_or_else(|| format!("f32_from_bits({text})"), |address| format!("*(f32 *){address}")))
        }
        // One place of 64-bit code has all of it.
        (F64, Some(&[bits]), _) => Some(crate::float_alu::double_literal(bits)),
        (F64, None, [text]) => {
            let load = text.strip_prefix("*(u64 *)");
            Some(load.map_or_else(|| format!("f64_from_bits({text})"), |address| format!("*(f64 *){address}")))
        }
        (F64, Some(&[low, high]), _) => Some(crate::float_alu::double_literal(high << 32 | low)),
        (F64, None, [low, high]) => Some(format!("f64_from_bits((u64){high} << 32 | (u32){low})")),
        (F80, Some(parts), _) => {
            let part = usize::try_from(crate::abi::ptr()).unwrap_or(8);
            let mut bytes: Vec<u8> = parts.iter().flat_map(|bits| bits.to_le_bytes().into_iter().take(part)).collect();
            bytes.truncate(10);
            let bytes: [u8; 10] = bytes.try_into().ok()?;
            Some(crate::fpu::literal::text(&bytes))
        }
        _ => None,
    }
}

/// The arguments in the `places` of the stack for a callee that takes them with `types`, none for one that is not
/// known. A number that has more than one place has its value in the first and nothing in the others.
pub fn arguments(
    places: &[String],
    types: Option<&BTreeMap<usize, &'static str>>,
    numbers: &HashSet<String>,
) -> Vec<String> {
    let (mut args, mut at) = (Vec::new(), 0);
    while at < places.len() {
        let ty = types.and_then(|types| types.get(&at).copied()).unwrap_or("");
        let count = crate::stack_args::places(ty).min(places.len() - at);
        if let Some(number) = joined(ty, &places[at..at + count], numbers) {
            args.push(number);
            at += count;
            continue;
        }
        if !places[at].is_empty() {
            // The parameter of a known callee has the type itself.
            let cast = ["(f64)", "(f32)"].iter().find_map(|cast| places[at].strip_prefix(cast));
            args.push(cast.filter(|_| types.is_some()).unwrap_or(&places[at]).to_owned());
        }
        at += 1;
    }
    args
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, HashSet};

    use super::{arguments, copied, part_of};

    #[test]
    fn a_copy_ends_where_the_register_gets_another_value() {
        let decoded = |bytes: &[u8]| -> Vec<iced_x86::Instruction> {
            iced_x86::Decoder::with_ip(64, bytes, 0x1000, iced_x86::DecoderOptions::NONE).into_iter().collect()
        };
        // mov rax, [rsp+8]; mov rdx, [rsp+16]; mov [rsp-24], rax; mov [rsp-16], rdx; fld tbyte ptr [rsp-24]
        let first = [0x48, 0x8b, 0x44, 0x24, 0x08, 0x48, 0x8b, 0x54, 0x24, 0x10];
        let last = [0x48, 0x89, 0x44, 0x24, 0xe8, 0x48, 0x89, 0x54, 0x24, 0xf0, 0xdb, 0x6c, 0x24, 0xe8];
        let loads = [(0, 0), (1, 1)];
        assert_eq!(copied(&decoded(&[&first[..], &last].concat()), &loads), [(0, "f80")]);
        // The same with xor eax, eax in between.
        assert_eq!(copied(&decoded(&[&first[..], &[0x31, 0xc0], &last].concat()), &loads), []);
    }

    #[test]
    fn two_pushes_pass_one_number() {
        let types = BTreeMap::from([(0, "f80"), (2, "f80")]);
        let pushed = [part_of("arg_6", 0, "u64"), part_of("arg_6", 8, "u64"), "fp_1".to_owned(), String::new()];
        assert_eq!(arguments(&pushed, Some(&types), &HashSet::new()), ["arg_6", "fp_1"]);
        // 2.5 as its 64 bits of mantissa and the word above them.
        let constant = ["0xa000000000000000".to_owned(), "0x4000".to_owned()];
        assert_eq!(arguments(&constant, Some(&types), &HashSet::new()), ["2.5"]);
        assert_eq!(arguments(&constant, None, &HashSet::new()).len(), 2);
    }
}
