/*
 * XRef — Jumps, calls, returns and the stack of the `run` interpreter
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Control flow: conditional and indirect jumps (a target outside the image code is a stop),
//! calls into the image (executed, with a call frame), calls to imports through a PLT stub or a
//! GOT slot (a `--stub` answers them, otherwise `unstubbed_call`), calls into the panic
//! machinery (`panic`), `ret` to the sentinel ending the case, and `push`/`pop`/`leave`.

use iced_x86::{Code, Decoder, DecoderOptions, Instruction, Mnemonic, OpKind, Register};

use super::case::{StubKey, StubRet};
use super::cpu::{Cpu, Flow, width};
use super::exec::SENTINEL;
use super::machine::{RBP, RCX, RDI, RDX, RSI, RSP};
use super::mapping::Mapping;
use super::stop::{Fault, Frame, Reason};

pub fn exec(cpu: &mut Cpu<'_, '_>, ins: &Instruction) -> Result<Flow, Fault> {
    match ins.mnemonic() {
        Mnemonic::Push => {
            // An operand-size prefix makes any push (register, memory or immediate) 2 bytes wide.
            if ins.stack_pointer_increment() != -8 {
                return Err(Fault::unsupported("16-bit push"));
            }
            let value = cpu.read(ins, 0)?;
            cpu.push(value).map(|()| Flow::Next)
        }
        Mnemonic::Pop => {
            if ins.stack_pointer_increment() != 8 || width(ins, 0) != 64 {
                return Err(Fault::unsupported("16-bit pop"));
            }
            let value = cpu.pop()?;
            cpu.write(ins, 0, value).map(|()| Flow::Next)
        }
        Mnemonic::Leave => {
            if ins.code() != Code::Leaveq {
                return Err(Fault::unsupported("16-bit leave"));
            }
            cpu.m.gpr[RSP] = cpu.m.gpr[RBP];
            cpu.m.gpr[RBP] = cpu.pop()?;
            Ok(Flow::Next)
        }
        Mnemonic::Ret => {
            let addr = cpu.pop()?;
            if ins.op_count() == 1 {
                cpu.m.gpr[RSP] = cpu.m.gpr[RSP].wrapping_add(ins.immediate(0));
            }
            return_to(cpu, addr)
        }
        Mnemonic::Jmp => {
            let target = target(cpu, ins)?;
            jump(cpu, target)
        }
        Mnemonic::Call => call(cpu, ins),
        Mnemonic::Jrcxz | Mnemonic::Jecxz => {
            let bits = if ins.mnemonic() == Mnemonic::Jrcxz { 64 } else { 32 };
            let taken = cpu.m.gpr[RCX] & super::alu::mask(bits) == 0;
            branch(cpu, taken, ins.near_branch_target())
        }
        _ if ins.is_jcc_short_or_near() => {
            let taken = cpu.m.condition(ins.condition_code());
            branch(cpu, taken, ins.near_branch_target())
        }
        mnemonic => Err(Fault::unsupported(format!("{mnemonic:?}").to_lowercase())),
    }
}

/// A conditional branch: a taken one is checked here, so a stop at a target outside the code
/// names the branch and not what would be fetched next.
fn branch(cpu: &Cpu<'_, '_>, taken: bool, target: u64) -> Result<Flow, Fault> {
    if !taken {
        return Ok(Flow::Next);
    }
    if cpu.map.is_code(target) { Ok(Flow::Jump(target)) } else { Err(Fault::at(Reason::IndirectTargetUnknown, target)) }
}

fn target(cpu: &Cpu<'_, '_>, ins: &Instruction) -> Result<u64, Fault> {
    match ins.op_kind(0) {
        OpKind::NearBranch64 => Ok(ins.near_branch64()),
        OpKind::Register if ins.op_register(0).size() == 8 => cpu.m.get(ins.op_register(0)),
        OpKind::Memory if width(ins, 0) == 64 => cpu.mem.read(cpu.address(ins)?, 64),
        kind => Err(Fault::unsupported(format!("branch operand {kind:?}"))),
    }
}

/// The import a PLT stub at `addr` jumps to through its GOT slot (`endbr64` allowed first).
fn plt_import<'m>(map: &'m Mapping<'_>, addr: u64) -> Option<(u64, &'m str)> {
    let mut at = addr;
    for _ in 0..2 {
        let bytes = map.code(at)?;
        let ins = Decoder::with_ip(64, bytes, at, DecoderOptions::NONE).decode();
        match ins.mnemonic() {
            Mnemonic::Endbr64 => at = ins.next_ip(),
            // The plain near `jmp [rip + slot]`: a far, EIP-relative, `fs`/`gs` or operand-size
            // prefixed form is not a PLT stub and stops as unsupported when executed.
            Mnemonic::Jmp
                if ins.code() == Code::Jmp_rm64
                    && ins.op_kind(0) == OpKind::Memory
                    && ins.memory_base() == Register::RIP
                    && !matches!(ins.segment_prefix(), Register::FS | Register::GS)
                    && !super::exec::narrows_operand(bytes) =>
            {
                let slot = ins.ip_rel_memory_address();
                return map.import_slot(slot).map(|name| (slot, name));
            }
            _ => return None,
        }
    }
    None
}

/// The first stub naming a call of `target` by any alias: the address called, and for an import
/// its PLT stub, its GOT slot or its name. One pass, so the order of the stubs decides.
fn stub(cpu: &Cpu<'_, '_>, target: u64, found: Option<(u64, u64, &str)>) -> Option<StubRet> {
    cpu.stubs
        .iter()
        .find(|(key, _)| match key {
            StubKey::Addr(at) => *at == target || found.is_some_and(|(shown, slot, _)| *at == shown || *at == slot),
            StubKey::Name(stubbed) => found.is_some_and(|(_, _, name)| stubbed == name),
        })
        .map(|(_, ret)| *ret)
}

const fn answer(cpu: &mut Cpu<'_, '_>, ret: StubRet) {
    match ret {
        StubRet::Int(value) => cpu.m.gpr[super::machine::RAX] = value,
        StubRet::Xmm(value) => cpu.m.xmm[0] = value,
    }
}

/// The panic `Location` a call of `target` passes, when the call never returns: `ud2` follows
/// it, or the function called cannot come back (a compiler that leaves the trap out after a call
/// it knows not to return gives no other sign). The location is the first one an argument
/// register holds.
fn panic_location(cpu: &Cpu<'_, '_>, target: u64, next: u64) -> Option<String> {
    let location = [RDI, RSI, RDX, RCX, 8, 9].iter().find_map(|&index| cpu.locations.get(&cpu.m.gpr[index]))?;
    let trap_follows = cpu.map.code(next).is_some_and(|bytes| {
        Decoder::with_ip(64, bytes, next, DecoderOptions::NONE).decode().mnemonic() == Mnemonic::Ud2
    });
    (trap_follows || cpu.map.never_returns(target)).then(|| location.clone())
}

/// The import at `target` (a synthetic GOT value or a PLT stub) as `(stub address, slot, name)`.
fn import<'m>(map: &'m Mapping<'_>, target: u64) -> Option<(u64, u64, &'m str)> {
    if let Some((slot, name)) = map.import_at(target) {
        return Some((slot, slot, name));
    }
    plt_import(map, target).map(|(slot, name)| (target, slot, name))
}

/// The calls a stub key answers, as [`stub`] matches them.
#[derive(Debug, PartialEq, Eq)]
pub enum Called {
    /// Calls of an address that is no import.
    Address(u64),
    /// Calls of an import, by the route a key names.
    Import(String, Route),
}

/// Which calls of an import a stub key answers.
#[derive(Debug, PartialEq, Eq)]
pub enum Route {
    /// Every call (a key naming the import).
    Any,
    /// Calls through one GOT slot, directly or by a PLT stub (a key naming the slot).
    Slot(u64),
    /// Calls of one target only, a PLT stub or the synthetic address in a slot, which goes
    /// through `slot` (a key naming that target).
    Exact { target: u64, slot: u64 },
}

pub fn called(map: &Mapping<'_>, key: &StubKey) -> Called {
    let at = match key {
        StubKey::Name(name) => return Called::Import(name.clone(), Route::Any),
        StubKey::Addr(at) => *at,
    };
    if let Some(name) = map.import_slot(at) {
        return Called::Import(name.to_owned(), Route::Slot(at));
    }
    import(map, at).map_or(Called::Address(at), |(_, slot, name)| {
        Called::Import(name.to_owned(), Route::Exact { target: at, slot })
    })
}

fn unstubbed(name: &str, target: u64) -> Fault {
    Fault { reason: Reason::UnstubbedCall, detail: Some(name.to_owned()), target: Some(target) }
}

fn call(cpu: &mut Cpu<'_, '_>, ins: &Instruction) -> Result<Flow, Fault> {
    let target = target(cpu, ins)?;
    let next = ins.next_ip();
    let found = import(cpu.map, target);
    // A stub is the user's word about this call, so it is asked before the panic rule.
    if let Some(ret) = stub(cpu, target, found) {
        answer(cpu, ret);
        return Ok(Flow::Next);
    }
    // A native helper returns, whatever stands after the call.
    if let Some(done) = found.and_then(|(_, _, name)| super::helpers::native(cpu, name)) {
        return done.map(|()| Flow::Next);
    }
    // A target that is neither code nor an import cannot be the panic machinery.
    let reachable = found.is_some() || cpu.map.is_code(target);
    if reachable && let Some(location) = panic_location(cpu, target, next) {
        return Err(Fault { reason: Reason::Panic, detail: Some(location), target: Some(target) });
    }
    if let Some((shown, _, name)) = found {
        return Err(unstubbed(name, shown));
    }
    if !cpu.map.is_code(target) {
        return Err(Fault::at(Reason::IndirectTargetUnknown, target));
    }
    cpu.push(next)?;
    cpu.frames.push(Frame { function: target, call_site: Some(ins.ip()) });
    Ok(Flow::Jump(target))
}

/// Answer a call of `target` in place: a stub, or for an import (through its PLT stub or GOT
/// slot) a native helper or the `unstubbed_call` stop. `None` when the target is to be executed.
fn answer_call(cpu: &mut Cpu<'_, '_>, target: u64) -> Option<Result<(), Fault>> {
    let found = import(cpu.map, target);
    if let Some(ret) = stub(cpu, target, found) {
        answer(cpu, ret);
        return Some(Ok(()));
    }
    let (shown, _, name) = found?;
    Some(import_call(cpu, name, shown))
}

/// A call of the import `name` no stub answers: its native helper, or the `unstubbed_call` stop.
fn import_call(cpu: &mut Cpu<'_, '_>, name: &str, shown: u64) -> Result<(), Fault> {
    super::helpers::native(cpu, name).unwrap_or_else(|| Err(unstubbed(name, shown)))
}

/// A `jmp`: inside the image code, or a tail call of an import or a stubbed function.
fn jump(cpu: &mut Cpu<'_, '_>, target: u64) -> Result<Flow, Fault> {
    if let Some(result) = answer_call(cpu, target) {
        result?;
        let addr = cpu.pop()?;
        return return_to(cpu, addr);
    }
    if cpu.map.is_code(target) { Ok(Flow::Jump(target)) } else { Err(Fault::at(Reason::IndirectTargetUnknown, target)) }
}

/// Return to `addr`; an address outside the code stops while the returning frame is still listed.
fn return_to(cpu: &mut Cpu<'_, '_>, addr: u64) -> Result<Flow, Fault> {
    if addr == SENTINEL {
        return Ok(Flow::Done);
    }
    if !cpu.map.is_code(addr) {
        return Err(Fault::at(Reason::IndirectTargetUnknown, addr));
    }
    if cpu.frames.len() > 1 {
        cpu.frames.pop();
    }
    Ok(Flow::Jump(addr))
}
