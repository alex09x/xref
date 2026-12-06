/*
 * XRef — Stop reasons, faults and call frames of the `run` interpreter
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Why a case stopped before its entry function returned, and the result of a finished case.

/// Why a case stopped. Every instruction whose effect is not reproduced exactly is a stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Syscall,
    UnstubbedCall,
    UnsupportedInstruction,
    UnmappedRead,
    UnmappedWrite,
    WriteToReadonly,
    Panic,
    StepLimit,
    DivideFault,
    IndirectTargetUnknown,
}

impl Reason {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Syscall => "syscall",
            Self::UnstubbedCall => "unstubbed_call",
            Self::UnsupportedInstruction => "unsupported_instruction",
            Self::UnmappedRead => "unmapped_read",
            Self::UnmappedWrite => "unmapped_write",
            Self::WriteToReadonly => "write_to_readonly",
            Self::Panic => "panic",
            Self::StepLimit => "step_limit",
            Self::DivideFault => "divide_fault",
            Self::IndirectTargetUnknown => "indirect_target_unknown",
        }
    }
}

/// A stop raised while executing one instruction: the reason, a short detail (the import name, the
/// panic location, the faulting address) and the address the instruction targets, when it has one.
#[derive(Debug, PartialEq, Eq)]
pub struct Fault {
    pub reason: Reason,
    pub detail: Option<String>,
    pub target: Option<u64>,
}

impl Fault {
    pub const fn new(reason: Reason) -> Self {
        Self { reason, detail: None, target: None }
    }

    pub fn with(reason: Reason, detail: impl Into<String>) -> Self {
        Self { reason, detail: Some(detail.into()), target: None }
    }

    pub fn at(reason: Reason, address: u64) -> Self {
        Self { reason, detail: Some(format!("address {address:#x}")), target: Some(address) }
    }

    pub fn unsupported(detail: impl Into<String>) -> Self {
        Self::with(Reason::UnsupportedInstruction, detail)
    }
}

/// One call frame: the function entered and the call instruction that entered it (none for the
/// entry function).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    pub function: u64,
    pub call_site: Option<u64>,
}

/// A stopped case: where, which instruction, and the call stack innermost first.
#[derive(Debug)]
pub struct Stop {
    pub fault: Fault,
    pub address: u64,
    pub instruction: String,
    pub frames: Vec<Frame>,
}

/// The registers a finished case returns in.
#[derive(Clone, Copy, Debug)]
pub struct Returned {
    pub rax: u64,
    pub rdx: u64,
    pub xmm0: u128,
}

/// The result of one case: returned registers or a stop, the instruction count and the bytes
/// written outside the emulated stack as merged `(address, bytes)` ranges.
#[derive(Debug)]
pub struct Outcome {
    pub entry: u64,
    pub steps: u64,
    pub returned: Option<Returned>,
    pub stop: Option<Stop>,
    pub writes: Vec<(u64, Vec<u8>)>,
}
