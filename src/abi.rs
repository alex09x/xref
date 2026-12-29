/*
 * XRef — the calling convention code is read with: System V x86-64, or Microsoft x64 (#301)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! ELF and Mach-O code follows System V: integer arguments in `rdi`, `rsi`, `rdx`, `rcx`, `r8`,
//! `r9`, the rest on the stack right above the return address. Windows x64 code (a PE32+ image)
//! follows Microsoft's: `rcx`, `rdx`, `r8`, `r9`, then the stack after a 32-byte shadow area the
//! caller reserves; `rdi` and `rsi` are callee-saved there. One convention holds for a run, chosen
//! by the image given with `-b`; `ABI_ARGS`, `CALLEE_SAVED` and `VOLATILE` read as the registers
//! of that convention wherever the analyses name them.
//!
//! Starting with v0.13.0 32-bit x86 code (a PE32 or ELF32 i386 image) is read with the i386
//! conventions (#349): stack slots and pointers take 4 bytes, `eax` returns, `ebx`, `esi`, `edi`
//! and `ebp` are callee-saved. Arguments go on the stack from `[esp+4]` at entry, except that a
//! fastcall or thiscall function takes its first ones in `ecx` and `edx`; which of cdecl, stdcall,
//! fastcall and thiscall a function follows is read from its code (`crate::i386::conv`).

use std::sync::atomic::{AtomicU8, Ordering};

use iced_x86::Register;

/// A calling convention.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Abi {
    SystemV,
    Win64,
    /// 32-bit x86: cdecl, stdcall, fastcall or thiscall per function.
    I386,
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

/// The convention the code of this run is read with.
pub fn current() -> Abi {
    match CURRENT.load(Ordering::Relaxed) {
        1 => Abi::Win64,
        2 => Abi::I386,
        _ => Abi::SystemV,
    }
}

/// Reads the code of this run with `abi`.
pub fn set(abi: Abi) {
    let value = match abi {
        Abi::SystemV => 0,
        Abi::Win64 => 1,
        Abi::I386 => 2,
    };
    CURRENT.store(value, Ordering::Relaxed);
}

/// The convention of `image`'s code: Microsoft x64 for a PE32+ image, System V otherwise. A
/// `ReadyToRun` .NET image is a PE image for every OS; code compiled for Linux or macOS follows
/// System V there (#343).
pub fn of(image: &crate::image::Image) -> Abi {
    if image.metadata.i386 {
        return Abi::I386;
    }
    let windows_code =
        image.metadata.dotnet.as_ref().is_none_or(|assembly| crate::dotnet::r2r::for_windows(&assembly.layout));
    if image.metadata.kind == crate::image_format::Kind::Pe && windows_code { Abi::Win64 } else { Abi::SystemV }
}

/// Bytes between `rsp` at a `call` and the callee's first stack argument in this run.
pub fn shadow() -> u64 {
    current().shadow()
}

/// Bytes of a pointer and of a stack slot in this run: 8, or 4 on 32-bit x86.
pub fn ptr() -> i64 {
    current().ptr()
}

/// [`ptr`] as an unsigned count.
pub fn ptr_u64() -> u64 {
    current().ptr().unsigned_abs()
}

/// The number the first stack argument of a function taking `regs` in registers takes: after the
/// convention's register arguments, or on 32-bit x86 after the `ecx` and `edx` the function reads.
pub fn stack_arg_first(regs: &[Register]) -> usize {
    let abi = current();
    if abi != Abi::I386 {
        return abi.register_args();
    }
    regs.iter().filter_map(|r| abi.args()[..3].iter().position(|a| a == r)).max().map_or(0, |k| k + 1)
}

impl Abi {
    /// Bytes of a pointer, of a stack slot and of the return address a `call` pushes.
    pub const fn ptr(self) -> i64 {
        match self {
            Self::I386 => 4,
            Self::SystemV | Self::Win64 => 8,
        }
    }

    /// How many integer arguments go in registers; the next is the first stack argument.
    pub const fn register_args(self) -> usize {
        match self {
            Self::SystemV => 6,
            Self::Win64 => 4,
            // A fastcall or thiscall function's `ecx` and `edx` come first, and `eax` where a compiler chose the
            // registers; see `stack_arg_first`.
            Self::I386 => 3,
        }
    }

    /// Bytes between `rsp` at a `call` and the callee's first stack argument: the shadow area.
    pub const fn shadow(self) -> u64 {
        match self {
            Self::SystemV | Self::I386 => 0,
            Self::Win64 => 0x20,
        }
    }

    /// The integer argument registers in order, six entries. Where the convention passes that
    /// argument on the stack the entry is a debug register, which user code never names: not
    /// `Register::None`, which an operand without a register reads as and would match.
    pub const fn args(self) -> &'static [Register; 6] {
        match self {
            Self::SystemV => &[Register::RDI, Register::RSI, Register::RDX, Register::RCX, Register::R8, Register::R9],
            Self::Win64 => &[Register::RCX, Register::RDX, Register::R8, Register::R9, Register::DR6, Register::DR7],
            // Read before written, `ecx` and `edx` are a fastcall or thiscall function's first two. GCC gives the
            // functions that only one file calls `eax` too, and so does Delphi.
            Self::I386 => &[Register::RCX, Register::RDX, Register::RAX, Register::DR3, Register::DR6, Register::DR7],
        }
    }

    /// The registers a callee preserves.
    pub const fn callee_saved(self) -> &'static [Register] {
        match self {
            Self::SystemV => {
                &[Register::RBX, Register::RBP, Register::R12, Register::R13, Register::R14, Register::R15]
            }
            Self::Win64 => &[
                Register::RBX,
                Register::RBP,
                Register::RDI,
                Register::RSI,
                Register::R12,
                Register::R13,
                Register::R14,
                Register::R15,
            ],
            Self::I386 => &[Register::RBX, Register::RBP, Register::RSI, Register::RDI],
        }
    }

    /// The registers a call may change.
    pub const fn volatile(self) -> &'static [Register] {
        match self {
            Self::SystemV => &[
                Register::RAX,
                Register::RCX,
                Register::RDX,
                Register::RSI,
                Register::RDI,
                Register::R8,
                Register::R9,
                Register::R10,
                Register::R11,
            ],
            Self::Win64 => {
                &[Register::RAX, Register::RCX, Register::RDX, Register::R8, Register::R9, Register::R10, Register::R11]
            }
            Self::I386 => &[Register::RAX, Register::RCX, Register::RDX],
        }
    }
}

/// The integer argument registers of this run's convention, in order.
#[derive(Clone, Copy)]
pub struct Args;
/// The registers a callee preserves in this run's convention.
#[derive(Clone, Copy)]
pub struct CalleeSaved;
/// The registers a call may change in this run's convention.
#[derive(Clone, Copy)]
pub struct Volatile;

pub static ABI_ARGS: Args = Args;
pub static CALLEE_SAVED: CalleeSaved = CalleeSaved;
pub static VOLATILE: Volatile = Volatile;

impl std::ops::Deref for Args {
    type Target = [Register; 6];
    fn deref(&self) -> &[Register; 6] {
        current().args()
    }
}

impl std::ops::Deref for CalleeSaved {
    type Target = [Register];
    fn deref(&self) -> &[Register] {
        current().callee_saved()
    }
}

impl std::ops::Deref for Volatile {
    type Target = [Register];
    fn deref(&self) -> &[Register] {
        current().volatile()
    }
}

/// `for register in ABI_ARGS`, `for &register in &ABI_ARGS`, as with the arrays they replace.
macro_rules! iterate {
    ($ty:ty, $all:ident) => {
        impl IntoIterator for &$ty {
            type Item = &'static Register;
            type IntoIter = std::slice::Iter<'static, Register>;
            fn into_iter(self) -> Self::IntoIter {
                current().$all().iter()
            }
        }
        impl IntoIterator for $ty {
            type Item = Register;
            type IntoIter = std::iter::Copied<std::slice::Iter<'static, Register>>;
            fn into_iter(self) -> Self::IntoIter {
                current().$all().iter().copied()
            }
        }
    };
}

iterate!(Args, args);
iterate!(CalleeSaved, callee_saved);
iterate!(Volatile, volatile);

#[cfg(test)]
mod tests {
    use super::Abi;
    use iced_x86::Register;

    #[test]
    fn each_convention_names_its_registers_and_shadow_area() {
        let win = Abi::Win64;
        assert_eq!(win.args()[..4], [Register::RCX, Register::RDX, Register::R8, Register::R9]);
        assert!(win.callee_saved().contains(&Register::RDI) && !win.volatile().contains(&Register::RSI));
        assert_eq!(win.shadow(), 0x20);
        // An operand without a register (`Register::None`) is no argument.
        assert!(!win.args().contains(&Register::None));
        let sysv = Abi::SystemV;
        assert_eq!(sysv.args()[0], Register::RDI);
        assert_eq!((sysv.volatile().len(), sysv.shadow()), (9, 0));
        let i386 = Abi::I386;
        assert_eq!((i386.ptr(), sysv.ptr(), i386.shadow()), (4, 8, 0));
        assert_eq!(i386.args()[..3], [Register::RCX, Register::RDX, Register::RAX]);
        assert!(i386.callee_saved().contains(&Register::RSI) && !i386.volatile().contains(&Register::RSI));
    }
}
