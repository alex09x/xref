/*
 * xref — pseudo-C of x86-64 code that must not say something false
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

//! tests/fixtures/native/code.c, queue.c and names.cpp (#453, #457, #463, #467, #470, #471, #472, #473,
//! #477).

use std::{error::Error, path::Path, process::Command};

fn run(binary: &str, args: &[&str]) -> Result<String, Box<dyn Error>> {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(binary);
    let output = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(binary).args(args).output()?;
    assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

/// The address `sym` gives for the first name that ends with `name`.
fn address(binary: &str, name: &str) -> Result<String, Box<dyn Error>> {
    let sym = run(binary, &["sym", name])?;
    let line = sym.lines().find(|line| line.split("  ").nth(1).is_some_and(|found| found.trim().ends_with(name)));
    Ok(line.and_then(|line| line.split(' ').next()).ok_or_else(|| format!("no {name}: {sym}"))?.to_owned())
}

/// The body of `name` as `c` prints it, one space for each run of blanks.
fn body(binary: &str, name: &str) -> Result<String, Box<dyn Error>> {
    let text = run(binary, &["c", &address(binary, name)?])?;
    let (_, body) = text.split_once("{\n").ok_or("no body")?;
    Ok(body.split_whitespace().collect::<Vec<_>>().join(" "))
}

const CODE: &str = "native/code.x86_64.elf";

#[test]
fn a_condition_reads_what_the_instruction_before_it_tested() -> Result<(), Box<dyn Error>> {
    let space = body(CODE, "is_space")?;
    assert!(space.contains("if (((0x100000600 >> (arg_0 & 63)) & 1) != 0) {") && !space.contains("< 32"), "{space}");
    assert!(body(CODE, "in_set")?.ends_with("return ((v_1 >> (arg_1 & 31)) & 1) != 0; }"));
    let lock = body(CODE, "try_lock")?;
    assert!(lock.contains(" = __sync_bool_compare_and_swap((u32 *)(arg_0), 0, arg_1); return swapped_"), "{lock}");
    assert_eq!(body(CODE, "leading")?, "return lzcnt32(arg_0); }");
    assert_eq!(body(CODE, "lowest")?, "return (arg_0 != 0 ? tzcnt32(arg_0) : 77); }");
    Ok(())
}

#[test]
fn a_switch_is_no_loop_and_keeps_the_calls_of_its_arms() -> Result<(), Box<dyn Error>> {
    let pick = body(CODE, "pick")?;
    assert!(!pick.contains("while") && !pick.contains("sw_idx"), "{pick}");
    let forward = body(CODE, "forward")?;
    for name in ["a", "b", "c", "d", "e", "f"] {
        assert!(pick.contains(&format!("v_1 = {name}();")), "{pick}");
        assert!(forward.contains(&format!("return {name}();")), "{forward}");
    }
    Ok(())
}

#[test]
fn a_call_is_printed_once_even_when_nothing_reads_its_value() -> Result<(), Box<dyn Error>> {
    assert_eq!(body(CODE, "work")?, "store(arg_0); return; /* callers ignore rax */ }");
    // Two conditions on one result.
    let sign = body(CODE, "sign")?;
    assert_eq!(sign.matches("probe(arg_0)").count(), 1, "{sign}");
    assert!(sign.contains("< 0") || sign.contains(">= 0"), "{sign}");
    Ok(())
}

#[test]
fn a_conditional_tail_call_is_a_call() -> Result<(), Box<dyn Error>> {
    assert_eq!(body(CODE, "count")?, "if (arg_0 < 10) { return other(); } return space(); }");
    assert!(body(CODE, "choose")?.contains("{ return thrice(arg_0); } return twice(arg_0); }"));
    let calls = run(CODE, &["calls", &address(CODE, "count")?])?;
    assert!(calls.contains(" other\n") && calls.ends_with("2 calls\n"), "{calls}");
    assert!(run(CODE, &["path", "count", "other"])?.ends_with("1 paths\n"));
    Ok(())
}

#[test]
fn a_slice_of_a_loop_has_the_value_for_its_next_pass() -> Result<(), Box<dyn Error>> {
    let queue = "native/queue.x86_64.elf";
    let slice = run(queue, &["slice", &address(queue, "drain")?, "--to", "send"])?;
    for kept in ["take(ptr_1);", "ptr_1 = v_3;", "return /* report(v_2) */;"] {
        assert!(slice.contains(kept), "{kept}: {slice}");
    }
    assert!(!slice.contains("v_2 = "), "{slice}");
    Ok(())
}

#[test]
fn a_frame_opened_with_lea_has_locals_and_no_stack_arguments() -> Result<(), Box<dyn Error>> {
    let place = body(CODE, "place")?;
    assert!(place.contains("check(slot_18)") && !place.contains("arg_6"), "{place}");
    let resend = body(CODE, "resend")?;
    assert!(resend.contains("slot_48 = v_2; slot_40 = v_1;") && !resend.contains("arg_12"), "{resend}");
    Ok(())
}

#[test]
fn the_address_of_a_variable_in_bss_is_a_reference() -> Result<(), Box<dyn Error>> {
    let data = run(CODE, &["sym", "--data", "table"])?;
    let table = data.split(' ').next().unwrap();
    let refs = run(CODE, &["refs", table])?;
    assert!(refs.contains(&format!("load_table  mov edi, {table}  ; address")), "{refs}");
    let callers = run(CODE, &["callers", table])?;
    let taken = callers.split_once("address taken\n").unwrap().1;
    assert!(taken.contains("load_table"), "{callers}");
    Ok(())
}

#[test]
fn names_from_dwarf_may_have_template_arguments_and_operators() -> Result<(), Box<dyn Error>> {
    let report = body("native/names.x86_64.elf", "report")?;
    for name in ["List<long>::add(", "List<long>::sum(", "Counter::operator+=(", "largest<long>(", "List<long>::~List("]
    {
        assert!(report.contains(name), "{report}");
    }
    assert!(!report.contains("fn_"), "{report}");
    Ok(())
}
