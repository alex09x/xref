/*
 * XRef — AArch64: the addresses a function's instructions name, with adrp pages followed
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A64 code reaches data in two steps: `adrp` puts a 4 KiB page in a register, and the `add`,
//! load or store that adds the low twelve bits completes the address. That instruction names the
//! address, the way a RIP-relative operand does on x86-64. Registers are followed through one
//! function in address order: a register is forgotten when another instruction writes it, and a
//! call forgets the registers the callee may change. A register loaded from a completed address
//! remembers that slot, so `blr x8` after `ldr x8, [x8, #:got_lo12:f]` is a call through it.
//!
//! An instruction after `b`, `br` or `ret` is reached by branches only: it starts with what every
//! forward branch to it carries, and knows nothing when none does (a loop entered from its end, a
//! jump table). So every address named is one the instruction reaches on some path.

use std::collections::HashMap;

use super::decode::{Kind, decode};
use crate::data_access::Access;

/// One instruction and the addresses it names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fact {
    pub ip: u64,
    pub word: u32,
    pub kind: Kind,
    /// The address `adr`, a literal load, or the `add`, load or store completing an `adrp` page
    /// names.
    pub memory: Option<u64>,
    /// For a call or jump through a register: the slot that register was loaded from.
    pub via: Option<u64>,
}

impl Fact {
    /// What the instruction does with the address it names.
    pub const fn access(&self) -> Option<Access> {
        match (self.memory, self.kind) {
            (None, _) => None,
            (_, Kind::Memory { load: true, .. } | Kind::Literal { load: true, .. }) => Some(Access::Read),
            // `prfm` neither loads nor stores.
            (_, Kind::Memory { load: false, .. }) if self.word & 0xffc0_0000 != 0xf980_0000 => Some(Access::Write),
            _ => Some(Access::Address),
        }
    }

    /// The direct target of a call or jump.
    pub const fn target(&self) -> Option<u64> {
        match self.kind {
            Kind::Call(target) | Kind::Jump(target) | Kind::CondJump(target) => Some(target),
            _ => None,
        }
    }
}

/// What a general-purpose register is known to hold.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Held {
    /// A page from `adrp`.
    Page(u64),
    /// The value loaded from this slot.
    Loaded(u64),
}

/// The registers a call may change: `x0`-`x18` and the link register.
const CLOBBERED: [u8; 20] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 30];

#[derive(Clone, Copy)]
struct Registers([Option<Held>; 32]);

impl Registers {
    const UNKNOWN: Self = Self([None; 32]);

    /// Keep what `other` holds too.
    fn meet(&mut self, other: &Self) {
        for (mine, theirs) in self.0.iter_mut().zip(&other.0) {
            if mine != theirs {
                *mine = None;
            }
        }
    }

    fn page(&self, register: u8) -> Option<u64> {
        match self.0.get(usize::from(register))? {
            Some(Held::Page(page)) => Some(*page),
            _ => None,
        }
    }

    fn loaded(&self, register: u8) -> Option<u64> {
        match self.0.get(usize::from(register))? {
            Some(Held::Loaded(slot)) => Some(*slot),
            _ => None,
        }
    }

    /// `register` now holds `value`; register 31 is the zero register or the stack pointer.
    fn set(&mut self, register: u8, value: Option<Held>) {
        if register < 31 {
            self.0[usize::from(register)] = value;
        }
    }

    fn forget(&mut self, register: u8) {
        self.set(register, None);
    }

    fn call(&mut self) {
        for register in CLOBBERED {
            self.forget(register);
        }
    }
}

/// The facts of the code `bytes` starting at `start`, one per four-byte word.
pub fn facts(bytes: &[u8], start: u64) -> Vec<Fact> {
    let end = start.wrapping_add(bytes.len() as u64);
    let mut registers = Registers::UNKNOWN;
    // What the forward branches to an address carry, met.
    let mut ahead: HashMap<u64, Registers> = HashMap::new();
    let mut falls_through = true;
    let mut out = Vec::with_capacity(bytes.len() / 4);
    let mut ip = start;
    for chunk in bytes.as_chunks::<4>().0 {
        let arriving = ahead.remove(&ip);
        if !falls_through {
            registers = arriving.unwrap_or(Registers::UNKNOWN);
        }
        let word = u32::from_le_bytes(*chunk);
        let kind = decode(word, ip);
        let (mut memory, mut via) = (None, None);
        match kind {
            Kind::Adrp { rd, page } => registers.set(rd, Some(Held::Page(page))),
            Kind::Adr { rd, target } => {
                memory = Some(target);
                registers.forget(rd);
            }
            Kind::AddImm { rd, rn, value } => {
                memory = registers.page(rn).map(|page| page.wrapping_add(value));
                registers.forget(rd);
            }
            Kind::Memory { load, rt, rn, offset, wide, vector } => {
                memory = registers.page(rn).map(|page| page.wrapping_add(offset));
                if load && !vector {
                    registers.set(rt, memory.filter(|_| wide).map(Held::Loaded));
                }
            }
            Kind::Literal { load, rt, target } => {
                memory = Some(target);
                if load {
                    registers.forget(rt);
                }
            }
            Kind::Call(_) => registers.call(),
            Kind::IndirectCall(rn) => {
                via = registers.loaded(rn);
                registers.call();
            }
            Kind::IndirectJump(rn) => via = registers.loaded(rn),
            Kind::Other { rd, rd2, writeback } => {
                for register in [Some(rd), rd2, writeback].into_iter().flatten() {
                    registers.forget(register);
                }
            }
            Kind::Jump(_) | Kind::CondJump(_) | Kind::Return => {}
        }
        if let Kind::Jump(target) | Kind::CondJump(target) = kind
            && target > ip
            && target < end
        {
            ahead.entry(target).and_modify(|held| held.meet(&registers)).or_insert(registers);
        }
        falls_through = !matches!(kind, Kind::Jump(_) | Kind::IndirectJump(_) | Kind::Return);
        out.push(Fact { ip, word, kind, memory, via });
        ip = ip.wrapping_add(4);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::facts;

    fn code(words: &[u32]) -> Vec<u8> {
        words.iter().flat_map(|word| word.to_le_bytes()).collect()
    }

    #[test]
    fn a_page_and_its_offset_name_one_address() {
        // adrp x0, 0x3000; add x0, x0, #0x123; adrp x8, 0x3000; ldr x8, [x8, #0x18]; blr x8;
        // add x1, x0, #4 (x0 was the call's result, no address).
        let bytes = code(&[0xb000_0000, 0x9104_8c00, 0xb000_0008, 0xf940_0d08, 0xd63f_0100, 0x9100_1001]);
        let found = facts(&bytes, 0x2000);
        assert_eq!(found[0].memory, None);
        assert_eq!(found[1].memory, Some(0x3123));
        assert_eq!(found[3].memory, Some(0x3018));
        assert_eq!(found[4].via, Some(0x3018));
        assert_eq!(found[5].memory, None);
    }

    #[test]
    fn an_overwritten_register_names_no_address() {
        // adrp x8, 0x3000; mov x8, x0; add x0, x8, #0x10; adrp x19, 0x3000; bl; add x0, x19, #8.
        let bytes = code(&[0xb000_0008, 0xaa00_03e8, 0x9100_4100, 0xb000_0013, 0x9400_0010, 0x9100_2260]);
        let found = facts(&bytes, 0x2000);
        assert_eq!(found[2].memory, None);
        // x19 is kept across the call.
        assert_eq!(found[5].memory, Some(0x3008));
    }

    #[test]
    fn a_block_after_a_jump_starts_from_the_branches_to_it() {
        // cbz x0, 0x200c; adrp x8, 0x3000; b 0x2010; add x0, x8, #0x10; ret: x8 is no page on
        // the one path to 0x200c.
        let bytes = code(&[0xb400_0060, 0xb000_0008, 0x1400_0002, 0x9100_4100, 0xd65f_03c0]);
        assert_eq!(facts(&bytes, 0x2000)[3].memory, None);
        // adrp x19, 0x3000; cbz x0, 0x2010; mov x1, x2; b 0x2018; add x0, x19, #8; ret; ret: the
        // branch to 0x2010 carries the page.
        let bytes = code(&[0xb000_0013, 0xb400_0060, 0xaa02_03e1, 0x1400_0003, 0x9100_2260, 0xd65f_03c0, 0xd65f_03c0]);
        assert_eq!(facts(&bytes, 0x2000)[4].memory, Some(0x3008));
    }
}
