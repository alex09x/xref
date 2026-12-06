/*
 * XRef — fixture: the same functions built for x86-64 Linux, aarch64 Linux and arm64 macOS
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

// Built by generate.py without a C library; the programs are compiled only, never run.
#![no_std]
#![no_main]

use core::hint::black_box;
use core::panic::PanicInfo;

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}

/// The prebuilt `core` names a personality routine; nothing unwinds with `panic=abort`.
#[unsafe(no_mangle)]
pub extern "C" fn rust_eh_personality() {}

static SEED: &str = "XREF_ARM64_SEED shared marker";

#[unsafe(no_mangle)]
#[inline(never)]
pub extern "C" fn same_target(x: u64) -> u64 {
    black_box(x).wrapping_mul(7)
}

#[unsafe(no_mangle)]
#[inline(never)]
pub extern "C" fn same_caller_a(x: u64) -> u64 {
    same_target(x).wrapping_add(1)
}

#[unsafe(no_mangle)]
#[inline(never)]
pub extern "C" fn same_caller_b(x: u64) -> u64 {
    same_target(x ^ 3).wrapping_add(2)
}

#[unsafe(no_mangle)]
#[inline(never)]
pub extern "C" fn same_seed() -> usize {
    let seed = black_box(SEED);
    seed.as_ptr() as usize + seed.len()
}

#[unsafe(no_mangle)]
#[inline(never)]
pub extern "C" fn same_index(values: &[u32; 4], at: usize) -> u32 {
    values[at]
}

#[unsafe(no_mangle)]
#[inline(never)]
pub extern "C" fn same_checked(x: u32) -> u32 {
    if x > 100 {
        panic!("value too large");
    }
    x * 2
}

static TABLE: [extern "C" fn(u64) -> u64; 2] = [same_caller_a, same_caller_b];

#[unsafe(no_mangle)]
#[inline(never)]
pub extern "C" fn same_dispatch(at: usize, x: u64) -> u64 {
    (black_box(&TABLE)[at & 1])(x)
}

#[inline(never)]
fn same_all() -> u64 {
    let values = [1, 2, 3, 4];
    let mut sum = same_caller_a(1).wrapping_add(same_caller_b(2));
    sum = sum.wrapping_add(same_seed() as u64);
    sum = sum.wrapping_add(u64::from(same_index(&values, black_box(2))));
    sum = sum.wrapping_add(u64::from(same_checked(black_box(3))));
    sum.wrapping_add(same_dispatch(black_box(1), 5))
}

#[cfg(target_os = "linux")]
#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    black_box(same_all());
    loop {}
}

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn getpid() -> i32;
}

/// A call through the stub of an import that libSystem binds.
#[cfg(target_os = "macos")]
#[unsafe(no_mangle)]
#[inline(never)]
pub extern "C" fn same_import() -> i32 {
    // SAFETY: `getpid` takes nothing and cannot fail; the program is never run.
    unsafe { getpid() }
}

#[cfg(target_os = "macos")]
#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    black_box(same_all());
    black_box(same_import());
    0
}
