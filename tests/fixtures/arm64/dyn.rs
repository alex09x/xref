/*
 * XRef — fixture: a call through a `&dyn Trait` with two implementations, for arm64 macOS
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

// Built optimized by generate.py; the program is compiled only, never run. `dyn_measure` calls
// `area` through the vtable (`ldr xN, [x1, #off]; blr xN`), `dyn_pointer` calls a plain function
// pointer passed in a register, which no vtable explains.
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

pub trait Shape {
    fn sides(&self) -> u64;
    fn area(&self) -> u64;
}

pub struct Square(u64);
pub struct Triangle(u64, u64);

#[unsafe(no_mangle)]
#[inline(never)]
pub extern "C" fn square_mark(x: u64) -> u64 {
    black_box(x).wrapping_mul(3)
}

#[unsafe(no_mangle)]
#[inline(never)]
pub extern "C" fn triangle_mark(x: u64) -> u64 {
    black_box(x).wrapping_mul(5)
}

#[unsafe(no_mangle)]
#[inline(never)]
pub extern "C" fn pointer_mark(x: u64) -> u64 {
    black_box(x).wrapping_mul(9)
}

impl Shape for Square {
    #[inline(never)]
    fn sides(&self) -> u64 {
        black_box(4)
    }
    #[inline(never)]
    fn area(&self) -> u64 {
        square_mark(self.0.wrapping_mul(self.0)).wrapping_add(1)
    }
}

impl Shape for Triangle {
    #[inline(never)]
    fn sides(&self) -> u64 {
        black_box(3)
    }
    #[inline(never)]
    fn area(&self) -> u64 {
        triangle_mark(self.0.wrapping_mul(self.1) / 2).wrapping_add(1)
    }
}

#[unsafe(no_mangle)]
#[inline(never)]
pub fn dyn_measure(shape: &dyn Shape) -> u64 {
    shape.area().wrapping_add(7)
}

#[unsafe(no_mangle)]
#[inline(never)]
pub fn dyn_pointer(f: extern "C" fn(u64) -> u64, x: u64) -> u64 {
    f(x).wrapping_add(11)
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let square = Square(black_box(6));
    let triangle = Triangle(black_box(4), black_box(5));
    let shapes: [&dyn Shape; 2] = [&square, &triangle];
    let shape = shapes[black_box(1usize) & 1];
    black_box(dyn_measure(black_box(shape)));
    black_box(shape.sides());
    let f: extern "C" fn(u64) -> u64 = black_box(pointer_mark);
    black_box(dyn_pointer(f, black_box(2)));
    0
}
