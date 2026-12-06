/*
 * XRef — Native helpers for libm and memory imports in the `run` interpreter
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Calls to a few pure imports are answered in place, selected by the import's name: the libm
//! rounding, `fabs`, `sqrt` and `fmod` functions (f64 and f32), and `memcpy`, `memmove`,
//! `memset`, `memcmp`, `bcmp` and `strlen` over the emulated memory. Their results follow glibc
//! on x86-64, NaN payloads included. A helper call counts as one instruction.

use super::cpu::Cpu;
use super::fp::{self, Fp};
use super::machine::{RAX, RDI, RDX, RSI};
use super::stop::{Fault, Reason};

/// Longest buffer a memory helper handles; a longer one is a stop rather than a huge copy.
const MAX_LENGTH: u64 = 1 << 28;

#[derive(Clone, Copy)]
enum Libm {
    Round,
    Floor,
    Ceil,
    Trunc,
    Fabs,
    Sqrt,
    Fmod,
}

fn libm(name: &str) -> Option<(Libm, bool)> {
    let (base, single) = name.strip_suffix('f').map_or((name, false), |base| (base, true));
    let function = match base {
        "round" => Libm::Round,
        "floor" => Libm::Floor,
        "ceil" => Libm::Ceil,
        "trunc" => Libm::Trunc,
        "fabs" => Libm::Fabs,
        "sqrt" => Libm::Sqrt,
        "fmod" => Libm::Fmod,
        _ => return None,
    };
    Some((function, single))
}

/// `function(x, y)` on raw lanes as glibc computes it.
fn compute<F: Fp>(function: Libm, x: u64, y: u64) -> u64 {
    let value = F::from_raw(x);
    match function {
        Libm::Fabs => return x & !(1u64 << (F::WIDTH - 1)),
        Libm::Sqrt => return fp::sqrt::<F>(x),
        Libm::Fmod => return fmod::<F>(x, y),
        _ if value.nan() => return x | F::QUIET,
        _ => {}
    }
    // An f32 widens exactly and the integers next to it are f32 values, so rounding in f64 and
    // narrowing back is exact.
    let wide = value.wide();
    let rounded = match function {
        Libm::Floor => wide.floor(),
        Libm::Ceil => wide.ceil(),
        Libm::Trunc => wide.trunc(),
        // Half away from zero, the sign of zero kept.
        _ => wide.round(),
    };
    if F::WIDTH == 64 { rounded.to_bits() } else { fp::narrow(rounded.to_bits()) }
}

/// `fmod`: exact; a NaN operand gives that NaN quieted, an infinite `x` or zero `y` the default NaN.
fn fmod<F: Fp>(x: u64, y: u64) -> u64 {
    let (a, b) = (F::from_raw(x), F::from_raw(y));
    if a.nan() {
        return x | F::QUIET;
    }
    if b.nan() {
        return y | F::QUIET;
    }
    let infinite = a.wide().is_infinite();
    if infinite || b.wide() == 0.0 {
        return F::DEFAULT_NAN;
    }
    if b.wide().is_infinite() {
        return x;
    }
    // The remainder of finite values is exact, so the host's `%` gives the same bits.
    let remainder = a.wide() % b.wide();
    if F::WIDTH == 64 { remainder.to_bits() } else { fp::narrow(remainder.to_bits()) }
}

fn float_helper(cpu: &mut Cpu<'_, '_>, function: Libm, single: bool) {
    let width = if single { 32 } else { 64 };
    let (x, y) = (fp::lane(cpu.m.xmm[0], 0, width), fp::lane(cpu.m.xmm[1], 0, width));
    let result = if single { compute::<f32>(function, x, y) } else { compute::<f64>(function, x, y) };
    cpu.m.xmm[0] = u128::from(result);
}

fn length(cpu: &Cpu<'_, '_>) -> Result<usize, Fault> {
    let n = cpu.m.gpr[RDX];
    if n > MAX_LENGTH {
        return Err(Fault::unsupported(format!("helper length {n:#x}")));
    }
    usize::try_from(n).map_err(|_| Fault::unsupported("helper length"))
}

fn memory_helper(cpu: &mut Cpu<'_, '_>, name: &str) -> Result<(), Fault> {
    let (dst, src) = (cpu.m.gpr[RDI], cpu.m.gpr[RSI]);
    match name {
        "memcpy" | "memmove" => {
            let bytes = cpu.mem.read_bytes(src, length(cpu)?)?;
            cpu.mem.write_bytes(dst, &bytes)?;
            cpu.m.gpr[RAX] = dst;
        }
        "memset" => {
            cpu.mem.fill(dst, length(cpu)?, src.to_le_bytes()[0])?;
            cpu.m.gpr[RAX] = dst;
        }
        "memcmp" | "bcmp" => {
            let n = length(cpu)?;
            let mut difference = 0i32;
            for offset in 0..u64::try_from(n).unwrap_or(0) {
                // Bytes are compared up to the first difference, so a span is checked as it is read.
                let past_end = |base: u64| Fault::at(Reason::UnmappedRead, base);
                let left = dst.checked_add(offset).ok_or_else(|| past_end(dst))?;
                let right = src.checked_add(offset).ok_or_else(|| past_end(src))?;
                let (x, y) = (cpu.mem.read(left, 8)?, cpu.mem.read(right, 8)?);
                if x != y {
                    difference = i32::from(x.to_le_bytes()[0]) - i32::from(y.to_le_bytes()[0]);
                    break;
                }
            }
            cpu.m.gpr[RAX] = u64::from(difference.cast_unsigned());
        }
        _ => {
            let mut len = 0u64;
            let past_end = || Fault::at(Reason::UnmappedRead, dst);
            while cpu.mem.read(dst.checked_add(len).ok_or_else(past_end)?, 8)? != 0 {
                len += 1;
                if len > MAX_LENGTH {
                    return Err(Fault::unsupported("strlen beyond the helper length limit"));
                }
            }
            cpu.m.gpr[RAX] = len;
        }
    }
    Ok(())
}

/// Answer a call to the import `name` natively, or `None` when no helper covers it.
pub fn native(cpu: &mut Cpu<'_, '_>, name: &str) -> Option<Result<(), Fault>> {
    let name = name.split('@').next().unwrap_or(name);
    if let Some((function, single)) = libm(name) {
        float_helper(cpu, function, single);
        return Some(Ok(()));
    }
    matches!(name, "memcpy" | "memmove" | "memset" | "memcmp" | "bcmp" | "strlen").then(|| memory_helper(cpu, name))
}
