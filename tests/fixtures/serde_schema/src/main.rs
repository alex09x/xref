/*
 * XRef — serde type shapes fixture: structs, tuple structs and enums in every tagging mode
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::hint::black_box;
use std::io::BufRead;

#[derive(Serialize, Deserialize, Debug)]
struct Plain {
    alpha: u64,
    beta: String,
    gamma: bool,
    delta: u32,
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
struct Optionals {
    first_item: u64,
    maybe_plain: Option<u32>,
    #[serde(default)]
    maybe_default: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    nick_name: Option<String>,
    #[serde(default)]
    counter: u32,
    #[serde(rename = "explicit")]
    renamed: u8,
    #[cfg(feature = "next")]
    #[serde(default)]
    extra: Option<u32>,
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct Strict {
    left: u16,
    right: u16,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    tags: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug)]
struct Pair(u32, String);

#[derive(Serialize, Deserialize, Debug)]
struct Wrapper(u64);

#[derive(Serialize, Deserialize, Debug)]
struct Outer {
    id: u32,
    inner: Plain,
    items: Vec<Pair>,
    wrapped: Wrapper,
    choice: External,
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
enum External {
    Idle,
    SetLimit(u32),
    MovePair(u32, String),
    #[serde(rename_all = "camelCase")]
    AppendSegment {
        ends: Pair,
        max_len: u64,
    },
    #[serde(rename_all = "camelCase")]
    AppendSegment2 {
        ends: Pair,
        max_len: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        nick_name: Option<String>,
    },
    Halt,
    #[cfg(feature = "next")]
    Resume,
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(tag = "type")]
enum Internal {
    Open { price: u64 },
    Close { reason: String },
    Flush,
}

#[derive(Serialize, Deserialize, Debug)]
struct Cancel {
    order: u64,
}

#[derive(Serialize, Deserialize, Debug)]
struct Transfer {
    to: String,
    amount: u64,
    #[serde(default)]
    memo: Option<String>,
}

#[derive(Serialize, Deserialize, Debug)]
struct Grant {
    recipient: String,
    sum: u64,
}

/// Every variant is a newtype (or a unit): the binary holds the enum's name only in its tagging
/// text, and the list of variant names apart from it.
#[derive(Serialize, Deserialize, Debug)]
#[serde(tag = "type", rename_all = "camelCase")]
enum Routed {
    Noop,
    Cancel(Cancel),
    Transfer(Transfer),
    Grant(Grant),
    PlainData(Plain),
    StrictData(Strict),
    Stop,
}

/// As many variants as `Routed`, and no name in the binary either: a second list of names of the
/// same length, which only the calls of each deserializer tell apart.
#[derive(Serialize, Deserialize, Debug)]
enum Mirror {
    Noop,
    Cancel(Cancel),
    Transfer(Transfer),
    Grant(Grant),
    PlainData(Plain),
    StrictData(Strict),
    Stop,
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(tag = "t", content = "c")]
enum Adjacent {
    Count(u32),
    Named { label: String },
    Empty,
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(untagged)]
enum Untagged {
    Number(u64),
    Text(String),
    Object { key: u32 },
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
enum Source {
    Registry { index: String },
    Git { repository: String, revision: String },
    Path { install_path: String },
    Url { location: String },
    Directory { install_path: String, editable: bool },
}

/// Newtype variants carrying std types, which no derive names, and struct variants of one and two
/// fields, which the enum's one serializer writes after the name of each variant.
#[derive(Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
enum Deploy {
    SetRates(Vec<(String, String)>),
    SetCaps(Vec<(String, u64)>),
    SetFlags(std::collections::BTreeMap<String, bool>),
    Pause,
    SetOwner {
        owner: String,
    },
    SetFee {
        fee: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
    },
    Register {
        label: String,
        decimals: u8,
    },
    Unpause,
}

/// Variants renamed to short keys, as a compact wire format has them: the list of names looks like
/// none of the Rust identifiers, and only the arm that calls a variant's visitor tells which key
/// builds which variant. The newtype and unit variants keep no Rust name in the binary.
#[derive(Serialize, Deserialize, Debug)]
enum Vote {
    #[serde(rename = "a")]
    SetCaps(Vec<(String, u64)>),
    #[serde(rename = "b")]
    Freeze { asset: u32, until: u64 },
    #[serde(rename = "c")]
    Halt,
    #[serde(rename = "d")]
    MoveStake(u64, String),
    #[serde(rename = "e")]
    SetFee { fee: u64 },
    #[serde(rename = "f")]
    SetAssets(Vec<u32>),
    #[serde(rename = "g")]
    Rotate { from: String, to: String, delay: u64 },
    #[serde(rename = "hh")]
    Retire(u32, u32),
    #[serde(rename = "iii")]
    Resume,
}

/// The last key is written under a test and a flattened enum follows it: the way around the
/// write goes on into the match of the enum's serializer.
#[derive(Serialize, Deserialize, Debug)]
struct Tail {
    name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    extras: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    marker: Option<String>,
    #[serde(flatten)]
    source: Source,
}

/// Written to a writer that can fail: every write of a key is followed by an error exit, the one
/// before the test of the last field included.
#[derive(Serialize, Deserialize, Debug)]
struct Logged {
    id: u32,
    label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    trace: Option<String>,
}

/// Read only, and from JSON text: no FIELDS array is kept, and what a short sequence may leave
/// out tells the `Option` (required there) and the default apart from the rest, but not from
/// each other. serde_json inlines the field identifier into the reader, each compare jumping
/// straight to its field's code, so no index of a name is set anywhere.
#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
struct Listing {
    display_name: String,
    quote_token: u32,
    updater: Option<String>,
    #[serde(default)]
    extension: Option<Extension>,
}

#[derive(Deserialize, Debug)]
struct Extension {
    level: u8,
}

#[inline(never)]
fn read_only<T: DeserializeOwned + std::fmt::Debug>(json: &str) {
    match serde_json::from_str::<T>(black_box(json)) {
        Ok(value) => println!("{value:?}"),
        Err(error) => println!("error: {error}"),
    }
}

#[inline(never)]
fn to_stdout<T: Serialize + DeserializeOwned>(json: &str) {
    let written = serde_json::from_str::<T>(black_box(json))
        .and_then(|value| serde_json::to_writer(std::io::stdout().lock(), black_box(&value)));
    match written {
        Ok(()) => println!(),
        Err(error) => println!("error: {error}"),
    }
}

/// One function per type, as a program that reads a type in more than one place has.
#[inline(never)]
fn round_trip<T: Serialize + DeserializeOwned + std::fmt::Debug>(json: &str) {
    match serde_json::from_str::<T>(black_box(json)) {
        Ok(value) => {
            let text = serde_json::to_string(black_box(&value)).unwrap_or_default();
            println!("{value:?} -> {text}");
        }
        Err(error) => println!("error: {error}"),
    }
}

fn main() {
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let Some((kind, json)) = line.split_once(' ') else { continue };
        match kind {
            "plain" => round_trip::<Plain>(json),
            "optionals" => round_trip::<Optionals>(json),
            "strict" => round_trip::<Strict>(json),
            "pair" => round_trip::<Pair>(json),
            "wrapper" => round_trip::<Wrapper>(json),
            "outer" => round_trip::<Outer>(json),
            "external" => round_trip::<External>(json),
            "internal" => round_trip::<Internal>(json),
            "routed" => round_trip::<Routed>(json),
            "mirror" => round_trip::<Mirror>(json),
            "adjacent" => round_trip::<Adjacent>(json),
            "untagged" => round_trip::<Untagged>(json),
            "tail" => round_trip::<Tail>(json),
            "deploy" => round_trip::<Deploy>(json),
            "vote" => round_trip::<Vote>(json),
            "logged" => to_stdout::<Logged>(json),
            "listing" => read_only::<Listing>(json),
            _ => println!("unknown kind {kind}"),
        }
    }
}
