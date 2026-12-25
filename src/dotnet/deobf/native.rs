/*
 * XRef — unmanaged memory and native functions a module initializer reaches through delegates (#413)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A protector that hooks the JIT keeps the real method bodies in memory of its own: it takes
//! `VirtualAlloc` from `GetProcAddress` as a delegate (`Marshal.GetDelegateForFunctionPointer`),
//! copies each body there with `Marshal.Copy` or a `WriteProcessMemory` delegate, and writes the
//! pointer of its `compileMethod` hook (`Marshal.GetFunctionPointerForDelegate`) over the JIT's
//! vtable slot. The evaluator gives that memory regions of its own, far above any image; a native
//! function's delegate behaves as the function its `Invoke` signature names; module handles,
//! procedure addresses and the JIT's interface are fake pointers into a range where reads are
//! consistent (an unwritten pointer reads as another fake pointer) and writes are kept.

// Addresses and sizes are kept in their IL widths: the casts keep them.
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap)]

use std::collections::HashMap;

use super::bodies::POINTERS;
use super::eval::Machine;
use super::fold::Const;
use super::runtime::Value;
use crate::dotnet::tables::{TYPE_DEF, row_of, table_of};

/// Where unmanaged allocations start, and where fake pointers live.
const REGIONS: u64 = 0x0000_6000_0000_0000;
const FAKE: u64 = 0x0000_7f00_0000_0000;
const FAKE_SPAN: u64 = 0x0000_0100_0000_0000;
/// The largest single allocation modelled.
const LARGEST: u64 = 64 << 20;

/// A delegate made over a native function pointer, by what its `Invoke` signature makes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Native {
    /// `nint VirtualAlloc(nint address, uint size, uint type, uint protect)`.
    Allocate,
    /// `int WriteProcessMemory(nint process, nint address, byte[] buffer, uint size, ref nint written)`.
    WriteMemory,
    /// `nint F()`, such as the JIT's `getJit`: answers a fake pointer, consistent with the others.
    Pointer,
    /// Any other function, by its pointer: never called by the evaluator.
    Function(u64),
}

/// Memory outside the image: allocated regions and the fake pointers' range.
#[derive(Default)]
pub struct Unmanaged {
    regions: Vec<(u64, Vec<u8>)>,
    fake: HashMap<u64, u8>,
    next_fake: u64,
}

impl Unmanaged {
    /// A new zeroed region of `size` bytes; its address.
    fn allocate(&mut self, size: u64) -> u64 {
        let at =
            self.regions.last().map_or(REGIONS, |(at, bytes)| (at + bytes.len() as u64).next_multiple_of(0x1_0000));
        self.regions.push((at, vec![0; size as usize]));
        at
    }

    /// A fresh fake pointer.
    const fn fake_pointer(&mut self) -> u64 {
        self.next_fake += 0x1000;
        FAKE + self.next_fake
    }

    /// The region holding `count` bytes at `at`, and the offset there.
    fn region(&self, at: u64, count: usize) -> Option<(usize, usize)> {
        self.regions.iter().enumerate().find_map(|(index, (start, bytes))| {
            let offset = usize::try_from(at.checked_sub(*start)?).ok()?;
            (offset.checked_add(count)? <= bytes.len()).then_some((index, offset))
        })
    }

    const fn fake_range(at: u64, count: usize) -> bool {
        at >= FAKE && at.saturating_add(count as u64) <= FAKE + FAKE_SPAN
    }

    pub(super) fn write(&mut self, at: u64, bytes: &[u8]) -> Option<()> {
        if let Some((index, offset)) = self.region(at, bytes.len()) {
            self.regions[index].1[offset..offset + bytes.len()].copy_from_slice(bytes);
            return Some(());
        }
        if !Self::fake_range(at, bytes.len()) {
            return None;
        }
        for (step, &byte) in bytes.iter().enumerate() {
            self.fake.insert(at + step as u64, byte);
        }
        Some(())
    }

    pub(super) fn read(&self, at: u64, count: usize) -> Option<Vec<u8>> {
        if let Some((index, offset)) = self.region(at, count) {
            return Some(self.regions[index].1[offset..offset + count].to_vec());
        }
        if !Self::fake_range(at, count) {
            return None;
        }
        // An unwritten word reads as a fake pointer derived from its address, the same each time.
        let byte = |address: u64| {
            let word = address & !7;
            let pointer = FAKE + (((word.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 24) % FAKE_SPAN) & !0xf);
            pointer.to_le_bytes()[(address & 7) as usize]
        };
        Some(
            (0..count as u64)
                .map(|step| self.fake.get(&(at + step)).copied().unwrap_or_else(|| byte(at + step)))
                .collect(),
        )
    }
}

const fn long(value: u64) -> Value {
    Value::Int(Const::I64(value.cast_signed()))
}

fn pointer_type(ty: &str) -> bool {
    POINTERS.contains(&ty) || ty.ends_with('*')
}

/// The native procedures whose address or handle the code asks a P/Invoke for.
const PROCEDURES: [&str; 9] = [
    "LoadLibrary",
    "LoadLibraryA",
    "LoadLibraryW",
    "LoadLibraryExA",
    "LoadLibraryExW",
    "GetModuleHandle",
    "GetModuleHandleA",
    "GetModuleHandleW",
    "GetProcAddress",
];

impl Machine<'_, '_> {
    /// A call on unmanaged memory, native function pointers or their delegates; `None` for one
    /// this does not model.
    pub(super) fn native_call(&mut self, owner: &str, member: &str, args: &[Value]) -> Option<Value> {
        if let ("Invoke", [Value::Native(native), rest @ ..]) = (member, args) {
            return self.invoke_native(*native, rest);
        }
        if PROCEDURES.contains(&member) || member == "getJit" {
            return self.fake_pointer();
        }
        if owner == "System.Diagnostics.Debugger" && matches!(member, "get_IsAttached" | "IsLogging") {
            return Some(Value::Int(Const::I32(0)));
        }
        if owner != super::bodies::MARSHAL {
            return None;
        }
        Some(match (member, args) {
            ("GetDelegateForFunctionPointer", [pointer, Value::Type(ty)]) => {
                let pointer = pointer.int().map_or(0, |value| value.wide().cast_unsigned());
                Value::Native(self.native_kind(*ty).unwrap_or(Native::Function(pointer)))
            }
            ("GetDelegateForFunctionPointer", [pointer]) => {
                Value::Native(Native::Function(pointer.int().map_or(0, |value| value.wide().cast_unsigned())))
            }
            ("GetFunctionPointerForDelegate", [_]) => self.fake_pointer()?,
            ("AllocHGlobal" | "AllocCoTaskMem", [size]) => self.allocate_unmanaged(size)?,
            ("FreeHGlobal" | "FreeCoTaskMem", [_]) => Value::Null,
            _ => return None,
        })
    }

    fn fake_pointer(&mut self) -> Option<Value> {
        Some(long(self.memory.as_mut()?.unmanaged.fake_pointer()))
    }

    /// A fake native pointer for a call that returns one (a P/Invoke no model answers).
    pub(super) fn native_pointer(&mut self) -> Option<Value> {
        self.fake_pointer()
    }

    /// What a delegate of the type `ty` is over a native function, by its `Invoke` signature.
    fn native_kind(&mut self, ty: u32) -> Option<Native> {
        let assembly = self.analysis.assembly;
        if table_of(ty) != TYPE_DEF {
            return None;
        }
        let invoke = assembly
            .type_def(row_of(ty))?
            .methods
            .clone()
            .find(|&row| assembly.methods.get(row as usize - 1).is_some_and(|method| method.name == "Invoke"))?;
        let sig = self.sig((0x06 << 24) | invoke)?;
        let params: Vec<&str> = sig.params.iter().map(String::as_str).collect();
        match params.as_slice() {
            [address, _, _, _] if pointer_type(&sig.ret) && pointer_type(address) => Some(Native::Allocate),
            [_, address, "byte[]", _, _] if pointer_type(address) => Some(Native::WriteMemory),
            [] if pointer_type(&sig.ret) => Some(Native::Pointer),
            _ => None,
        }
    }

    fn allocate_unmanaged(&mut self, size: &Value) -> Option<Value> {
        let size = size.int()?.wide().cast_unsigned();
        if size == 0 || size > LARGEST {
            return None;
        }
        self.allocate(size as usize)?;
        Some(long(self.memory.as_mut()?.unmanaged.allocate(size)))
    }

    fn invoke_native(&mut self, native: Native, args: &[Value]) -> Option<Value> {
        match (native, args) {
            (Native::Allocate, [address, size, _, _]) => {
                // Committing memory already reserved gives its address back.
                let at = address.int().map_or(0, |value| value.wide().cast_unsigned());
                let count = size.int()?.wide() as u32 as usize;
                if at != 0 && self.memory.as_ref()?.unmanaged.region(at, count).is_some() {
                    return Some(long(at));
                }
                self.allocate_unmanaged(&Value::Int(Const::I64(count as i64)))
            }
            (Native::WriteMemory, [_, address, buffer, size, written]) => {
                let count = size.int()?.wide() as u32 as usize;
                let bytes = self.bytes_of(buffer, Some((0, count)))?;
                self.memory.as_mut()?.write(address, &bytes)?;
                if matches!(written, Value::FieldAddr(..) | Value::StaticAddr(_) | Value::ElemAddr(..)) {
                    self.store_at(written, long(count as u64))?;
                }
                Some(Value::Int(Const::I32(1)))
            }
            (Native::Pointer, []) => self.fake_pointer(),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{FAKE, REGIONS, Unmanaged};

    #[test]
    fn regions_and_fake_pointers_read_back_what_was_written() {
        assert_eq!(read_back(), Some(()));
    }

    fn read_back() -> Option<()> {
        let mut memory = Unmanaged::default();
        let first = memory.allocate(16);
        let second = memory.allocate(4);
        assert_eq!(first, REGIONS);
        assert!(second >= first + 16);
        memory.write(first + 4, &[1, 2, 3])?;
        assert_eq!(memory.read(first + 3, 5)?, [0, 1, 2, 3, 0]);
        // Past a region's end, or outside both ranges, nothing reads.
        assert!(memory.read(second, 8).is_none() && memory.read(0x1000, 1).is_none());
        // A fake pointer's unwritten words read the same each time, as fake pointers.
        let jit = memory.fake_pointer();
        let slot = memory.read(jit, 8)?;
        assert_eq!(memory.read(jit, 8)?, slot);
        assert!(u64::from_le_bytes(slot.try_into().ok()?) >= FAKE);
        memory.write(jit, &7_u64.to_le_bytes())?;
        assert_eq!(memory.read(jit, 8)?, 7_u64.to_le_bytes());
        Some(())
    }
}
