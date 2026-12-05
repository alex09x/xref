/*
 * XRef — Fixture for `xref errors`: an error enum whose Display mixes plain and formatted arms
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

// Built twice: plain, and with `--cfg inserted`, which adds four variants in the middle.

use std::fmt;
use std::hint::black_box;

#[allow(dead_code)]
pub enum AppError {
    V00,
    V01(u16),
    V02,
    V03(u32, u32),
    V04,
    V05(u32),
    V06,
    V07(u64, u64),
    V08,
    V09(u8),
    V10,
    V11(u64, u64),
    V12,
    V13(u64),
    V14,
    V15(u64, u32),
    V16,
    V17(u64),
    V18,
    V19(u16, u16),
    #[cfg(inserted)]
    Inserted1,
    #[cfg(inserted)]
    Inserted2,
    #[cfg(inserted)]
    Inserted3,
    #[cfg(inserted)]
    Inserted4,
    V20,
    V21(u64),
    V22,
    V23(u8, u64),
    V24,
    V25(u32),
    V26,
    V27(u32, u64),
    V28,
    V29(u8),
    V30,
    V31(i32, i32),
    V32,
    V33(u16),
    V34,
    V35(u64, u64),
    V36,
    V37(u64),
    V38,
    V39(u16, u64),
    V40,
    V41(u64),
    V42,
    V43,
    V44(u64),
    V45,
    V46,
    V47(u8),
    V48(i64),
    V49(u32),
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AppError::V00 => f.write_str("connection refused by peer"),
            AppError::V01(a) => write!(f, "bad port {}", a),
            AppError::V02 => f.write_str("configuration file is empty"),
            AppError::V03(a, b) => write!(f, "expected {} bytes, got {}", a, b),
            AppError::V04 => f.write_str("permission denied for the store"),
            AppError::V05(a) => write!(f, "unknown user id {}", a),
            AppError::V06 => f.write_str("the queue is full"),
            AppError::V07(a, b) => write!(f, "range {}..{} is empty", a, b),
            AppError::V08 => f.write_str("the journal is corrupt"),
            AppError::V09(a) => write!(f, "retry limit {} reached", a),
            AppError::V10 => f.write_str("a lock is already held"),
            AppError::V11(a, b) => write!(f, "user {} lacks role {}", a, b),
            AppError::V12 => f.write_str("the session has expired"),
            AppError::V13(a) => write!(f, "missing key {}", a),
            AppError::V14 => f.write_str("no route to the cluster"),
            AppError::V15(a, b) => write!(f, "file {} line {} is malformed", a, b),
            AppError::V16 => f.write_str("the snapshot is missing"),
            AppError::V17(a) => write!(f, "invalid offset {}", a),
            AppError::V18 => f.write_str("the index is out of date"),
            AppError::V19(a, b) => write!(f, "version {} conflicts with {}", a, b),
            #[cfg(inserted)]
            AppError::Inserted1 => f.write_str("the ledger is sealed"),
            #[cfg(inserted)]
            AppError::Inserted2 => f.write_str("the mirror is stale"),
            #[cfg(inserted)]
            AppError::Inserted3 => f.write_str("the certificate expired"),
            #[cfg(inserted)]
            AppError::Inserted4 => f.write_str("the tenant is suspended"),
            AppError::V20 => f.write_str("checksum mismatch in the header"),
            AppError::V21(a) => write!(f, "table {} not found", a),
            AppError::V22 => f.write_str("the stream ended early"),
            AppError::V23(a, b) => write!(f, "node {} rejected term {}", a, b),
            AppError::V24 => f.write_str("the token was revoked"),
            AppError::V25(a) => write!(f, "timeout after {} ms", a),
            AppError::V26 => f.write_str("the archive is read only"),
            AppError::V27(a, b) => write!(f, "slot {} holds {}", a, b),
            AppError::V28 => f.write_str("quota exhausted for today"),
            AppError::V29(a) => write!(f, "disk {} is full", a),
            AppError::V30 => f.write_str("the backup is incomplete"),
            AppError::V31(a, b) => write!(f, "budget {} below cost {}", a, b),
            AppError::V32 => f.write_str("the replica is lagging"),
            AppError::V33(a) => write!(f, "protocol version {} unsupported", a),
            AppError::V34 => f.write_str("the schema is unknown"),
            AppError::V35(a, b) => write!(f, "key {} hashes to {}", a, b),
            AppError::V36 => f.write_str("the request was cancelled"),
            AppError::V37(a) => write!(f, "record {} was deleted", a),
            AppError::V38 => f.write_str("the cache is cold"),
            AppError::V39(a, b) => write!(f, "pipe {} closed by {}", a, b),
            AppError::V40 => f.write_str("the shard is offline"),
            AppError::V41(a) => write!(f, "host {} unreachable", a),
            AppError::V42 => f.write_str("the handshake failed"),
            AppError::V43 => f.write_str("the volume is unmounted"),
            AppError::V44(a) => write!(f, "column {} is ambiguous", a),
            AppError::V45 => f.write_str("the payload is too large"),
            AppError::V46 => f.write_str("the clock is skewed"),
            AppError::V47(a) => write!(f, "invalid flag {}", a),
            AppError::V48(a) => write!(f, "negative balance {}", a),
            AppError::V49(a) => write!(f, "page {} is torn", a),
        }
    }
}

#[inline(never)]
fn make(i: u32) -> AppError {
    match i % 50 {
        0 => AppError::V00,
        1 => AppError::V01(i as u16),
        2 => AppError::V02,
        3 => AppError::V03(i, i),
        4 => AppError::V04,
        5 => AppError::V05(i),
        6 => AppError::V06,
        7 => AppError::V07(u64::from(i), u64::from(i)),
        8 => AppError::V08,
        9 => AppError::V09(i as u8),
        10 => AppError::V10,
        11 => AppError::V11(u64::from(i), u64::from(i)),
        12 => AppError::V12,
        13 => AppError::V13(u64::from(i)),
        14 => AppError::V14,
        15 => AppError::V15(u64::from(i), i),
        16 => AppError::V16,
        17 => AppError::V17(u64::from(i)),
        18 => AppError::V18,
        19 => AppError::V19(i as u16, i as u16),
        20 => AppError::V20,
        21 => AppError::V21(u64::from(i)),
        22 => AppError::V22,
        23 => AppError::V23(i as u8, u64::from(i)),
        24 => AppError::V24,
        25 => AppError::V25(i),
        26 => AppError::V26,
        27 => AppError::V27(i, u64::from(i)),
        28 => AppError::V28,
        29 => AppError::V29(i as u8),
        30 => AppError::V30,
        31 => AppError::V31(i as i32, i as i32),
        32 => AppError::V32,
        33 => AppError::V33(i as u16),
        34 => AppError::V34,
        35 => AppError::V35(u64::from(i), u64::from(i)),
        36 => AppError::V36,
        37 => AppError::V37(u64::from(i)),
        38 => AppError::V38,
        39 => AppError::V39(i as u16, u64::from(i)),
        40 => AppError::V40,
        41 => AppError::V41(u64::from(i)),
        42 => AppError::V42,
        43 => AppError::V43,
        44 => AppError::V44(u64::from(i)),
        45 => AppError::V45,
        46 => AppError::V46,
        47 => AppError::V47(i as u8),
        48 => AppError::V48(-i64::from(i)),
        49 => AppError::V49(i),
        _ => AppError::V00,
    }
}

#[cfg(inserted)]
#[inline(never)]
fn make_inserted(i: u32) -> AppError {
    match i % 4 {
        0 => AppError::Inserted1,
        1 => AppError::Inserted2,
        2 => AppError::Inserted3,
        _ => AppError::Inserted4,
    }
}

fn main() {
    for i in 0..black_box(64u32) {
        black_box(make(black_box(i)).to_string());
        #[cfg(inserted)]
        black_box(make_inserted(black_box(i)).to_string());
    }
}
