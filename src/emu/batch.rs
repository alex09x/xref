/*
 * XRef — `run --cases`: many inputs of one function from JSON lines
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Each non-empty input line is one JSON object with optional `args`, `mem` and `stubs`, each a
//! list of `KEY=VALUE` strings or an object `{KEY: VALUE}` in the syntax of the matching flag. The
//! command-line flags are defaults every case starts from (a case's register, memory or stub
//! overrides them). The image is mapped once; each case gets fresh registers, stack and
//! copy-on-write data and prints one JSON line, in input order. A malformed line prints an error
//! line for its case and the run goes on; the command then fails.

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, Write};

use serde::de::{IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};

use super::case::{Case, StubKey, StubRet};
use super::control::{Called, Route, called};
use super::exec::Emulator;
use super::report::{self, SCHEMA_VERSION};

/// The `KEY=VALUE` texts of one field of a case object.
fn entries(field: &str, value: Option<&Value>) -> Result<Vec<String>, String> {
    let text = |value: &Value| match value {
        Value::String(text) => Ok(text.clone()),
        // The digits of a JSON number are not bytes, and a long one loses digits when parsed.
        other if field == "mem" => Err(format!("`mem` value {other} is not a string of hex digits")),
        // serde_json reads the integer token `-0` as a float; the flags take it as written.
        Value::Number(number) if number.as_f64().is_some_and(|zero| zero.to_bits() == (-0.0_f64).to_bits()) => {
            Ok("-0".to_owned())
        }
        Value::Number(number) => Ok(number.to_string()),
        other => Err(format!("`{field}` value {other} is not a string or a number")),
    };
    // A key is the part before `=`: one holding `=` would move the split into the key.
    let pair = |(key, value): (&String, &Value)| {
        if key.contains('=') {
            return Err(format!("`{field}` key {key:?} holds `=`"));
        }
        Ok(format!("{key}={}", text(value)?))
    };
    match value {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(items)) => items.iter().map(text).collect(),
        Some(Value::Object(map)) => map.iter().map(pair).collect(),
        Some(other) => Err(format!("`{field}` is {other}, not a list or an object")),
    }
}

/// The keys of the fields of a case line as written. `Value` keeps the last of two equal keys
/// and drops the other unseen; this reading sees both, and serde refuses a field given twice.
#[derive(Deserialize)]
struct Written {
    args: Option<Keys>,
    mem: Option<Keys>,
    stubs: Option<Keys>,
}

/// The keys of an object in the order written; none for a list.
struct Keys(Vec<String>);

impl<'de> Deserialize<'de> for Keys {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Read;
        impl<'de> Visitor<'de> for Read {
            type Value = Keys;
            fn expecting(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                out.write_str("a list or an object")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Keys, A::Error> {
                while items.next_element::<IgnoredAny>()?.is_some() {}
                Ok(Keys(Vec::new()))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Keys, A::Error> {
                let mut keys = Vec::new();
                while let Some((key, IgnoredAny)) = map.next_entry::<String, IgnoredAny>()? {
                    keys.push(key);
                }
                Ok(Keys(keys))
            }
        }
        deserializer.deserialize_any(Read)
    }
}

/// A key written twice in an object field of `line`, or a field written twice.
fn written_twice(line: &str) -> Result<(), String> {
    let written: Written = serde_json::from_str(line).map_err(|error| format!("{error}"))?;
    for (field, keys) in [("args", written.args), ("mem", written.mem), ("stubs", written.stubs)] {
        let mut seen = HashSet::new();
        if let Some(key) =
            keys.map(|Keys(keys)| keys).unwrap_or_default().into_iter().find(|key| !seen.insert(key.clone()))
        {
            return Err(format!("`{field}` key {key:?} is written twice"));
        }
    }
    Ok(())
}

/// The routes to one import that stub keys named so far.
#[derive(Default)]
struct Routes {
    any: bool,
    slots: HashSet<u64>,
    targets: HashSet<u64>,
    target_slots: HashSet<u64>,
}

impl Routes {
    /// Whether `route` answers a call one named before answers too; then it is recorded.
    fn clashes(&mut self, route: &Route) -> bool {
        let clash = self.any
            || match *route {
                Route::Any => !self.slots.is_empty() || !self.targets.is_empty(),
                Route::Slot(slot) => self.slots.contains(&slot) || self.target_slots.contains(&slot),
                Route::Exact { target, slot } => self.targets.contains(&target) || self.slots.contains(&slot),
            };
        match *route {
            Route::Any => self.any = true,
            Route::Slot(slot) => {
                self.slots.insert(slot);
            }
            Route::Exact { target, slot } => {
                self.targets.insert(target);
                self.target_slots.insert(slot);
            }
        }
        clash
    }
}

/// Whether two of `stubs` can answer one call, resolved by `called`: one address that is no
/// import, or two routes to one import that a call can take both of.
fn one_call(stubs: &[(StubKey, StubRet)], called: &dyn Fn(&StubKey) -> Called) -> bool {
    let mut addresses = HashSet::new();
    let mut imports: HashMap<String, Routes> = HashMap::new();
    stubs.iter().any(|(key, _)| match called(key) {
        Called::Address(at) => !addresses.insert(at),
        Called::Import(name, route) => imports.entry(name).or_default().clashes(&route),
    })
}

/// Why the object `field` of a case names one destination twice: two keys for one register
/// (`rax` and `eax`), two byte ranges that overlap (`16` and `0x10`), two stubs that can answer
/// one call (`16` and `0x10`, or an import's name and its PLT stub or GOT slot). The keys of an
/// object have no order, so which would win cannot be told from the line.
fn twice(field: &str, own: &Case, called: &dyn Fn(&StubKey) -> Called) -> Option<String> {
    let (repeated, what) = match field {
        "args" => {
            let mut seen = HashSet::new();
            let gprs = own.gprs.iter().map(|&(at, _)| (false, at));
            let mut registers = gprs.chain(own.xmms.iter().map(|&(at, _)| (true, at)));
            (registers.any(|register| !seen.insert(register)), "one register")
        }
        "mem" => {
            // `(first, last)` of each entry that writes a byte; an empty one writes none.
            let mut spans: Vec<(u64, u64)> = own
                .mem
                .iter()
                .filter_map(|(at, bytes)| Some((*at, at.saturating_add(bytes.len().checked_sub(1)? as u64))))
                .collect();
            spans.sort_unstable();
            (spans.windows(2).any(|pair| pair[1].0 <= pair[0].1), "one byte")
        }
        _ => (one_call(&own.stubs, called), "one call"),
    };
    repeated.then(|| format!("`{field}` names {what} twice; give a list to apply its entries in order"))
}

/// The case a line describes, on top of the command-line `defaults`; stub keys are resolved to
/// the calls they answer with `called`.
fn parse_line(line: &str, defaults: &Case, called: &dyn Fn(&StubKey) -> Called) -> Result<Case, String> {
    let value: Value = serde_json::from_str(line).map_err(|error| format!("not JSON: {error}"))?;
    let Value::Object(object) = &value else {
        return Err("a case is a JSON object".to_owned());
    };
    if let Some(key) = object.keys().find(|key| !matches!(key.as_str(), "args" | "mem" | "stubs")) {
        return Err(format!("unknown key `{key}` (expected args, mem, stubs)"));
    }
    let own = Case::parse(
        &entries("args", object.get("args"))?,
        &entries("mem", object.get("mem"))?,
        &entries("stubs", object.get("stubs"))?,
    )?;
    written_twice(line)?;
    let given_as_object = |field: &str| object.get(field).is_some_and(Value::is_object);
    if let Some(error) =
        ["args", "mem", "stubs"].into_iter().filter(|f| given_as_object(f)).find_map(|f| twice(f, &own, called))
    {
        return Err(error);
    }
    // Registers and memory apply in order (the case last); the first matching stub wins (the case first).
    let mut case = defaults.clone();
    case.gprs.extend(own.gprs);
    case.xmms.extend(own.xmms);
    case.mem.extend(own.mem);
    let shared = std::mem::take(&mut case.stubs);
    case.stubs = own.stubs.into_iter().chain(shared).collect();
    Ok(case)
}

/// Run every case of `input`, one JSON line each; the number of malformed lines is returned.
pub fn run(
    emulator: &mut Emulator<'_>,
    entry: u64,
    defaults: &Case,
    input: &mut dyn BufRead,
    max_steps: u64,
    out: &mut dyn Write,
) -> Result<usize, Box<dyn std::error::Error>> {
    let mut failed = 0;
    let mut index = 0u64;
    let mut raw = Vec::new();
    loop {
        raw.clear();
        if input.read_until(b'\n', &mut raw)? == 0 {
            break;
        }
        // A line that is not UTF-8 is a malformed case, not the end of the batch.
        let parsed = std::str::from_utf8(&raw).map_err(|error| format!("not UTF-8: {error}"));
        // Only JSON's own whitespace makes a line empty; any other character is a malformed case.
        let blank = |line: &&str| line.bytes().all(|byte| matches!(byte, b' ' | b'\t' | b'\r' | b'\n'));
        if parsed.as_ref().is_ok_and(blank) {
            continue;
        }
        let calls = |key: &StubKey| called(&emulator.mapping, key);
        let checked = parsed.and_then(|line| parse_line(line, defaults, &calls)).and_then(|case| {
            emulator.check(&case)?;
            Ok(case)
        });
        let mut value = match checked {
            Ok(case) => report::json(&emulator.run(entry, &case, max_steps)),
            Err(error) => {
                failed += 1;
                json!({"schema_version": SCHEMA_VERSION, "status": "error", "error": error})
            }
        };
        if let Value::Object(map) = &mut value {
            map.insert("case".to_owned(), Value::from(index));
        }
        // Each answer leaves as soon as it is known: a client that sends one case on a pipe and
        // waits for its line before the next gets it.
        writeln!(out, "{value}")?;
        out.flush()?;
        index += 1;
    }
    Ok(failed)
}
