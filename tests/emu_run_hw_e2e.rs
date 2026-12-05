/*
 * XRef — End-to-end tests of `xref run` against the processor on single instructions
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
#![allow(clippy::unwrap_used, clippy::expect_used)]

//! Builds `tests/fixtures/emu_hw.rs`, whose functions wrap one instruction each in inline
//! assembly, runs them natively and under `xref run`, and compares the results: what the
//! interpreter computes for these edge forms is settled by the processor, not by a table.

use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;

use serde_json::Value;

const SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/emu_hw.rs");

fn fixture() -> &'static PathBuf {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT.get_or_init(|| {
        let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("xref-emu-hw");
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

fn native(function: &str, words: &[u64]) -> String {
    let output = Command::new(fixture())
        .arg(function)
        .args(words.iter().map(|word| format!("{word:#x}")))
        .output()
        .expect("fixture starts");
    assert!(output.status.success(), "native {function}: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

/// `rax` of `xref run FUNCTION` with `registers` set, in hexadecimal.
fn emulated(function: &str, registers: &[(&str, String)]) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_xref"));
    command.arg("--bin").arg(fixture()).args(["run", "--json", function]);
    for (name, value) in registers {
        command.args(["--arg", &format!("{name}={value}")]);
    }
    let output = command.output().expect("xref starts");
    assert!(output.status.success(), "xref run {function}: {}", String::from_utf8_lossy(&output.stderr));
    let report: Value = serde_json::from_slice(&output.stdout).expect("one JSON object");
    assert_eq!(report["status"], "returned", "{function} {registers:?}: {report}");
    let rax = report["rax"].as_str().expect("rax");
    format!("{:#x}", u64::from_str_radix(rax.trim_start_matches("0x"), 16).unwrap())
}

#[test]
fn emu_run_hw_32_bit_shift_by_a_count_masking_to_zero_matches_the_processor() {
    for x in [u64::MAX, 0x1234_5678_9abc_def0, 1 << 40] {
        for count in [0u64, 32, 64, 1, 31] {
            let expected = native("hw_shl32", &[x, count]);
            let got = emulated("hw_shl32", &[("rdi", format!("{x:#x}")), ("rsi", count.to_string())]);
            assert_eq!(got, expected, "shl eax, cl with rax={x:#x} cl={count}");
        }
    }
}

#[test]
fn emu_run_hw_16_bit_double_shifts_up_to_the_width_match_the_processor() {
    for function in ["hw_shld16", "hw_shrd16"] {
        for dst in [0x1235u64, 0x9234, 0x8001, 0xffff] {
            for count in [1u64, 15, 16] {
                let src = 0xabcd;
                let expected = native(function, &[dst, src, count]);
                let registers =
                    [("rdi", format!("{dst:#x}")), ("rsi", format!("{src:#x}")), ("rdx", count.to_string())];
                assert_eq!(emulated(function, &registers), expected, "{function} dst={dst:#x} count={count}");
            }
        }
    }
}

#[test]
fn emu_run_hw_cmpxchg_on_a_32_bit_register_matches_the_processor() {
    // A miss, which loads the accumulator and leaves the destination register whole, and a hit.
    let (dst, src) = (0x1111_2222_0000_0002u64, 0x3333_4444_0000_0007u64);
    for function in ["hw_cmpxchg32_dst", "hw_cmpxchg32_acc"] {
        for acc in [0xffff_ffff_0000_0001u64, 0xffff_ffff_0000_0002] {
            let expected = native(function, &[acc, dst, src]);
            let registers = [("rdi", format!("{acc:#x}")), ("rsi", format!("{dst:#x}")), ("rdx", format!("{src:#x}"))];
            assert_eq!(emulated(function, &registers), expected, "{function} acc={acc:#x}");
        }
    }
}

#[test]
fn emu_run_hw_xadd_into_memory_addressed_by_its_source_matches_the_processor() {
    for function in ["hw_xadd_mem64", "hw_xadd_mem32"] {
        for value in [42u64, 0x7fff_ffff, 0xdead_beef_0000_0005] {
            let expected = native(function, &[value]);
            assert_eq!(emulated(function, &[("rdi", format!("{value:#x}"))]), expected, "{function} {value:#x}");
        }
    }
}

#[test]
fn emu_run_hw_sse_compare_predicates_with_high_bits_match_the_processor() {
    let values = [1.5f64, 2.5, -0.0, 0.0, f64::NAN, f64::INFINITY];
    for function in ["hw_cmpsd8", "hw_cmpsd13"] {
        for a in values {
            for b in values {
                let expected = native(function, &[a.to_bits(), b.to_bits()]);
                let registers =
                    [("xmm0", format!("bits:{:#x}", a.to_bits())), ("xmm1", format!("bits:{:#x}", b.to_bits()))];
                assert_eq!(emulated(function, &registers), expected, "{function}({a}, {b})");
            }
        }
    }
}
