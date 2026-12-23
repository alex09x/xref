/*
 * XRef — `schema` end to end: serde shapes of a real derive fixture, stripped, in two builds
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
#![allow(clippy::unwrap_used, clippy::expect_used)] // Assertions against the fixture's own source.
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::OnceLock,
};

/// The fixture in two builds, both stripped: `base`, and `next` with one more optional field and
/// one more enum variant.
struct Builds {
    base: PathBuf,
    next: PathBuf,
}

/// A rustc that keeps a format template as an array of `&str` pieces in data (#427): the
/// project's minimum supported version, which CI installs.
const OLD_RUSTC: &str = "+1.88.0";

fn build(feature: Option<&str>, name: &str) -> PathBuf {
    build_with(None, feature, name)
}

fn build_with(toolchain: Option<&str>, feature: Option<&str>, name: &str) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let target = root.join("target/tests/serde-schema-fixture").join(name);
    let builder = std::env::var("XREF_TEST_RUST_BUILDER").unwrap_or_else(|_| "cargo".to_owned());
    assert!(builder == "cargo" || builder == "mitts", "unknown explicit fixture builder");
    let mut command = Command::new(&builder);
    command.args(toolchain);
    command.args(["build", "--release", "--manifest-path", "tests/fixtures/serde_schema/Cargo.toml", "--target-dir"]);
    command.arg(&target).current_dir(&root);
    if let Some(feature) = feature {
        command.args(["--features", feature]);
    }
    if builder == "mitts" {
        command.arg("--native");
    } else {
        command.args(["--locked", "--offline"]);
    }
    let built = command.output().expect("spawn the explicit Rust fixture builder");
    assert!(built.status.success(), "{command:?}: {}", String::from_utf8_lossy(&built.stderr));
    let stripped =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("serde-schema-{name}-{}", std::process::id()));
    let mut strip = Command::new("objcopy");
    strip
        .args(["--strip-all", "--keep-section=.eh_frame"])
        .arg(target.join("release/serde_schema_fixture"))
        .arg(&stripped);
    let done = strip.output().expect("spawn objcopy");
    assert!(done.status.success(), "{strip:?}: {}", String::from_utf8_lossy(&done.stderr));
    stripped
}

fn builds() -> &'static Builds {
    static BUILDS: OnceLock<Builds> = OnceLock::new();
    BUILDS.get_or_init(|| Builds { base: build(None, "base"), next: build(Some("next"), "next") })
}

/// The `base` fixture built by [`OLD_RUSTC`].
fn old_build() -> &'static PathBuf {
    static OLD: OnceLock<PathBuf> = OnceLock::new();
    OLD.get_or_init(|| build_with(Some(OLD_RUSTC), None, "old-rustc"))
}

fn xref(bin: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(bin).args(args).output().expect("spawn xref")
}

fn text(bin: &Path, args: &[&str]) -> String {
    let output = xref(bin, args);
    assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap()
}

fn json(bin: &Path, args: &[&str]) -> Value {
    serde_json::from_str(&text(bin, args)).unwrap()
}

/// The type named `name` in a `schema --json` report.
fn named<'a>(report: &'a Value, name: &str) -> &'a Value {
    let types = report["types"].as_array().unwrap();
    types.iter().find(|found| found["name"] == name).unwrap_or_else(|| panic!("no type {name} in {report:#}"))
}

/// `(name, in_sequence, in_map, skipped_on_serialize)` of every field, in order.
fn fields(found: &Value) -> Vec<(String, String, String, Option<bool>)> {
    let text = |value: &Value| value.as_str().unwrap_or("-").to_owned();
    found["fields"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .map(|(at, field)| {
            assert_eq!(field["index"], at, "{found:#}");
            (
                text(&field["name"]),
                text(&field["in_sequence"]),
                text(&field["in_map"]),
                field["skipped_on_serialize"].as_bool(),
            )
        })
        .collect()
}

fn row(name: &str, sequence: &str, map: &str, skipped: Option<bool>) -> (String, String, String, Option<bool>) {
    (name.to_owned(), sequence.to_owned(), map.to_owned(), skipped)
}

/// `(index, wire name, payload kind, payload size)` of every variant, in order.
fn variants(found: &Value) -> Vec<(Option<u64>, String, String, Option<u64>)> {
    found["variants"]
        .as_array()
        .unwrap()
        .iter()
        .map(|variant| {
            let payload = &variant["payload"];
            let size = payload["fields"].as_u64().or_else(|| payload["elements"].as_u64());
            let name = variant["name"].as_str().or_else(|| variant["ident"].as_str()).unwrap_or("-");
            (variant["index"].as_u64(), name.to_owned(), payload["kind"].as_str().unwrap().to_owned(), size)
        })
        .collect()
}

#[test]
fn schema_structs_match_the_fixture_source() {
    let report = json(&builds().base, &["schema", "--json"]);
    assert_eq!(report["schema_version"], 1);
    assert_eq!(
        fields(named(&report, "Optionals")),
        [
            row("firstItem", "required", "required", Some(false)),
            row("maybePlain", "required", "optional", Some(false)),
            row("maybeDefault", "optional", "optional", Some(false)),
            row("nickName", "optional", "optional", Some(true)),
            row("counter", "optional", "optional", Some(false)),
            row("explicit", "required", "required", Some(false)),
        ]
    );
    assert_eq!(
        fields(named(&report, "Strict")),
        [
            row("left", "required", "required", Some(false)),
            row("right", "required", "required", Some(false)),
            row("tags", "optional", "optional", Some(true)),
        ]
    );
    assert_eq!(named(&report, "Strict")["order"], "fields_array");
    let plain: Vec<String> = fields(named(&report, "Plain")).into_iter().map(|field| field.0).collect();
    assert_eq!(plain, ["alpha", "beta", "gamma", "delta"]);
    let outer = fields(named(&report, "Outer"));
    assert_eq!(
        outer.iter().map(|field| field.0.as_str()).collect::<Vec<_>>(),
        ["id", "inner", "items", "wrapped", "choice"]
    );
    assert!(outer.iter().all(|field| field.1 == "required" && field.2 == "required"), "{outer:?}");
    let pair = named(&report, "Pair");
    assert_eq!(pair["kind"], "tuple_struct");
    assert_eq!(fields(pair), [row("-", "required", "unknown", None), row("-", "required", "unknown", None)]);
    assert_eq!(
        fields(named(&report, "External::AppendSegment2")),
        [
            row("ends", "required", "required", Some(false)),
            row("maxLen", "required", "required", Some(false)),
            row("nickName", "optional", "optional", Some(true)),
        ]
    );
    for found in report["types"].as_array().unwrap() {
        assert!(matches!(found["confidence"].as_str(), Some("derived" | "inferred")), "{found:#}");
    }
}

/// `Tail` ends with a key written under a test, and a flattened enum follows it: the way around
/// the write goes through the jump table of the enum's serializer before it returns.
#[test]
fn schema_tells_a_skipped_last_key_before_a_flattened_enum() {
    let report = json(&builds().base, &["schema", "--json"]);
    let tail: Vec<(String, String, Option<bool>)> =
        fields(named(&report, "Tail")).into_iter().map(|(name, _, map, skipped)| (name, map, skipped)).collect();
    let field = |name: &str, map: &str, skipped: bool| (name.to_owned(), map.to_owned(), Some(skipped));
    assert_eq!(
        tail,
        [field("name", "required", false), field("extras", "optional", true), field("marker", "optional", true)]
    );
}

/// `Logged` goes to a writer that can fail: every write of a key has an error exit after it, and
/// none of them is a way around the last field.
#[test]
fn schema_tells_a_skipped_last_key_of_a_writer_that_can_fail() {
    let report = json(&builds().base, &["schema", "--json"]);
    let logged: Vec<(String, Option<bool>)> =
        fields(named(&report, "Logged")).into_iter().map(|(name, _, _, skipped)| (name, skipped)).collect();
    let field = |name: &str, skipped: bool| (name.to_owned(), Some(skipped));
    assert_eq!(logged, [field("id", false), field("label", false), field("trace", true)]);
}

#[test]
fn schema_enums_match_the_fixture_source() {
    let report = json(&builds().base, &["schema", "--json"]);
    let unit = |index: u64, name: &str| (Some(index), name.to_owned(), "unit_or_newtype".to_owned(), None);
    let external = named(&report, "External");
    assert_eq!(external["tagging"]["mode"], "external");
    assert_eq!(
        variants(external),
        [
            unit(0, "idle"),
            unit(1, "setLimit"),
            (Some(2), "movePair".to_owned(), "tuple".to_owned(), Some(2)),
            (Some(3), "appendSegment".to_owned(), "struct".to_owned(), Some(2)),
            (Some(4), "appendSegment2".to_owned(), "struct".to_owned(), Some(3)),
            unit(5, "halt"),
        ]
    );
    let internal = named(&report, "Internal");
    assert_eq!(internal["tagging"], serde_json::json!({ "mode": "internal", "tag": "type" }));
    assert_eq!(
        variants(internal),
        [
            (Some(0), "Open".to_owned(), "struct".to_owned(), Some(1)),
            (Some(1), "Close".to_owned(), "struct".to_owned(), Some(1)),
            unit(2, "Flush"),
        ]
    );
    let adjacent = named(&report, "Adjacent");
    assert_eq!(adjacent["tagging"]["mode"], "adjacent");
    let names: Vec<String> = variants(adjacent).into_iter().map(|variant| variant.1).collect();
    assert_eq!(names, ["Count", "Named", "Empty"]);
    assert_eq!(named(&report, "Untagged")["tagging"]["mode"], "untagged");
}

/// `Routed` has only unit and newtype variants: the binary holds its name in the tagging text
/// alone, and its variant names in a list that names no enum. The match in its deserializer
/// ties the two together and names what each variant carries.
#[test]
fn schema_names_what_each_newtype_variant_carries() {
    let report = json(&builds().base, &["schema", "--json"]);
    let routed = named(&report, "Routed");
    assert_eq!(routed["tagging"], serde_json::json!({ "mode": "internal", "tag": "type" }));
    assert_eq!(routed["confidence"], "inferred");
    let shown = |found: &Value| -> Vec<(u64, String, Vec<String>)> {
        let variants = found["variants"].as_array().unwrap().iter();
        variants
            .map(|variant| {
                let reads = variant["reads"].as_array().map_or_else(Vec::new, |reads| {
                    reads.iter().map(|name| name.as_str().unwrap().to_owned()).collect()
                });
                (variant["index"].as_u64().unwrap(), variant["name"].as_str().unwrap().to_owned(), reads)
            })
            .collect()
    };
    let entry = |index: u64, name: &str, reads: &[&str]| {
        (index, name.to_owned(), reads.iter().map(|read| (*read).to_owned()).collect::<Vec<_>>())
    };
    // `Mirror` has as many variants and no name in the binary at all. Its list stays on its own,
    // and the match above the reader of its variant's name names what each variant carries.
    let types = report["types"].as_array().unwrap();
    let mirror = types.iter().find(|found| found["name"].as_str().unwrap().starts_with("{Noop|")).unwrap();
    assert_eq!(
        shown(mirror),
        [
            entry(0, "Noop", &[]),
            entry(1, "Cancel", &["Cancel"]),
            entry(2, "Transfer", &["Transfer"]),
            entry(3, "Grant", &["Grant"]),
            entry(4, "PlainData", &["Plain"]),
            entry(5, "StrictData", &["Strict"]),
            entry(6, "Stop", &[]),
        ]
    );
    let note = routed["notes"][0].as_str().unwrap();
    assert!(note.contains("the one its deserializer reads, of the 2 lists that long"), "{routed:#}");
    assert_eq!(
        shown(routed),
        [
            entry(0, "noop", &[]),
            entry(1, "cancel", &["Cancel"]),
            entry(2, "transfer", &["Transfer"]),
            entry(3, "grant", &["Grant"]),
            entry(4, "plainData", &["Plain"]),
            entry(5, "strictData", &["Strict"]),
            entry(6, "stop", &[]),
        ]
    );
    let evidence = routed["evidence"].as_array().unwrap();
    assert!(evidence.iter().any(|evidence| evidence["what"] == "variant match"), "{routed:#}");
    // The list of names is shown once, under the enum that owns it.
    let names: Vec<&str> =
        report["types"].as_array().unwrap().iter().map(|found| found["name"].as_str().unwrap()).collect();
    assert!(!names.iter().any(|name| name.starts_with("{noop")), "{names:?}");
    // One name is too little to know a serializer by: the function that writes `order` writes the
    // keys of every other variant too. Three names in declaration order are enough.
    assert_eq!(fields(named(&report, "Cancel")), [row("order", "required", "required", None)]);
    assert_eq!(named(&report, "Cancel")["confidence"], "derived");
    assert_eq!(
        fields(named(&report, "Transfer")),
        [
            row("to", "required", "required", Some(false)),
            row("amount", "required", "required", Some(false)),
            row("memo", "optional", "optional", Some(false)),
        ]
    );

    let tree = text(&builds().base, &["schema", "Routed"]);
    assert!(tree.contains("\n   2  transfer    newtype of Transfer\n"), "{tree}");
    assert!(tree.contains("\n  struct Transfer  3 fields"), "{tree}");
    let variant = text(&builds().base, &["schema", "transfer"]);
    assert!(variant.starts_with("root: variant \"transfer\" of enum Routed\nstruct Transfer  3 fields"), "{variant}");
}

/// `Deploy` carries std types in its newtype variants, which only serde's own visitors tell, and
/// its one serializer writes the struct variants of one and two fields after each variant's name.
#[test]
fn schema_tells_std_payloads_and_the_writer_of_short_struct_variants() {
    let report = json(&builds().base, &["schema", "--json"]);
    let deploy = named(&report, "Deploy");
    let expects = |name: &str| -> Vec<String> {
        let variants = deploy["variants"].as_array().unwrap();
        let variant = variants.iter().find(|variant| variant["name"] == name).unwrap();
        let texts = variant["expects"].as_array().into_iter().flatten();
        texts.map(|expect| expect["text"].as_str().unwrap().to_owned()).collect()
    };
    let shapes: [(&str, &[&str]); 3] = [
        ("setRates", &["a sequence", "a tuple of size 2", "a string"]),
        ("setCaps", &["a sequence", "a tuple of size 2", "u64"]),
        // serde_json reads a map's keys without a visitor that checks their type.
        ("setFlags", &["a map", "a boolean"]),
    ];
    for (name, wanted) in shapes {
        let found = expects(name);
        assert!(wanted.iter().all(|text| found.iter().any(|seen| seen == text)), "{name}: {found:?}\n{deploy:#}");
    }
    assert_eq!(fields(named(&report, "Deploy::SetOwner")), [row("owner", "required", "required", Some(false))]);
    assert_eq!(
        fields(named(&report, "Deploy::SetFee")),
        [row("fee", "required", "required", Some(false)), row("note", "optional", "optional", Some(true))]
    );
    assert_eq!(
        fields(named(&report, "Deploy::Register")),
        [row("label", "required", "required", Some(false)), row("decimals", "required", "required", Some(false))]
    );
    let tree = text(&builds().base, &["schema", "Deploy"]);
    let line = tree.lines().find(|line| line.starts_with("   0  setRates  ")).unwrap_or_else(|| panic!("{tree}"));
    assert!(line.contains("unit or newtype; its arm expects ") && line.contains("a sequence"), "{tree}");
}

/// `Vote` renames every variant to a short key (#424): the key list looks like no Rust name, and
/// the arm of the match that calls a variant's visitor tells which key builds it.
#[test]
fn schema_links_short_wire_keys_to_the_variants_their_arms_build() {
    let tree = text(&builds().base, &["schema", "Vote"]);
    assert!(tree.starts_with("root: enum Vote\nenum Vote  9 variants  externally tagged"), "{tree}");
    let rows: Vec<(&str, &str, Option<&str>)> = tree
        .lines()
        .skip(2)
        .take(9)
        .map(|line| {
            let mut words = line.split_whitespace();
            let (index, key) = (words.next().unwrap(), words.next().unwrap());
            (index, key, line.split_whitespace().find(|word| word.starts_with("Vote::")))
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("0", "a", None),
            ("1", "b", Some("Vote::Freeze")),
            ("2", "c", None),
            ("3", "d", Some("Vote::MoveStake")),
            ("4", "e", Some("Vote::SetFee")),
            ("5", "f", None),
            ("6", "g", Some("Vote::Rotate")),
            ("7", "hh", Some("Vote::Retire")),
            ("8", "iii", None),
        ],
        "{tree}"
    );
    assert!(tree.contains("whose match calls its variants' visitors"), "{tree}");
    assert!(!tree.contains("enum {a|b|c|"), "the key list is no enum of its own:\n{tree}");
    let report = json(&builds().base, &["schema", "--json"]);
    let variants = named(&report, "Vote")["variants"].as_array().unwrap();
    let freeze = variants.iter().find(|variant| variant["name"] == "b").unwrap();
    assert_eq!((&freeze["index"], &freeze["ident"]), (&Value::from(1), &Value::from("Freeze")), "{freeze:#}");
}

/// #427: an older rustc keeps format templates as arrays of pieces and serde's `missing field`
/// and `unknown variant` reports out of line. The same source then still gives the variant lists
/// and the field names, and no field is said to take a default that the current build says is
/// required: what the older build cannot tell is `unknown`.
#[test]
fn schema_reads_a_build_of_an_older_rustc_without_wrong_presence() {
    let (old, new) = (json(old_build(), &["schema", "--json"]), json(&builds().base, &["schema", "--json"]));
    let names = |found: &Value| fields(found).into_iter().map(|field| field.0).collect::<Vec<_>>();
    assert_eq!(names(named(&old, "Plain")), ["alpha", "beta", "gamma", "delta"], "{old:#}");
    assert_eq!(names(named(&old, "Strict")), ["left", "right", "tags"], "{old:#}");
    let routed: Vec<String> = variants(named(&old, "Routed")).into_iter().map(|variant| variant.1).collect();
    assert_eq!(routed, ["noop", "cancel", "transfer", "grant", "plainData", "strictData", "stop"]);
    let vote = named(&old, "Vote")["variants"].as_array().unwrap();
    assert!(vote.iter().any(|variant| variant["name"] == "b" && variant["ident"] == "Freeze"), "{old:#}");
    let types = old["types"].as_array().unwrap();
    for found in types.iter().filter(|found| found["fields"].is_array()) {
        let name = found["name"].as_str().unwrap();
        let Some(current) = new["types"].as_array().unwrap().iter().find(|other| other["name"] == name) else {
            continue;
        };
        for (mine, theirs) in fields(found).iter().zip(fields(current)) {
            if mine.0 != theirs.0 {
                continue;
            }
            for (key, (said, known)) in [("sequence", (&mine.1, &theirs.1)), ("map", (&mine.2, &theirs.2))] {
                assert!(
                    said == known || said == "unknown",
                    "{name}.{} {key}: {said} where the current build has {known}",
                    mine.0
                );
            }
        }
    }
}

#[test]
fn schema_prints_the_tree_under_a_root_and_resolves_wire_names() {
    let tree = text(&builds().base, &["schema", "Outer"]);
    let at = |needle: &str| tree.find(needle).unwrap_or_else(|| panic!("{needle:?} is not in:\n{tree}"));
    assert!(tree.starts_with("root: struct Outer\nstruct Outer  5 fields"), "{tree}");
    assert!(at("\n  struct Plain  4 fields") > at("struct Outer"), "{tree}");
    assert!(at("\n  tuple struct Pair  2 fields") > at("struct Outer"), "{tree}");
    assert!(at("\n  enum External  6 variants  externally tagged") > at("struct Outer"), "{tree}");
    assert!(at("\n    struct variant External::AppendSegment2  3 fields") > at("enum External"), "{tree}");
    assert!(!tree.contains("Optionals"), "{tree}");

    let variant = text(&builds().base, &["schema", "appendSegment2"]);
    assert!(variant.starts_with("root: variant \"appendSegment2\" of enum External\n"), "{variant}");
    assert!(
        variant.contains(
            "\n   2  nickName  option<string>  sequence optional  map optional  left out by the serializer under a condition\n"
        ),
        "{variant}"
    );

    let missing = xref(&builds().base, &["schema", "appendSegment9"]);
    assert!(!missing.status.success());
    let error = String::from_utf8_lossy(&missing.stderr);
    assert!(error.contains("no type, variant or field is named \"appendSegment9\""), "{error}");
}

#[test]
fn schema_diff_reports_exactly_the_added_field_and_the_added_variant() {
    let builds = builds();
    let other = builds.next.to_str().unwrap();
    let report = json(&builds.base, &["schema", "--diff", other, "--json"]);
    let changes: Vec<(String, String, String)> = report["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|change| {
            assert!(change["this"].is_null(), "{change:#}");
            let text = |value: &Value| value.as_str().unwrap().to_owned();
            (text(&change["type"]), text(&change["change"]), text(&change["other"]))
        })
        .collect();
    assert_eq!(
        changes,
        [
            (
                "External".to_owned(),
                "variant_added".to_owned(),
                "[6] resume: unit or newtype; its arm expects unit".to_owned()
            ),
            (
                "Optionals".to_owned(),
                "field_added".to_owned(),
                "[6] extra: option<u32>, sequence optional, map optional, always written by the serializer".to_owned()
            ),
        ]
    );
    let printed = text(&builds.base, &["schema", "--diff", other]);
    assert!(
        printed.starts_with(
            "enum External\n  variant added (only in other): [6] resume: unit or newtype; its arm expects unit\n"
        ),
        "{printed}"
    );
    assert!(printed.contains("\n2 changes between this binary"), "{printed}");
    let same = text(&builds.base, &["schema", "--diff", builds.base.to_str().unwrap()]);
    assert!(same.starts_with("0 changes between this binary"), "{same}");
    let rooted = text(&builds.base, &["schema", "Optionals", "--diff", other]);
    assert!(rooted.starts_with("struct Optionals\n  field added (only in other): [6] extra"), "{rooted}");
    assert!(rooted.contains("\n1 change between this binary"), "{rooted}");
    fs::metadata(&builds.next).unwrap();
}

/// `Listing` is only read, by JSON, which keeps no FIELDS array for it, and presence leaves its
/// `Option` and its default each with two places. `serde_json` jumps from each compare of a name
/// straight to the field's code: whatever a compiler makes of that, a name is placed where the
/// source declares it or not at all.
#[test]
fn schema_places_a_name_only_where_the_field_identifier_puts_it() {
    let report = json(&builds().base, &["schema", "--json"]);
    let listing = named(&report, "Listing");
    let presence: Vec<(String, String)> = fields(listing).into_iter().map(|field| (field.1, field.2)).collect();
    assert_eq!(
        presence.iter().map(|(sequence, _)| sequence.as_str()).collect::<Vec<_>>(),
        ["required", "required", "required", "optional"]
    );
    let declared = ["displayName", "quoteToken", "updater", "extension"];
    for (at, field) in fields(listing).into_iter().enumerate() {
        assert!(field.0 == "-" || field.0 == declared[at], "{listing:#}");
    }
    let placed = fields(listing).iter().any(|field| field.0 != "-");
    assert_eq!(listing["order"] == "identifier", placed, "{listing:#}");
}

/// The label of a value, short: `option<u32>`.
fn label(value: &Value) -> String {
    let of: Vec<String> = value["of"].as_array().into_iter().flatten().map(label).collect();
    let kind = value["kind"].as_str().unwrap_or("?");
    match kind {
        "type" => value["name"].as_str().unwrap().to_owned(),
        _ if of.is_empty() => kind.to_owned(),
        _ => format!("{kind}<{}>", of.join(", ")),
    }
}

/// What each field holds (#437), read from JSON and from the buffer serde keeps an internally
/// tagged value in. An older rustc may leave a value unread, and gives no other one.
#[test]
fn schema_values_match_the_fixture_source_in_both_builds() {
    let (old, new) = (json(old_build(), &["schema", "--json"]), json(&builds().base, &["schema", "--json"]));
    let expected: [(&str, &[&str]); 12] = [
        ("Plain", &["u64", "string", "bool", "u32"]),
        ("Optionals", &["u64", "option<u32>", "option<u32>", "option<string>", "u32", "u8"]),
        ("Strict", &["u16", "u16", "seq<string>"]),
        ("Pair", &["u32", "string"]),
        // On the wire a newtype is the value it holds.
        ("Outer", &["u32", "Plain", "seq<Pair>", "u64", "External"]),
        ("External::AppendSegment2", &["Pair", "u64", "option<string>"]),
        ("Internal::Open", &["u64"]),
        ("Transfer", &["string", "u64", "option<string>"]),
        ("Deploy::Register", &["string", "u8"]),
        ("Vote::Rotate", &["string", "string", "u64"]),
        ("Tail", &["string", "seq<string>", "option<string>"]),
        ("Listing", &["string", "u32", "option<string>", "option<Extension>"]),
    ];
    for (name, wanted) in expected {
        let held = |report: &Value| -> Vec<String> {
            named(report, name)["fields"].as_array().unwrap().iter().map(|field| label(&field["value"])).collect()
        };
        assert_eq!(held(&new), wanted, "{name}");
        // Not every type of the source is found in the older build.
        if !old["types"].as_array().unwrap().iter().any(|found| found["name"] == name) {
            continue;
        }
        for (seen, known) in held(&old).iter().zip(wanted) {
            // `seq` alone: what is in the list was not seen.
            assert!(
                seen == known || seen == "?" || known.starts_with(&format!("{seen}<")),
                "{name}: {seen}, not {known}"
            );
        }
    }
}
