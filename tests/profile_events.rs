/*
 * XRef — `live profile` with several events end to end: a miss column, ratios, totals (#285)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::cast_precision_loss)]

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};

fn xref(program: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(program).args(args).output().unwrap()
}

fn profile(program: &Path, pid: &str, events: &[&str], out: &Path) -> Result<serde_json::Value, String> {
    let mut args = vec!["live", "profile", "--pid", pid, "--duration", "2s", "--out", out.to_str().unwrap()];
    for event in events {
        args.extend(["--event", event]);
    }
    let recorded = xref(program, &args);
    if !recorded.status.success() {
        return Err(String::from_utf8_lossy(&recorded.stderr).into_owned());
    }
    let report = xref(program, &["profile", "report", out.to_str().unwrap(), "--json"]);
    assert!(report.status.success(), "{}", String::from_utf8_lossy(&report.stderr));
    Ok(serde_json::from_slice(&report.stdout).unwrap())
}

#[test]
fn one_session_samples_cycles_and_cache_misses_side_by_side() {
    let dir = std::env::temp_dir().join(format!("xref-profile-events-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/events.c");
    let program = dir.join("events");
    let built = Command::new("cc").args(["-O2", "-g", "-o"]).arg(&program).arg(source).status();
    if !built.is_ok_and(|status| status.success()) {
        eprintln!("skipped: no C compiler");
        return;
    }
    let mut target = Command::new(&program).stdout(Stdio::piped()).spawn().unwrap();
    let mut ready = String::new();
    BufReader::new(target.stdout.take().unwrap()).read_line(&mut ready).unwrap();
    let pid = target.id().to_string();
    let both = profile(&program, &pid, &["cycles", "cache-misses"], &dir.join("both.xprof"));
    let cycles = profile(&program, &pid, &["cycles"], &dir.join("cycles.xprof"));
    let misses = profile(&program, &pid, &["cache-misses"], &dir.join("misses.xprof"));
    let _ = target.kill();
    let _ = target.wait();
    let (both, cycles, misses) = match (both, cycles, misses) {
        (Ok(both), Ok(cycles), Ok(misses)) => (both, cycles, misses),
        (Err(reason), _, _) | (_, Err(reason), _) | (_, _, Err(reason)) => {
            eprintln!("skipped: this machine cannot sample these events: {reason}");
            return;
        }
    };
    let events = &both["events"];
    assert_eq!(events["events"], serde_json::json!(["cycles", "cache-misses"]), "{events:#}");
    let row = |name: &str| {
        events["functions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["label"] == format!("target:{name}"))
            .unwrap_or_else(|| panic!("{name}: {events:#}"))
            .clone()
    };
    let (walk, mix) = (row("walk_list"), row("mix_numbers"));
    // The memory-bound function takes most misses and far more per cycle; the compute-bound one few.
    assert!(walk["cells"][1]["percent"].as_f64().unwrap() > 80.0, "{walk:#}");
    assert!(mix["cells"][1]["percent"].as_f64().unwrap() < 10.0, "{mix:#}");
    let per_kilo = |row: &serde_json::Value| row["cache_misses_per_kilo_cycle"].as_f64().unwrap_or(0.0);
    assert!(per_kilo(&walk) > 10.0 * per_kilo(&mix).max(0.01), "{walk:#} {mix:#}");
    // Each event's count matches a session that sampled it alone, within sampling error.
    let close = |a: f64, b: f64| (a - b).abs() <= 0.25 * a.max(b);
    let periods = events["periods"].as_array().unwrap();
    let alone = |report: &serde_json::Value| report["total_period"].as_u64().unwrap() as f64;
    assert!(close(periods[0].as_u64().unwrap() as f64, alone(&cycles)), "{periods:?} {}", alone(&cycles));
    assert!(close(periods[1].as_u64().unwrap() as f64, alone(&misses)), "{periods:?} {}", alone(&misses));
    // #314: each function row of the report counts every event itself, self and total, with ratios.
    let function = |name: &str| {
        both["functions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["label"] == format!("target:{name}"))
            .unwrap_or_else(|| panic!("{name}: {both:#}"))
            .clone()
    };
    let walk = function("walk_list");
    let counted: Vec<&str> = walk["events"].as_array().unwrap().iter().map(|e| e["event"].as_str().unwrap()).collect();
    assert_eq!(counted, ["cycles", "cache-misses"], "{walk:#}");
    let misses = &walk["events"][1];
    assert!(
        misses["self_period"].as_u64().unwrap() > 0
            && misses["total_period"].as_u64() >= misses["self_period"].as_u64()
    );
    assert!(misses["self_percent"].as_f64().unwrap() > 80.0, "{walk:#}");
    assert_eq!(walk["ratios"]["self"]["cache_misses_per_kilo_cycle"], row("walk_list")["cache_misses_per_kilo_cycle"]);
    assert!(walk["ratios"]["total"]["cache_misses_per_kilo_cycle"].as_f64().is_some(), "{walk:#}");
    // So does each call chain.
    let chain = both["paths"].as_array().unwrap().first().unwrap_or_else(|| panic!("{both:#}"));
    assert_eq!(chain["events"].as_array().map(Vec::len), Some(2), "{chain:#}");
    // #346: so do the rows of --by line, caller and callsite --of F, with counted periods and ratios.
    let recording = dir.join("both.xprof");
    for by in ["line", "caller", "callsite"] {
        let args = ["profile", "report", recording.to_str().unwrap(), "--by", by, "--of", "walk_list", "--json"];
        let output = xref(&program, &args);
        assert!(output.status.success(), "{by}: {}", String::from_utf8_lossy(&output.stderr));
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let row = report["rows"].as_array().and_then(|rows| rows.first()).unwrap_or_else(|| panic!("{report:#}"));
        let counts = row["event_counts"].as_array().unwrap_or_else(|| panic!("{by}: {row:#}"));
        let counted: Vec<&str> = counts.iter().map(|e| e["event"].as_str().unwrap()).collect();
        assert_eq!(counted, ["cycles", "cache-misses"], "{by}: {row:#}");
        assert!(counts[0]["total_period"].as_u64().unwrap() > 0, "{by}: {row:#}");
        assert!(counts[1]["total_samples"].as_u64() >= counts[1]["self_samples"].as_u64(), "{by}: {row:#}");
        assert!(row["ratios"]["total"].is_object() && row["ratios"]["self"].is_object(), "{by}: {row:#}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
