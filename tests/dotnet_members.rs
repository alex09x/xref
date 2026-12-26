/*
 * xref — .NET methods called through a slot, sharing a body, or with a generated name
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

//! Members.cs, Generated.cs, Hooked.cs and Placeholders.il in tests/fixtures/dotnet (#461, #464, #465,
//! #468, #475).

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

const MEMBERS: &str = "dotnet/Members.dll";

#[test]
fn callers_lists_the_calls_through_an_interface_or_a_base_method() -> Result<(), Box<dyn Error>> {
    for (name, through, calls) in [
        ("Net::Send", "through Xref.Members.ISink::Send, which Xref.Members.Net::Send implements", 2),
        ("Log::Xref.Members.ISink.Send", "through Xref.Members.ISink::Send, which", 2),
        ("Mem::Put", "through Xref.Members.IStore<int>::Put, which", 1),
        ("Res::Dispose", "through System.IDisposable::Dispose, which", 2),
        ("Copy::Step", "through Xref.Members.Job::Step, which Xref.Members.Copy::Step overrides", 1),
        ("Wide::Size", "through Xref.Members.Base::Size, which Xref.Members.Wide::Size overrides", 1),
        // A class that inherits the method adds the interface.
        ("Base::Close", "through Xref.Members.ICloser::Close, which Xref.Members.Base::Close implements", 1),
        ("Bin<T>::Put", "through Xref.Members.IStore<int>::Put, which Xref.Members.Bin<T>::Put implements", 1),
        // Of two methods of one name only the generic one is called.
        ("Asker::Execute", "through System.Linq.IQueryProvider::Execute, which", 1),
        ("Label::Put", "through Xref.Members.IStore<string>::Put, which", 1),
    ] {
        let text = run(MEMBERS, &["callers", name])?;
        let (direct, slot) = text.split_once("0 callers\n").ok_or_else(|| text.clone())?;
        assert!(direct.is_empty() && slot.starts_with(through), "{name}: {text}");
        assert!(
            slot.contains(" (a call may reach another ") && slot.ends_with(&format!("\n{calls} callers\n")),
            "{text}"
        );
    }
    let classes = run(MEMBERS, &["classes"])?;
    for line in [
        "Net  class : object, Xref.Members.ISink  token",
        "Door  class : Xref.Members.Base, Xref.Members.ICloser  token",
    ] {
        assert!(classes.contains(&format!("Xref.Members.{line}")), "{classes}");
    }
    Ok(())
}

#[test]
fn methods_that_share_a_body_are_all_shown() -> Result<(), Box<dyn Error>> {
    let width = address(MEMBERS, "Door::Width")?;
    assert_eq!(width, address(MEMBERS, "Door::Locked")?);
    let c = run(MEMBERS, &["c", &width])?;
    assert!(
        c.contains("int Width()\n{\n    return 0;\n}") && c.contains("bool Locked(string key)\n{\n    return false;"),
        "{c}"
    );
    assert!(run(MEMBERS, &["asm", &width])?.contains("  same body: Xref.Members.Door::Locked  token 0x06"));
    let pour = address(MEMBERS, "Cup<A>::Pour")?;
    let asm = run(MEMBERS, &["asm", &pour])?;
    assert!(asm.contains("  A Pour(A what)\n") && asm.contains("  B Fill(B with)\n"), "{asm}");
    let c = run(MEMBERS, &["c", &pour])?;
    assert!(c.contains("A Pour(A what)\n") && c.contains("B Fill(B with)\n"), "{c}");
    let func = run(MEMBERS, &["func", &width])?;
    assert!(func.contains("Door::Width  token") && func.contains("Door::Locked  token"), "{func}");
    // A token names one of them.
    let token = func.lines().find(|line| line.contains("Locked")).and_then(|line| line.split("token ").nth(1)).unwrap();
    let one = run(MEMBERS, &["c", token.trim()])?;
    assert!(one.contains("bool Locked") && !one.contains("int Width"), "{one}");
    let callers = run(MEMBERS, &["callers", &width])?;
    assert!(callers.contains("callvirt Xref.Members.Door::Width\n1 callers\n"), "{callers}");
    Ok(())
}

#[test]
fn a_type_nested_in_a_generic_one_keeps_its_name() -> Result<(), Box<dyn Error>> {
    let each = body(MEMBERS, "Door::Each")?;
    assert!(each.starts_with("System.Collections.Generic.List<string>.Enumerator V_0;"), "{each}");
    Ok(())
}

#[test]
fn a_member_of_a_generic_type_has_one_name() -> Result<(), Box<dyn Error>> {
    let file = "dotnet/Generated.dll";
    let callers = run(file, &["callers", &address(file, "Box<T>::Box_m1")?])?;
    assert!(callers.contains(" Box<T>::Box_m0  call Box<T>::Box_m1\n1 callers"), "{callers}");
    assert!(body(file, "Box<T>::Box_m0")?.starts_with("this.Box_m1((n + 1));"));
    let main = run(file, &["c", &address(file, "Program::Main")?])?;
    assert!(main.contains(")).Box_m0(") && main.contains("Box_m0 (was PaleHarbor)"), "{main}");
    let fields = run(file, &["classes", "--fields", "Box"])?;
    assert!(fields.contains("T <Value>k__BackingField  generated (was amberGate)"), "{fields}");
    Ok(())
}

#[test]
fn the_table_of_a_hook_names_its_methods() -> Result<(), Box<dyn Error>> {
    let file = "dotnet/Hooked.dll";
    let stats = run(file, &["stats"])?;
    assert!(stats.contains("stub bodies restored: 2 through the JIT hook table"), "{stats}");
    assert!(stats.contains("JIT hook table: 2 entries, 0 at no method's code"), "{stats}");
    assert_eq!(body(file, "Rules::Allowed")?, "return (Rules.Limit(n) < 40); }");
    assert!(run(file, &["callers", "Rules::Limit"])?.ends_with("1 callers\n"));
    // Without a table `return true;` may be the code: it gets a hint among other stubs.
    let file = "dotnet/Placeholders.dll";
    assert!(run(file, &["stats"])?.contains("maybe stub bodies: 1 more, `return true;` and nothing else"));
    let allowed = body(file, "Rules::Allowed")?;
    assert!(allowed.starts_with("// maybe a stub body:") && allowed.ends_with("return true; }"), "{allowed}");
    Ok(())
}
