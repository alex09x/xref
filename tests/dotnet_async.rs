/*
 * XRef — `c` of a C# async method's MoveNext reads as the async method, with await (#415)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{
    error::Error,
    path::{Path, PathBuf},
    process::Command,
};

/// `tests/fixtures/dotnet/Async.dll`; `build_async.sh` builds it from Async.cs.
fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dotnet/Async.dll")
}

/// `xref -b Async.dll ARGS`.
fn run(args: &[&str]) -> Result<String, Box<dyn Error>> {
    let output = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(fixture()).args(args).output()?;
    assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

/// `c` of the method `sym PATTERN` lists first whose line holds `member`.
fn c_of(pattern: &str, member: &str) -> Result<String, Box<dyn Error>> {
    let sym = run(&["sym", pattern])?;
    let line = sym.lines().find(|line| line.starts_with("0x") && line.contains(member)).unwrap_or_default();
    let address = line.split_whitespace().next().unwrap_or_default();
    assert!(!address.is_empty(), "no {member} in {sym}");
    run(&["c", address])
}

/// `c` of the `MoveNext` of `<NAME>d__N`, which must read as an async method awaiting `awaited`.
fn move_next(name: &str, awaited: &[&str]) -> Result<String, Box<dyn Error>> {
    let text = c_of(&format!("<{name}>d__"), "::MoveNext")?;
    assert!(text.contains("read back with await"), "{text}");
    for value in awaited {
        assert!(text.contains(&format!("await {value}")), "await {value}: {text}");
    }
    for machine in ["<>1__state", "AwaitUnsafeOnCompleted", "<>u__", "<>t__builder", "goto"] {
        assert!(!text.contains(machine), "{machine}: {text}");
    }
    // `return v;` is not followed by the `return;` of the `ret` that ends MoveNext.
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    assert!(!lines.windows(2).any(|w| w[0].starts_with("return ") && w[1] == "return;"), "{text}");
    Ok(text)
}

#[test]
fn async_methods_read_as_await() -> Result<(), Box<dyn Error>> {
    // One await of Task<int>; `<>4__this` reads as `this`.
    let single = move_next("Single", &["Worker.Fetch(value)"])?;
    assert!(single.contains(".bias") && single.contains("return "), "{single}");
    // Two awaits in sequence; the local kept across them, a field, reads as `left`.
    let sequence = move_next("Sequence", &["Worker.Fetch(first)", "Worker.Fetch(left)"])?;
    assert!(sequence.contains("left = "), "{sequence}");
    // An await in a loop.
    let looped = move_next("Loop", &["Worker.Fetch(i)"])?;
    assert!(looped.contains("while (") || looped.contains("for ("), "{looped}");
    // Awaits inside try/catch and try/finally keep their handlers; the outer catch goes.
    let guarded = move_next("Guarded", &["Worker.Fetch(value)"])?;
    assert!(guarded.contains("try {") && guarded.contains("catch (System.InvalidOperationException"), "{guarded}");
    assert!(!guarded.contains("System.Exception") && !guarded.contains("SetException"), "{guarded}");
    let cleanup = move_next("Cleanup", &["Worker.Fetch(value)"])?;
    assert!(cleanup.contains("try {") && cleanup.contains("finally {"), "{cleanup}");
    assert!(cleanup.contains("Console.WriteLine(\"done\")"), "{cleanup}");
    // ConfigureAwait(false), a ValueTask<int> method, an async void method, a string result.
    move_next("Configured", &["Worker.Fetch(value).ConfigureAwait(false)"])?;
    let valued = move_next("Valued", &["Worker.FetchValue(value)"])?;
    assert!(valued.contains("return "), "{valued}");
    let fire = move_next("Fire", &["Worker.Pause();"])?;
    assert!(fire.contains("Console.WriteLine(value)") && !fire.contains("return "), "{fire}");
    let label = move_next("Label", &["Worker.Fetch(value)"])?;
    assert!(label.contains("\"value \"") && label.contains("return "), "{label}");
    Ok(())
}

#[test]
fn the_kickoff_method_names_its_move_next() -> Result<(), Box<dyn Error>> {
    let kickoff = c_of("Worker::Sequence", "Sequence")?;
    assert!(kickoff.contains("async: the body is in Xref.Async.Worker.<Sequence>d__"), "{kickoff}");
    assert!(kickoff.contains("::MoveNext at 0x"), "{kickoff}");
    Ok(())
}

#[test]
fn a_method_that_is_not_async_prints_unchanged() -> Result<(), Box<dyn Error>> {
    let plain = c_of("Worker::Plain", "Plain")?;
    assert!(!plain.contains("async:") && !plain.contains("await"), "{plain}");
    assert!(plain.contains("return (value + 7);"), "{plain}");
    Ok(())
}
