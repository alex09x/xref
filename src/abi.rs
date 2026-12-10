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

use std::sync::atomic::{AtomicU8, Ordering};

use iced_x86::Register;

/// A calling convention.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Abi {
    SystemV,
    Win64,
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

/// The convention the code of this run is read with.
pub fn current() -> Abi {
    if CURRENT.load(Ordering::Relaxed) == 1 { Abi::Win64 } else { Abi::SystemV }
}

/// Reads the code of this run with `abi`.
pub fn set(abi: Abi) {
    CURRENT.store(u8::from(abi == Abi::Win64), Ordering::Relaxed);
}

/// The convention of `image`'s code: Microsoft x64 for a PE32+ image, System V otherwise. A
/// `ReadyToRun` .NET image is a PE image for every OS; code compiled for Linux or macOS follows
/// System V there (#343).
pub fn of(image: &crate::image::Image) -> Abi {
    let windows_code =
        image.metadata.dotnet.as_ref().is_none_or(|assembly| crate::dotnet::r2r::for_windows(&assembly.layout));
    if image.metadata.kind == crate::image_format::Kind::Pe && windows_code { Abi::Win64 } else { Abi::SystemV }
}

/// Bytes between `rsp` at a `call` and the callee's first stack argument in this run.
pub fn shadow() -> u64 {
    current().shadow()
}

impl Abi {
    /// How many integer arguments go in registers; the next is the first stack argument.
    pub const fn register_args(self) -> usize {
        match self {
            Self::SystemV => 6,
            Self::Win64 => 4,
        }
    }

    /// Bytes between `rsp` at a `call` and the callee's first stack argument: the shadow area.
    pub const fn shadow(self) -> u64 {
        match self {
            Self::SystemV => 0,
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
    }
}
