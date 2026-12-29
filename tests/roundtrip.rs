/*
 * XRef — listings compute what the functions compute (#539 to #547, #562 to #585)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Functions that scripts/roundtrip.py has made: tests/fixtures/native/mixed.c mixes the widths and the signs of
//! integers, memory.c works with a structure behind a pointer, numbers.c computes in floating point, extended.c
//! with the 80 bits of a `long double`, and flow.c nests `switch`, `goto` and loops. The C compiler of the host compiles their listings, and both
//! sides run with the same arguments.

#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{collections::BTreeMap, error::Error, fmt::Write as _, path::Path, process::Command};

/// The functions of one source.
struct Kind {
    source: &'static str,
    count: usize,
    returned: &'static str,
    parameters: &'static str,
    /// What the parameters of a listing get.
    arguments: &'static [(&'static str, &'static str)],
    /// The function of `roundtrip.h` that compares both sides.
    compare: &'static str,
}

const MIXED: Kind = Kind {
    source: "mixed",
    count: 150,
    returned: "u64",
    parameters: "u64 a, u64 b",
    arguments: &[("arg_0", "a"), ("arg_1", "b")],
    compare: "compare",
};
const FLOW: Kind = Kind { source: "flow", count: 78, ..MIXED };
const MEMORY: Kind = Kind {
    source: "memory",
    count: 80,
    returned: "u64",
    parameters: "struct record *r, u64 x",
    arguments: &[("arg_0", "(void *)r"), ("arg_1", "x")],
    compare: "compare_memory",
};
const FLOW_MEMORY: Kind = Kind { source: "flowmem", count: 9, ..MEMORY };
const NUMBERS: Kind = Kind {
    source: "numbers",
    count: 80,
    returned: "double",
    parameters: "double x, double y",
    // On arm64 the parameters count from the first one, on x86-64 those in `xmm` registers on their own.
    arguments: &[("arg_0", "x"), ("arg_1", "y"), ("arg_f0", "x"), ("arg_f1", "y")],
    compare: "compare_numbers",
};

/// Only x86-64 has this type, so the check runs there.
#[cfg(target_arch = "x86_64")]
const EXTENDED: Kind = Kind {
    source: "extended",
    count: 50,
    returned: "long double",
    parameters: "struct numbers *r, long double x, long double y",
    arguments: &[("arg_0", "(void *)r"), ("arg_6", "x"), ("arg_8", "y")],
    compare: "compare_extended",
};

fn output(command: &mut Command) -> Result<String, Box<dyn Error>> {
    let output = command.output()?;
    assert!(output.status.success(), "{command:?}: {}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

/// The listings of the functions `t0`, `t1` and so on, by their numbers.
fn listings(binary: &Path) -> Result<BTreeMap<usize, String>, Box<dyn Error>> {
    let xref = |args: &[&str]| output(Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(binary).args(args));
    let symbols = xref(&["sym", ""])?;
    let number = |name: &str| name.strip_prefix('t').and_then(|number| number.parse::<usize>().ok());
    let mut places = BTreeMap::new();
    for line in symbols.lines() {
        let mut words = line.split_whitespace();
        if let (Some(at), Some(number)) = (words.next(), words.next().and_then(number)) {
            places.insert(number, at);
        }
    }
    let args: Vec<&str> = std::iter::once("c").chain(places.values().copied()).collect();
    let text = xref(&args)?;
    let functions = text.split("/*\n * t").skip(1).filter_map(|listing| {
        let (number, _) = listing.split_once(' ')?;
        Some((number.parse().ok()?, listing.split_once("\n */\n")?.1.trim().to_owned()))
    });
    Ok(functions.collect())
}

/// `case 1 (0x1):` as C.
fn without_hex(body: &str) -> String {
    let mut parts = body.split("case ");
    let mut code = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let (head, rest) = part.split_once(':').unwrap_or((part, ""));
        write!(code, "case {}:{rest}", head.split(' ').next().unwrap_or(head)).unwrap();
    }
    code
}

/// `listing` as `x_N`, and `w_N` that calls it with two arguments.
fn wrapped(kind: &Kind, number: usize, listing: &str) -> String {
    let (head, body) = listing.split_once('{').expect("no body");
    let head = head.replace(&format!(" t{number}("), &format!(" x_{number}("));
    let body = without_hex(body);
    // `int f()` and `u64 f()` with a value of 32 bits are the same code.
    let low = match head.split(' ').next() {
        Some(ty @ ("i8" | "i16" | "i32")) => format!("(u{})", &ty[1..]),
        _ => String::new(),
    };
    let names = head.split(['(', ',', ')']).skip(1).filter_map(|parameter| parameter.trim().rsplit([' ', '*']).next());
    let given: Vec<&str> = names
        .filter(|name| name.starts_with("arg_"))
        .map(|name| kind.arguments.iter().find(|(parameter, _)| *parameter == name).map_or("0", |(_, given)| given))
        .collect();
    let call = format!("{low}x_{number}({})", given.join(", "));
    let (returned, parameters) = (kind.returned, kind.parameters);
    format!("static {head}{{{body}\nstatic {returned} w_{number}({parameters}) {{ return ({returned}){call}; }}\n")
}

/// Runs the functions and their listings, and gives the lines of those that differ. `level` is what the name of
/// the binary has behind that of the source.
fn differences(kind: &Kind, level: &str, arch: &str) -> Result<String, Box<dyn Error>> {
    let binary = format!("{}{level}.{arch}.elf", kind.source);
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/native");
    let listings = listings(&fixtures.join(&binary))?;
    assert_eq!(listings.len(), kind.count);
    let (mut code, mut calls) = ("#include \"roundtrip.h\"\n".to_owned(), String::new());
    for (&number, listing) in &listings {
        // An instruction without pseudo-C is a comment with its operands.
        assert!(!listing.contains("/* mov") && !listing.contains("xmm0, "), "{binary}: {listing}");
        write!(code, "{} t{number}({});\n{}", kind.returned, kind.parameters, wrapped(kind, number, listing))?;
        writeln!(calls, "  {}({number}, t{number}, w_{number});", kind.compare)?;
    }
    writeln!(code, "int main(void) {{\n{calls}  return 0;\n}}")?;
    let folder = std::env::temp_dir().join(format!("xref-roundtrip-{binary}-{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    let (source, program) = (folder.join("listings.c"), folder.join("compare"));
    std::fs::write(&source, code)?;
    // Sums wrap in the source of the fixture and in the processor. A listing assigns addresses and numbers to
    // each other as the code does.
    let mut compiler = Command::new("cc");
    compiler.args(["-O1", "-w", "-fwrapv", "-fno-strict-aliasing", "-ffp-contract=off", "-fno-math-errno"]);
    compiler.args(["-Wno-int-conversion", "-Wno-incompatible-pointer-types", "-I"]).arg(&fixtures);
    let original = fixtures.join(format!("{}.c", kind.source));
    output(compiler.arg(&source).arg(original).arg("-o").arg(&program).arg("-lm"))?;
    let found = output(&mut Command::new(&program))?;
    std::fs::remove_dir_all(&folder)?;
    Ok(found)
}

/// Compares the listings of both processors, with and without optimisation.
fn all_agree(kind: &Kind) -> Result<(), Box<dyn Error>> {
    for arch in ["x86_64", "aarch64"] {
        for level in ["", "0"] {
            assert_eq!(differences(kind, level, arch)?, "", "{}{level}.{arch}", kind.source);
        }
    }
    Ok(())
}

#[test]
fn listings_with_integers_compute_what_the_functions_compute() -> Result<(), Box<dyn Error>> {
    all_agree(&MIXED)
}

#[test]
fn listings_with_a_structure_compute_what_the_functions_compute() -> Result<(), Box<dyn Error>> {
    all_agree(&MEMORY)
}

#[test]
#[cfg(target_arch = "x86_64")]
fn listings_with_a_long_double_compute_what_the_functions_compute() -> Result<(), Box<dyn Error>> {
    for level in ["", "0"] {
        assert_eq!(differences(&EXTENDED, level, "x86_64")?, "", "extended{level}");
    }
    Ok(())
}

#[test]
fn listings_with_floating_point_compute_what_the_functions_compute() -> Result<(), Box<dyn Error>> {
    all_agree(&NUMBERS)
}

#[test]
fn listings_with_nested_control_flow_compute_what_the_functions_compute() -> Result<(), Box<dyn Error>> {
    for arch in ["x86_64", "aarch64"] {
        for level in ["", "0", "2"] {
            assert_eq!(differences(&FLOW, level, arch)?, "", "flow{level}.{arch}");
            assert_eq!(differences(&FLOW_MEMORY, level, arch)?, "", "flowmem{level}.{arch}");
        }
    }
    Ok(())
}
