/*
 * XRef — `route` end to end: from a serde variant name to its dispatchers and handlers
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
#![allow(clippy::unwrap_used, clippy::expect_used)] // Assertions against the fixture's own source.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use object::{Object, ObjectSymbol};
use serde_json::Value;

/// `Action`'s variants in declaration order: wire name and the handler's name.
const ACTION: [(&str, &str); 20] = [
    ("deposit", "on_deposit"),
    ("withdraw", "on_withdraw"),
    ("transfer", "on_transfer"),
    ("freeze", "on_freeze"),
    ("unfreeze", "on_unfreeze"),
    ("close", "on_close"),
    ("open", "on_open"),
    ("rename", "on_rename"),
    ("setLimit", "on_set_limit"),
    ("clearLimit", "on_clear_limit"),
    ("addTag", "on_add_tag"),
    ("removeTag", "on_remove_tag"),
    ("audit", "on_audit"),
    ("snapshot", "on_snapshot"),
    ("restore", "on_restore"),
    ("pause", "on_pause"),
    ("resume", "on_resume"),
    ("charge", "on_charge"),
    ("refund", "on_refund"),
    ("ping", "on_ping"),
];
/// The two names `Admin` shares, with their index in `Admin` and its handler.
const SHARED: [(&str, usize, &str); 2] = [("freeze", 2, "admin_freeze"), ("audit", 3, "admin_audit")];
/// The two ledgers `dispatch` is instantiated for.
const LEDGERS: [&str; 2] = ["Book", "Tally"];

struct Fixture {
    stripped: PathBuf,
    /// `(name, address)` of every defined function symbol of the unstripped build (v0 mangling).
    symbols: Vec<(String, u64)>,
}

/// A v0 identifier: its length, then its text.
fn ident(name: &str) -> String {
    format!("{}{name}", name.len())
}

impl Fixture {
    /// The address of the symbol holding every one of `parts`; exactly one must.
    fn address(&self, parts: &[&str]) -> u64 {
        let mut found: Vec<u64> =
            self.symbols.iter().filter(|(n, _)| parts.iter().all(|p| n.contains(p))).map(|(_, a)| *a).collect();
        found.sort_unstable();
        found.dedup();
        assert_eq!(found.len(), 1, "symbols holding {parts:?}: {found:x?} (is the fixture built with v0 mangling?)");
        found[0]
    }

    /// The instantiation of the generic `function` for `ledger`.
    fn instance(&self, function: &str, ledger: &str) -> u64 {
        self.address(&[&ident(function), &ident(ledger)])
    }
}

fn build() -> Fixture {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let target = root.join("target/tests/route-fixture");
    let builder = std::env::var("XREF_TEST_RUST_BUILDER").unwrap_or_else(|_| "cargo".to_owned());
    assert!(builder == "cargo" || builder == "mitts", "unknown explicit fixture builder");
    let mut command = Command::new(&builder);
    command.args(["build", "--release", "--manifest-path", "tests/fixtures/route/Cargo.toml", "--target-dir"]);
    command.arg(&target).current_dir(&root).env("RUSTFLAGS", "-Csymbol-mangling-version=v0");
    if builder == "mitts" {
        command.arg("--native");
    } else {
        command.args(["--locked", "--offline"]);
    }
    let built = command.output().expect("spawn the explicit Rust fixture builder");
    assert!(built.status.success(), "{command:?}: {}", String::from_utf8_lossy(&built.stderr));
    let unstripped = target.join("release/route_fixture");
    let stripped = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("route-{}", std::process::id()));
    let mut strip = Command::new("objcopy");
    strip.args(["--strip-all", "--keep-section=.eh_frame"]).arg(&unstripped).arg(&stripped);
    let done = strip.output().expect("spawn objcopy");
    assert!(done.status.success(), "{strip:?}: {}", String::from_utf8_lossy(&done.stderr));
    let bytes = fs::read(&unstripped).unwrap();
    let file = object::File::parse(bytes.as_slice()).unwrap();
    let symbols = file
        .symbols()
        .filter(|s| s.size() > 0 && s.address() > 0)
        .filter_map(|s| Some((s.name().ok()?.to_owned(), s.address())))
        .collect();
    Fixture { stripped, symbols }
}

fn fixture() -> &'static Fixture {
    static FIXTURE: OnceLock<Fixture> = OnceLock::new();
    FIXTURE.get_or_init(build)
}

fn route(bin: &Path, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(bin).arg("route").args(args).output().unwrap();
    assert!(output.status.success(), "route {args:?}: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap()
}

fn json(name: &str, extra: &[&str]) -> Value {
    let mut args = vec![name, "--json"];
    args.extend_from_slice(extra);
    serde_json::from_str(&route(&fixture().stripped, &args)).unwrap()
}

fn address(value: &Value) -> u64 {
    u64::from_str_radix(value.as_str().unwrap().trim_start_matches("0x"), 16).unwrap()
}

/// The handlers listed under the table of `function` in `found`, as a row of its own or as a copy
/// under the row of another instantiation; `None` when it is not listed.
fn handlers_under(found: &Value, function: u64) -> Option<Vec<u64>> {
    let tables = found["tables"].as_array().unwrap();
    if let Some(row) = tables.iter().find(|t| address(&t["function"]) == function) {
        return Some(row["handlers"].as_array().unwrap().iter().map(|h| address(&h["address"])).collect());
    }
    let copies = tables.iter().flat_map(|t| t["copies"].as_array().unwrap());
    let copy = copies.into_iter().find(|c| address(&c["function"]) == function)?;
    Some(copy["handlers"].as_array().unwrap().iter().map(address).collect())
}

/// The rows of `found` tied to it in the way `tied_by`, as `(confidence, distinct_handlers)`.
fn tiers(found: &Value, tied_by: &str) -> Vec<(String, u64)> {
    let tables = found["tables"].as_array().unwrap().iter().filter(|t| t["tied_by"] == tied_by);
    tables.map(|t| (t["confidence"].as_str().unwrap().to_owned(), t["distinct_handlers"].as_u64().unwrap())).collect()
}

/// Both instantiations of `dispatch` are listed under `found`, each with its own handler of `handler`.
fn assert_dispatchers(found: &Value, handler: &str, report: &Value) {
    let fixture = fixture();
    for ledger in LEDGERS {
        let dispatcher = fixture.instance("dispatch", ledger);
        let listed = handlers_under(found, dispatcher)
            .unwrap_or_else(|| panic!("dispatch<{ledger}> {dispatcher:#x} not listed: {report:#}"));
        let expected = fixture.instance(handler, ledger);
        assert!(listed.contains(&expected), "dispatch<{ledger}>: {handler} {expected:#x} not in {listed:x?}");
    }
}

#[test]
fn route_e2e_each_action_only_name_reaches_its_handler_in_both_dispatchers() {
    for (index, (name, handler)) in ACTION.iter().enumerate() {
        if SHARED.iter().any(|(shared, ..)| shared == name) {
            continue;
        }
        let report = json(name, &[]);
        let enums = report["enums"].as_array().unwrap();
        assert_eq!(enums.len(), 1, "{name}: {report:#}");
        assert_eq!(report["ambiguous"], false, "{name}");
        assert_eq!(enums[0]["variants"], 20, "{name}");
        assert_eq!(enums[0]["index"], index, "{name}");
        assert_dispatchers(&enums[0], handler, &report);
    }
}

#[test]
fn route_e2e_a_dispatcher_is_tied_by_the_niche_tag_of_the_enum_and_its_copy_goes_under_it() {
    let fixture = fixture();
    let report = json("refund", &[]);
    let action = &report["enums"][0];
    // `Action` keeps its tag in a niche, and its `Serialize` reads it the way `dispatch` does.
    let writers = action["writers"].as_array().unwrap();
    assert!(writers.iter().any(|w| w["tag"].as_str().unwrap().contains("dataful index 17")), "{report:#}");
    let dispatchers: Vec<u64> = LEDGERS.iter().map(|ledger| fixture.instance("dispatch", ledger)).collect();
    let tables = action["tables"].as_array().unwrap();
    let rows: Vec<&Value> = tables.iter().filter(|t| dispatchers.contains(&address(&t["function"]))).collect();
    assert!(!rows.is_empty(), "{report:#}");
    for row in &rows {
        assert_eq!(row["tied_by"], "niche tag", "{report:#}");
        assert_eq!(row["confidence"], "high", "{report:#}");
        assert_eq!(row["distinct_handlers"], 20, "{report:#}");
        assert!(row["confidence_reason"].is_null());
    }
    // Each instantiation is listed once: as a row, or as a copy under the row of the other.
    let copies: Vec<u64> =
        rows.iter().flat_map(|row| row["copies"].as_array().unwrap()).map(|copy| address(&copy["function"])).collect();
    let mut listed: Vec<u64> = rows.iter().map(|row| address(&row["function"])).chain(copies).collect();
    listed.sort_unstable();
    let mut expected = dispatchers;
    expected.sort_unstable();
    assert_eq!(listed, expected, "{report:#}");
    // No table of the fixture reads the tag of `Action` another way and is still listed as its own.
    assert_eq!(tiers(action, "plain tag"), Vec::new(), "{report:#}");
}

#[test]
fn route_e2e_an_enum_with_a_plain_tag_is_never_rated_high() {
    let report = json("rotate", &[]);
    let enums = report["enums"].as_array().unwrap();
    assert_eq!(enums.len(), 1, "{report:#}");
    let admin = &enums[0];
    assert_eq!(admin["variants"], 6, "{report:#}");
    assert_eq!(admin["index"], 4, "{report:#}");
    let dispatcher = fixture().address(&[&ident("admin_dispatch")]);
    let row = admin["tables"].as_array().unwrap().iter().find(|t| address(&t["function"]) == dispatcher);
    let row = row.unwrap_or_else(|| panic!("admin_dispatch not listed: {report:#}"));
    assert_eq!(row["confidence"], "medium", "{report:#}");
    assert!(row["tied_by"] == "plain tag" || row["tied_by"] == "arm count", "{report:#}");
    assert!(row["confidence_reason"].is_string());
    assert!(admin["tables"].as_array().unwrap().iter().all(|t| t["confidence"] != "high"), "{report:#}");
}

#[test]
fn route_e2e_shared_names_report_both_enums_as_ambiguous() {
    let fixture = fixture();
    for (name, admin_index, admin_handler) in SHARED {
        let text = route(&fixture.stripped, &[name]);
        assert!(text.lines().last().unwrap().ends_with("ambiguous"), "{text}");
        let report = json(name, &[]);
        assert_eq!(report["ambiguous"], true);
        let enums = report["enums"].as_array().unwrap();
        assert_eq!(enums.len(), 2, "{report:#}");
        let action = enums.iter().find(|e| e["variants"] == 20).unwrap();
        let action_index = ACTION.iter().position(|(n, _)| *n == name).unwrap();
        assert_eq!(action["index"], action_index);
        assert_dispatchers(action, ACTION[action_index].1, &report);
        let admin = enums.iter().find(|e| e["variants"] == 6).unwrap();
        assert_eq!(admin["index"], admin_index);
        let dispatcher = fixture.address(&[&ident("admin_dispatch")]);
        let listed =
            handlers_under(admin, dispatcher).unwrap_or_else(|| panic!("admin_dispatch not listed: {report:#}"));
        assert!(listed.contains(&fixture.address(&[&ident(admin_handler)])), "{listed:x?}");
    }
}

#[test]
fn route_e2e_a_text_that_is_no_variant_is_not_placed() {
    // `on_transfer` is the text of a panic message, referenced from code but no variant name.
    let report = json("on_transfer", &[]);
    assert_eq!(report["enums"].as_array().map(Vec::len), Some(0), "{report:#}");
    assert!(report["string_references"].as_u64().unwrap() > 0, "{report:#}");
    let text = route(&fixture().stripped, &["on_transfer"]);
    assert!(text.contains("not placed in an enum") && text.contains("code references"), "{text}");
    let absent = json("noSuchVariant", &[]);
    assert_eq!(absent["string_references"], 0);
    assert_eq!(absent["enums"].as_array().map(Vec::len), Some(0));
}

#[test]
fn route_e2e_json_carries_the_rows_of_the_text() {
    let fixture = fixture();
    let text = route(&fixture.stripped, &["refund"]);
    let report = json("refund", &[]);
    assert_eq!(report["schema_version"], 1);
    let found = &report["enums"][0];
    assert!(
        text.contains(&format!("enum {}  20 variants  \"refund\" index 18", found["label"].as_str().unwrap())),
        "{text}"
    );
    for table in found["tables"].as_array().unwrap() {
        let line = format!("  table {} in {}", table["table"].as_str().unwrap(), table["function"].as_str().unwrap());
        assert!(text.contains(&line), "{line} missing from\n{text}");
        for handler in table["handlers"].as_array().unwrap() {
            assert!(text.contains(&format!("    handler {}", handler["address"].as_str().unwrap())), "{text}");
        }
        for copy in table["copies"].as_array().unwrap() {
            let line =
                format!("    copy {}  table {}", copy["function"].as_str().unwrap(), copy["table"].as_str().unwrap());
            assert!(text.contains(&line), "{line} missing from\n{text}");
        }
    }
    for writer in found["writers"].as_array().unwrap() {
        assert!(text.contains(&format!("  writer {}", writer["function"].as_str().unwrap())), "{text}");
    }
    let listed = found["tables"].as_array().unwrap().len();
    assert!(text.lines().last().unwrap().starts_with(&format!("1 enums; {listed} tables listed")), "{text}");
}

#[test]
fn route_e2e_depth_two_lists_the_callee_of_a_handler() {
    let fixture = fixture();
    let report = json("transfer", &["--depth", "2"]);
    let fee = fixture.address(&[&ident("transfer_fee")]);
    let found = &report["enums"][0];
    // The instantiation with a row of its own; the other one is a row too or a copy under it.
    let mut expanded = 0;
    for ledger in LEDGERS {
        let dispatcher = fixture.instance("dispatch", ledger);
        let handler = fixture.instance("on_transfer", ledger);
        let Some(table) = found["tables"].as_array().unwrap().iter().find(|t| address(&t["function"]) == dispatcher)
        else {
            continue;
        };
        let row = table["handlers"].as_array().unwrap().iter().find(|h| address(&h["address"]) == handler).unwrap();
        let callees: Vec<u64> = row["callees"].as_array().unwrap().iter().map(|c| address(&c["address"])).collect();
        assert!(callees.contains(&fee), "on_transfer<{ledger}> callees {callees:x?}, transfer_fee {fee:#x}");
        expanded += 1;
    }
    assert!(expanded > 0, "no instantiation of dispatch has a row of its own: {report:#}");
    let shallow = json("transfer", &[]);
    let tables = shallow["enums"][0]["tables"].as_array().unwrap();
    assert!(
        tables
            .iter()
            .flat_map(|t| t["handlers"].as_array().unwrap())
            .all(|h| h["callees"].as_array().unwrap().is_empty())
    );
}
