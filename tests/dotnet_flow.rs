/*
 * xref — .NET code that leaves a try block to another place than right behind it
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

//! tests/fixtures/dotnet/Flow.cs has the ways out of a `try`, `lock` and `foreach`; Dead.il has
//! instructions that never run in front of a flattened method (#454, #455, #456, #459, #460, #466).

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

#[test]
fn code_that_a_try_statement_goes_on_to_is_printed_where_it_runs() -> Result<(), Box<dyn Error>> {
    let drain = body("dotnet/Flow.dll", "Box::Drain")?;
    assert!(drain.contains("foreach (V_1 in names) { this.Print(V_1); } while (this.q.Count > 0) {"), "{drain}");
    assert!(drain.ends_with("} this.Print(\"done\"); }"), "{drain}");
    let count = body("dotnet/Flow.dll", "Box::Count")?;
    assert!(count.ends_with("while (this.n > 0) { this.n = (this.n - 1); } this.Print(\"zero\"); }"), "{count}");
    // The code behind the `if` and its `else`, and the early return.
    for (name, after) in [("Box::Pick", ""), ("Box::PickInTry", " } finally { this.Print(\"end\"); }")] {
        let pick = body("dotnet/Flow.dll", name)?;
        let joined = format!("V_3 = V_0.Count; this.Print(string.Concat(\"picked \", V_3.ToString()));{after} }}");
        assert!(pick.ends_with(&joined) && pick.matches("\"picked \"").count() == 1, "{pick}");
    }
    let early = body("dotnet/Flow.dll", "Box::PickInTry")?;
    assert!(early.contains("this.Print(\"no names\"); return; }"), "{early}");
    Ok(())
}

#[test]
fn a_return_or_break_in_a_try_block_is_one_in_the_listing() -> Result<(), Box<dyn Error>> {
    let put = body("dotnet/Flow.dll", "Gate::Put")?;
    assert!(put.contains("if (s == null) { return false; } if (this.q.Count > 9) { return false; }"), "{put}");
    assert!(put.ends_with("this.Print(string.Concat(\"put \", s)); return true; }"), "{put}");
    let first = body("dotnet/Flow.dll", "Gate::First")?;
    assert!(first.contains("if (V_1 == null) { return false; } this.last = int.Parse(V_1); return true; } catch"));
    assert!(first.ends_with("this.Print(string.Concat(\"skip \", V_1)); } } return false; }"), "{first}");
    let sum = body("dotnet/Flow.dll", "Gate::Sum")?;
    assert!(sum.contains("this.Print(\"too big\"); break; } V_0 = (V_0 + V_1);"), "{sum}");
    // The last `catch` goes on with the loop, the one before it leaves it.
    let feed = body("dotnet/Flow.dll", "Feed::Sum")?;
    assert!(feed.contains("while (this.q.Count > 0) {") && !feed.contains("goto"), "{feed}");
    assert!(
        feed.contains("catch (System.OverflowException ex) { break; } catch (System.FormatException ex) { this.Print(\"skipped\"); } }"),
        "{feed}"
    );
    Ok(())
}

#[test]
fn a_jump_out_of_a_try_block_has_its_place_in_the_listing() -> Result<(), Box<dyn Error>> {
    let each = body("dotnet/Flow.dll", "Jumps::Each")?;
    assert!(each.contains("try { if (Jumps.Skip(V_0)) continue;"), "{each}");
    let retry = body("dotnet/Flow.dll", "Jumps::Retry")?;
    assert!(retry.contains("while (1) { try { if (n == 0) { return false; }"), "{retry}");
    assert!(retry.ends_with("catch (System.DivideByZeroException ex) { n = (n - 1); } } }"), "{retry}");
    let once = body("dotnet/Flow.dll", "Jumps::Once")?;
    assert!(once.contains("if (Jumps.Skip(n)) { return; }"), "{once}");
    Ok(())
}

#[test]
fn async_lambdas_and_local_functions_read_with_await() -> Result<(), Box<dyn Error>> {
    for (machine, name, printed) in [
        ("Lambda>b__0>d::MoveNext", "<Lambda>b__0", "lambda"),
        ("g__Inner|0>d::MoveNext", "<Local>g__Inner|0", "local"),
    ] {
        let c = run("dotnet/Flow.dll", &["c", &address("dotnet/Flow.dll", machine)?])?;
        assert!(c.contains(&format!("async: the state machine of {name}, read back with await")), "{c}");
        assert!(c.contains("await V_1.t;") && c.contains(&format!(".Print(\"{printed}\");")), "{c}");
    }
    // Three awaits in a `try` whose `catch` awaits too: the code behind it stands behind it.
    let thrice = body("dotnet/Flow.dll", "Thrice>b__0>d::MoveNext")?;
    assert_eq!(thrice.matches("await V_1.<>4__this.Send(V_1.s);").count(), 3, "{thrice}");
    assert!(thrice.contains("this.<>7__wrap2 = 1; } V_4 = this.<>7__wrap2; if (V_4 == 1) {"), "{thrice}");
    assert!(thrice.contains("await V_1.<>4__this.Clean(V_5); }") && !thrice.contains("goto"), "{thrice}");
    Ok(())
}

#[test]
fn instructions_that_never_run_leave_nothing_behind() -> Result<(), Box<dyn Error>> {
    for name in ["T::One", "T::Two"] {
        assert_eq!(
            body("dotnet/Dead.dll", name)?,
            "int V_0; t1 = 1; while (1) { V_0 = t1; switch (V_0) { case 0:default: return; case 1: \
             Console.WriteLine(\"A\"); t1 = 0; break; } } }"
        );
    }
    Ok(())
}

/// Every `goto` of every fixture has its label, and `dump` says nothing about missing ones.
#[test]
fn no_listing_has_a_goto_without_its_label() -> Result<(), Box<dyn Error>> {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dotnet");
    for entry in std::fs::read_dir(fixtures)? {
        let path = entry?.path();
        if path.extension().is_none_or(|extension| extension != "dll") {
            continue;
        }
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        let out = std::env::temp_dir().join(format!("xref-flow-{}-{name}", std::process::id()));
        let lines = run(&format!("dotnet/{name}"), &["dump", "--out", out.to_str().unwrap()]);
        let text: String =
            std::fs::read_dir(&out)?.map(|file| std::fs::read_to_string(file?.path())).collect::<Result<_, _>>()?;
        std::fs::remove_dir_all(&out)?;
        assert!(!lines?.contains("is not in this listing") && !text.contains("is not in this listing"), "{name}");
    }
    Ok(())
}
