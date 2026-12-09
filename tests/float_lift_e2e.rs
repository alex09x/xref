/*
 * XRef — x86-64 binary analysis and cross-reference tooling
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use object::{Object, ObjectSymbol};
use std::{
    collections::BTreeMap,
    error::Error,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Result<Self, Box<dyn Error>> {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        // Parallel tests in one process: a counter keeps fixtures from one clock tick apart.
        let seq = {
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        };
        let path = std::env::temp_dir().join(format!("xref-f64-{}-{nonce}-{seq}", std::process::id()));
        fs::create_dir_all(&path)?;
        let binary = path.join("float-fixture");
        let compile = Command::new("cc")
            .args(["-nostdlib", "-no-pie", "-Wl,--build-id=none,-e,float_formula"])
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/float_lift.S"))
            .arg("-o")
            .arg(&binary)
            .output()?;
        assert!(compile.status.success(), "{}", String::from_utf8_lossy(&compile.stderr));
        let stripped = path.join("float-fixture-stripped");
        let strip = Command::new("objcopy")
            .args(["--strip-all", "--keep-section=.eh_frame"])
            .arg(&binary)
            .arg(&stripped)
            .output()?;
        assert!(strip.status.success(), "{}", String::from_utf8_lossy(&strip.stderr));
        Ok(Self(path.join("float-fixture")))
    }

    fn symbols(&self) -> Result<BTreeMap<String, u64>, Box<dyn Error>> {
        let bytes = fs::read(&self.0)?;
        let object = object::File::parse(bytes.as_slice())?;
        Ok(object.symbols().filter_map(|s| Some((s.name().ok()?.to_owned(), s.address()))).collect())
    }

    fn stripped(&self) -> PathBuf {
        self.0.with_file_name("float-fixture-stripped")
    }

    fn c(binary: &Path, address: u64) -> Result<Output, std::io::Error> {
        Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(binary).args(["c", &format!("{address:#x}")]).output()
    }

    fn slice(binary: &Path, address: u64, target: u64) -> Result<Output, std::io::Error> {
        Command::new(env!("CARGO_BIN_EXE_xref"))
            .arg("-b")
            .arg(binary)
            .args(["slice", &format!("{address:#x}"), "--to"])
            .arg(format!("{target:#x}"))
            .output()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if let Some(parent) = self.0.parent() {
            let _ = fs::remove_dir_all(parent);
        }
    }
}

fn text(output: Output) -> Result<String, Box<dyn Error>> {
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned().into());
    }
    Ok(String::from_utf8(output.stdout)?)
}

#[test]
fn compiled_and_stripped_elf_lifts_sse2_doubles_constants_and_slice_dependencies() -> Result<(), Box<dyn Error>> {
    let fixture = Fixture::new()?;
    let symbols = fixture.symbols()?;
    let formula = symbols["float_formula"];
    let signed = symbols["convert_signed_double"];
    let integer_rodata = symbols["convert_integer_rodata"];
    let unsigned = symbols["convert_u64_double"];
    let near_miss = symbols["near_miss_u64_double"];
    let copy_chain = symbols["float_copy_chain"];
    let slice_site = symbols["convert_u64_double_add_site"];
    for binary in [&fixture.0, &fixture.stripped()] {
        let report = text(Fixture::c(binary, formula)?)?;
        for literal in ["0.015", "1000.0", "31557600.0", "-0.5", "10.0", "INFINITY"] {
            assert!(report.contains(literal), "missing read-only double {literal} in:\n{report}");
        }
        // `ja` not taken is `!(a > b)`: true on a NaN too, so no separate NaN test (#281).
        for operation in ["sqrt(", " > ", " < ", "if (!(", "f64 zmm"] {
            assert!(report.contains(operation), "missing scalar double operation {operation} in:\n{report}");
        }
        // xmm0 and xmm1 are read before written: parameters, not uninitialised locals.
        assert!(report.contains("(f64 arg_f0, f64 arg_f1) {"), "float parameters in:\n{report}");
        for register in ["zmm0", "zmm1"] {
            assert!(!report.contains(&format!("f64 {register};")), "{register} is a parameter:\n{report}");
        }
        for register in ["zmm2", "zmm3", "zmm4", "zmm5"] {
            assert_eq!(
                report.matches(&format!("f64 {register};")).count(),
                1,
                "one declaration for {register}:\n{report}"
            );
        }
        assert!(
            !report.contains("*(u64 *)"),
            "read-only scalar constants should be rendered as double literals:\n{report}"
        );
        // x = xmm0; xmm0 = x; xmm0 *= x; xmm3 = y; xmm3 /= x; xmm0 /= xmm3; ret: an f64 result in
        // xmm0, so the single-use temporaries fold into `return (x * x) / (y / x)`.
        let copy_chain_text = text(Fixture::c(binary, copy_chain)?)?;
        assert!(
            copy_chain_text.lines().any(|l| l.starts_with("f64 ") && l.ends_with("(f64 arg_f0, f64 arg_f1) {")),
            "f64 result of two f64 parameters:\n{copy_chain_text}"
        );
        let copy = copy_chain_text
            .lines()
            .find_map(|line| line.trim().strip_prefix("f64 ")?.strip_suffix(" = arg_f0;"))
            .ok_or_else(|| format!("the movsd copy of arg_f0 is named:\n{copy_chain_text}"))?;
        let expected = format!("return (({copy} * {copy}) / (arg_f1 / {copy}));");
        assert!(
            copy_chain_text.lines().any(|l| l.trim() == expected),
            "the movapd copy and its source both reach the multiply; the second division consumes the first; \
             expected `{expected}` in:\n{copy_chain_text}"
        );
        assert!(!copy_chain_text.contains("movapd"), "register copy must be lifted:\n{copy_chain_text}");
        assert!(!copy_chain_text.contains("movsd"), "scalar register copy must be lifted:\n{copy_chain_text}");
        let converted = text(Fixture::c(binary, signed)?)?;
        assert!(converted.contains("(f64)(i64)"), "signed integer-to-double conversion:\n{converted}");
        assert!(converted.contains("(i64)("), "double-to-signed-integer truncation:\n{converted}");

        let converted_integer = text(Fixture::c(binary, integer_rodata)?)?;
        assert!(
            converted_integer.contains("*(u64 *)"),
            "integer memory operand must remain integer-valued:\n{converted_integer}"
        );
        assert!(
            !converted_integer.contains("1000.0"),
            "cvtsi2sd must not reinterpret an integer constant as an f64:\n{converted_integer}"
        );

        let converted_u64 = text(Fixture::c(binary, unsigned)?)?;
        assert!(
            converted_u64.contains("(f64)(u64)(arg_0)"),
            "recognized exact uint64 conversion idiom:\n{converted_u64}"
        );
        assert!(
            !converted_u64.contains("punpckldq"),
            "the recognized conversion is lifted instead of left as SIMD comments:\n{converted_u64}"
        );
        let slice = text(Fixture::slice(binary, unsigned, slice_site)?)?;
        assert!(
            slice.contains(&format!("fp_{slice_site:x} =")),
            "slice retains a value at the requested addsd site:\n{slice}"
        );
        assert!(
            slice.contains("(f64)(u64)(arg_0)"),
            "slice follows the xmm conversion dependency to its integer source:\n{slice}"
        );
        assert!(
            !slice.contains("punpckldq"),
            "slice omits unrelated implementation instructions once their dataflow is lifted:\n{slice}"
        );

        let near_miss_text = text(Fixture::c(binary, near_miss)?)?;
        assert!(
            near_miss_text.contains("punpckldq"),
            "a changed magic constant must remain visible as unsupported SIMD:\n{near_miss_text}"
        );
        assert!(
            !near_miss_text.contains("(f64)(u64)(arg_0)"),
            "near-miss constants must not be claimed as a conversion:\n{near_miss_text}"
        );
    }
    Ok(())
}

#[test]
fn u64_to_f64_partial_is_snapshotted_before_its_source_changes() -> Result<(), Box<dyn Error>> {
    // movsd xmm2,[rdi]; unpcklps; subpd; movapd xmm1,xmm2; unpckhpd xmm1,xmm2; addsd xmm1,xmm2;
    // mov qword [rdi],0; addsd xmm1,xmm2 (reads the partial low half); movsd [rsi],xmm1
    let fixture = Fixture::new()?;
    let function = fixture.symbols()?["u64_partial_after_store"];
    let report = text(Fixture::c(&fixture.stripped(), function)?)?;
    let lines: Vec<&str> = report.lines().collect();
    let position = |needle: &str| lines.iter().position(|line| line.contains(needle));
    let snapshot = position("_lo = (f64)(u32)(").ok_or_else(|| format!("no partial snapshot in:\n{report}"))?;
    let store = position("= 0;").ok_or_else(|| format!("no store of 0 in:\n{report}"))?;
    let name = lines[snapshot].trim().trim_start_matches("f64 ").split(' ').next().unwrap_or_default().to_owned();
    let read = lines.iter().rposition(|line| line.contains(&name) && !line.contains("(f64)(u32)("));
    assert!(snapshot < store, "the partial must be snapshotted before the store:\n{report}");
    assert!(read.is_some_and(|read| read > store), "the read after the store must use {name}:\n{report}");
    Ok(())
}

#[test]
fn u64_to_f64_partial_passed_to_a_call_is_snapshotted_before_the_store() -> Result<(), Box<dyn Error>> {
    // Partial in xmm0 (an argument register); the source memory is zeroed, then `call` may read xmm0.
    let fixture = Fixture::new()?;
    let function = fixture.symbols()?["u64_partial_to_call"];
    let report = text(Fixture::c(&fixture.stripped(), function)?)?;
    let lines: Vec<&str> = report.lines().collect();
    let position = |needle: &str| lines.iter().position(|line| line.contains(needle));
    let snapshot = position("_lo = (f64)(u32)(").ok_or_else(|| format!("no partial snapshot in:\n{report}"))?;
    let store = position("= 0;").ok_or_else(|| format!("no store of 0 in:\n{report}"))?;
    assert!(snapshot < store, "the partial must be snapshotted before the store:\n{report}");
    Ok(())
}
