/*
 * XRef — the 32-bit x86 calling convention of a function, read from its code (#349)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Starting with v0.13.0 each function of a 32-bit x86 image is read with the convention its code
//! shows. A `ret N` with N above zero means the callee pops its stack arguments: stdcall, or
//! fastcall and thiscall when the function also reads `ecx` or `edx` before writing them. Reading
//! `ecx` or `edx` before writing them means fastcall (thiscall when only `ecx` is read and the
//! callee pops, as MSVC member functions do), and reading `eax` the registers of GCC's local functions. Otherwise the function is cdecl: every argument on
//! the stack from `[esp+4]` at entry, and the caller pops them.

use std::ops::Range;

use iced_x86::{Mnemonic, Register};

use crate::abi::Abi;
use crate::image::Image;
use crate::sig::FnSig;

/// A 32-bit x86 calling convention.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Convention {
    Cdecl,
    Stdcall,
    Fastcall,
    Thiscall,
    /// The registers of GCC's `regparm`, which it takes for functions that one file calls alone, and of Delphi.
    Registers,
}

impl Convention {
    /// The name the pseudo-C header gives it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Cdecl => "cdecl",
            Self::Stdcall => "stdcall",
            Self::Fastcall => "fastcall",
            Self::Thiscall => "thiscall",
            Self::Registers => "arguments in eax, edx and ecx",
        }
    }
}

/// The bytes a `ret N` of `function` pops besides the return address: the largest N, 0 for none.
pub fn callee_pops(image: &Image, function: &Range<u64>) -> u64 {
    let Some(bytes) = image.code(function) else {
        return 0;
    };
    let mut pops = 0;
    crate::scan::decode(bytes, function.start, |instruction| {
        if instruction.mnemonic() == Mnemonic::Ret {
            pops = pops.max(u64::from(instruction.immediate16()));
        }
    });
    pops
}

/// The convention of a function that pops `pops` bytes and reads `regs` before writing them.
pub fn classify(regs: &[Register], pops: u64) -> Convention {
    let (ecx, edx) = (regs.contains(&Register::RCX), regs.contains(&Register::RDX));
    if regs.contains(&Register::RAX) {
        return Convention::Registers;
    }
    match (ecx || edx, pops > 0) {
        (false, false) => Convention::Cdecl,
        (false, true) => Convention::Stdcall,
        (true, true) if !edx => Convention::Thiscall,
        (true, _) => Convention::Fastcall,
    }
}

/// How many stack arguments `function` takes: the slots it reads, or as many as its `ret N` pops.
pub fn stack_arg_count(image: &Image, function: &Range<u64>, sig: &FnSig) -> usize {
    let read = sig.stack.count();
    let popped = callee_pops(image, function) / crate::abi::ptr_u64();
    read.max(usize::try_from(popped).unwrap_or(0))
}

/// The header line naming the convention of `function` on a 32-bit x86 image: none on x86-64.
pub fn header(image: &Image, function: &Range<u64>, sig: &FnSig) -> Option<String> {
    if crate::abi::current() != Abi::I386 {
        return None;
    }
    let pops = callee_pops(image, function);
    let convention = classify(&sig.regs, pops).name();
    Some(if pops > 0 { format!("{convention} (the callee pops {pops} bytes)") } else { convention.to_owned() })
}

#[cfg(test)]
mod tests {
    use super::{Convention, classify};
    use iced_x86::Register;

    #[test]
    fn the_convention_follows_ret_n_and_the_registers_read_first() {
        assert_eq!(classify(&[], 0), Convention::Cdecl);
        assert_eq!(classify(&[], 8), Convention::Stdcall);
        assert_eq!(classify(&[Register::RCX], 4), Convention::Thiscall);
        assert_eq!(classify(&[Register::RCX, Register::RDX], 4), Convention::Fastcall);
        assert_eq!(classify(&[Register::RCX], 0), Convention::Fastcall);
        assert_eq!(classify(&[Register::RDX, Register::RAX], 0), Convention::Registers);
    }
}
