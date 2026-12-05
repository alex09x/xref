/*
 * XRef — Fixture for `xref twins`: generic functions instantiated for several types, and decoys
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use std::hint::black_box;

trait Weight {
    fn weight(&self) -> u64;
}

impl Weight for u32 {
    fn weight(&self) -> u64 {
        u64::from(*self)
    }
}

impl Weight for u64 {
    fn weight(&self) -> u64 {
        *self
    }
}

#[derive(Clone, Copy)]
struct Wide {
    a: u64,
    b: u64,
    c: u64,
}

impl Weight for Wide {
    fn weight(&self) -> u64 {
        self.a ^ self.b.rotate_left(7) ^ self.c
    }
}

#[inline(never)]
fn mix<T: Weight>(item: &T) -> u64 {
    item.weight().wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x2545_f491
}

#[inline(never)]
fn summarize<T: Weight>(items: &[T], pick: usize) -> u64 {
    let mut acc = 0x1234_5678u64;
    for (i, item) in items.iter().enumerate() {
        acc = acc.wrapping_add(item.weight()).rotate_left((i % 13) as u32);
        if acc % 1_000_003 == 17 {
            black_box("twins: accumulator hit the marker");
        }
    }
    acc ^ mix(&items[pick])
}

trait Area {
    fn area(&self) -> u64;
}

impl Area for u16 {
    #[inline(always)]
    fn area(&self) -> u64 {
        u64::from(*self)
    }
}

struct Grid {
    cells: [u32; 16],
    stride: usize,
}

impl Area for Grid {
    /// Much more code than the `u16` one, all of it inlined into `measure`.
    #[inline(always)]
    fn area(&self) -> u64 {
        let mut total = 0u64;
        let mut run = 0u64;
        for (i, cell) in self.cells.iter().enumerate() {
            if *cell == 0 {
                run = 0;
                continue;
            }
            run += 1;
            if i % self.stride.max(1) == 0 {
                total = total.wrapping_mul(0x0001_0001).wrapping_add(u64::from(*cell) << 3);
            } else if *cell > 0x0040_0000 {
                total ^= u64::from(cell.rotate_left(9)).wrapping_mul(0x51ed_2701);
            } else if run > 3 {
                total = total.wrapping_add(run * 0x0bad_cafe).rotate_right(5);
            } else {
                total = total.wrapping_sub(u64::from(*cell / 7));
            }
        }
        total ^ run
    }
}

/// One source function whose two copies differ in shape: `area` is inlined into each.
#[inline(never)]
fn measure<T: Area>(items: &[T], pick: usize, floor: u64) -> u64 {
    let area = items[pick].area();
    if area < floor {
        black_box("twins: measured area is below the floor");
    }
    area.wrapping_mul(31).wrapping_add(floor)
}

#[inline(never)]
fn decoy_string(values: &[u64], limit: u64) -> u64 {
    let mut total = 0u64;
    for v in values {
        if *v > limit {
            black_box("twins: accumulator hit the marker");
            total = total.wrapping_sub(v / 3);
        } else {
            total = total.wrapping_add(v.wrapping_mul(5));
        }
    }
    total
}

#[inline(never)]
fn decoy_callee(values: &[u64], start: usize) -> u64 {
    let mut best = 0u64;
    let mut idx = start;
    while idx < values.len() {
        best = best.max(values[idx] >> 2);
        idx += 2;
    }
    best.wrapping_add(mix(&best))
}

#[inline(never)]
fn decoy_sort(values: &mut [u32]) -> u32 {
    for i in 1..values.len() {
        let mut j = i;
        while j > 0 && values[j - 1] > values[j] {
            values.swap(j - 1, j);
            j -= 1;
        }
    }
    values.first().copied().unwrap_or(0)
}

#[inline(never)]
fn decoy_hash(bytes: &[u8], seed: u64) -> u64 {
    let mut h = seed ^ 0xcbf2_9ce4_8422_2325;
    for chunk in bytes.chunks(3) {
        for b in chunk {
            h = (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
        }
        h = h.rotate_right(11);
    }
    h
}

#[inline(never)]
fn tiny(x: u64) -> u64 {
    x.wrapping_add(1)
}

fn main() {
    let narrow: Vec<u32> = black_box(vec![3, 1, 4, 1, 5, 9, 2, 6]);
    let words: Vec<u64> = black_box(vec![2, 7, 1, 8, 2, 8, 1, 8]);
    let wide: Vec<Wide> = black_box(vec![Wide { a: 1, b: 2, c: 3 }, Wide { a: 4, b: 5, c: 6 }]);
    let pick = black_box(1usize);
    let mut sum = summarize(black_box(&narrow), pick);
    sum ^= summarize(black_box(&words), pick);
    sum ^= summarize(black_box(&wide), pick);
    sum ^= decoy_string(black_box(&words), black_box(5));
    sum ^= decoy_callee(black_box(&words), pick);
    let mut sorted = narrow.clone();
    sum ^= u64::from(decoy_sort(black_box(&mut sorted)));
    sum ^= decoy_hash(black_box(b"twins fixture bytes"), black_box(9));
    sum ^= tiny(black_box(sum));
    let thin: Vec<u16> = black_box(vec![7, 11, 13]);
    let grids: Vec<Grid> = black_box(vec![Grid { cells: [5; 16], stride: 4 }, Grid { cells: [9; 16], stride: 3 }]);
    sum ^= measure(black_box(&thin), pick, black_box(40));
    sum ^= measure(black_box(&grids), pick, black_box(40));
    println!("{sum}");
}
