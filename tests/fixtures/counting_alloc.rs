// XRef - a Rust program with its own #[global_allocator] for the live alloc tests (#291).
// Copyright (c) 2026 Alexander Panasenko. SPDX-License-Identifier: MIT OR Apache-2.0
//
// The allocator counts the bytes and calls of every allocation and reallocation made while
// counting is on, then forwards to the system allocator. The program prints "ready", waits for a
// line, grows vectors in grow_vectors with counting on, prints "counted BYTES CALLS", and waits for
// another line before it exits.
use std::alloc::{GlobalAlloc, Layout, System};
use std::io::BufRead;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

struct Counting;

static ON: AtomicBool = AtomicBool::new(false);
static BYTES: AtomicU64 = AtomicU64::new(0);
static CALLS: AtomicU64 = AtomicU64::new(0);

fn count(size: usize) {
    if ON.load(Ordering::Relaxed) {
        BYTES.fetch_add(size as u64, Ordering::Relaxed);
        CALLS.fetch_add(1, Ordering::Relaxed);
    }
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(layout.size());
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        count(new_size);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

#[inline(never)]
fn grow_vectors(rounds: u64) -> u64 {
    let mut total = 0;
    for round in 0..rounds {
        let mut values = Vec::new();
        for value in 0..1000 {
            values.push(round ^ value);
        }
        total += std::hint::black_box(values).len() as u64;
        // Paced below the kernel's perf sample rate, so no probe hit is throttled.
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    total
}

fn main() {
    let stdin = std::io::stdin();
    let mut lines = stdin.lock().lines();
    println!("ready");
    let _ = lines.next();
    ON.store(true, Ordering::Relaxed);
    let total = grow_vectors(200);
    ON.store(false, Ordering::Relaxed);
    println!("counted {} {} {total}", BYTES.load(Ordering::Relaxed), CALLS.load(Ordering::Relaxed));
    let _ = lines.next();
}
