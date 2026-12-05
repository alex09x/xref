/*
 * XRef — `changes` fixture: one program in two builds that differ by exactly four things
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

// Built twice: plain, and with the cargo feature `next`. Each difference sits on a line both
// builds have, so the source lines (and the panic locations) of everything else stay the same.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::hint::black_box;
use std::io::Read;

#[derive(Serialize, Deserialize, Debug)]
struct Settings {
    name: String,
    port: u16,
    verbose: bool,
    #[cfg(feature = "next")] #[serde(default)] retries: Option<u32>,
}

#[allow(dead_code)]
enum StoreError {
    Closed,
    BadPort(u16),
    Empty,
    Short(u32, u32),
    Denied,
    UnknownUser(u32),
    #[cfg(feature = "next")] Throttled(u64),
    Full,
    Corrupt(u64),
    Locked,
    Expired(u64),
    NoRoute,
    Malformed(u64, u32),
    Missing,
    Offset(u64),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::Closed => f.write_str("the store is closed"),
            StoreError::BadPort(a) => write!(f, "bad store port {}", a),
            StoreError::Empty => f.write_str("the store file is empty"),
            StoreError::Short(a, b) => write!(f, "wanted {} store bytes, read {}", a, b),
            StoreError::Denied => f.write_str("store permission denied"),
            StoreError::UnknownUser(a) => write!(f, "unknown store user {}", a),
            #[cfg(feature = "next")] StoreError::Throttled(a) => write!(f, "store throttled for {} ms", a),
            StoreError::Full => f.write_str("the store queue is full"),
            StoreError::Corrupt(a) => write!(f, "store journal corrupt at {}", a),
            StoreError::Locked => f.write_str("the store lock is held"),
            StoreError::Expired(a) => write!(f, "store session {} expired", a),
            StoreError::NoRoute => f.write_str("no route to the store"),
            StoreError::Malformed(a, b) => write!(f, "store file {} line {} is malformed", a, b),
            StoreError::Missing => f.write_str("the store snapshot is missing"),
            StoreError::Offset(a) => write!(f, "invalid store offset {}", a),
        }
    }
}

#[inline(never)]
fn make_error(i: u32) -> StoreError {
    match i % 16 {
        0 => StoreError::Closed,
        1 => StoreError::BadPort(i as u16),
        2 => StoreError::Empty,
        3 => StoreError::Short(i, i + 1),
        4 => StoreError::Denied,
        5 => StoreError::UnknownUser(i),
        #[cfg(feature = "next")] 6 => StoreError::Throttled(u64::from(i)),
        7 => StoreError::Full,
        8 => StoreError::Corrupt(u64::from(i)),
        9 => StoreError::Locked,
        10 => StoreError::Expired(u64::from(i)),
        11 => StoreError::NoRoute,
        12 => StoreError::Malformed(u64::from(i), i),
        13 => StoreError::Missing,
        _ => StoreError::Offset(u64::from(i)),
    }
}

/// The changed constant: a limit of 1000 that the next build raises to 1500.
#[inline(never)]
fn within_limit(v: &[u64], i: usize) -> u64 {
    let limit: u64 = if cfg!(feature = "next") { 1500 } else { 1000 };
    let total = v[i].wrapping_add(v[i / 2]);
    if total > limit {
        println!("total {} over the limit", total);
        return 0;
    }
    total
}

/// The new early return: the next build gives up on a zero item before the loop.
#[inline(never)]
fn checksum(v: &[u64], i: usize) -> u64 {
    if cfg!(feature = "next") && v[i] == 0 { return 7; }
    let mut sum = v[i / 3];
    for (k, x) in v.iter().enumerate() {
        sum = sum.rotate_left(5) ^ x.wrapping_mul(k as u64 + 0x9e37);
    }
    println!("checksum of {} items", v.len());
    sum
}

// changes-fixture: others begin
#[inline(never)]
fn other_00(v: &[u64], i: usize) -> u64 {
    let (a, b) = (v[i].wrapping_mul(260), v[(i + 2) % v.len()]);
    if a % 3 == 0 { println!("other 00 picked {} at {}", b, i); }
    a ^ b.rotate_left(1) ^ v[i / 2]
}
#[inline(never)]
fn other_01(v: &[u64], i: usize) -> u64 {
    let (a, b) = (v[i].wrapping_mul(524), v[(i + 3) % v.len()]);
    if a % 4 == 1 { println!("other 01 picked {} at {}", b, i); }
    a ^ b.rotate_left(2) ^ v[i / 3]
}
#[inline(never)]
fn other_02(v: &[u64], i: usize) -> u64 {
    let (a, b) = (v[i].wrapping_mul(788), v[(i + 4) % v.len()]);
    if a % 5 == 2 { println!("other 02 picked {} at {}", b, i); }
    a ^ b.rotate_left(3) ^ v[i / 4]
}
#[inline(never)]
fn other_03(v: &[u64], i: usize) -> u64 {
    let (a, b) = (v[i].wrapping_mul(1052), v[(i + 5) % v.len()]);
    if a % 6 == 0 { println!("other 03 picked {} at {}", b, i); }
    a ^ b.rotate_left(4) ^ v[i / 5]
}
#[inline(never)]
fn other_04(v: &[u64], i: usize) -> u64 {
    let (a, b) = (v[i].wrapping_mul(1316), v[(i + 6) % v.len()]);
    if a % 7 == 1 { println!("other 04 picked {} at {}", b, i); }
    a ^ b.rotate_left(5) ^ v[i / 6]
}
#[inline(never)]
fn other_05(v: &[u64], i: usize) -> u64 {
    let (a, b) = (v[i].wrapping_mul(1580), v[(i + 2) % v.len()]);
    if a % 8 == 2 { println!("other 05 picked {} at {}", b, i); }
    a ^ b.rotate_left(6) ^ v[i / 2]
}
#[inline(never)]
fn other_06(v: &[u64], i: usize) -> u64 {
    let (a, b) = (v[i].wrapping_mul(1844), v[(i + 3) % v.len()]);
    if a % 9 == 0 { println!("other 06 picked {} at {}", b, i); }
    a ^ b.rotate_left(7) ^ v[i / 3]
}
#[inline(never)]
fn other_07(v: &[u64], i: usize) -> u64 {
    let (a, b) = (v[i].wrapping_mul(2108), v[(i + 4) % v.len()]);
    if a % 10 == 1 { println!("other 07 picked {} at {}", b, i); }
    a ^ b.rotate_left(8) ^ v[i / 4]
}
#[inline(never)]
fn other_08(v: &[u64], i: usize) -> u64 {
    let (a, b) = (v[i].wrapping_mul(2372), v[(i + 5) % v.len()]);
    if a % 11 == 2 { println!("other 08 picked {} at {}", b, i); }
    a ^ b.rotate_left(9) ^ v[i / 5]
}
#[inline(never)]
fn other_09(v: &[u64], i: usize) -> u64 {
    let (a, b) = (v[i].wrapping_mul(2636), v[(i + 6) % v.len()]);
    if a % 12 == 0 { println!("other 09 picked {} at {}", b, i); }
    a ^ b.rotate_left(10) ^ v[i / 6]
}
#[inline(never)]
fn other_10(v: &[u64], i: usize) -> u64 {
    let (a, b) = (v[i].wrapping_mul(2900), v[(i + 2) % v.len()]);
    if a % 13 == 1 { println!("other 10 picked {} at {}", b, i); }
    a ^ b.rotate_left(11) ^ v[i / 2]
}
#[inline(never)]
fn other_11(v: &[u64], i: usize) -> u64 {
    let (a, b) = (v[i].wrapping_mul(3164), v[(i + 3) % v.len()]);
    if a % 14 == 2 { println!("other 11 picked {} at {}", b, i); }
    a ^ b.rotate_left(12) ^ v[i / 3]
}
#[inline(never)]
fn other_12(v: &[u64], i: usize) -> u64 {
    let (a, b) = (v[i].wrapping_mul(3428), v[(i + 4) % v.len()]);
    if a % 15 == 0 { println!("other 12 picked {} at {}", b, i); }
    a ^ b.rotate_left(13) ^ v[i / 4]
}
#[inline(never)]
fn other_13(v: &[u64], i: usize) -> u64 {
    let (a, b) = (v[i].wrapping_mul(3692), v[(i + 5) % v.len()]);
    if a % 16 == 1 { println!("other 13 picked {} at {}", b, i); }
    a ^ b.rotate_left(14) ^ v[i / 5]
}
#[inline(never)]
fn other_14(v: &[u64], i: usize) -> u64 {
    let (a, b) = (v[i].wrapping_mul(3956), v[(i + 6) % v.len()]);
    if a % 17 == 2 { println!("other 14 picked {} at {}", b, i); }
    a ^ b.rotate_left(15) ^ v[i / 6]
}
#[inline(never)]
fn other_15(v: &[u64], i: usize) -> u64 {
    let (a, b) = (v[i].wrapping_mul(4220), v[(i + 2) % v.len()]);
    if a % 18 == 0 { println!("other 15 picked {} at {}", b, i); }
    a ^ b.rotate_left(16) ^ v[i / 2]
}
#[inline(never)]
fn other_16(v: &[u64], i: usize) -> u64 {
    let (a, b) = (v[i].wrapping_mul(4484), v[(i + 3) % v.len()]);
    if a % 19 == 1 { println!("other 16 picked {} at {}", b, i); }
    a ^ b.rotate_left(17) ^ v[i / 3]
}
#[inline(never)]
fn other_17(v: &[u64], i: usize) -> u64 {
    let (a, b) = (v[i].wrapping_mul(4748), v[(i + 4) % v.len()]);
    if a % 20 == 2 { println!("other 17 picked {} at {}", b, i); }
    a ^ b.rotate_left(18) ^ v[i / 4]
}
#[inline(never)]
fn other_18(v: &[u64], i: usize) -> u64 {
    let (a, b) = (v[i].wrapping_mul(5012), v[(i + 5) % v.len()]);
    if a % 21 == 0 { println!("other 18 picked {} at {}", b, i); }
    a ^ b.rotate_left(19) ^ v[i / 5]
}
#[inline(never)]
fn other_19(v: &[u64], i: usize) -> u64 {
    let (a, b) = (v[i].wrapping_mul(5276), v[(i + 6) % v.len()]);
    if a % 22 == 1 { println!("other 19 picked {} at {}", b, i); }
    a ^ b.rotate_left(20) ^ v[i / 6]
}
#[inline(never)]
fn other_20(v: &[u64], i: usize) -> u64 {
    let (a, b) = (v[i].wrapping_mul(5540), v[(i + 2) % v.len()]);
    if a % 23 == 2 { println!("other 20 picked {} at {}", b, i); }
    a ^ b.rotate_left(21) ^ v[i / 2]
}
#[inline(never)]
fn other_21(v: &[u64], i: usize) -> u64 {
    let (a, b) = (v[i].wrapping_mul(5804), v[(i + 3) % v.len()]);
    if a % 24 == 0 { println!("other 21 picked {} at {}", b, i); }
    a ^ b.rotate_left(22) ^ v[i / 3]
}
// changes-fixture: others end

type Other = fn(&[u64], usize) -> u64;

const OTHERS: [Other; 22] = [
    other_00, other_01, other_02, other_03, other_04, other_05, other_06, other_07, other_08, other_09, other_10,
    other_11, other_12, other_13, other_14, other_15, other_16, other_17, other_18, other_19, other_20, other_21,
];

fn main() {
    let mut input = String::new();
    let _ = std::io::stdin().read_to_string(&mut input);
    match serde_json::from_str::<Settings>(black_box(&input)) {
        Ok(settings) => println!("{}", serde_json::to_string(black_box(&settings)).unwrap_or_default()),
        Err(e) => println!("bad settings: {e}"),
    }
    let v: Vec<u64> = input.bytes().map(u64::from).chain(0..black_box(32u64)).collect();
    let i = black_box(v.len() / 2);
    let mut acc = within_limit(black_box(&v), i) ^ checksum(black_box(&v), i);
    for other in black_box(OTHERS) {
        acc ^= other(black_box(&v), black_box(i));
    }
    for n in 0..black_box(16u32) {
        black_box(make_error(black_box(n)).to_string());
    }
    println!("{acc}");
}
