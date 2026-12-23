/*
 * XRef — `schema` end to end: the value each field of a stripped serde fixture holds
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
#![allow(clippy::unwrap_used, clippy::expect_used)] // Assertions against the fixture's own source.
use serde_json::{Value, json};
use std::{path::PathBuf, process::Command, sync::OnceLock};

/// The fixture, built with `opt-level = 3` and fat LTO and stripped, as a release is.
fn fixture() -> &'static PathBuf {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT.get_or_init(|| {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let target = root.join("target/tests/serde-values-fixture");
        let builder = std::env::var("XREF_TEST_RUST_BUILDER").unwrap_or_else(|_| "cargo".to_owned());
        assert!(builder == "cargo" || builder == "mitts", "unknown explicit fixture builder");
        let mut command = Command::new(&builder);
        command.args(["build", "--release", "--manifest-path", "tests/fixtures/serde_values/Cargo.toml"]);
        command.arg("--target-dir").arg(&target).current_dir(&root);
        if builder == "mitts" {
            command.arg("--native");
        } else {
            command.args(["--locked", "--offline"]);
        }
        let built = command.output().expect("spawn the explicit Rust fixture builder");
        assert!(built.status.success(), "{command:?}: {}", String::from_utf8_lossy(&built.stderr));
        let stripped = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("serde-values-{}", std::process::id()));
        let mut strip = Command::new("objcopy");
        strip.args(["--strip-all", "--keep-section=.eh_frame"]);
        strip.arg(target.join("release/serde_values_fixture")).arg(&stripped);
        let done = strip.output().expect("spawn objcopy");
        assert!(done.status.success(), "{strip:?}: {}", String::from_utf8_lossy(&done.stderr));
        stripped
    })
}

fn schema(args: &[&str]) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_xref"));
    let output = command.arg("-b").arg(fixture()).arg("schema").args(args).output().expect("spawn xref");
    assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap()
}

fn report() -> &'static Value {
    static REPORT: OnceLock<Value> = OnceLock::new();
    REPORT.get_or_init(|| serde_json::from_str(&schema(&["--json"])).unwrap())
}

fn named(name: &str) -> &'static Value {
    let types = report()["types"].as_array().unwrap();
    types.iter().find(|found| found["name"] == name).unwrap_or_else(|| panic!("no type {name} in {:#}", report()))
}

/// The `value` of every field of the type `name`, in order.
fn values(name: &str) -> Vec<Value> {
    named(name)["fields"].as_array().unwrap().iter().map(|field| field["value"].clone()).collect()
}

/// The six kinds of value #437 asks for, in the build it describes.
#[test]
fn schema_says_what_each_field_holds() {
    let names: Vec<&str> =
        named("Sample")["fields"].as_array().unwrap().iter().map(|field| field["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["count", "stamp", "flag", "label", "pairs", "inner"]);
    let pair = json!({ "kind": "tuple", "len": 2, "of": [{ "kind": "string" }, { "kind": "u32", "nonzero": true }] });
    assert_eq!(
        values("Sample"),
        [
            json!({ "kind": "u32" }),
            json!({ "kind": "u64" }),
            json!({ "kind": "option", "of": [{ "kind": "bool" }] }),
            json!({ "kind": "string" }),
            json!({ "kind": "seq", "of": [pair] }),
            json!({ "kind": "type", "name": "Inner" }),
        ]
    );
}

#[test]
fn schema_tells_every_width_and_nesting_apart() {
    let kinds = |name: &str| -> Vec<String> {
        values(name).iter().map(|value| value["kind"].as_str().unwrap().to_owned()).collect()
    };
    assert_eq!(kinds("Scalars"), ["u8", "u16", "i64", "i32", "f64", "bool", "char", "u64"]);
    assert_eq!(values("Scalars")[7]["nonzero"], true);
    let tree = schema(&["Nested"]);
    let shown: Vec<&str> = tree
        .lines()
        .skip(2)
        .take(8)
        .map(|line| line.split("  ").map(str::trim).filter(|part| !part.is_empty()).nth(2).unwrap())
        .collect();
    assert_eq!(
        shown,
        [
            "option<u32>",
            "seq<string>",
            // JSON reads the keys of a map without a visitor that names their type.
            "map<? u64>",
            "(u32, string)",
            "option<seq<u64>>",
            "seq<Inner>",
            "Choice",
            "seq<seq<u16>>",
        ],
        "{tree}"
    );
}

/// `key` is a text the program turns into bytes itself. The value is the text, and the function
/// that reads the field is where that rule is.
#[test]
fn schema_names_the_functions_that_read_a_value() {
    let fields = named("Parsed")["fields"].as_array().unwrap();
    assert_eq!(fields[0]["value"], json!({ "kind": "string" }), "{fields:#?}");
    assert_eq!(fields[1]["value"], json!({ "kind": "u64" }), "{fields:#?}");
    let amount = fields[1]["read_by"].as_array().unwrap();
    assert!(!amount.is_empty() && amount.iter().all(|at| at.as_str().unwrap().starts_with("0x")), "{fields:#?}");
    let stamp = &named("Sample")["fields"].as_array().unwrap()[1];
    assert_eq!(stamp["read_by"], fields[1]["read_by"], "one function reads every u64");
}

/// Values are read on several threads: the answer is the same every time.
#[test]
fn schema_values_do_not_depend_on_the_order_types_are_read_in() {
    let first = schema(&["--json"]);
    for _ in 0..3 {
        assert_eq!(schema(&["--json"]), first);
    }
}
