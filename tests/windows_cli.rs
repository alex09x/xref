/*
 * xref — Ultra blazing fast binary analysis
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![cfg(windows)]

use std::process::Command;

#[test]
fn windows_cli_omits_live_commands_and_rejects_them() -> Result<(), Box<dyn std::error::Error>> {
    let xref = env!("CARGO_BIN_EXE_xref");
    let help = Command::new(xref).arg("--help").output()?;
    assert!(help.status.success());
    let text = String::from_utf8(help.stdout)?;
    assert!(!text.lines().any(|line| line.trim_start().starts_with("live ")), "{text}");
    assert!(!text.contains("field-daemon"), "{text}");
    let live = Command::new(xref).args(["live", "--help"]).output()?;
    assert!(!live.status.success());
    assert!(String::from_utf8(live.stderr)?.contains("unrecognized subcommand"));
    let mcp = Command::new(xref).args(["mcp", "--help"]).output()?;
    assert!(mcp.status.success());
    let mcp_help = String::from_utf8(mcp.stdout)?;
    assert!(!mcp_help.contains("--allow-live-pid"));
    assert!(!mcp_help.contains("live PID"));
    let option = Command::new(xref).args(["-b", xref, "mcp", "--allow-live-pid", "1"]).output()?;
    assert!(!option.status.success());
    assert!(String::from_utf8(option.stderr)?.contains("unexpected argument"));
    Ok(())
}

#[test]
fn windows_cli_reads_pe_fixture() -> Result<(), Box<dyn std::error::Error>> {
    let xref = env!("CARGO_BIN_EXE_xref");
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/pe/app.exe");
    let output = Command::new(xref).arg("-b").arg(fixture).arg("stats").output()?;
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let text = String::from_utf8(output.stdout)?;
    assert!(text.contains("functions ") && text.contains("pointers "), "{text}");
    Ok(())
}
