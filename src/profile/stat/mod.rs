/*
 * XRef — `live stat`: exact hardware and software counter totals per thread; `stat diff`
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `xref live stat --pid P` counts events (instructions, cycles, cache misses, page faults...) with
//! one perf counter per thread and event, without sampling, and prints the totals per thread. With
//! `--pid` each counter also counts the threads its thread creates afterwards; with `--tid` it
//! counts that thread alone. `--json` keeps the enabled and running time of every counter, so a
//! multiplexed counter shows, and `xref stat diff` compares such runs: the change of each counter
//! and the spread of the runs on each side.
#![cfg_attr(not(all(target_os = "linux", target_arch = "x86_64")), allow(dead_code, unused_imports))]

pub mod args;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod capture;
pub mod diff;
pub mod report;
#[cfg(test)]
mod tests;

use std::io::Write;

pub use args::{StatArgs, StatCommand, StatSubcommand};

#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
pub fn run(args: &StatArgs, _out: &mut dyn Write) -> Result<(), Box<dyn std::error::Error>> {
    args.validate()?;
    Err("unsupported_platform: live stat requires Linux x86-64".into())
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub fn run(args: &StatArgs, out: &mut dyn Write) -> Result<(), Box<dyn std::error::Error>> {
    use std::os::unix::fs::OpenOptionsExt;

    args.validate()?;
    // Created before counting, so a taken path fails at once and not after a long run.
    let mut file = match &args.out {
        Some(path) => Some(
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o644)
                .open(path)
                .map_err(|error| format!("{}: {error}", path.display()))?,
        ),
        None => None,
    };
    let interrupted = crate::live::register_interrupt_flag()?;
    let settings = capture::Settings {
        pid: args.pid,
        tids: &args.tids,
        events: &args.events,
        kernel: args.kernel,
        duration: args.duration,
        cancel: Some(&interrupted),
    };
    let report = capture::count(&settings).inspect_err(|_| {
        // The empty file of a failed count would block the retry.
        if let Some(path) = &args.out {
            let _ = std::fs::remove_file(path);
        }
    })?;
    if let Some(file) = &mut file {
        serde_json::to_writer(&mut *file, &report)?;
        writeln!(file)?;
    }
    if args.json {
        serde_json::to_writer(&mut *out, &report)?;
        writeln!(out)?;
    } else {
        report::render(&report, out)?;
    }
    Ok(())
}

/// `xref stat ...`: offline commands over `live stat --json` runs.
pub fn run_offline(command: &StatCommand, out: &mut dyn Write) -> Result<(), Box<dyn std::error::Error>> {
    match &command.command {
        StatSubcommand::Diff(args) => diff::run(args, out),
    }
}
