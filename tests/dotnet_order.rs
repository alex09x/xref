/*
 * XRef — .NET: the order of statements, the end of a try block, calls into generic classes, enum
 * constants (#446, #447, #448, #449)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{error::Error, path::Path, process::Command};

/// `xref -b tests/fixtures/dotnet/NAME ARGS`; `build_order.sh` builds Order.dll and Stack.dll.
fn run(name: &str, args: &[&str]) -> Result<String, Box<dyn Error>> {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dotnet").join(name);
    let output = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(binary).args(args).output()?;
    assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

/// The addresses of the methods `sym` finds for `name`.
fn addresses(binary: &str, name: &str) -> Result<Vec<String>, Box<dyn Error>> {
    let sym = run(binary, &["sym", name])?;
    let found: Vec<String> =
        sym.lines().filter(|line| line.starts_with("0x")).map(|l| l.split(' ').next().unwrap().to_owned()).collect();
    assert!(!found.is_empty(), "no {name}: {sym}");
    Ok(found)
}

/// The body of the method `Type::name` as `c` prints it, one space for each run of blanks.
fn body(binary: &str, name: &str) -> Result<String, Box<dyn Error>> {
    let text = run(binary, &["c", &addresses(binary, name)?[0]])?;
    let (_, body) = text.split_once("\n{\n").ok_or("no body")?;
    Ok(body.split_whitespace().collect::<Vec<_>>().join(" "))
}

#[test]
fn an_else_that_ends_a_try_block_stays() -> Result<(), Box<dyn Error>> {
    let update = body("Order.dll", "Handler::Update")?;
    assert!(update.contains("this.at = now; } else { this.mean = 0.0; this.at = now; } } catch"), "{update}");
    let dispatch = body("Order.dll", "Handler::Dispatch")?;
    assert!(dispatch.contains("this.OnMark(body); } else if (string.op_Equality(kind, \"ticker\")) {"), "{dispatch}");
    let looped = body("Order.dll", "Handler::Loop")?;
    assert!(looped.contains("V_0 = 0; } else { V_0 = (V_0 + 1); Thread.Sleep(1); } } catch"), "{looped}");
    // `break` out of a foreach goes where the loop ends.
    let find = body("Order.dll", "Handler::Find")?;
    assert!(find.contains("foreach (V_2 in known) {") && find.contains("break; }"), "{find}");
    Ok(())
}

#[test]
fn a_value_loaded_before_it_is_overwritten_keeps_its_old_value() -> Result<(), Box<dyn Error>> {
    assert_eq!(
        body("Stack.dll", "Stack::M")?,
        "int V_0; int V_1; V_0 = a; var t1 = V_0; V_0 = 255; V_1 = t1; return ((t1 * V_0) + V_1); }"
    );
    // Below a condition and both of its arms, and across a call that changes a static field.
    assert_eq!(body("Stack.dll", "Stack::Joined")?, "var t1 = a; a = 7; return ((t1 - (!flag ? 2 : 1)) * a); }");
    assert_eq!(
        body("Stack.dll", "Stack::Called")?,
        "var t1 = Stack.seed; Stack.Advance(); return (t1 - Stack.seed); }"
    );
    Ok(())
}

#[test]
fn csharp_that_reads_before_it_writes_keeps_the_order() -> Result<(), Box<dyn Error>> {
    let fill = body("Order.dll", "Waiting::Fill")?;
    assert!(
        fill.contains("var t1 = V_0; V_0 = (V_0 + 1); var t2 = first; first = (first - 1); items[t1] = t2;"),
        "{fill}"
    );
    let take = body("Order.dll", "Waiting::Take")?;
    assert_eq!(take, "var t1 = this.buffer; this.buffer = null; return t1; }");
    let next = body("Order.dll", "Waiting::Next")?;
    assert_eq!(next, "var t1 = this.count; this.count = 0; return t1; }");
    // Calls in one expression run in the order it reads, and need no temporaries.
    let same = body("Order.dll", "Waiting::Same")?;
    assert_eq!(same, "return (this.Read() == this.Skip(this.Read())); }");
    let named = body("Order.dll", "Waiting::Named")?;
    assert!(named.ends_with("t1[1] = text.Trim(); this.names.Add(string.Join(\",\", t1)); }"), "{named}");
    Ok(())
}

#[test]
fn callers_of_a_method_of_a_generic_class_are_found_through_its_instances() -> Result<(), Box<dyn Error>> {
    let restarts = addresses("Order.dll", "Box<T>::Restart")?;
    let [times, why] = restarts.as_slice() else { return Err(format!("{restarts:?}").into()) };
    // `Restart(int)` on Box<int> and Box<string>, `Restart(string)` on Box<int>.
    let by_times = run("Order.dll", &["callers", times])?;
    assert!(by_times.contains("Box<int>::Restart") && by_times.contains("Box<string>::Restart"), "{by_times}");
    assert!(by_times.ends_with("2 callers\n"), "{by_times}");
    assert!(run("Order.dll", &["callers", why])?.ends_with("1 callers\n"));
    // `calls` gives the address of the method itself.
    let calls = run("Order.dll", &["calls", &addresses("Order.dll", "Program::Main")?[0]])?;
    assert!(calls.contains(&format!("Box<string>::Restart ({times})")), "{calls}");
    // The field of the generic class, stored by its constructor and by Set.
    let fields = run("Order.dll", &["classes", "Box", "--exact", "--fields"])?;
    let token = fields.split_whitespace().skip_while(|word| *word != "field").nth(1).ok_or("no field")?;
    assert!(run("Order.dll", &["refs", token])?.ends_with("3 hits\n"));
    Ok(())
}

#[test]
fn classes_prints_the_values_of_constants_and_takes_an_exact_name() -> Result<(), Box<dyn Error>> {
    let kind = run("Order.dll", &["classes", "Kind", "--exact", "--fields"])?;
    assert!(kind.contains(".Kind Trade = 12\n") && kind.contains(".Kind Book = 61\n"), "{kind}");
    assert!(kind.ends_with("1 types\n"), "{kind}");
    let limits = run("Order.dll", &["classes", "Xref.Order.Limits", "--exact", "--fields"])?;
    for constant in [
        "int Retries = 5",
        r#"string Name = "order \"book\"""#,
        "Xref.Order.Kind Default = Kind.Depth",
        "bool Strict = true",
        "char Mark = 'x'",
        "double Ratio = 2.0",
        "string Nothing = null",
        "ulong Mask = 18446744073709551615",
    ] {
        assert!(limits.contains(&format!("static {constant}\n")), "{constant}: {limits}");
    }
    assert!(run("Order.dll", &["classes", "Kin", "--exact"])?.ends_with("0 types\n"));
    Ok(())
}

#[test]
fn a_constant_next_to_an_enum_value_reads_as_its_member() -> Result<(), Box<dyn Error>> {
    let test = body("Order.dll", "Feed::Test")?;
    for part in [
        "if (asked == Kind.Depth) {",
        "if (this.kind != Kind.Book) {",
        "if (this.Current() == (Kind)7) {",
        "if (this.kind == Kind.None) {",
        "(this.rights & (Rights.Write | Rights.Admin)) == Rights.None",
    ] {
        assert!(test.contains(part), "{part}: {test}");
    }
    // C# compiles the switch as one on `asked - 12`.
    let switch = body("Order.dll", "Feed::Switch")?;
    assert!(switch.starts_with("switch (asked) { case Kind.Trade: return 1; case Kind.Depth: return 20;"), "{switch}");
    assert!(switch.contains("default: return 0;"), "{switch}");
    Ok(())
}

#[test]
fn dump_writes_the_methods_whose_name_holds_a_text() -> Result<(), Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let out = dir.path().join("waiting");
    run("Order.dll", &["dump", "--src", "Waiting::", "--out", out.to_str().unwrap()])?;
    assert_eq!(std::fs::read_dir(&out)?.count(), 10);
    Ok(())
}
