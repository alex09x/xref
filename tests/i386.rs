/*
 * XRef — 32-bit x86 input: PE32 and ELF32 i386, read for navigation (#349)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{error::Error, path::Path, process::Command};

/// `xref -b tests/fixtures/i386/<fixture> <args>`. The fixtures are built by `build.sh` next to
/// them from `app.c` (the PE32 one imports `scale_by` and `mix_in` from `lib.dll`, the second through a thunk).
fn xref(fixture: &str, args: &[&str]) -> std::process::Output {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/i386").join(fixture);
    Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(binary).args(args).output().expect("xref runs")
}

fn run(fixture: &str, args: &[&str]) -> Result<String, Box<dyn Error>> {
    let output = xref(fixture, args);
    assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

fn functions(stats: &str) -> usize {
    stats.split_whitespace().nth(1).and_then(|n| n.parse().ok()).unwrap_or_default()
}

/// The address `sym` gives `name`.
fn address(fixture: &str, name: &str) -> Result<String, Box<dyn Error>> {
    let sym = run(fixture, &["sym", name])?;
    assert!(sym.contains(&format!("  {name}\n")), "{sym}");
    Ok(sym.split_whitespace().next().unwrap().to_owned())
}

/// `card` lifts x86-64 code only: it stops with the commands a 32-bit image answers.
fn refuses_lifting(fixture: &str, function: &str) {
    let output = xref(fixture, &["card", function]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(
            "this command reads x86-64 code; on a 32-bit x86 image xref answers func, sym, refs, callers, calls, asm, stats, deps, data, c and args"
        ),
        "{stderr}"
    );
}

/// `c` of `function`, asserting it names every one of `expected`.
fn c_names(fixture: &str, function: &str, expected: &[&str]) -> Result<String, Box<dyn Error>> {
    let c = run(fixture, &["c", function])?;
    for text in expected {
        assert!(c.contains(text), "{fixture} {function}: no {text:?} in\n{c}");
    }
    Ok(c)
}

#[test]
fn a_pe32_image_reads_functions_imports_relocations_and_exports() -> Result<(), Box<dyn Error>> {
    let stats = run("app.exe", &["stats"])?;
    // No `.pdata` on x86: the entry point, the export, the three handlers the relocated table
    // points to, announce (called) and run (the entry point's tail jump).
    // Since #349's second stage, also weigh (stdcall) and blend (fastcall), called by run.
    // Since #374, also the import thunk of mix_in and settle, placed after it.
    assert_eq!(functions(&stats), 11, "{stats}");
    assert!(stats.contains("imports 2 "), "{stats}");
    let dispatch = address("app.exe", "dispatch")?;
    let func = run("app.exe", &["func", &dispatch])?;
    assert!(func.contains(&dispatch), "{func}");
    let asm = run("app.exe", &["asm", &dispatch])?;
    assert!(asm.contains("push ebp") && asm.contains("mov ebp, esp"), "{asm}");
    let calls = run("app.exe", &["calls", &dispatch])?;
    assert!(calls.contains("scale_by via 0x40209c"), "the import through its IAT slot:\n{calls}");
    let callers = run("app.exe", &["callers", "scale_by"])?;
    assert!(callers.contains(&format!("in {dispatch} dispatch")), "{callers}");
    // announce names the string by its absolute address; dispatch calls announce.
    let refs = run("app.exe", &["refs", "i386 fixture ready"])?;
    let announce = refs.lines().find(|line| line.contains("mov ecx, 0x")).expect("the string's user");
    let announce = announce.split_whitespace().nth(2).unwrap();
    let callers = run("app.exe", &["callers", announce])?;
    assert!(callers.contains(&format!("in {dispatch} dispatch")), "{callers}");
    refuses_lifting("app.exe", &dispatch);
    Ok(())
}

#[test]
fn a_pe32_dll_reads_its_exports() -> Result<(), Box<dyn Error>> {
    address("lib.dll", "scale_by")?;
    address("lib.dll", "mix_in")?;
    Ok(())
}

#[test]
fn a_pe32_import_thunk_is_a_function_of_its_own_named_by_its_import() -> Result<(), Box<dyn Error>> {
    // `jmp dword ptr [IAT slot]` and one int3 of padding, then settle's `push ebp`.
    let thunk = address("app.exe", "thunk_mix_in")?;
    let func = run("app.exe", &["func", &thunk])?;
    assert!(func.contains("size 0x7") && func.ends_with("thunk_mix_in\n"), "{func}");
    let start = u64::from_str_radix(thunk.trim_start_matches("0x"), 16)?;
    let settle = format!("{:#x}", start + 7);
    let func = run("app.exe", &["func", &settle])?;
    assert!(func.contains(&format!("in {settle}..")), "settle has its own range:\n{func}");
    // The thunk is not read as settle's stdcall; settle keeps its `ret 8`.
    let c = c_names("app.exe", &thunk, &["thunk_mix_in — ", "import thunk", "return mix_in();"])?;
    assert!(!c.contains("stdcall"), "{c}");
    c_names("app.exe", &settle, &["convention: stdcall (the callee pops 8 bytes)"])?;
    // run calls mix_in through the thunk and scale_by through its IAT slot.
    let (run_fn, _) = call_site("app.exe", "dispatch")?;
    let c = c_names("app.exe", &run_fn, &["mix_in(*(u32 *)(0x403000), 5)", "scale_by(*(u32 *)(0x403000), 4)"])?;
    assert!(!c.contains("*(u32 *)(0x402"), "no call through a bare IAT slot:\n{c}");
    let calls = run("app.exe", &["calls", &run_fn])?;
    assert!(calls.contains(&format!("call {thunk} thunk_mix_in")) && calls.contains("call scale_by via"), "{calls}");
    let args = run("app.exe", &["args", "mix_in"])?;
    assert!(args.contains("stack1=5") && !args.contains("stack2"), "{args}");
    Ok(())
}

#[test]
fn an_elf32_image_reads_functions_from_its_unwind_entries() -> Result<(), Box<dyn Error>> {
    let stats = run("app.elf", &["stats"])?;
    assert_eq!(functions(&stats), 12, "{stats}");
    let announce = address("app.elf", "announce")?;
    let dispatch = address("app.elf", "dispatch")?;
    let func = run("app.elf", &["func", &announce])?;
    assert!(func.contains("announce"), "{func}");
    let asm = run("app.elf", &["asm", &announce])?;
    assert!(asm.contains("push ebp") && asm.contains("mov eax, [ebp+8]"), "{asm}");
    assert!(asm.contains("\"i386 fixture ready\""), "the string by its immediate address:\n{asm}");
    let refs = run("app.elf", &["refs", "i386 fixture ready"])?;
    assert!(refs.contains(&format!("in {announce} announce")), "{refs}");
    let callers = run("app.elf", &["callers", &announce])?;
    assert!(callers.contains(&format!("in {dispatch} dispatch")), "{callers}");
    let calls = run("app.elf", &["calls", &dispatch])?;
    assert!(calls.contains(&format!("{announce} announce")) && calls.contains("scale_by"), "{calls}");
    refuses_lifting("app.elf", &announce);
    Ok(())
}

/// The function `args` places the call sites of `callee` in, with its argument line.
fn call_site(fixture: &str, callee: &str) -> Result<(String, String), Box<dyn Error>> {
    let args = run(fixture, &["args", callee])?;
    let line = args.lines().next().unwrap_or_default().to_owned();
    let function = line.split_whitespace().nth(2).and_then(|range| range.split("..").next()).unwrap_or_default();
    Ok((function.to_owned(), line))
}

#[test]
fn c_reads_cdecl_stack_parameters_and_the_arguments_of_each_call() -> Result<(), Box<dyn Error>> {
    for fixture in ["app.exe", "app.elf"] {
        let dispatch = address(fixture, "dispatch")?;
        // int dispatch(int which, int value): both from the stack, `value` passed to the handler.
        c_names(
            fixture,
            &dispatch,
            &[
                "convention: cdecl",
                "arg_0 (stack +0x0)",
                "arg_1 (stack +0x4)",
                "dispatch(unk32 arg_0, unk32 arg_1)",
                "(arg_1);",
            ],
        )?;
        // run calls dispatch(sink, 41), weigh(sink, 7) and blend(sink, 2, 9), pushed or stored at [esp].
        let (run_fn, line) = call_site(fixture, &dispatch)?;
        assert!(line.contains("stack1=0x29"), "{line}");
        let c = c_names(fixture, &run_fn, &["convention: cdecl", "dispatch(", ", 41)", ", 7)", ", 2, 9)"])?;
        // Stack slots are named by `esp` in 32-bit code.
        assert!(!c.contains("[rsp"), "{c}");
    }
    Ok(())
}

#[test]
fn c_names_stdcall_and_fastcall_from_ret_n_and_the_registers_read_first() -> Result<(), Box<dyn Error>> {
    let weigh = address("app.elf", "weigh")?;
    c_names(
        "app.elf",
        &weigh,
        &[
            "convention: stdcall (the callee pops 8 bytes)",
            "weigh(unk32 arg_0, unk32 arg_1)",
            "v_1 = arg_0;",
            "* 5 + arg_1)",
        ],
    )?;
    let blend = address("app.elf", "blend")?;
    c_names(
        "app.elf",
        &blend,
        &["convention: fastcall (the callee pops 4 bytes)", "arg_0 (ecx)", "arg_1 (edx)", "arg_2 (stack +0x0)"],
    )?;
    let (_, line) = call_site("app.elf", "blend")?;
    assert!(line.contains("edx=2") && line.contains("stack0=9") && !line.contains("stack1"), "{line}");
    Ok(())
}

#[test]
fn args_lists_the_values_pushed_or_stored_before_each_call() -> Result<(), Box<dyn Error>> {
    for fixture in ["app.exe", "app.elf"] {
        let (_, line) = call_site(fixture, "dispatch")?;
        assert!(line.contains("stack0=") && line.contains("stack1=0x29") && !line.contains("stack2"), "{line}");
        assert!(!line.contains("ecx=") && !line.contains("rdi="), "a cdecl call passes no register:\n{line}");
    }
    let announce = address("app.elf", "announce")?;
    let (_, line) = call_site("app.elf", &announce)?;
    assert!(line.contains("stack0=eax") && !line.contains("stack1"), "{line}");
    let (_, line) = call_site("app.elf", "weigh")?;
    assert!(line.contains("stack1=7"), "{line}");
    Ok(())
}
