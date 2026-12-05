/*
 * XRef — Fixture program for the `xref run` end-to-end tests
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

// Exported functions `xref run` executes, and a `main` that runs one natively:
// `emu_run FUNCTION ARGS...` prints the result as hexadecimal, `emu_run cases` does the same for
// every stdin line. Add a function by adding it below and an arm to `call`.

use std::hint::black_box;

static TABLE: [u32; 16] = [3, 141, 59, 26, 535, 89, 79, 323, 846, 264, 338, 327, 950, 288, 419, 716];

/// Branches on thresholds, multiplies (wrapping and saturating), rotates and divides.
#[no_mangle]
pub extern "C" fn emu_arith(a: i64, b: i64) -> i64 {
    let mixed = if a < -100 {
        a.wrapping_mul(7) ^ b
    } else if a > 100 {
        a.saturating_mul(b)
    } else {
        a.wrapping_add(b).rotate_left(5)
    };
    let divisor = (b & 0xff) + 1;
    mixed.saturating_add(mixed / divisor)
}

/// Unsigned division and remainder by a run-time divisor.
#[no_mangle]
pub extern "C" fn emu_udiv(a: u64, b: u64) -> u64 {
    if b == 0 {
        return u64::MAX;
    }
    (a / b).wrapping_add(a % b).wrapping_mul(0x9e37_79b9_7f4a_7c15)
}

/// Reads a static table behind a bounds check (out of bounds panics).
#[no_mangle]
pub extern "C" fn emu_table(index: usize) -> u32 {
    TABLE[index].wrapping_mul(3) ^ 0x55
}

#[repr(C)]
pub struct Record {
    pub tag: u8,
    pub count: u32,
    pub total: u64,
}

/// Reads u8, u32 and u64 fields through a pointer.
#[no_mangle]
pub unsafe extern "C" fn emu_record(record: *const Record) -> u64 {
    let record = &*record;
    match record.tag {
        0 => record.total,
        1 => record.total.wrapping_add(u64::from(record.count)),
        tag => record.total.wrapping_mul(u64::from(record.count)) ^ u64::from(tag),
    }
}

extern "C" {
    fn getpid() -> i32;
}

/// Calls an import.
#[no_mangle]
pub extern "C" fn emu_pid_mix(x: i64) -> i64 {
    let pid = i64::from(unsafe { getpid() });
    x.wrapping_mul(31).wrapping_add(pid)
}

/// Stores two words through a pointer.
#[no_mangle]
pub unsafe extern "C" fn emu_store(out: *mut u64, value: u64) {
    *out = value.swap_bytes();
    *out.add(1) = u64::from(value.count_ones());
}


/// `round()` (a libm import on baseline x86-64) of an f64.
#[no_mangle]
pub extern "C" fn emu_round(x: f64) -> f64 {
    x.round()
}

/// `round()` cast to u64 (saturating) mixed with the truncating cast to i64 (saturating).
#[no_mangle]
pub extern "C" fn emu_round_mix(x: f64) -> u64 {
    let unsigned = x.round() as u64;
    let signed = x as i64;
    unsigned ^ (signed as u64).rotate_left(17)
}

static TIERS: [f64; 4] = [0.25, 1.5, 3.75, 12.5];

/// One of four f64 constants selected by an integer, scaled and cast to u64.
#[no_mangle]
pub extern "C" fn emu_tier(level: u64, factor: f64) -> u64 {
    let base = TIERS[level.min(3) as usize];
    (base * factor) as u64
}

/// Linear interpolation between two u64 values behind a guard on `t`.
#[no_mangle]
pub extern "C" fn emu_lerp(a: u64, b: u64, t: f64) -> f64 {
    if t <= 1.01 {
        let (a, b) = (a as f64, b as f64);
        a + (b - a) * t
    } else {
        b as f64
    }
}

/// f32 arithmetic: multiply, add, square root, divide and the NaN-ignoring max.
#[no_mangle]
pub extern "C" fn emu_f32(x: f32, y: f32) -> f32 {
    (x * y + 0.5).sqrt() - x / (y + 1.0) + x.max(y)
}

fn number(text: &str) -> u64 {
    match text.strip_prefix("0x") {
        Some(hex) => u64::from_str_radix(hex, 16).unwrap(),
        None => text.parse::<i64>().map(|value| value as u64).or_else(|_| text.parse::<u64>()).unwrap(),
    }
}

fn f64_arg(bits: u64) -> f64 {
    f64::from_bits(bits)
}

fn f32_arg(bits: u64) -> f32 {
    f32::from_bits(bits as u32)
}

/// Run `function` natively on integer arguments (float arguments as their bits) and format the
/// result in hexadecimal (a float as its bits).
fn call(function: &str, n: &[u64]) -> String {
    match function {
        "emu_arith" => {
            let f = black_box(emu_arith as extern "C" fn(i64, i64) -> i64);
            format!("{:#x}", f(n[0] as i64, n[1] as i64) as u64)
        }
        "emu_udiv" => {
            let f = black_box(emu_udiv as extern "C" fn(u64, u64) -> u64);
            format!("{:#x}", f(n[0], n[1]))
        }
        "emu_table" => {
            let f = black_box(emu_table as extern "C" fn(usize) -> u32);
            format!("{:#x}", f(n[0] as usize))
        }
        "emu_record" => {
            let f = black_box(emu_record as unsafe extern "C" fn(*const Record) -> u64);
            let record = Record { tag: n[0] as u8, count: n[1] as u32, total: n[2] };
            format!("{:#x}", unsafe { f(&record) })
        }
        "emu_pid_mix" => {
            let f = black_box(emu_pid_mix as extern "C" fn(i64) -> i64);
            let pid = unsafe { getpid() };
            format!("{pid} {:#x}", f(n[0] as i64) as u64)
        }
        "emu_store" => {
            let f = black_box(emu_store as unsafe extern "C" fn(*mut u64, u64));
            let mut out = [0u64; 2];
            unsafe { f(out.as_mut_ptr(), n[0]) };
            format!("{:#x} {:#x}", out[0], out[1])
        }
        "emu_round" => {
            let f = black_box(emu_round as extern "C" fn(f64) -> f64);
            format!("{:#x}", f(f64_arg(n[0])).to_bits())
        }
        "emu_round_mix" => {
            let f = black_box(emu_round_mix as extern "C" fn(f64) -> u64);
            format!("{:#x}", f(f64_arg(n[0])))
        }
        "emu_tier" => {
            let f = black_box(emu_tier as extern "C" fn(u64, f64) -> u64);
            format!("{:#x}", f(n[0], f64_arg(n[1])))
        }
        "emu_lerp" => {
            let f = black_box(emu_lerp as extern "C" fn(u64, u64, f64) -> f64);
            format!("{:#x}", f(n[0], n[1], f64_arg(n[2])).to_bits())
        }
        "emu_f32" => {
            let f = black_box(emu_f32 as extern "C" fn(f32, f32) -> f32);
            format!("{:#x}", f(f32_arg(n[0]), f32_arg(n[1])).to_bits())
        }
        other => panic!("unknown function {other}"),
    }
}

/// `emu_run FUNCTION ARGS...` prints one result; `emu_run cases` reads `FUNCTION ARGS...` lines
/// from stdin and prints one result per line.
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args[0] == "cases" {
        use std::io::{BufRead, Write};
        let stdout = std::io::stdout();
        let mut out = std::io::BufWriter::new(stdout.lock());
        for line in std::io::stdin().lock().lines() {
            let line = line.unwrap();
            let mut words = line.split_whitespace();
            let function = words.next().unwrap();
            let n: Vec<u64> = words.map(number).collect();
            writeln!(out, "{}", call(function, &n)).unwrap();
        }
        return;
    }
    let n: Vec<u64> = args[1..].iter().map(|arg| number(arg)).collect();
    println!("{}", call(&args[0], &n));
}
