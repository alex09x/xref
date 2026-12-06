/*
 * XRef — AArch64: the instruction classes cross-references need, decoded from one word
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Every A64 instruction is one little-endian word. Branches, `adr`, `adrp`, `add` with an
//! immediate and loads and stores with an immediate offset are decoded here, because those name
//! code and data addresses; everything else is `Other`, with the register its `Rd` field names.

/// What one A64 word does, as far as addresses are concerned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `bl`: a call to the target.
    Call(u64),
    /// `b`: a jump to the target.
    Jump(u64),
    /// `b.cond`, `cbz`, `cbnz`, `tbz`, `tbnz`.
    CondJump(u64),
    /// `blr` and its pointer-authenticated forms: a call through register `Rn`.
    IndirectCall(u8),
    /// `br` and its pointer-authenticated forms: a jump through register `Rn`.
    IndirectJump(u8),
    /// `ret`, `eret`, `drps` and the authenticated returns.
    Return,
    /// `adr rd, target`.
    Adr { rd: u8, target: u64 },
    /// `adrp rd, page`.
    Adrp { rd: u8, page: u64 },
    /// `add xd, xn, #value` (64-bit, flags not set).
    AddImm { rd: u8, rn: u8, value: u64 },
    /// A load or store with an unsigned scaled offset: `ldr xt, [xn, #offset]`. `wide` is a
    /// 64-bit general-purpose load, the form that reads a pointer; `vector` names a SIMD and
    /// floating-point `rt`.
    Memory { load: bool, rt: u8, rn: u8, offset: u64, wide: bool, vector: bool },
    /// `ldr rt, target` (`prfm` too, with `load` false).
    Literal { load: bool, rt: u8, target: u64 },
    /// Any other instruction; `rd` is the register its low five bits name (a destination for
    /// most), `rd2` a second destination of a register pair load.
    Other { rd: u8, rd2: Option<u8>, writeback: Option<u8> },
}

/// `value`, `bits` wide, sign-extended to 64 bits.
fn signed(value: u32, bits: u32) -> i64 {
    let shift = 64 - bits;
    (i64::from(value) << shift) >> shift
}

/// `pc + offset`, wrapping like the processor does.
const fn relative(pc: u64, offset: i64) -> u64 {
    pc.wrapping_add_signed(offset)
}

const fn field(word: u32, low: u32, width: u32) -> u32 {
    (word >> low) & ((1 << width) - 1)
}

fn reg(word: u32, low: u32) -> u8 {
    u8::try_from(field(word, low, 5)).unwrap_or(31)
}

/// The branch classes: direct, conditional and through a register.
fn branch(word: u32, pc: u64) -> Option<Kind> {
    let imm26 = || relative(pc, signed(field(word, 0, 26), 26) * 4);
    let imm19 = || relative(pc, signed(field(word, 5, 19), 19) * 4);
    Some(match word {
        _ if word & 0xfc00_0000 == 0x9400_0000 => Kind::Call(imm26()),
        _ if word & 0xfc00_0000 == 0x1400_0000 => Kind::Jump(imm26()),
        _ if word & 0xff00_0000 == 0x5400_0000 => Kind::CondJump(imm19()),
        _ if word & 0x7e00_0000 == 0x3400_0000 => Kind::CondJump(imm19()),
        _ if word & 0x7e00_0000 == 0x3600_0000 => Kind::CondJump(relative(pc, signed(field(word, 5, 14), 14) * 4)),
        _ if word & 0xfe1f_0000 == 0xd61f_0000 => match field(word, 21, 3) {
            0 => Kind::IndirectJump(reg(word, 5)),
            1 => Kind::IndirectCall(reg(word, 5)),
            2 | 4 | 5 => Kind::Return,
            _ => return None,
        },
        _ => return None,
    })
}

/// Loads and stores with an unsigned immediate offset, and loads of a PC-relative literal.
fn memory(word: u32, pc: u64) -> Option<Kind> {
    let vector = field(word, 26, 1) == 1;
    if word & 0x3b00_0000 == 0x3900_0000 {
        let (size, opc) = (field(word, 30, 2), field(word, 22, 2));
        let scale = if vector && opc >= 2 { 4 } else { size };
        let load = if vector { opc & 1 == 1 } else { opc != 0 && !(size == 3 && opc == 2) };
        return Some(Kind::Memory {
            load,
            rt: reg(word, 0),
            rn: reg(word, 5),
            offset: u64::from(field(word, 10, 12)) << scale,
            wide: !vector && size == 3 && opc == 1,
            vector,
        });
    }
    if word & 0x3b00_0000 == 0x1800_0000 {
        let prefetch = !vector && field(word, 30, 2) == 3;
        let target = relative(pc, signed(field(word, 5, 19), 19) * 4);
        return Some(Kind::Literal { load: !prefetch, rt: reg(word, 0), target });
    }
    None
}

/// Decode the word at `pc`.
pub fn decode(word: u32, pc: u64) -> Kind {
    if let Some(kind) = branch(word, pc).or_else(|| memory(word, pc)) {
        return kind;
    }
    let immediate = signed((field(word, 5, 19) << 2) | field(word, 29, 2), 21);
    if word & 0x9f00_0000 == 0x1000_0000 {
        return Kind::Adr { rd: reg(word, 0), target: relative(pc, immediate) };
    }
    if word & 0x9f00_0000 == 0x9000_0000 {
        return Kind::Adrp { rd: reg(word, 0), page: relative(pc & !0xfff, immediate << 12) };
    }
    if word & 0xff80_0000 == 0x9100_0000 {
        let value = u64::from(field(word, 10, 12)) << (12 * field(word, 22, 1));
        return Kind::AddImm { rd: reg(word, 0), rn: reg(word, 5), value };
    }
    // Load and store pairs name a second register; the pre- and post-indexed forms of loads,
    // stores and pairs write their base back.
    let pair = word & 0x3a00_0000 == 0x2800_0000;
    let loads = word & 0x0a00_0000 == 0x0800_0000;
    let indexed = (loads && word & 0x3b20_0400 == 0x3800_0400) || (pair && field(word, 23, 2) & 1 == 1);
    Kind::Other {
        rd: reg(word, 0),
        rd2: (pair && field(word, 22, 1) == 1).then(|| reg(word, 10)),
        writeback: indexed.then(|| reg(word, 5)),
    }
}

#[cfg(test)]
mod tests {
    use super::{Kind, decode};

    #[test]
    fn branches_name_their_targets() {
        // bl +0x10; b -0x8; b.ne +0x20; cbz x1, +0x8; tbnz w2, #3, -0x4.
        assert_eq!(decode(0x9400_0004, 0x1000), Kind::Call(0x1010));
        assert_eq!(decode(0x17ff_fffe, 0x1000), Kind::Jump(0xff8));
        assert_eq!(decode(0x5400_0101, 0x1000), Kind::CondJump(0x1020));
        assert_eq!(decode(0xb400_0041, 0x1000), Kind::CondJump(0x1008));
        assert_eq!(decode(0x371f_ffe2, 0x1000), Kind::CondJump(0xffc));
        // blr x8; br x17; ret; retaa; blraaz x1.
        assert_eq!(decode(0xd63f_0100, 0), Kind::IndirectCall(8));
        assert_eq!(decode(0xd61f_0220, 0), Kind::IndirectJump(17));
        assert_eq!(decode(0xd65f_03c0, 0), Kind::Return);
        assert_eq!(decode(0xd65f_0bff, 0), Kind::Return);
        assert_eq!(decode(0xd63f_083f, 0), Kind::IndirectCall(1));
    }

    #[test]
    fn page_addresses_and_their_offsets_are_decoded() {
        // adrp x0 one and two pages on from 0x401234; add x0, x0, #0x123; add x1, x2, #1, lsl #12.
        assert_eq!(decode(0xb000_0000, 0x40_1234), Kind::Adrp { rd: 0, page: 0x40_2000 });
        assert_eq!(decode(0xd000_0000, 0x40_1234), Kind::Adrp { rd: 0, page: 0x40_3000 });
        assert_eq!(decode(0x9104_8c00, 0), Kind::AddImm { rd: 0, rn: 0, value: 0x123 });
        assert_eq!(decode(0x9140_0441, 0), Kind::AddImm { rd: 1, rn: 2, value: 0x1000 });
        // adr x3, -0x4.
        assert_eq!(decode(0x10ff_ffe3, 0x2000), Kind::Adr { rd: 3, target: 0x1ffc });
    }

    #[test]
    fn loads_and_stores_scale_their_offsets() {
        // ldr x1, [x16, #0x18]; ldrb w2, [x3, #5]; str w4, [x5, #8]; ldr q0, [x8, #0x20].
        let memory = |load, rt, rn, offset, wide, vector| Kind::Memory { load, rt, rn, offset, wide, vector };
        assert_eq!(decode(0xf940_0e01, 0), memory(true, 1, 16, 0x18, true, false));
        assert_eq!(decode(0x3940_1462, 0), memory(true, 2, 3, 5, false, false));
        assert_eq!(decode(0xb900_08a4, 0), memory(false, 4, 5, 8, false, false));
        assert_eq!(decode(0x3dc0_0900, 0), memory(true, 0, 8, 0x20, false, true));
        // ldr x0, +0x40 (literal); prfm pldl1keep, +0x8.
        assert_eq!(decode(0x5800_0200, 0x1000), Kind::Literal { load: true, rt: 0, target: 0x1040 });
        assert_eq!(decode(0xd800_0040, 0x1000), Kind::Literal { load: false, rt: 0, target: 0x1008 });
    }

    #[test]
    fn other_instructions_name_what_they_overwrite() {
        // mov x8, x0 (orr); ldp x19, x20, [sp], #0x20 (post-index); stp x29, x30, [sp, #-0x10]!.
        assert_eq!(decode(0xaa00_03e8, 0), Kind::Other { rd: 8, rd2: None, writeback: None });
        assert_eq!(decode(0xa8c2_53f3, 0), Kind::Other { rd: 19, rd2: Some(20), writeback: Some(31) });
        assert_eq!(decode(0xa9bf_7bfd, 0), Kind::Other { rd: 29, rd2: None, writeback: Some(31) });
    }
}
