/*
 * XRef — .NET assemblies: metadata, IL cross-references, asm, pseudo-C# and portable PDB (#343)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{error::Error, path::Path, process::Command};

/// `tests/fixtures/dotnet/Shapes.dll` and its portable `Shapes.pdb`, built by `build.sh` next to
/// them from `Shapes.cs`.
fn xref(args: &[&str]) -> Result<(bool, String, String), Box<dyn Error>> {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dotnet/Shapes.dll");
    let output = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(binary).args(args).output()?;
    Ok((output.status.success(), String::from_utf8(output.stdout)?, String::from_utf8(output.stderr)?))
}

fn run(args: &[&str]) -> Result<String, Box<dyn Error>> {
    let (ok, stdout, stderr) = xref(args)?;
    assert!(ok, "{args:?}: {stderr}");
    Ok(stdout)
}

/// The address of the method `name` from `sym`.
fn method(name: &str) -> Result<String, Box<dyn Error>> {
    let sym = run(&["sym", name])?;
    let line = sym.lines().find(|line| line.contains(&format!("::{name} "))).unwrap_or_default();
    Ok(line.split_whitespace().next().unwrap_or_default().to_owned())
}

#[test]
fn an_assembly_reads_its_metadata() -> Result<(), Box<dyn Error>> {
    let stats = run(&["stats"])?;
    assert!(stats.contains("format .NET assembly (PE32, machine 0x014c)"), "{stats}");
    assert!(stats.contains("flags 0x1 (ILONLY)") && stats.contains("metadata v4.0.30319"), "{stats}");
    assert!(stats.contains("assembly Shapes 1.0.0.0") && stats.contains("ReadyToRun no"), "{stats}");
    assert!(stats.contains("entry point 0x") && stats.contains("Xref.Fixture.Program::Main"), "{stats}");
    assert!(stats.contains("System.Console 7.0.0.0") && stats.contains("portable PDB: 3 documents"), "{stats}");
    let sym = run(&["sym", "Describe"])?;
    assert!(sym.contains("Xref.Fixture.Program::Describe  static string Describe(int which, double size)"), "{sym}");
    let classes = run(&["classes", "Fixture", "--fields", "--methods"])?;
    assert!(classes.contains("Xref.Fixture.Circle  sealed class : Xref.Fixture.Shape"), "{classes}");
    assert!(classes.contains("Xref.Fixture.Shape  abstract class : object"), "{classes}");
    assert!(classes.contains("Xref.Fixture.Program  static class"), "{classes}");
    assert!(classes.contains("Xref.Fixture.IShape  interface  token"), "{classes}");
    assert!(classes.contains("Xref.Fixture.Point  struct : System.ValueType"), "{classes}");
    assert!(classes.contains("field 0x04000003  static int Count"), "{classes}");
    assert!(classes.contains("static T First<T>(System.Collections.Generic.List<T> items)"), "{classes}");
    Ok(())
}

#[test]
fn refs_callers_and_calls_follow_tokens() -> Result<(), Box<dyn Error>> {
    let describe = method("Describe")?;
    let main = method("Main")?;
    let refs = run(&["refs", "unknown shape"])?;
    assert!(refs.contains("string 0x70") && refs.contains("\"unknown shape\""), "{refs}");
    assert!(refs.contains(&format!("in {describe} Xref.Fixture.Program::Describe  ldstr \"unknown shape\"")), "{refs}");
    assert!(refs.ends_with("1 hits\n"), "{refs}");
    let callers = run(&["callers", "Describe"])?;
    assert!(
        callers.contains(&format!("in {main} Xref.Fixture.Program::Main  call Xref.Fixture.Program::Describe")),
        "{callers}"
    );
    // A method of another assembly, by its name.
    let writes = run(&["callers", "System.Console::WriteLine"])?;
    assert!(writes.ends_with("1 callers\n"), "{writes}");
    let calls = run(&["calls", &main])?;
    assert!(calls.contains(&format!("call Xref.Fixture.Program::Describe ({describe})")), "{calls}");
    assert!(calls.contains("call Xref.Fixture.Program::First<int>"), "{calls}");
    assert!(calls.contains("newobj System.Collections.Generic.List<int>::.ctor"), "{calls}");
    Ok(())
}

#[test]
fn asm_and_c_read_the_il() -> Result<(), Box<dyn Error>> {
    let describe = method("Describe")?;
    let asm = run(&["asm", &describe])?;
    assert!(asm.contains(".locals init (Xref.Fixture.Shape shape, string V_1)"), "the PDB names the local:\n{asm}");
    assert!(asm.contains("ldstr \"unknown shape\"") && asm.contains("newobj Xref.Fixture.Circle::.ctor (0x"), "{asm}");
    assert!(asm.contains("// /src/Shapes.cs:86"), "{asm}");
    assert!(asm.contains("catch System.FormatException") && asm.contains("finally  IL_"), "{asm}");
    let c = run(&["c", &describe])?;
    for expected in [
        "static string Describe(int which, double size)",
        "if (which != 0) {",
        "shape = new Circle(size);",
        "shape = new Rect(size, (size * 2.0));",
        "throw new ArgumentOutOfRangeException(\"which\", \"unknown shape\");",
        "            return shape.ToString();\n        } catch (System.FormatException ex) {",
        "} catch (System.FormatException ex) {",
        "} finally {",
        "Shape.Count = (Shape.Count - 1);",
    ] {
        assert!(c.contains(expected), "{expected}\n{c}");
    }
    assert!(!c.contains("goto") && !c.contains("IL_"), "{c}");
    let first = run(&["c", &method("First")?])?;
    assert!(first.contains("return items[0];") && first.contains("default(T)"), "{first}");
    let func = run(&["func", &describe])?;
    assert!(func.contains("Xref.Fixture.Program::Describe  token 0x0600000e"), "{func}");
    Ok(())
}

/// `c` of `name`, which must hold every line of `expected` and no `goto` or stack temporary.
fn structured(name: &str, expected: &[&str]) -> Result<(), Box<dyn Error>> {
    let c = run(&["c", &method(name)?])?;
    for line in expected {
        assert!(c.contains(line), "{name}: {line}\n{c}");
    }
    assert!(!c.contains("goto") && !c.contains("stack_") && !c.contains("IL_"), "{name}\n{c}");
    Ok(())
}

#[test]
fn c_structures_loops_branches_and_switches() -> Result<(), Box<dyn Error>> {
    structured("Total", &["total = 0.0;", "foreach (shape in shapes) {", "total = (total + shape.Area());"])?;
    structured("SumTo", &["for (i = 0; i < n; i++) {", "sum = (sum + i);", "return sum;"])?;
    structured("Halve", &["while (n > 1) {", "n = (n / 2);", "return steps;"])?;
    structured("Longest", &["foreach (word in words) {", "if (word.Length > best) {"])?;
    structured("SumList", &["foreach (item in items) {", "sum = (sum + item);"])?;
    structured(
        "Grade",
        &["if (score >= 90) {", "} else if (score >= 50) {", "grade = \"middle\";", "} else {", "grade = \"low\";"],
    )?;
    structured("Name", &["switch (day) {", "case 0:", "case 3:", "default:", "name = \"many\";"])?;
    structured("Clamp", &["return ((value <= limit ? value : limit) + 1);"])?;
    structured(
        "Doubled",
        &["Enumerable.Select<int, int>(items, <>c.<>9__11_0 ?? (<>c.<>9__11_0 = new Func<int, int>("],
    )?;
    Ok(())
}

#[test]
fn native_commands_say_the_assembly_holds_il() -> Result<(), Box<dyn Error>> {
    let (ok, _, stderr) = xref(&["card", &method("Describe")?])?;
    assert!(!ok && stderr.contains("a .NET assembly holds IL"), "{stderr}");
    Ok(())
}
