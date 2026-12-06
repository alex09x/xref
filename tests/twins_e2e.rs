/*
 * XRef — End-to-end test of `xref twins` on a compiled Rust fixture
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use std::collections::BTreeSet;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use object::{Object, ObjectSymbol};

struct Fixture {
    stripped: PathBuf,
    /// The three instantiations of `summarize`.
    twins: Vec<u64>,
    decoys: Vec<(String, u64)>,
    tiny: u64,
    /// The two instantiations of `measure`, the smaller first.
    measure: Vec<u64>,
}

fn build() -> Result<Fixture, String> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("twins-e2e-{}", std::process::id()));
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let unstripped = dir.join("twins");
    let stripped = dir.join("twins-stripped");
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_owned());
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/twins.rs");
    let compile = Command::new(rustc)
        .args(["--edition", "2021", "-C", "opt-level=2", "-C", "debuginfo=0"])
        .arg(&src)
        .arg("-o")
        .arg(&unstripped)
        .output()
        .map_err(|e| e.to_string())?;
    if !compile.status.success() {
        return Err(format!("rustc failed: {}", String::from_utf8_lossy(&compile.stderr)));
    }
    let strip = Command::new("objcopy")
        .args(["--strip-all", "--keep-section=.eh_frame"])
        .arg(&unstripped)
        .arg(&stripped)
        .output()
        .map_err(|e| e.to_string())?;
    if !strip.status.success() {
        return Err(format!("objcopy failed: {}", String::from_utf8_lossy(&strip.stderr)));
    }
    let bytes = fs::read(&unstripped).map_err(|e| e.to_string())?;
    let file = object::File::parse(bytes.as_slice()).map_err(|e| e.to_string())?;
    let named = |part: &str| -> Vec<u64> {
        let mut v: Vec<u64> = file
            .symbols()
            .filter(|s| s.name().is_ok_and(|n| n.contains(part)) && s.size() > 0)
            .map(|s| s.address())
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    };
    let twins = named("5twins9summarize");
    if twins.len() != 3 {
        return Err(format!("expected 3 instantiations of summarize, found {twins:x?}"));
    }
    let mut decoys = Vec::new();
    for name in ["decoy_string", "decoy_callee", "decoy_sort", "decoy_hash"] {
        let found = named(name);
        let first = *found.first().ok_or_else(|| format!("missing {name}"))?;
        decoys.push((name.to_owned(), first));
    }
    let tiny = *named("5twins4tiny").first().ok_or("missing tiny")?;
    let mut measure: Vec<(u64, u64)> = file
        .symbols()
        .filter(|s| s.name().is_ok_and(|n| n.contains("5twins7measure")) && s.size() > 0)
        .map(|s| (s.size(), s.address()))
        .collect();
    measure.sort_unstable();
    measure.dedup();
    if measure.len() != 2 {
        return Err(format!("expected 2 instantiations of measure, found {measure:x?}"));
    }
    let measure = measure.into_iter().map(|(_, address)| address).collect();
    Ok(Fixture { stripped, twins, decoys, tiny, measure })
}

fn fixture() -> &'static Fixture {
    static FIXTURE: OnceLock<Result<Fixture, String>> = OnceLock::new();
    match FIXTURE.get_or_init(build) {
        Ok(f) => f,
        Err(e) => panic!("fixture: {e}"),
    }
}

fn xref(args: &[&str]) -> Result<String, Box<dyn Error>> {
    let out = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(&fixture().stripped).args(args).output()?;
    if !out.status.success() {
        return Err(format!("xref {args:?} failed: {}", String::from_utf8_lossy(&out.stderr)).into());
    }
    Ok(String::from_utf8(out.stdout)?)
}

fn hex_value(text: &str) -> Result<u64, Box<dyn Error>> {
    Ok(u64::from_str_radix(text.trim_start_matches("0x"), 16)?)
}

/// Starts of the twin rows of a text report (the rows before `related:`).
fn rows(text: &str) -> Result<BTreeSet<u64>, Box<dyn Error>> {
    text.lines()
        .take_while(|l| *l != "related:")
        .filter(|l| l.starts_with("  0x"))
        .map(|l| hex_value(l.trim_start().split("..").next().unwrap_or_default()))
        .collect()
}

#[test]
fn twins_e2e_each_instantiation_lists_exactly_the_other_two() -> Result<(), Box<dyn Error>> {
    let f = fixture();
    for &query in &f.twins {
        let text = xref(&["twins", &format!("{query:#x}")])?;
        let expected: BTreeSet<u64> = f.twins.iter().copied().filter(|&t| t != query).collect();
        assert_eq!(rows(&text)?, expected, "query {query:#x}:\n{text}");
        assert!(text.contains("candidates rejected within"), "{text}");
    }
    Ok(())
}

#[test]
fn twins_e2e_decoys_list_no_instantiation() -> Result<(), Box<dyn Error>> {
    let f = fixture();
    for (name, addr) in &f.decoys {
        let text = xref(&["twins", &format!("{addr:#x}")])?;
        let listed = rows(&text)?;
        assert!(f.twins.iter().all(|t| !listed.contains(t)), "{name} lists an instantiation:\n{text}");
    }
    let text = xref(&["twins", &format!("{:#x}", f.twins[0])])?;
    let listed = rows(&text)?;
    assert!(f.decoys.iter().all(|(_, a)| !listed.contains(a)), "a decoy is listed as a twin:\n{text}");
    Ok(())
}

#[test]
fn twins_e2e_json_has_the_same_rows() -> Result<(), Box<dyn Error>> {
    let f = fixture();
    let addr = format!("{:#x}", f.twins[1]);
    let text = xref(&["twins", &addr])?;
    let json: serde_json::Value = serde_json::from_str(&xref(&["twins", "--json", &addr])?)?;
    assert_eq!(json["schema_version"], 1);
    assert_eq!(json["verdict"], "twins");
    let twins = json["twins"].as_array().ok_or("twins is not an array")?;
    let starts: BTreeSet<u64> =
        twins.iter().map(|t| hex_value(t["start"].as_str().unwrap_or_default())).collect::<Result<_, _>>()?;
    assert_eq!(starts, rows(&text)?);
    for t in twins {
        let score = t["score"].as_f64().ok_or("score")?;
        assert!(score >= json["min_score"].as_f64().ok_or("min_score")?, "{t}");
        assert!(["high", "medium", "low"].contains(&t["confidence"].as_str().unwrap_or_default()));
    }
    Ok(())
}

#[test]
fn twins_e2e_a_copy_of_another_shape_is_listed_as_related() -> Result<(), Box<dyn Error>> {
    let f = fixture();
    for (query, other) in [(f.measure[0], f.measure[1]), (f.measure[1], f.measure[0])] {
        let text = xref(&["twins", &format!("{query:#x}")])?;
        assert!(rows(&text)?.is_empty(), "the other shape scored as a twin:\n{text}");
        let related: Vec<&str> = text.lines().skip_while(|l| *l != "related:").skip(1).collect();
        let row = related.first().ok_or_else(|| format!("no related section:\n{text}"))?;
        assert!(row.starts_with(&format!("  {other:#x}..")), "{text}");
        assert!(row.contains("(every panic location of the query, another shape)"), "{text}");
        assert!(text.contains("0 twins; 1 related; "), "{text}");
        let json: serde_json::Value = serde_json::from_str(&xref(&["twins", "--json", &format!("{query:#x}")])?)?;
        assert_eq!(json["verdict"], "no twins");
        assert_eq!(json["related"][0]["start"], format!("{other:#x}"));
        assert!(json["related"][0]["score"].as_f64().ok_or("score")? < json["min_score"].as_f64().ok_or("min")?);
    }
    // The instantiations of `summarize` are twins of each other, so they have no related rows.
    let text = xref(&["twins", &format!("{:#x}", f.twins[0])])?;
    assert!(text.contains("2 twins; 0 related; ") && !text.contains("related:"), "{text}");
    Ok(())
}

#[test]
fn twins_e2e_tiny_function_reports_too_little_evidence() -> Result<(), Box<dyn Error>> {
    let f = fixture();
    let text = xref(&["twins", &format!("{:#x}", f.tiny)])?;
    assert!(text.contains("too little evidence"), "{text}");
    assert!(rows(&text)?.is_empty(), "{text}");
    Ok(())
}

#[test]
fn twins_e2e_score_does_not_depend_on_which_function_is_the_query() -> Result<(), Box<dyn Error>> {
    let f = fixture();
    let score_of = |query: u64, other: u64| -> Result<f64, Box<dyn Error>> {
        let json: serde_json::Value = serde_json::from_str(&xref(&["twins", "--json", &format!("{query:#x}")])?)?;
        let rows = json["twins"].as_array().ok_or("twins is not an array")?;
        let row = rows
            .iter()
            .find(|t| t["start"].as_str().and_then(|s| hex_value(s).ok()) == Some(other))
            .ok_or_else(|| format!("{other:#x} is not listed for {query:#x}"))?;
        Ok(row["score"].as_f64().ok_or("score")?)
    };
    for (i, &a) in f.twins.iter().enumerate() {
        for &b in &f.twins[i + 1..] {
            let (ab, ba) = (score_of(a, b)?, score_of(b, a)?);
            assert!((ab - ba).abs() < 1e-9, "{a:#x}->{b:#x} {ab} vs {b:#x}->{a:#x} {ba}");
        }
    }
    Ok(())
}

#[test]
fn twins_e2e_rejects_top_zero_and_min_score_outside_zero_to_one() -> Result<(), Box<dyn Error>> {
    let addr = format!("{:#x}", fixture().twins[0]);
    for args in [["--top", "0"], ["--min-score", "1.5"], ["--min-score", "NaN"]] {
        let out = Command::new(env!("CARGO_BIN_EXE_xref"))
            .arg("-b")
            .arg(&fixture().stripped)
            .args(["twins", &addr])
            .args(args)
            .output()?;
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success(), "{args:?} was accepted");
        assert!(err.contains("at least 1") || err.contains("range 0 to 1"), "{args:?}: {err}");
    }
    Ok(())
}
