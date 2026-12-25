/*
 * XRef — structured queries read each kind of image as the command line does
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

fn xref(image: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(image).args(args).output().expect("spawn xref")
}

fn text(image: &Path, args: &[&str]) -> String {
    let output = xref(image, args);
    assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap()
}

/// The answer to one query, an error included.
fn query(image: &Path, arch: &[&str], request: &Value) -> Value {
    let request = request.to_string();
    let args: Vec<&str> = arch.iter().copied().chain(["query", &request]).collect();
    serde_json::from_slice(&xref(image, &args).stdout).unwrap()
}

/// The address `sym` gives the first symbol that holds `name`.
fn address(image: &Path, name: &str) -> String {
    let listed = text(image, &["sym", name]);
    listed.split_whitespace().next().unwrap().to_owned()
}

/// `c` of `name` is the text the command line prints, and the identity names the architecture.
fn same_code(file: &str, name: &str, architecture: &str) -> String {
    let image = fixture(file);
    let address = address(&image, name);
    let request = json!({ "operation": "c", "address": address, "page": { "limit": 16384 } });
    let answer = query(&image, &[], &request);
    assert_eq!(answer["error"], Value::Null, "{file}: {answer:#}");
    let shown = answer["data"]["text"].as_str().unwrap();
    assert_eq!(shown.trim_end(), text(&image, &["c", &address]).trim_end(), "{file}");
    assert_eq!(answer["image"]["architecture"], architecture, "{file}");
    shown.to_owned()
}

#[test]
fn windows_code_reads_its_arguments_from_the_registers_windows_passes_them_in() {
    let shown = same_code("pe/app.exe", "dispatch", "x86_64");
    assert!(shown.contains("(rcx)") && !shown.contains("(rdi)"), "{shown}");
}

#[test]
fn thirty_two_bit_code_is_decoded_as_such_and_other_operations_are_refused() {
    let shown = same_code("i386/app.elf", "add_one", "i386");
    assert!(shown.contains("return (v_1 + 1);"), "{shown}");
    let image = fixture("i386/app.elf");
    // `mov dword ptr [message], 0x4000f4`: the string's address is an immediate.
    let shown = text(&image, &["refs", "i386 fixture"]);
    let place = shown.strip_prefix("text ").and_then(|rest| rest.split_whitespace().next()).unwrap();
    let found = query(&image, &[], &json!({ "operation": "refs", "address": place }));
    assert_eq!(found["data"]["references"][0]["memory_address"], place, "{found:#}");
    let refused = query(&image, &[], &json!({ "operation": "card", "address": address(&image, "add_one") }));
    assert_eq!(refused["error"]["code"], "unsupported_architecture", "{refused:#}");
    assert!(refused["error"]["message"].as_str().unwrap().contains("calls, callers, asm, c"), "{refused:#}");
}

#[test]
fn a_dotnet_method_reads_as_csharp_and_never_as_native_code() {
    let shown = same_code("dotnet/Shapes.dll", "Program::Main", "cil");
    assert!(shown.contains("Main("), "{shown}");
    let image = fixture("dotnet/Shapes.dll");
    let address = address(&image, "Program::Main");
    for operation in ["asm", "calls", "card", "refs", "callers"] {
        let refused = query(&image, &[], &json!({ "operation": operation, "address": address }));
        assert_eq!(refused["error"]["code"], "unsupported_architecture", "{operation}: {refused:#}");
    }
    let info = query(&image, &[], &json!({ "operation": "info" }));
    assert_eq!(info["data"]["triage"]["language"], "dotnet", "{info:#}");
}

/// Every request `info` recommends is one the image answers.
#[test]
fn recommended_queries_answer_on_the_image_they_are_given_for() {
    for file in ["pe/app.exe", "i386/app.elf", "dotnet/Shapes.dll", "arm64/same.arm64.macho", "macho/legacy.macho"] {
        let image = fixture(file);
        let info = query(&image, &[], &json!({ "operation": "info" }));
        let recommended = info["data"]["triage"]["recommended_queries"].as_array().unwrap();
        assert!(!recommended.is_empty(), "{file}: {info:#}");
        for next in recommended {
            let answer = query(&image, &[], &next["request"]);
            assert_eq!(answer["error"], Value::Null, "{file}: {next}");
        }
    }
}

#[test]
fn a_universal_binary_answers_from_the_slice_that_arch_names() {
    let fat = fixture("macho/fat.macho");
    let bytes = std::fs::read(&fat).unwrap();
    let mut digest = String::new();
    for byte in Sha256::digest(&bytes) {
        write!(digest, "{byte:02x}").unwrap();
    }
    for (arch, thin, architecture) in
        [("x86_64", "macho/basic.macho", "x86_64"), ("arm64", "arm64/same.arm64.macho", "aarch64")]
    {
        let request = json!({ "operation": "info" });
        let answer = query(&fat, &["--arch", arch], &request);
        assert_eq!(answer["error"], Value::Null, "{arch}: {answer:#}");
        assert_eq!(answer["data"], query(&fixture(thin), &[], &request)["data"], "{arch}");
        // The identity is the file's, as `shasum` and `ls` give it.
        let identity = &answer["image"];
        assert_eq!(
            (&identity["sha256"], &identity["bytes"], &identity["architecture"]),
            (&json!(digest), &json!(bytes.len()), &json!(architecture))
        );
    }
}

#[test]
fn a_member_of_a_dotnet_assembly_is_an_image_of_its_own() {
    let member = PathBuf::from(format!("{}!Lathe", fixture("dotnet/Packed.dll").display()));
    let info = query(&member, &[], &json!({ "operation": "info" }));
    assert_eq!((&info["error"], &info["image"]["bytes"]), (&Value::Null, &json!(4096)), "{info:#}");
}
