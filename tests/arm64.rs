/*
 * XRef — the same source built for x86-64 and arm64 gives the same answers
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! tests/fixtures/arm64/same.rs built for x86-64 Linux, aarch64 Linux and arm64 macOS
//! (generate.py). Addresses differ between the builds; the functions, callers, callees and
//! source lines the commands name must not.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

type Error = Box<dyn std::error::Error>;

const BUILDS: [&str; 3] = ["same.x86_64.elf", "same.aarch64.elf", "same.arm64.macho"];

fn input(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/arm64").join(name)
}

fn xref(file: &Path, args: &[&str]) -> Result<String, Error> {
    let out = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(file).args(args).output()?;
    if !out.status.success() {
        return Err(format!("xref {args:?}: {}", String::from_utf8_lossy(&out.stderr)).into());
    }
    Ok(String::from_utf8(out.stdout)?)
}

fn query(file: &Path, request: &Value) -> Result<Value, Error> {
    let out =
        Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(file).arg("query").arg(request.to_string()).output()?;
    Ok(serde_json::from_slice(&out.stdout)?)
}

fn hex(text: &str) -> Option<u64> {
    u64::from_str_radix(text.strip_prefix("0x")?, 16).ok()
}

/// The fixture's functions by address, named without the `_` Mach-O puts before C names, and
/// the entry point (`_start` or `main`) named `entry`.
fn names(file: &Path) -> Result<BTreeMap<u64, String>, Error> {
    let mut found = BTreeMap::new();
    for line in xref(file, &["sym", ""])?.lines() {
        let Some((address, name)) = line.split_once("  ") else { continue };
        let (Some(address), name) = (hex(address), name.strip_prefix('_').unwrap_or(name)) else { continue };
        let name = match name {
            "start" | "main" => "entry",
            name if name.contains("same_all") => "same_all",
            name => name,
        };
        found.insert(address, name.to_owned());
    }
    Ok(found)
}

fn address(names: &BTreeMap<u64, String>, wanted: &str) -> Result<String, Error> {
    let found = names.iter().find(|(_, name)| *name == wanted).ok_or_else(|| format!("no symbol {wanted}"))?;
    Ok(format!("{:#x}", found.0))
}

/// The functions named after `in` on the lines of one section of the output.
fn functions_in(text: &str, names: &BTreeMap<u64, String>) -> BTreeSet<String> {
    let start = |line: &str| line.split("  in ").nth(1)?.split_whitespace().next().and_then(hex);
    text.lines().filter_map(start).map(|at| names.get(&at).cloned().unwrap_or_else(|| format!("{at:#x}"))).collect()
}

/// Every answer the commands give on one build, with addresses replaced by function names.
fn answers(file: &Path) -> Result<BTreeMap<&'static str, String>, Error> {
    let names = names(file)?;
    let at = |name| address(&names, name);
    let mut out = BTreeMap::new();
    out.insert("refs", format!("{:?}", functions_in(&xref(file, &["refs", "XREF_ARM64_SEED"])?, &names)));
    let callers = xref(file, &["callers", &at("same_target")?])?;
    out.insert("callers", format!("{:?}", functions_in(&callers, &names)));
    let taken = xref(file, &["callers", &at("same_caller_a")?])?;
    let (branches, address_taken) = taken.split_once("address taken").ok_or("no address-taken section")?;
    let slots = branches.lines().filter(|line| line.starts_with("slot ")).count();
    out.insert(
        "taken",
        format!("{:?} {slots} {:?}", functions_in(branches, &names), functions_in(address_taken, &names)),
    );
    let calls = xref(file, &["calls", &at("same_all")?])?;
    let reached: BTreeSet<String> = calls
        .lines()
        .filter_map(|line| line.split_whitespace().nth(2).and_then(hex))
        .filter_map(|target| names.get(&target).cloned())
        .collect();
    out.insert("calls", format!("{reached:?}"));
    let asm = xref(file, &["asm", &at("same_caller_a")?])?;
    let notes: Vec<String> = (asm.lines().filter_map(|line| line.split(" ; ").nth(1)))
        // An x86-64 note names the function after its address: the address is the first word.
        .map(|note| {
            let address = note.split_whitespace().next().unwrap_or(note);
            hex(address).and_then(|at| names.get(&at).cloned()).unwrap_or_else(|| note.to_owned())
        })
        .collect();
    out.insert("asm", format!("{notes:?}"));
    for function in ["same_index", "same_checked"] {
        let lines: BTreeSet<String> = (xref(file, &["src", &at(function)?])?.lines())
            .filter_map(|line| line.split("  ").nth(1).filter(|place| place.contains("same.rs")).map(str::to_owned))
            .collect();
        out.insert(function, format!("{lines:?}"));
    }
    let places = xref(file, &["where", "same.rs"])?;
    let starts = places.lines().filter_map(|line| line.split("..").next().and_then(hex));
    out.insert("where", format!("{:?}", starts.filter_map(|at| names.get(&at)).collect::<BTreeSet<_>>()));
    out.insert("files", xref(file, &["files", "same.rs"])?);
    Ok(out)
}

#[test]
fn the_same_source_answers_the_same_on_x86_64_and_arm64() -> Result<(), Error> {
    let x86 = answers(&input(BUILDS[0]))?;
    assert_eq!(x86["refs"], r#"{"same_seed"}"#);
    assert_eq!(x86["callers"], r#"{"same_caller_a", "same_caller_b"}"#);
    assert_eq!(x86["taken"], r#"{"same_all"} 1 {"same_dispatch"}"#);
    assert!(x86["calls"].contains("same_caller_a") && x86["calls"].contains("same_dispatch"), "{}", x86["calls"]);
    assert_eq!(x86["asm"], r#"["same_target"]"#);
    assert!(x86["same_index"].contains("same.rs:"), "{}", x86["same_index"]);
    assert_eq!(x86["where"], r#"{"same_checked", "same_index"}"#);
    for build in &BUILDS[1..] {
        assert_eq!(answers(&input(build))?, x86, "{build}");
    }
    Ok(())
}

#[test]
fn queries_read_arm64_code_and_refuse_what_reads_x86_64_only() -> Result<(), Error> {
    for build in &BUILDS[1..] {
        let file = input(build);
        let names = names(&file)?;
        let info = query(&file, &json!({"operation": "info"}))?;
        assert_eq!(info["image"]["architecture"], "aarch64", "{build}");
        let calls = query(&file, &json!({"operation": "calls", "address": address(&names, "same_caller_a")?}))?;
        let target = address(&names, "same_target")?;
        assert!(
            calls["data"]["calls"].as_array().is_some_and(|rows| rows.iter().any(|row| row["target"] == target)),
            "{calls}"
        );
        let asm = query(&file, &json!({"operation": "asm", "address": address(&names, "same_caller_a")?}))?;
        assert!(
            asm["data"]["instructions"].as_array().is_some_and(|rows| rows.iter().all(|row| row["size_bytes"] == 4)),
            "{asm}"
        );
        // Starting with v0.13.0 the API `c` operation answers with the AAPCS64 lifter's text.
        let c = query(&file, &json!({"operation": "c", "address": address(&names, "same_caller_a")?}))?;
        assert_eq!(c["data"]["format"], "pseudo_c", "{c}");
        assert!(c["data"]["text"].as_str().is_some_and(|text| text.contains("same_target(")), "{c}");
        let paths = json!({"operation": "c", "address": target, "only_paths_to": target});
        assert_eq!(query(&file, &paths)?["error"]["code"], "unsupported_architecture", "{build}");
        let refused = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(&file).args(["arm", &target]).output()?;
        assert!(!refused.status.success() && String::from_utf8_lossy(&refused.stderr).contains("x86-64 code only"));
    }
    Ok(())
}

#[test]
fn a_call_through_an_arm64_mach_o_stub_names_its_import() -> Result<(), Error> {
    let file = input(BUILDS[2]);
    let calls = xref(&file, &["calls", &address(&names(&file)?, "same_import")?])?;
    assert!(calls.contains("(getpid)"), "{calls}");
    Ok(())
}

#[test]
fn a_call_through_an_aarch64_plt_entry_names_its_import() -> Result<(), Error> {
    let file = input("plt.aarch64.so");
    let calls = xref(&file, &["calls", &address(&names(&file)?, "plt_caller")?])?;
    assert!(calls.contains("(getpid)"), "{calls}");
    Ok(())
}

#[test]
fn an_arm64_image_is_refused_where_x86_64_code_is_read() -> Result<(), Error> {
    let (x86, arm) = (input(BUILDS[0]), input(BUILDS[1]));
    let arm_path = arm.to_str().ok_or("non-utf8 fixture path")?;
    // The second binary of a comparison, and a live process.
    for args in [vec!["schema", "--diff", arm_path], vec!["live", "maps", "--pid", "1"]] {
        let file = if args[0] == "live" { &arm } else { &x86 };
        let out = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(file).args(&args).output()?;
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success(), "{args:?} succeeded");
        assert!(
            stderr.contains("x86-64 code only")
                || stderr.contains("requires an x86-64 ELF binary")
                || (cfg!(windows) && args[0] == "live" && stderr.contains("unrecognized subcommand"))
                || stderr.contains("unsupported_platform"),
            "{args:?}: {stderr}"
        );
    }
    Ok(())
}

/// #347: `c` and `args` read `AArch64` code under `AAPCS64` and give the bodies and arguments the
/// x86-64 build gives.
#[test]
fn c_and_args_lift_arm64_code_like_the_x86_64_build() -> Result<(), Error> {
    for build in &BUILDS[1..] {
        let file = input(build);
        let names = names(&file)?;
        let caller = xref(&file, &["c", &address(&names, "same_caller_b")?])?;
        assert!(caller.contains("same_target(arg_0 ^ 3) + 2;") && caller.contains("(u64 arg_0)"), "{build}: {caller}");
        let index = xref(&file, &["c", &address(&names, "same_index")?])?;
        assert!(index.contains("if (arg_1 <= 3) {"), "{build}: {index}");
        assert!(index.contains("return *(u32 *)(arg_0 + (arg_1 << 2));"), "{build}: {index}");
        let dispatch = xref(&file, &["c", &address(&names, "same_dispatch")?])?;
        assert!(dispatch.contains("(arg_1);") && !dispatch.contains("x29"), "{build}: {dispatch}");
        let args = xref(&file, &["args", &address(&names, "same_target")?])?;
        assert!(
            args.contains("x0=arg_0 ^ 3") && args.contains("x0=arg_0\n") && args.ends_with("2 call sites\n"),
            "{build}: {args}"
        );
    }
    Ok(())
}
