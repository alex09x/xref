/*
 * XRef — Delphi Win64 System helpers named by the shape of their code (#372)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The helpers of Delphi's System unit (`@IsClass`, `@UStrClr`, ...) have no symbol and no VMT
//! entry. What each one must do does not depend on the compiler version: `@IsClass` walks the
//! parent chain of the object's VMT (`[vmt-0x78]`) comparing with the class reference,
//! `@UStrClr` clears the variable and decrements the reference count at `[p-8]` before it frees
//! the string, `@IntfClear` clears the variable and calls `Release` (`[vtable+0x10]`). A function
//! is named only when it is the one function of the image with that shape; the names are
//! inferred, never read from the image.

use iced_x86::{Decoder, DecoderOptions, FlowControl, Mnemonic, OpKind, Register};

use crate::image::Image;

/// The longest helper read, in bytes.
const MAX_LEN: u64 = 0x180;
/// `vmtParent`, `vmtAfterConstruction` and `vmtNewInstance` on Win64.
const VMT_PARENT: i64 = -0x78;
const VMT_AFTER_CONSTRUCTION: i64 = -0x50;
const VMT_NEW_INSTANCE: i64 = -0x30;
/// The reference count of a string (`StrRec`) and of a dynamic array on Win64.
const STR_REFCOUNT: i64 = -8;
const ARRAY_REFCOUNT: i64 = -0x10;
/// `IInterface.Release` in an interface's method table.
const RELEASE: i64 = 0x10;
/// The most entries of `TMemoryManagerEx` reached by helpers.
const MAX_MANAGER: u64 = 6;

/// What one function does, as far as the rules below look.
#[derive(Default, Debug)]
struct Shape {
    start: u64,
    len: u64,
    /// Direct calls and tail jumps out of the function.
    calls: Vec<u64>,
    /// `call`/`jmp [rip+X]`: the slot X.
    slots: Vec<u64>,
    /// `call`/`jmp [reg+disp]`: disp.
    indirect: Vec<i64>,
    /// Displacements of memory reads through a register other than `rsp` and `rbp`.
    loads: Vec<i64>,
    lock_inc: Vec<i64>,
    lock_dec: Vec<i64>,
    /// A branch back inside the function.
    loops: bool,
    /// Reads `[rcx]`, the first argument's target.
    reads_arg: bool,
    /// Stores zero to `[rcx]`.
    clears_arg: bool,
}

impl Shape {
    fn targets(&self) -> Vec<u64> {
        let mut targets = self.calls.clone();
        targets.sort_unstable();
        targets.dedup();
        targets
    }
}

/// `(address, System.@Name)` of every helper whose shape is unambiguous in `image`.
pub fn rtl_names(image: &Image) -> Vec<(u64, String)> {
    if image.metadata.pointer_size() != 8 {
        return Vec::new();
    }
    let imports: std::collections::HashSet<u64> = image.imports.iter().map(|(at, _)| *at).collect();
    let shapes: Vec<Shape> = image
        .functions
        .iter()
        .filter(|range| range.end > range.start && range.end - range.start <= MAX_LEN)
        .filter_map(|range| shape(image, range.start, range.end))
        .map(|mut shape| {
            shape.slots.retain(|slot| !imports.contains(slot));
            shape
        })
        .collect();
    let mut names: Vec<(u64, String)> =
        infer(&shapes).into_iter().map(|(at, name)| (at, format!("System.{name}"))).collect();
    names.sort_unstable();
    names
}

/// Whether `name` is one `rtl_names` gives.
pub fn is_inferred(name: &str) -> bool {
    name.starts_with("System.@") || name == "System.TObject.InheritsFrom"
}

/// The one function `matches` accepts, if exactly one does.
fn unique(shapes: &[Shape], matches: impl Fn(&Shape) -> bool) -> Option<u64> {
    let mut found = shapes.iter().filter(|shape| matches(shape));
    let first = found.next()?;
    found.next().is_none().then_some(first.start)
}

/// The helpers among `shapes`, by rule.
fn infer(shapes: &[Shape]) -> Vec<(u64, &'static str)> {
    let mut names = Vec::new();
    let walks = |shape: &Shape| shape.loads.contains(&VMT_PARENT) && shape.loops && shape.calls.is_empty();
    // The parent walk from a class (`TObject.InheritsFrom`) or from an object (`@IsClass`).
    let inherits = unique(shapes, |shape| walks(shape) && !shape.reads_arg);
    let mut is_class = unique(shapes, |shape| walks(shape) && shape.reads_arg);
    if let Some(at) = inherits {
        names.push((at, "TObject.InheritsFrom"));
        // `@IsClass` loads the object's VMT and calls the walk.
        is_class = is_class.or_else(|| {
            unique(shapes, |shape| shape.reads_arg && !shape.loops && shape.targets() == [at] && shape.len <= 0x40)
        });
    }
    if let Some(at) = is_class {
        names.push((at, "@IsClass"));
    }
    // `@AsClass` calls `@IsClass` (or the walk) and raises on failure: two callees.
    let tests: Vec<u64> = inherits.into_iter().chain(is_class).collect();
    if !tests.is_empty() {
        let as_class = unique(shapes, |shape| {
            let targets = shape.targets();
            !shape.loops && shape.len <= 0x80 && targets.len() == 2 && targets.iter().any(|t| tests.contains(t))
        });
        names.extend(as_class.map(|at| (at, "@AsClass")));
    }
    let free_mem = memory_manager(shapes, &mut names);
    if let Some(free) = free_mem {
        let string = |shape: &Shape| {
            shape.lock_dec.contains(&STR_REFCOUNT) && shape.calls.contains(&free) && !shape.lock_inc.is_empty()
        };
        let clear = |shape: &Shape| {
            shape.clears_arg
                && shape.lock_dec.contains(&STR_REFCOUNT)
                && shape.lock_inc.is_empty()
                && shape.calls.contains(&free)
        };
        names.extend(unique(shapes, |shape| clear(shape) && !shape.loops).map(|at| (at, "@UStrClr")));
        names.extend(unique(shapes, |shape| clear(shape) && shape.loops).map(|at| (at, "@UStrArrayClr")));
        // An assignment takes a reference to the source and drops the old value: `@UStrLAsg` calls
        // only `@FreeMem`, `@UStrAsg` also copies a constant source.
        names.extend(unique(shapes, |shape| string(shape) && shape.targets() == [free]).map(|at| (at, "@UStrLAsg")));
        names.extend(unique(shapes, |shape| string(shape) && shape.targets().len() >= 2).map(|at| (at, "@UStrAsg")));
        names.extend(
            unique(shapes, |shape| {
                shape.clears_arg && shape.lock_dec.contains(&ARRAY_REFCOUNT) && shape.calls.contains(&free)
            })
            .map(|at| (at, "@DynArrayClear")),
        );
    }
    names.extend(
        unique(shapes, |shape| {
            shape.reads_arg
                && shape.clears_arg
                && shape.indirect == [RELEASE]
                && shape.calls.is_empty()
                && shape.lock_dec.is_empty()
                && shape.len <= 0x30
        })
        .map(|at| (at, "@IntfClear")),
    );
    let virtual_call = |disp: i64| unique(shapes, |shape| shape.indirect.contains(&disp));
    names.extend(virtual_call(VMT_AFTER_CONSTRUCTION).map(|at| (at, "@AfterConstruction")));
    names.extend(virtual_call(VMT_NEW_INSTANCE).map(|at| (at, "@ClassCreate")));
    names
}

/// `@GetMem` and `@FreeMem` call the memory manager through two neighbouring slots of one record
/// (`GetMem`, then `FreeMem`); the address of `@FreeMem` when exactly one such record is found.
fn memory_manager(shapes: &[Shape], names: &mut Vec<(u64, &'static str)>) -> Option<u64> {
    let mut by_slot: std::collections::BTreeMap<u64, Vec<u64>> = std::collections::BTreeMap::new();
    for shape in shapes.iter().filter(|shape| shape.slots.len() == 1 && !shape.loops && shape.len <= 0x60) {
        by_slot.entry(shape.slots[0]).or_default().push(shape.start);
    }
    let one = |slot: u64| by_slot.get(&slot).filter(|users| users.len() == 1).map(|users| users[0]);
    // A record starts at a slot one function uses, with none before it; its next slot is used too.
    let starts: Vec<u64> = by_slot
        .keys()
        .copied()
        .filter(|&slot| {
            one(slot).is_some() && one(slot + 8).is_some() && !by_slot.contains_key(&(slot.wrapping_sub(8)))
        })
        .filter(|&slot| (0..=MAX_MANAGER).take_while(|i| by_slot.contains_key(&(slot + 8 * i))).count() <= 6)
        .collect();
    let [start] = starts[..] else { return None };
    let (get, free) = (one(start)?, one(start + 8)?);
    names.push((get, "@GetMem"));
    names.push((free, "@FreeMem"));
    Some(free)
}

/// The shape of the function at `start..end`.
fn shape(image: &Image, start: u64, end: u64) -> Option<Shape> {
    let bytes = image.read(start, usize::try_from(end - start).ok()?)?;
    let mut shape = Shape { start, len: end - start, ..Shape::default() };
    let mut regs = Regs { alias: vec![Register::RCX], zero: Vec::new(), constant: Vec::new() };
    for ins in Decoder::with_ip(64, bytes, start, DecoderOptions::NONE) {
        if ins.is_invalid() {
            return None;
        }
        let memory = (0..ins.op_count()).find(|&i| ins.op_kind(i) == OpKind::Memory);
        let base = ins.memory_base().full_register();
        let disp = ins.memory_displacement64().cast_signed();
        let through =
            memory.is_some() && !matches!(base, Register::RSP | Register::RBP | Register::RIP | Register::None);
        match ins.flow_control() {
            FlowControl::Call | FlowControl::UnconditionalBranch | FlowControl::ConditionalBranch
                if ins.op0_kind() == OpKind::NearBranch64 =>
            {
                let target = ins.near_branch_target();
                if (start..end).contains(&target) {
                    shape.loops |= target <= ins.ip();
                } else if ins.flow_control() != FlowControl::ConditionalBranch {
                    shape.calls.push(target);
                }
                continue;
            }
            FlowControl::IndirectCall | FlowControl::IndirectBranch if memory.is_some() => {
                if ins.is_ip_rel_memory_operand() {
                    shape.slots.push(ins.ip_rel_memory_address());
                } else if through {
                    shape.indirect.push(disp);
                }
                continue;
            }
            _ => {}
        }
        if ins.has_lock_prefix() && memory == Some(0) {
            let source = (ins.op_count() > 1 && ins.op1_kind() == OpKind::Register)
                .then(|| regs.constant.iter().rev().find(|(reg, _)| *reg == ins.op1_register().full_register()))
                .flatten()
                .map(|(_, value)| *value);
            let immediate =
                (ins.op_count() > 1 && ins.op1_kind() != OpKind::Register).then(|| ins.immediate(1).cast_signed());
            let delta = match ins.mnemonic() {
                Mnemonic::Inc => Some(1),
                Mnemonic::Dec => Some(-1),
                Mnemonic::Add | Mnemonic::Xadd => immediate.or(source),
                Mnemonic::Sub => immediate.or(source).map(|value| -value),
                _ => None,
            };
            match delta {
                Some(value) if value > 0 => shape.lock_inc.push(disp),
                Some(value) if value < 0 => shape.lock_dec.push(disp),
                _ => {}
            }
        }
        if let Some(index) = memory
            && through
        {
            let on_arg = regs.alias.contains(&base) && disp == 0 && ins.memory_index() == Register::None;
            if index == 0 && ins.mnemonic() == Mnemonic::Mov && on_arg {
                let stored_zero = match ins.op1_kind() {
                    OpKind::Register => regs.zero.contains(&ins.op1_register().full_register()),
                    _ => ins.immediate(1) == 0,
                };
                shape.clears_arg |= stored_zero;
            } else if index != 0 || ins.mnemonic() == Mnemonic::Cmp {
                shape.loads.push(disp);
                shape.reads_arg |= on_arg;
            }
        }
        regs.write(&ins, memory.is_some());
    }
    Some(shape)
}

/// Registers holding the first argument, registers known to be zero, and the last constant in each.
struct Regs {
    alias: Vec<Register>,
    zero: Vec<Register>,
    constant: Vec<(Register, i64)>,
}

impl Regs {
    /// What a write to a register leaves it holding.
    fn write(&mut self, ins: &iced_x86::Instruction, memory: bool) {
        if ins.op_count() == 0
            || ins.op0_kind() != OpKind::Register
            || matches!(ins.mnemonic(), Mnemonic::Cmp | Mnemonic::Test | Mnemonic::Push)
        {
            return;
        }
        let dest = ins.op0_register().full_register();
        let from_reg =
            (ins.op_count() > 1 && ins.op1_kind() == OpKind::Register).then(|| ins.op1_register().full_register());
        let is_mov = ins.mnemonic() == Mnemonic::Mov;
        let self_xor = ins.mnemonic() == Mnemonic::Xor && from_reg == Some(dest);
        self.alias.retain(|&reg| reg != dest);
        self.zero.retain(|&reg| reg != dest);
        self.constant.retain(|(reg, _)| *reg != dest);
        if is_mov && from_reg.is_some_and(|reg| self.alias.contains(&reg)) {
            self.alias.push(dest);
        }
        if self_xor || (is_mov && from_reg.is_some_and(|reg| self.zero.contains(&reg))) {
            self.zero.push(dest);
        }
        if is_mov && !memory && from_reg.is_none() {
            // A 32-bit `mov eax, -1` counts as -1, as `lock xadd [m], eax` adds it.
            let value = if ins.op0_register().size() == 4 {
                i64::from(ins.immediate32().cast_signed())
            } else {
                ins.immediate(1).cast_signed()
            };
            self.constant.push((dest, value));
            if value == 0 {
                self.zero.push(dest);
            }
        }
    }
}

#[cfg(test)]
#[path = "delphi_rtl_tests.rs"]
mod tests;
