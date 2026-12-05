/*
 * XRef — The fetch, decode and dispatch loop of the `run` interpreter
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The emulator of one image: the shared mapping, the decoded-instruction cache and the panic
//! locations, and the loop running one case from its entry until the entry returns or a stop.

use std::collections::HashMap;
use std::error::Error;

use iced_x86::{Decoder, DecoderOptions, EncodingKind, FlowControl, Instruction, Mnemonic};

use super::case::Case;
use super::cpu::{Cpu, Flow};
use super::machine::{RAX, RDX, RSP};
use super::mapping::Mapping;
use super::memory::STACK_TOP;
use super::stop::{Fault, Frame, Outcome, Reason, Returned, Stop};
use super::{bits, control, int_ops, muldiv, sse, strings};
use crate::image::Image;

/// The return address pushed for the entry function: its `ret` to here ends the case.
pub const SENTINEL: u64 = 0xffff_e000_0000_0000;
/// `rsp` before the entry's return address is pushed; the stack above is the caller's.
const CALLER_RSP: u64 = STACK_TOP - 0x1000;
/// Where the entry's return address lies.
const RETURN_SLOT: u64 = CALLER_RSP - 8;

pub struct Emulator<'a> {
    pub mapping: Mapping<'a>,
    cache: HashMap<u64, Instruction>,
    locations: HashMap<u64, String>,
}

/// Whether the instruction starting `bytes` has an operand-size prefix (`66`) that no `REX.W`
/// overrides, as the `data16 rex64 call` of a thread-local access does. Only a REX right before
/// the opcode counts: one followed by another prefix is ignored by the processor.
pub(super) fn narrows_operand(bytes: &[u8]) -> bool {
    let legacy = |byte: u8| matches!(byte, 0x26 | 0x2e | 0x36 | 0x3e | 0x64..=0x67 | 0xf0 | 0xf2 | 0xf3);
    let rex = |byte: u8| byte & 0xf0 == 0x40;
    let count = bytes.iter().take_while(|byte| legacy(**byte) || rex(**byte)).count();
    let prefixes = &bytes[..count];
    let wide = prefixes.last().is_some_and(|last| rex(*last) && last & 0x08 != 0);
    !wide && prefixes.contains(&0x66)
}

/// The instruction at `rip`, decoded once per emulator.
fn fetch(cache: &mut HashMap<u64, Instruction>, map: &Mapping<'_>, rip: u64) -> Result<Instruction, Fault> {
    if let Some(ins) = cache.get(&rip) {
        return Ok(*ins);
    }
    let bytes = map.code(rip).ok_or_else(|| Fault::at(Reason::IndirectTargetUnknown, rip))?;
    let ins = Decoder::with_ip(64, bytes, rip, DecoderOptions::NONE).decode();
    if ins.is_invalid() {
        return Err(Fault::unsupported("undecodable bytes"));
    }
    // A branch, call or return with an operand-size prefix has a 64-bit operand on Intel
    // processors and a 16-bit one on AMD's (a `jcc` even differs in length), so it is not
    // executed as either.
    let transfers = !matches!(
        ins.flow_control(),
        FlowControl::Next | FlowControl::Interrupt | FlowControl::Exception | FlowControl::XbeginXabortXend
    );
    if transfers && narrows_operand(bytes) {
        return Err(Fault::unsupported("operand-size prefix on a branch"));
    }
    cache.insert(rip, ins);
    Ok(ins)
}

impl<'a> Emulator<'a> {
    pub fn new(image: &'a Image) -> Result<Self, Box<dyn Error>> {
        let locations = crate::locations::locations(image)
            .into_iter()
            .map(|location| (location.place, format!("{}:{}:{}", location.file, location.line, location.col)))
            .collect();
        Ok(Self { mapping: Mapping::new(image)?, cache: HashMap::new(), locations })
    }

    #[cfg(test)]
    pub fn from_mapping(mapping: Mapping<'a>, locations: HashMap<u64, String>) -> Self {
        Self { mapping, cache: HashMap::new(), locations }
    }

    /// Refuse `--mem` bytes over what a case cannot replace: code is executed as the image has
    /// it, an import is answered by its name, whatever its GOT slot holds, and the entry's return
    /// address is pushed after the bytes are written.
    pub fn check(&self, case: &Case) -> Result<(), String> {
        for (addr, bytes) in &case.mem {
            let last = addr.saturating_add((bytes.len() as u64).saturating_sub(1));
            if !bytes.is_empty() && *addr < RETURN_SLOT + 8 && last >= RETURN_SLOT {
                return Err(format!("--mem {addr:#x}: {RETURN_SLOT:#x} holds the return address of the function run"));
            }
            if let Some(at) = self.mapping.code_within(*addr, bytes.len()) {
                return Err(format!("--mem {addr:#x}: {at:#x} is code, which runs as the binary has it"));
            }
            if let Some(slot) = self.mapping.import_slot_within(*addr, bytes.len()) {
                let name = self.mapping.import_slot(slot).unwrap_or("an import");
                return Err(format!(
                    "--mem {addr:#x}: {slot:#x} is the GOT slot of {name}; answer its calls with --stub"
                ));
            }
        }
        Ok(())
    }

    pub fn run(&mut self, entry: u64, case: &Case, max_steps: u64) -> Outcome {
        let mut cpu = Cpu::new(&self.mapping, &case.stubs, &self.locations);
        cpu.max_steps = max_steps;
        for &(index, value) in &case.gprs {
            cpu.m.gpr[index] = value;
        }
        for &(index, value) in &case.xmms {
            cpu.m.xmm[index] = value;
        }
        for (addr, bytes) in &case.mem {
            cpu.mem.poke(*addr, bytes);
        }
        cpu.m.gpr[RSP] = CALLER_RSP;
        cpu.m.rip = entry;
        cpu.frames.push(Frame { function: entry, call_site: None });
        let stop = cpu.push(SENTINEL).err().map(|fault| stop(&cpu, fault, None)).or_else(|| {
            if self.mapping.is_code(entry) {
                execute(&mut cpu, &mut self.cache)
            } else {
                Some(stop(&cpu, Fault::at(Reason::IndirectTargetUnknown, entry), None))
            }
        });
        let returned =
            stop.is_none().then(|| Returned { rax: cpu.m.gpr[RAX], rdx: cpu.m.gpr[RDX], xmm0: cpu.m.xmm[0] });
        Outcome { entry, steps: cpu.steps, returned, stop, writes: cpu.mem.writes() }
    }
}

fn stop(cpu: &Cpu<'_, '_>, fault: Fault, ins: Option<&Instruction>) -> Stop {
    Stop {
        fault,
        address: cpu.m.rip,
        instruction: ins.map(crate::scan::format).unwrap_or_default(),
        frames: cpu.frames.iter().rev().copied().collect(),
    }
}

/// Run until the entry returns (`None`) or a stop.
fn execute(cpu: &mut Cpu<'_, '_>, cache: &mut HashMap<u64, Instruction>) -> Option<Stop> {
    loop {
        // The budget comes first; the next instruction is shown when it decodes.
        if cpu.steps >= cpu.max_steps {
            let next = fetch(cache, cpu.map, cpu.m.rip).ok();
            return Some(stop(cpu, Fault::new(Reason::StepLimit), next.as_ref()));
        }
        let ins = match fetch(cache, cpu.map, cpu.m.rip) {
            Ok(ins) => ins,
            Err(fault) => return Some(stop(cpu, fault, None)),
        };
        cpu.steps += 1;
        match step(cpu, &ins) {
            Ok(Flow::Next) => cpu.m.rip = ins.next_ip(),
            Ok(Flow::Jump(target)) => cpu.m.rip = target,
            Ok(Flow::Done) => return None,
            Err(fault) => return Some(stop(cpu, fault, Some(&ins))),
        }
    }
}

/// Execute one instruction.
pub fn step(cpu: &mut Cpu<'_, '_>, ins: &Instruction) -> Result<Flow, Fault> {
    if ins.encoding() != EncodingKind::Legacy {
        return Err(Fault::unsupported("VEX/EVEX encoding"));
    }
    if ins.is_jcc_short_or_near() || ins.is_jcx_short() {
        return control::exec(cpu, ins);
    }
    if int_ops::is_cmovcc(ins.mnemonic()) || int_ops::is_setcc(ins.mnemonic()) {
        return int_ops::conditional(cpu, ins).map(|()| Flow::Next);
    }
    let done = |result: Result<(), Fault>| result.map(|()| Flow::Next);
    match ins.mnemonic() {
        Mnemonic::Jmp | Mnemonic::Call | Mnemonic::Ret | Mnemonic::Push | Mnemonic::Pop | Mnemonic::Leave => {
            control::exec(cpu, ins)
        }
        Mnemonic::Mov
        | Mnemonic::Movzx
        | Mnemonic::Movsx
        | Mnemonic::Movsxd
        | Mnemonic::Lea
        | Mnemonic::Xchg
        | Mnemonic::Bswap
        | Mnemonic::Cbw
        | Mnemonic::Cwde
        | Mnemonic::Cdqe
        | Mnemonic::Cwd
        | Mnemonic::Cdq
        | Mnemonic::Cqo
        | Mnemonic::Nop
        | Mnemonic::Pause
        | Mnemonic::Mfence
        | Mnemonic::Lfence
        | Mnemonic::Sfence
        | Mnemonic::Endbr64
        | Mnemonic::Clc
        | Mnemonic::Stc
        | Mnemonic::Cmc
        | Mnemonic::Cld => done(int_ops::data(cpu, ins)),
        Mnemonic::Add
        | Mnemonic::Adc
        | Mnemonic::Sub
        | Mnemonic::Sbb
        | Mnemonic::Cmp
        | Mnemonic::And
        | Mnemonic::Or
        | Mnemonic::Xor
        | Mnemonic::Test
        | Mnemonic::Inc
        | Mnemonic::Dec
        | Mnemonic::Neg
        | Mnemonic::Not
        | Mnemonic::Xadd
        | Mnemonic::Cmpxchg => done(int_ops::arith(cpu, ins)),
        Mnemonic::Shl
        | Mnemonic::Sal
        | Mnemonic::Shr
        | Mnemonic::Sar
        | Mnemonic::Rol
        | Mnemonic::Ror
        | Mnemonic::Shld
        | Mnemonic::Shrd => done(int_ops::shift(cpu, ins)),
        Mnemonic::Mul | Mnemonic::Imul | Mnemonic::Div | Mnemonic::Idiv => done(muldiv::exec(cpu, ins)),
        Mnemonic::Bt
        | Mnemonic::Bts
        | Mnemonic::Btr
        | Mnemonic::Btc
        | Mnemonic::Bsf
        | Mnemonic::Bsr
        | Mnemonic::Popcnt
        | Mnemonic::Lzcnt
        | Mnemonic::Tzcnt => done(bits::exec(cpu, ins)),
        Mnemonic::Movsb
        | Mnemonic::Movsw
        | Mnemonic::Movsq
        | Mnemonic::Stosb
        | Mnemonic::Stosw
        | Mnemonic::Stosd
        | Mnemonic::Stosq => done(strings::exec(cpu, ins)),
        Mnemonic::Movsd if strings::is_string(ins) => done(strings::exec(cpu, ins)),
        mnemonic if sse::handles(mnemonic) => done(sse::exec(cpu, ins)),
        Mnemonic::Ud2 => Err(Fault::with(Reason::Panic, "ud2")),
        Mnemonic::Syscall | Mnemonic::Sysenter | Mnemonic::Int | Mnemonic::Int1 | Mnemonic::Int3 | Mnemonic::Into => {
            Err(Fault::new(Reason::Syscall))
        }
        mnemonic => Err(Fault::unsupported(format!("{mnemonic:?}").to_lowercase())),
    }
}
