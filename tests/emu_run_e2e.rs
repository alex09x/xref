/*
 * XRef — End-to-end tests of `xref run` against native runs of a compiled fixture
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
#![allow(clippy::unwrap_used, clippy::expect_used)]

//! Builds `tests/fixtures/emu_run.rs` with `rustc -C opt-level=2`, runs each exported function
//! natively through the fixture's `main` and under `xref run`, and compares the results.

use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;

use serde_json::Value;

const SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/emu_run.rs");
/// Where `--mem` puts inputs: far from the image and the emulated stack.
const USER: u64 = 0x5000_0000_0000;

fn fixture() -> &'static PathBuf {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT.get_or_init(|| {
        let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("xref-emu-run");
        let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_owned());
        let status = Command::new(rustc)
            .args(["--edition", "2021", "-C", "opt-level=2", "-o"])
            .arg(&out)
            .arg(SOURCE)
            .status()
            .expect("rustc starts");
        assert!(status.success(), "fixture build failed");
        out
    })
}

fn native(args: &[String]) -> String {
    let output = Command::new(fixture()).args(args).output().expect("fixture starts");
    assert!(output.status.success(), "native {args:?}: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

fn run(function: &str, options: &[String]) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_xref"))
        .arg("--bin")
        .arg(fixture())
        .args(["run", "--json", function])
        .args(options)
        .output()
        .expect("xref starts");
    assert!(output.status.success(), "xref run {options:?}: {}", String::from_utf8_lossy(&output.stderr));
    let report: Value = serde_json::from_slice(&output.stdout).expect("one JSON object");
    assert_eq!(report["schema_version"], 1);
    report
}

fn hex(value: &Value) -> u64 {
    let text = value.as_str().unwrap_or_else(|| panic!("not a hex string: {value}"));
    u64::from_str_radix(text.trim_start_matches("0x"), 16).unwrap()
}

fn hex_string(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// `rax` of a returned run, with the whole report in the panic message otherwise.
fn rax(report: &Value) -> u64 {
    assert_eq!(report["status"], "returned", "{report}");
    hex(&report["rax"])
}

fn args(registers: &[(&str, String)]) -> Vec<String> {
    registers.iter().flat_map(|(name, value)| ["--arg".to_owned(), format!("{name}={value}")]).collect()
}

const EDGES: [i64; 14] = [0, 1, -1, i64::MIN, i64::MAX, -101, -100, -99, 99, 100, 101, 255, 256, 7];

#[test]
fn emu_run_e2e_integer_function_matches_native_across_inputs() {
    for a in EDGES {
        for b in [0, 1, -1, i64::MIN, i64::MAX, 255, 3, -256] {
            let expected = native(&["emu_arith".to_owned(), a.to_string(), b.to_string()]);
            let report = run("emu_arith", &args(&[("rdi", a.to_string()), ("rsi", b.to_string())]));
            assert_eq!(format!("{:#x}", rax(&report)), expected, "emu_arith({a}, {b})");
        }
    }
}

#[test]
fn emu_run_e2e_unsigned_division_matches_native() {
    for a in [0u64, 1, u64::MAX, 1 << 32, 0xffff_ffff, 12_345_678_901] {
        for b in [0u64, 1, 2, 7, u64::MAX, 1 << 32, 0x1_0000_0001] {
            let expected = native(&["emu_udiv".to_owned(), a.to_string(), b.to_string()]);
            let report = run("emu_udiv", &args(&[("rdi", a.to_string()), ("rsi", b.to_string())]));
            assert_eq!(format!("{:#x}", rax(&report)), expected, "emu_udiv({a}, {b})");
        }
    }
}

#[test]
fn emu_run_e2e_static_table_reads_match_and_out_of_bounds_is_a_panic() {
    for index in 0..16u64 {
        let expected = native(&["emu_table".to_owned(), index.to_string()]);
        let report = run("emu_table", &args(&[("rdi", index.to_string())]));
        assert_eq!(format!("{:#x}", rax(&report) & 0xffff_ffff), expected, "emu_table({index})");
    }
    for index in ["16", "-1"] {
        let report = run("emu_table", &args(&[("rdi", index.to_owned())]));
        assert_eq!(report["stop"]["reason"], "panic", "{report}");
        let detail = report["stop"]["detail"].as_str().unwrap_or_default();
        assert!(detail.contains("emu_run.rs:"), "the bounds-check location names the fixture: {report}");
    }
}

#[test]
fn emu_run_e2e_struct_fields_read_through_mem_match_native() {
    for tag in [0u8, 1, 2, 255] {
        for count in [0u32, 1, u32::MAX] {
            for total in [0u64, 1, u64::MAX, 12_345] {
                let mut bytes = vec![tag, 0, 0, 0];
                bytes.extend_from_slice(&count.to_le_bytes());
                bytes.extend_from_slice(&total.to_le_bytes());
                let hex_bytes = hex_string(&bytes);
                let mut options = args(&[("rdi", format!("{USER:#x}"))]);
                options.extend(["--mem".to_owned(), format!("{USER:#x}={hex_bytes}")]);
                let expected =
                    native(&["emu_record".to_owned(), tag.to_string(), count.to_string(), total.to_string()]);
                let report = run("emu_record", &options);
                assert_eq!(format!("{:#x}", rax(&report)), expected, "emu_record({tag}, {count}, {total})");
                assert_eq!(report["writes"], serde_json::json!([]), "{report}");
            }
        }
    }
}

#[test]
fn emu_run_e2e_import_call_stops_unstubbed_and_finishes_when_stubbed() {
    let stopped = run("emu_pid_mix", &args(&[("rdi", "3".to_owned())]));
    let stop = &stopped["stop"];
    assert_eq!(stop["reason"], "unstubbed_call", "{stopped}");
    assert_eq!(stop["detail"], "getpid", "{stopped}");
    assert!(stop["instruction"].as_str().unwrap_or_default().starts_with("call"), "{stopped}");
    // The stop is at a call site inside the entry function, the only frame.
    let frames = stop["frames"].as_array().expect("frames");
    assert_eq!(frames.len(), 1, "{stopped}");
    assert_eq!(frames[0]["function"], stopped["entry"]);
    assert!(hex(&stop["address"]) > hex(&stopped["entry"]), "{stopped}");
    for x in [0i64, 3, -1, i64::MAX, i64::MIN] {
        let printed = native(&["emu_pid_mix".to_owned(), x.to_string()]);
        let (pid, expected) = printed.split_once(' ').expect("pid and result");
        for key in ["getpid".to_owned(), stop["target"].as_str().expect("a target").to_owned()] {
            let mut options = args(&[("rdi", x.to_string())]);
            options.extend(["--stub".to_owned(), format!("{key}={pid}")]);
            let report = run("emu_pid_mix", &options);
            assert_eq!(format!("{:#x}", rax(&report)), expected, "emu_pid_mix({x}) with {key}={pid}");
        }
    }
}

#[test]
fn emu_run_e2e_stores_are_reported_as_written_bytes() {
    for value in [0u64, 1, u64::MAX, 0x0123_4567_89ab_cdef] {
        let printed = native(&["emu_store".to_owned(), value.to_string()]);
        let words: Vec<u64> = printed.split(' ').map(|word| hex(&Value::String(word.to_owned()))).collect();
        let expected = hex_string(&words.iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<u8>>());
        let mut options = args(&[("rdi", format!("{USER:#x}")), ("rsi", value.to_string())]);
        options.extend(["--mem".to_owned(), format!("{USER:#x}={}", "00".repeat(16))]);
        let report = run("emu_store", &options);
        assert_eq!(report["status"], "returned", "{report}");
        let writes = serde_json::json!([{"address": format!("{USER:#x}"), "length": 16, "bytes": expected}]);
        assert_eq!(report["writes"], writes, "emu_store({value})");
    }
}

#[test]
fn emu_run_e2e_text_report_names_the_stop_and_its_frame() {
    let output = Command::new(env!("CARGO_BIN_EXE_xref"))
        .arg("--bin")
        .arg(fixture())
        .args(["run", "emu_table", "--arg", "rdi=99"])
        .output()
        .expect("xref starts");
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.starts_with("stopped: panic at 0x"), "{text}");
    assert!(text.contains("(entry)") && text.contains("after "), "{text}");
}

#[test]
fn emu_run_e2e_an_address_inside_a_function_is_refused() {
    let entry = hex(&run("emu_arith", &args(&[("rdi", "1".to_owned())]))["entry"]);
    let output = Command::new(env!("CARGO_BIN_EXE_xref"))
        .arg("--bin")
        .arg(fixture())
        .args(["run", &format!("{:#x}", entry + 1)])
        .output()
        .expect("xref starts");
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "a start inside a function ran: {}", String::from_utf8_lossy(&output.stdout));
    assert!(error.contains(&format!("is inside the function {entry:#x}..")), "{error}");
}

/// Where a native result is in the report: `rax`, or the low 64 or 32 bits of `xmm0`.
#[derive(Clone, Copy)]
enum Out {
    Int,
    F64,
    F32,
}

fn result_of(report: &Value, out: Out) -> String {
    assert_eq!(report["status"], "returned", "{report}");
    let xmm0 = || {
        let text = report["xmm0"]["bits"].as_str().expect("xmm0 bits");
        u128::from_str_radix(text.trim_start_matches("0x"), 16).unwrap()
    };
    match out {
        Out::Int => format!("{:#x}", hex(&report["rax"])),
        Out::F64 => format!("{:#x}", xmm0() & u128::from(u64::MAX)),
        Out::F32 => format!("{:#x}", xmm0() & u128::from(u32::MAX)),
    }
}

/// Results of `function` for every case: natively (`emu_run cases`, one process) and through
/// `xref run --cases` (from `input`: a file path or `-` for stdin). Each case is the native
/// argument words and the matching `--arg` texts.
fn batch(function: &str, cases: &[(Vec<u64>, Vec<String>)], out: Out, from_stdin: bool) -> (Vec<String>, Vec<String>) {
    use std::fmt::Write as _;
    use std::io::Write as _;
    use std::process::Stdio;
    let mut native_input = String::new();
    let mut xref_input = String::new();
    for (words, args) in cases {
        let words: Vec<String> = words.iter().map(|word| format!("{word:#x}")).collect();
        let _ = writeln!(native_input, "{function} {}", words.join(" "));
        let _ = writeln!(xref_input, "{}", serde_json::json!({ "args": args }));
    }
    let feed = |command: &mut Command, input: &str| {
        let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().expect("starts");
        let mut stdin = child.stdin.take().expect("stdin");
        let input = input.to_owned();
        let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()).expect("input written"));
        let output = child.wait_with_output().expect("finishes");
        writer.join().expect("writer");
        assert!(output.status.success(), "{command:?} failed");
        String::from_utf8(output.stdout).expect("utf-8")
    };
    let native = feed(Command::new(fixture()).arg("cases"), &native_input);
    let mut xref = Command::new(env!("CARGO_BIN_EXE_xref"));
    xref.arg("--bin").arg(fixture()).args(["run", function, "--cases"]);
    if from_stdin {
        xref.arg("-");
    } else {
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("emu-run-{function}.jsonl"));
        std::fs::write(&path, &xref_input).expect("cases file");
        xref.arg(path);
    }
    let started = std::time::Instant::now();
    let emulated: Vec<String> = feed(&mut xref, if from_stdin { &xref_input } else { "" })
        .lines()
        .map(|line| result_of(&serde_json::from_str(line).expect("a JSON line"), out))
        .collect();
    println!("{function}: {} cases under xref run in {:?}", cases.len(), started.elapsed());
    (native.lines().map(str::to_owned).collect(), emulated)
}

fn assert_batch(function: &str, cases: &[(Vec<u64>, Vec<String>)], out: Out) {
    let (native, emulated) = batch(function, cases, out, false);
    assert_eq!(native.len(), cases.len());
    assert_eq!(emulated.len(), cases.len());
    for ((case, expected), got) in cases.iter().zip(&native).zip(&emulated) {
        assert_eq!(got, expected, "{function} {:?}", case.1);
    }
}

const FLOAT_EDGES: [f64; 12] = [
    0.0,
    -0.0,
    0.5,
    1.5,
    2.5,
    -0.5,
    1e19,
    1.844_674_407_370_955_2e19,
    1e300,
    f64::NAN,
    f64::INFINITY,
    f64::NEG_INFINITY,
];
const INT_EDGES: [u64; 6] = [0, 1, 3, 12_345, u64::MAX, 1 << 63];

fn f64_case(register: &str, value: f64) -> String {
    format!("{register}=bits:{:#x}", value.to_bits())
}

#[test]
fn emu_run_e2e_float_functions_match_native_bit_for_bit_on_edge_inputs() {
    let one: Vec<_> = FLOAT_EDGES.iter().map(|&x| (vec![x.to_bits()], vec![f64_case("xmm0", x)])).collect();
    assert_batch("emu_round", &one, Out::F64);
    assert_batch("emu_round_mix", &one, Out::Int);
    let mut tier = Vec::new();
    let mut lerp = Vec::new();
    let mut single = Vec::new();
    for x in FLOAT_EDGES.iter().copied().chain([1.0, 1.01, 1.010_000_000_000_000_2, 0.3]) {
        for level in INT_EDGES.iter().copied().chain([2]) {
            tier.push((vec![level, x.to_bits()], vec![format!("rdi={level}"), f64_case("xmm0", x)]));
        }
        for a in INT_EDGES {
            for b in INT_EDGES {
                let args = vec![format!("rdi={a}"), format!("rsi={b}"), f64_case("xmm0", x)];
                lerp.push((vec![a, b, x.to_bits()], args));
            }
        }
        for y in FLOAT_EDGES {
            #[allow(clippy::cast_possible_truncation)]
            let (x, y) = ((x as f32).to_bits(), (y as f32).to_bits());
            let args = vec![format!("xmm0=bits:{x:#x}"), format!("xmm1=bits:{y:#x}")];
            single.push((vec![u64::from(x), u64::from(y)], args));
        }
    }
    assert_batch("emu_tier", &tier, Out::Int);
    assert_batch("emu_lerp", &lerp, Out::F64);
    assert_batch("emu_f32", &single, Out::F32);
}

#[test]
fn emu_run_e2e_ten_thousand_generated_cases_match_native() {
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let cases: Vec<_> = (0..10_000)
        .map(|i| {
            let (a, b) = (next() >> (next() % 64), next() >> (next() % 64));
            #[allow(clippy::cast_precision_loss)]
            let t = match i % 4 {
                0 => (next() % 1_200_000) as f64 / 1_000_000.0,
                1 => f64::from_bits(next()),
                2 => FLOAT_EDGES[i % FLOAT_EDGES.len()],
                _ => 1.0 + (next() % 200) as f64 / 10_000.0,
            };
            let args = vec![format!("rdi={a}"), format!("rsi={b}"), f64_case("xmm0", t)];
            (vec![a, b, t.to_bits()], args)
        })
        .collect();
    let (native, emulated) = batch("emu_lerp", &cases, Out::F64, true);
    assert_eq!((native.len(), emulated.len()), (10_000, 10_000));
    let mismatches: Vec<_> = (0..10_000).filter(|&i| native[i] != emulated[i]).collect();
    assert!(
        mismatches.is_empty(),
        "{} mismatches, first {:?}",
        mismatches.len(),
        mismatches.first().map(|&i| &cases[i].1)
    );
}

#[test]
fn emu_run_e2e_a_malformed_case_line_is_reported_and_fails_the_command() {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("emu-run-malformed.jsonl");
    std::fs::write(&path, "{\"args\": [\"rdi=7\"]}\n{\"args\": [\"nosuch=1\"]}\n").expect("cases file");
    let output = Command::new(env!("CARGO_BIN_EXE_xref"))
        .arg("--bin")
        .arg(fixture())
        .args(["run", "emu_table", "--cases"])
        .arg(&path)
        .output()
        .expect("xref starts");
    assert!(!output.status.success());
    let lines: Vec<Value> =
        String::from_utf8_lossy(&output.stdout).lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    assert_eq!(lines.len(), 2);
    assert_eq!((lines[0]["case"].as_u64(), lines[0]["status"].as_str()), (Some(0), Some("returned")));
    assert_eq!((lines[1]["case"].as_u64(), lines[1]["status"].as_str()), (Some(1), Some("error")));
    let expected = native(&["emu_table".to_owned(), "7".to_owned()]);
    assert_eq!(format!("{:#x}", rax(&lines[0]) & 0xffff_ffff), expected);
}
