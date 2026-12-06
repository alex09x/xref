/*
 * XRef — fixture: an aarch64 shared object that calls an import through its PLT
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

// Built by generate.py; `getpid` stays undefined, so the object is compiled only, never loaded.
#![no_std]

use core::panic::PanicInfo;

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}

unsafe extern "C" {
    fn getpid() -> i32;
}

#[unsafe(no_mangle)]
#[inline(never)]
pub extern "C" fn plt_caller() -> i32 {
    // SAFETY: `getpid` takes nothing and cannot fail.
    (unsafe { getpid() }) + 1
}
