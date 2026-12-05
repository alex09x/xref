/*
 * XRef — Integer results and status flags of the `run` interpreter
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Pure functions computing a result and its CF, PF, AF, ZF, SF and OF for one operand width.
//! Each returns the new flag bits; the caller keeps the flags an instruction leaves unchanged.
//! Where the manuals call a flag undefined, AF is cleared and OF follows the count-1 rule.

pub const CF: u64 = 1;
pub const PF: u64 = 1 << 2;
pub const AF: u64 = 1 << 4;
pub const ZF: u64 = 1 << 6;
pub const SF: u64 = 1 << 7;
pub const DF: u64 = 1 << 10;
pub const OF: u64 = 1 << 11;
pub const STATUS: u64 = CF | PF | AF | ZF | SF | OF;

pub const fn mask(bits: u32) -> u64 {
    if bits >= 64 { u64::MAX } else { (1u64 << bits) - 1 }
}

pub const fn msb(value: u64, bits: u32) -> bool {
    (value >> (bits - 1)) & 1 == 1
}

/// `value` of `bits` sign-extended to 64 bits.
pub const fn sext(value: u64, bits: u32) -> u64 {
    if bits >= 64 {
        value
    } else {
        let shift = 64 - bits;
        ((value << shift).cast_signed() >> shift).cast_unsigned()
    }
}

const fn bit(set: bool, flag: u64) -> u64 {
    if set { flag } else { 0 }
}

/// SF, ZF and PF of a result.
pub const fn szp(result: u64, bits: u32) -> u64 {
    let result = result & mask(bits);
    bit(result == 0, ZF) | bit(msb(result, bits), SF) | bit((result & 0xff).count_ones().is_multiple_of(2), PF)
}

/// `a + b + carry`: the result and all six status flags.
pub fn add(a: u64, b: u64, carry: bool, bits: u32) -> (u64, u64) {
    let m = mask(bits);
    let (a, b) = (a & m, b & m);
    let wide = u128::from(a) + u128::from(b) + u128::from(carry);
    let result = a.wrapping_add(b).wrapping_add(u64::from(carry)) & m;
    let flags = szp(result, bits)
        | bit(wide > u128::from(m), CF)
        | bit(msb((a ^ result) & (b ^ result), bits), OF)
        | bit((a ^ b ^ result) & 0x10 != 0, AF);
    (result, flags)
}

/// `a - b - borrow`: the result and all six status flags.
pub fn sub(a: u64, b: u64, borrow: bool, bits: u32) -> (u64, u64) {
    let m = mask(bits);
    let (a, b) = (a & m, b & m);
    let result = a.wrapping_sub(b).wrapping_sub(u64::from(borrow)) & m;
    let flags = szp(result, bits)
        | bit(u128::from(a) < u128::from(b) + u128::from(borrow), CF)
        | bit(msb((a ^ b) & (a ^ result), bits), OF)
        | bit((a ^ b ^ result) & 0x10 != 0, AF);
    (result, flags)
}

/// Flags of `and`, `or`, `xor` and `test`: CF and OF clear.
pub const fn logic(result: u64, bits: u32) -> u64 {
    szp(result, bits)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shift {
    Shl,
    Shr,
    Sar,
    Rol,
    Ror,
}

/// The count after the hardware mask: five bits, six for 64-bit operands.
pub fn masked_count(count: u64, bits: u32) -> u32 {
    u32::try_from(count & if bits == 64 { 0x3f } else { 0x1f }).unwrap_or(0)
}

const fn rotate_left(value: u64, count: u32, bits: u32) -> u64 {
    if count == 0 { value } else { ((value << count) | (value >> (bits - count))) & mask(bits) }
}

/// A shift or rotate: the result, the flags it computes and the mask of the flags it changes
/// (none when the masked count is zero).
pub fn shift(kind: Shift, a: u64, count: u64, bits: u32) -> (u64, u64, u64) {
    let m = mask(bits);
    let a = a & m;
    let c = masked_count(count, bits);
    if c == 0 {
        return (a, 0, 0);
    }
    match kind {
        Shift::Shl => {
            let result = if c >= bits { 0 } else { (a << c) & m };
            let carry = c <= bits && (a >> (bits - c)) & 1 == 1;
            let flags = szp(result, bits) | bit(carry, CF) | bit(msb(result, bits) != carry, OF);
            (result, flags, STATUS)
        }
        Shift::Shr => {
            let result = if c >= bits { 0 } else { a >> c };
            let carry = c <= bits && (a >> (c - 1)) & 1 == 1;
            let flags = szp(result, bits) | bit(carry, CF) | bit(c == 1 && msb(a, bits), OF);
            (result, flags, STATUS)
        }
        Shift::Sar => {
            let signed = sext(a, bits).cast_signed();
            let result = (signed >> c).cast_unsigned() & m;
            let carry = (signed >> (c - 1)) & 1 == 1;
            (result, szp(result, bits) | bit(carry, CF), STATUS)
        }
        Shift::Rol => {
            let result = rotate_left(a, c % bits, bits);
            let carry = result & 1 == 1;
            (result, bit(carry, CF) | bit(msb(result, bits) != carry, OF), CF | OF)
        }
        Shift::Ror => {
            let result = rotate_left(a, (bits - c % bits) % bits, bits);
            let top = msb(result, bits);
            let next = (result >> (bits - 2)) & 1 == 1;
            (result, bit(top, CF) | bit(top != next, OF), CF | OF)
        }
    }
}

/// `shld`/`shrd dst, src, count`: `None` when a 16-bit count exceeds the width (undefined result).
/// A count equal to the width (16 only) moves the source into the destination.
pub fn double_shift(left: bool, dst: u64, src: u64, count: u64, bits: u32) -> Option<(u64, u64, u64)> {
    let m = mask(bits);
    let (dst, src) = (dst & m, src & m);
    let c = masked_count(count, bits);
    if c == 0 {
        return Some((dst, 0, 0));
    }
    if c > bits {
        return None;
    }
    let (result, carry) = if left {
        (((dst << c) | (src >> (bits - c))) & m, (dst >> (bits - c)) & 1 == 1)
    } else {
        (((dst >> c) | (src << (bits - c))) & m, (dst >> (c - 1)) & 1 == 1)
    };
    let flags = szp(result, bits) | bit(carry, CF) | bit(msb(result, bits) != msb(dst, bits), OF);
    Some((result, flags, STATUS))
}
