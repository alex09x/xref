/*
 * XRef — serde field values fixture: one field of every kind of value a visitor tells apart
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
use serde::{Deserialize, Deserializer, de::DeserializeOwned};
use std::collections::BTreeMap;
use std::hint::black_box;
use std::io::BufRead;
use std::num::{NonZeroU32, NonZeroU64};

/// The six kinds the issue asks for.
#[derive(Deserialize, Debug)]
struct Sample {
    count: u32,
    stamp: u64,
    flag: Option<bool>,
    label: String,
    pairs: Vec<(String, NonZeroU32)>,
    inner: Inner,
}

#[derive(Deserialize, Debug)]
struct Inner {
    level: u8,
    note: Option<String>,
}

#[derive(Deserialize, Debug)]
struct Scalars {
    small: u8,
    short: u16,
    signed: i64,
    narrow: i32,
    ratio: f64,
    switch: bool,
    letter: char,
    token: NonZeroU64,
}

#[derive(Deserialize, Debug)]
struct Nested {
    limits: Option<u32>,
    names: Vec<String>,
    table: BTreeMap<String, u64>,
    pair: (u32, String),
    maybe_list: Option<Vec<u64>>,
    many: Vec<Inner>,
    choice: Choice,
    grid: Vec<Vec<u16>>,
}

#[derive(Deserialize, Debug)]
enum Choice {
    Plain,
    Amount(u64),
    Both { left: u32, right: u32 },
}

fn from_hex<'de, D: Deserializer<'de>>(deserializer: D) -> Result<[u8; 4], D::Error> {
    let text = String::deserialize(deserializer)?;
    decode(&text).ok_or_else(|| serde::de::Error::custom("not eight hex digits"))
}

#[inline(never)]
fn decode(text: &str) -> Option<[u8; 4]> {
    let digits = text.strip_prefix("0x")?;
    if digits.len() != 8 {
        return None;
    }
    u32::from_str_radix(digits, 16).ok().map(u32::to_be_bytes)
}

#[derive(Deserialize, Debug)]
struct Parsed {
    #[serde(deserialize_with = "from_hex")]
    key: [u8; 4],
    amount: u64,
}

#[inline(never)]
fn read<T: DeserializeOwned + std::fmt::Debug>(json: &str) {
    match serde_json::from_str::<T>(black_box(json)) {
        Ok(value) => println!("{value:?}"),
        Err(error) => println!("error: {error}"),
    }
}

fn main() {
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let Some((kind, json)) = line.split_once(' ') else { continue };
        match kind {
            "sample" => read::<Sample>(json),
            "scalars" => read::<Scalars>(json),
            "nested" => read::<Nested>(json),
            "parsed" => read::<Parsed>(json),
            _ => println!("unknown kind {kind}"),
        }
    }
}
