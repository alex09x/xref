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
    /// Direct calls made with a known constant in `rcx`/`cl`: the error procedure takes a
    /// `TRuntimeError` there (1 out of memory, 2 invalid pointer, 10 invalid cast).
    coded_calls: Vec<(u64, i64)>,
}

/// `TRuntimeError` codes the helpers pass to the error procedure.
const RE_OUT_OF_MEMORY: i64 = 1;
const RE_INVALID_PTR: i64 = 2;
const RE_INVALID_CAST: i64 = 10;

impl Shape {
    fn raises(&self, code: i64) -> bool {
        self.coded_calls.iter().any(|&(_, value)| value == code)
    }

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
    // The parent walk is a class method the RTTI names when the image keeps its method tables.
    let walk = image.symbols.iter().find(|(_, name)| name == "TObject.InheritsFrom").map(|(at, _)| *at);
    let mut names: Vec<(u64, String)> =
        infer(&shapes, walk).into_iter().map(|(at, name)| (at, format!("System.{name}"))).collect();
    names.sort_unstable();
    names
}

/// Whether `name` is one `rtl_names` gives.
pub fn is_inferred(name: &str) -> bool {
    name.starts_with("System.@")
        || matches!(name, "System.TObject.InheritsFrom" | "System.ErrorAt" | "System.Error")
}

/// The one function `matches` accepts, if exactly one does.
fn unique(shapes: &[Shape], matches: impl Fn(&Shape) -> bool) -> Option<u64> {
    let mut found = shapes.iter().filter(|shape| matches(shape));
    let first = found.next()?;
    found.next().is_none().then_some(first.start)
}

/// The helpers among `shapes`, by rule; `walk` is `TObject.InheritsFrom` when a symbol names it.
fn infer(shapes: &[Shape], walk: Option<u64>) -> Vec<(u64, &'static str)> {
    let mut names = Vec::new();
    // The parent walk from a class (`TObject.InheritsFrom`): it reads only the VMTs it walks.
    let inherits = walk.or_else(|| {
        let found = unique(shapes, |shape| {
            shape.loads.contains(&VMT_PARENT) && shape.loops && shape.calls.is_empty() && !shape.reads_arg
        });
        names.extend(found.map(|at| (at, "TObject.InheritsFrom")));
        found
    });
    // `@IsClass` loads the object's VMT and calls the walk, nothing else; other short functions
    // may too (an `is` test of their own).
    let candidates: Vec<u64> = inherits.map_or_else(Vec::new, |at| {
        let shape_of = |shape: &&Shape| shape.reads_arg && !shape.loops && shape.targets() == [at] && shape.len <= 0x40;
        shapes.iter().filter(shape_of).map(|shape| shape.start).collect()
    });
    // `@AsClass` calls `@IsClass` and, when it fails, the error procedure: two callees, one of
    // them a candidate. It picks `@IsClass` among several.
    let as_class = unique(shapes, |shape| {
        !shape.loops
            && shape.len <= 0x40
            && shape.raises(RE_INVALID_CAST)
            && shape.targets().iter().filter(|target| candidates.contains(target)).count() == 1
    });
    let is_class = match candidates[..] {
        [one] => Some(one),
        _ => as_class
            .and_then(|at| shapes.iter().find(|shape| shape.start == at))
            .and_then(|shape| shape.targets().into_iter().find(|target| candidates.contains(target))),
    };
    if let Some(at) = is_class {
        names.push((at, "@IsClass"));
        names.extend(as_class.map(|at| (at, "@AsClass")));
    }
    let free_mem = memory_manager(shapes, &mut names);
    // `@AsClass` raises `reInvalidCast` through `ErrorAt(code, ReturnAddress)`. `@FreeMem` raises
    // `reInvalidPtr` through the same routine, or through `Error(code)`, which calls it (#401).
    let raised = |at: u64, code: i64| -> Option<u64> {
        let shape = shapes.iter().find(|shape| shape.start == at)?;
        shape.coded_calls.iter().find(|&&(_, value)| value == code).map(|&(target, _)| target)
    };
    if let Some(error_at) = as_class.and_then(|at| raised(at, RE_INVALID_CAST)) {
        match free_mem.and_then(|at| raised(at, RE_INVALID_PTR)) {
            None => names.push((error_at, "ErrorAt")),
            Some(error) if error == error_at => names.push((error_at, "ErrorAt")),
            Some(error) => {
                if shapes.iter().any(|shape| shape.start == error && shape.calls.contains(&error_at)) {
                    names.extend([(error_at, "ErrorAt"), (error, "Error")]);
                }
            }
        }
    }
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
        // `@UStrClr` and `@LStrClr` have the same code on Win64: two such functions are named for
        // what both do, `@StrClr`.
        let clears: Vec<u64> =
            shapes.iter().filter(|shape| clear(shape) && !shape.loops).map(|shape| shape.start).collect();
        match clears[..] {
            [one] => names.push((one, "@UStrClr")),
            [a, b] => names.extend([(a, "@StrClr"), (b, "@StrClr")]),
            _ => {}
        }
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
                && shape.len <= 0x40
        })
        .map(|at| (at, "@IntfClear")),
    );
    let virtual_call = |disp: i64| unique(shapes, |shape| shape.indirect.contains(&disp));
    names.extend(virtual_call(VMT_AFTER_CONSTRUCTION).map(|at| (at, "@AfterConstruction")));
    // `@ClassCreate` calls the class's `NewInstance` unless told not to, and nothing else.
    names.extend(
        unique(shapes, |shape| {
            shape.indirect == [VMT_NEW_INSTANCE]
                && shape.calls.is_empty()
                && shape.slots.is_empty()
                && shape.len <= 0x20
        })
        .map(|at| (at, "@ClassCreate")),
    );
    names
}

/// `@GetMem` and `@FreeMem` call the memory manager through two neighbouring slots of one record
/// (`GetMem`, then `FreeMem`) and raise `reOutOfMemory` and `reInvalidPtr` when it fails;
/// `GetMemory` and `FreeMemory` call the same slots but raise nothing, and `@AllocMem` raises
/// `reOutOfMemory` through another slot. The address of `@FreeMem`, when both are found.
fn memory_manager(shapes: &[Shape], names: &mut Vec<(u64, &'static str)>) -> Option<u64> {
    let through_slot = |shape: &&Shape| shape.slots.len() == 1 && !shape.loops && shape.len <= 0x60;
    let free = unique(shapes, |shape| through_slot(&shape) && shape.raises(RE_INVALID_PTR))?;
    let slot = shapes.iter().find(|shape| shape.start == free)?.slots[0];
    // The record keeps `GetMem` in the slot before `FreeMem`.
    let get = unique(shapes, |shape| {
        through_slot(&shape) && shape.raises(RE_OUT_OF_MEMORY) && shape.slots[0].wrapping_add(8) == slot
    })?;
    names.push((get, "@GetMem"));
    names.push((free, "@FreeMem"));
    Some(free)
}

/// The shape of the function at `start..end`.
fn shape(image: &Image, start: u64, end: u64) -> Option<Shape> {
    let bytes = image.read(start, usize::try_from(end - start).ok()?)?;
    let mut shape = Shape { start, len: end - start, ..Shape::default() };
    let mut regs = Regs { alias: vec![Register::RCX], zero: Vec::new(), constant: Vec::new(), offset: Vec::new() };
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
                    if let Some(&(_, code)) = regs.constant.iter().rev().find(|(reg, _)| *reg == Register::RCX) {
                        shape.coded_calls.push((target, code));
                    }
                }
                // A call leaves nothing known in the registers it may change.
                if ins.flow_control() == FlowControl::Call {
                    regs.constant.retain(|(reg, _)| !matches!(reg, Register::RAX | Register::RCX | Register::RDX));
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
            // The displacement from the pointer the register held before an `lea` moved it.
            let at = disp + regs.offset_of(base);
            match delta {
                Some(value) if value > 0 => shape.lock_inc.push(at),
                Some(value) if value < 0 => shape.lock_dec.push(at),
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

/// Registers holding the first argument, registers known to be zero, the last constant in each,
/// and how far an `lea` moved a register from the pointer it was loaded with (a string's header).
struct Regs {
    alias: Vec<Register>,
    zero: Vec<Register>,
    constant: Vec<(Register, i64)>,
    offset: Vec<(Register, i64)>,
}

impl Regs {
    fn offset_of(&self, register: Register) -> i64 {
        self.offset.iter().rev().find(|(reg, _)| *reg == register).map_or(0, |(_, offset)| *offset)
    }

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
        // `lea r, [s + d]` moves r d bytes from s's pointer; a `mov` copy keeps the offset.
        let base = ins.memory_base().full_register();
        let moved = if ins.mnemonic() == Mnemonic::Lea
            && ins.memory_index() == Register::None
            && !matches!(base, Register::RIP | Register::None)
        {
            Some(self.offset_of(base) + ins.memory_displacement64().cast_signed())
        } else {
            from_reg.filter(|_| is_mov).map(|reg| self.offset_of(reg))
        };
        self.offset.retain(|(reg, _)| *reg != dest);
        if let Some(offset) = moved.filter(|&offset| offset != 0) {
            self.offset.push((dest, offset));
        }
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
        // `or edx, -1` sets every bit: the -1 a `lock xadd` then adds.
        if ins.mnemonic() == Mnemonic::Or && !memory && from_reg.is_none() && ins.op_count() > 1 {
            let raw = ins.immediate(1);
            let ones = if ins.op0_register().size() == 4 { u64::from(u32::MAX) } else { u64::MAX };
            if raw & ones == ones {
                self.constant.push((dest, -1));
            }
        }
    }
}

#[cfg(test)]
#[path = "delphi_rtl_tests.rs"]
mod tests;
