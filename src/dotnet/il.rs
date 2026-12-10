/*
 * XRef — CIL method bodies: the tiny and fat headers, exception clauses and instructions (#343)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A method body starts with a header. A tiny header is one byte holding the code size (up to 63
//! bytes, a stack of 8, no locals). A fat header is 12 bytes: flags, the maximum stack, the code
//! size and the token of the locals' signature. With `MoreSects` set, data sections follow the
//! code at a 4-byte boundary; an exception section lists the try blocks and their handlers.

// Metadata rows and indexes are at most 24 bits and IL offsets 32: the casts below keep them.
#![allow(clippy::cast_possible_truncation)]

use std::ops::Range;

use super::opcodes::{Kind, one_byte, two_byte};

/// What handles a try block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handler {
    /// `catch` of the exception type this token names.
    Catch(u32),
    /// A filter starting at this IL offset.
    Filter(u32),
    Finally,
    Fault,
}

/// One exception clause: the try block and its handler, as IL offsets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clause {
    pub handler: Handler,
    pub try_range: Range<u32>,
    pub handler_range: Range<u32>,
}

/// A method body.
#[derive(Clone, Debug, Default)]
pub struct Body {
    pub header_size: usize,
    pub max_stack: u16,
    /// The code's file offsets.
    pub code: Range<usize>,
    /// The `StandAloneSig` token of the locals, 0 for none.
    pub locals: u32,
    pub init_locals: bool,
    pub clauses: Vec<Clause>,
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

/// The body whose header is at file offset `at`.
pub fn body(data: &[u8], at: usize) -> Option<Body> {
    let first = *data.get(at)?;
    if first & 3 == 2 {
        let size = usize::from(first >> 2);
        data.get(at + 1..at + 1 + size)?;
        return Some(Body { header_size: 1, max_stack: 8, code: at + 1..at + 1 + size, ..Body::default() });
    }
    if first & 3 != 3 {
        return None;
    }
    let flags = u16_at(data, at)?;
    let header_size = usize::from(flags >> 12) * 4;
    let size = u32_at(data, at + 4)? as usize;
    let code = at + header_size..(at + header_size).checked_add(size)?;
    data.get(code.clone())?;
    let mut body = Body {
        header_size,
        max_stack: u16_at(data, at + 2)?,
        code: code.clone(),
        locals: u32_at(data, at + 8)?,
        init_locals: flags & 0x10 != 0,
        clauses: Vec::new(),
    };
    if flags & 0x08 != 0 {
        body.clauses = sections(data, code.end.next_multiple_of(4));
    }
    Some(body)
}

/// The exception clauses of the data sections starting at `at`.
fn sections(data: &[u8], mut at: usize) -> Vec<Clause> {
    let mut clauses = Vec::new();
    // A body has a handful of sections; a damaged one should not loop for long.
    for _ in 0..64 {
        let Some(&kind) = data.get(at) else { break };
        let fat = kind & 0x40 != 0;
        let size = if fat {
            data.get(at + 1..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], 0]) as usize)
        } else {
            data.get(at + 1).map_or(0, |&b| usize::from(b))
        };
        if size < 4 {
            break;
        }
        if kind & 0x01 != 0 {
            let width = if fat { 24 } else { 12 };
            for index in 0..(size - 4) / width {
                if let Some(clause) = clause(data, at + 4 + index * width, fat) {
                    clauses.push(clause);
                }
            }
        }
        if kind & 0x80 == 0 {
            break;
        }
        at = (at + size).next_multiple_of(4);
    }
    clauses
}

fn clause(data: &[u8], at: usize, fat: bool) -> Option<Clause> {
    let (flags, try_offset, try_length, handler_offset, handler_length, extra) = if fat {
        (
            u32_at(data, at)?,
            u32_at(data, at + 4)?,
            u32_at(data, at + 8)?,
            u32_at(data, at + 12)?,
            u32_at(data, at + 16)?,
            u32_at(data, at + 20)?,
        )
    } else {
        (
            u32::from(u16_at(data, at)?),
            u32::from(u16_at(data, at + 2)?),
            u32::from(*data.get(at + 4)?),
            u32::from(u16_at(data, at + 5)?),
            u32::from(*data.get(at + 7)?),
            u32_at(data, at + 8)?,
        )
    };
    let handler = match flags {
        0 => Handler::Catch(extra),
        1 => Handler::Filter(extra),
        2 => Handler::Finally,
        4 => Handler::Fault,
        _ => return None,
    };
    Some(Clause {
        handler,
        try_range: try_offset..try_offset.saturating_add(try_length),
        handler_range: handler_offset..handler_offset.saturating_add(handler_length),
    })
}

/// An instruction's operand.
#[derive(Clone, Debug, PartialEq)]
pub enum Operand {
    None,
    Int(i64),
    Float(f64),
    Token(u32),
    /// An argument or local index.
    Var(u16),
    /// A branch target, as an IL offset.
    Target(u32),
    Targets(Vec<u32>),
}

/// One decoded instruction.
#[derive(Clone, Debug)]
pub struct Instruction {
    /// Its IL offset.
    pub offset: u32,
    /// The opcode: one byte, or `0xfe00 | byte` for a two-byte one.
    pub code: u16,
    pub name: &'static str,
    pub operand: Operand,
}

/// The instructions of `code`; decoding stops at an unknown opcode or a truncated operand.
pub fn decode(code: &[u8]) -> Vec<Instruction> {
    let mut out = Vec::new();
    let mut at = 0_usize;
    while at < code.len() {
        let start = at;
        let (opcode, info) = if code[at] == 0xfe {
            let Some(&second) = code.get(at + 1) else { break };
            at += 2;
            (0xfe00 | u16::from(second), two_byte(second))
        } else {
            at += 1;
            (u16::from(code[start]), one_byte(code[start]))
        };
        let Some((name, kind)) = info else { break };
        let Some((operand, len)) = operand(code, at, kind) else { break };
        at += len;
        // Displacements count from the next instruction; a body is far shorter than `i64::MAX`.
        let next = i64::try_from(at).unwrap_or(i64::MAX);
        let operand = match operand {
            // Branch displacements count from the next instruction.
            Operand::Int(delta) if matches!(kind, Kind::Branch8 | Kind::Branch32) => {
                Operand::Target(u32::try_from(next + delta).unwrap_or(u32::MAX))
            }
            Operand::Targets(deltas) => Operand::Targets(
                deltas.iter().map(|&d| u32::try_from(next + i64::from(d.cast_signed())).unwrap_or(u32::MAX)).collect(),
            ),
            other => other,
        };
        out.push(Instruction { offset: start as u32, code: opcode, name, operand });
    }
    out
}

/// The operand of `kind` at `at`, and its length.
fn operand(code: &[u8], at: usize, kind: Kind) -> Option<(Operand, usize)> {
    let bytes = |n: usize| code.get(at..at + n);
    Some(match kind {
        Kind::None => (Operand::None, 0),
        Kind::I8 | Kind::Branch8 => (Operand::Int(i64::from(bytes(1)?.first()?.cast_signed())), 1),
        Kind::U8 => (Operand::Var(u16::from(*bytes(1)?.first()?)), 1),
        Kind::U16 => (Operand::Var(u16::from_le_bytes(bytes(2)?.try_into().ok()?)), 2),
        Kind::I32 | Kind::Branch32 => (Operand::Int(i64::from(i32::from_le_bytes(bytes(4)?.try_into().ok()?))), 4),
        Kind::I64 => (Operand::Int(i64::from_le_bytes(bytes(8)?.try_into().ok()?)), 8),
        Kind::R4 => (Operand::Float(f64::from(f32::from_le_bytes(bytes(4)?.try_into().ok()?))), 4),
        Kind::R8 => (Operand::Float(f64::from_le_bytes(bytes(8)?.try_into().ok()?)), 8),
        Kind::Token => (Operand::Token(u32::from_le_bytes(bytes(4)?.try_into().ok()?)), 4),
        Kind::Switch => {
            let count = u32::from_le_bytes(bytes(4)?.try_into().ok()?) as usize;
            let table = code.get(at + 4..at + 4 + count.checked_mul(4)?)?;
            let deltas = table.as_chunks::<4>().0.iter().map(|d| u32::from_le_bytes(*d)).collect();
            (Operand::Targets(deltas), 4 + count * 4)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::{Handler, Operand, body, decode};

    #[test]
    fn tiny_and_fat_bodies_with_a_finally_clause() {
        // Tiny: 3 bytes of code, `ldarg.0 ldarg.1 add`.
        let tiny = [0x0e, 0x02, 0x03, 0x58];
        let small = body(&tiny, 0).unwrap_or_default();
        assert_eq!((small.header_size, small.code.clone()), (1, 1..4));
        assert_eq!(decode(&tiny[small.code]).iter().map(|i| i.name).collect::<Vec<_>>(), ["ldarg.0", "ldarg.1", "add"]);
        // Fat: flags 0x301b (fat, more sections, init locals, 3 dwords), stack 2, code 6, locals 0x11000001;
        // code: leave.s +0 (2 bytes), nop, endfinally, ret, nop; a small EH section with one finally.
        let mut fat = vec![0x1b, 0x30, 2, 0, 6, 0, 0, 0, 1, 0, 0, 0x11];
        fat.extend_from_slice(&[0xde, 0x02, 0x00, 0xdc, 0x2a, 0x00]);
        fat.extend_from_slice(&[0, 0]);
        fat.extend_from_slice(&[0x01, 16, 0, 0, 2, 0, 0, 0, 2, 2, 0, 1, 0, 0, 0, 0]);
        let body = body(&fat, 0).unwrap_or_default();
        assert_eq!((body.header_size, body.max_stack, body.locals, body.init_locals), (12, 2, 0x1100_0001, true));
        assert_eq!(body.clauses.len(), 1);
        assert_eq!(body.clauses[0].handler, Handler::Finally);
        assert_eq!((body.clauses[0].try_range.clone(), body.clauses[0].handler_range.clone()), (0..2, 2..3));
        let code = decode(&fat[body.code]);
        assert_eq!(code[0].operand, Operand::Target(4));
    }

    #[test]
    fn switch_and_two_byte_opcodes() {
        // switch (2) +0 +1; ceq; ldloc 0x0102
        let code = [0x45, 2, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0xfe, 0x01, 0xfe, 0x0c, 0x02, 0x01];
        let decoded = decode(&code);
        assert_eq!(decoded[0].operand, Operand::Targets(vec![13, 14]));
        assert_eq!((decoded[1].name, decoded[1].code), ("ceq", 0xfe01));
        assert_eq!(decoded[2].operand, Operand::Var(0x0102));
    }
}
