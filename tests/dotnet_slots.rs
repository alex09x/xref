/*
 * xref — .NET calls that reach a method through a slot, and the names callers and refs take
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

//! Stubbed.cs and Slots.cs in tests/fixtures/dotnet (#508-#513).

use std::{error::Error, path::Path, process::Command};

fn run(binary: &str, args: &[&str]) -> Result<String, Box<dyn Error>> {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(binary);
    let output = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(binary).args(args).output()?;
    assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

/// The lines of an answer with the address of each call left out.
fn lines(text: &str) -> Vec<String> {
    let line = |line: &str| line.split_once("  in ").map_or(line, |(_, rest)| rest).to_owned();
    text.lines().map(line).collect()
}

const STUBBED: &str = "dotnet/Stubbed.dll";
const SLOTS: &str = "dotnet/Slots.dll";

#[test]
fn the_block_of_a_slot_has_the_calls_through_its_stubs() -> Result<(), Box<dyn Error>> {
    let text = run(STUBBED, &["callers", "Net::Send"])?;
    let wanted = [
        "0 callers",
        "through ISink::Send, which Net::Send implements (a call may reach another implementation):",
        "0x1000214e P::Run  callvirt ISink::Send",
        "0x1000214e P::Run  call ISink::Send /* via Relay.Send */",
        "2 callers",
    ];
    assert_eq!(lines(&text), wanted, "{text}");
    let text = run(STUBBED, &["callers", "Copy::Step"])?;
    let wanted = [
        "0 callers",
        "through Job::Step, which Copy::Step overrides (a call may reach another override):",
        "0x1000214e P::Run  call Job::Step /* via Relay.Step */",
        "1 callers",
    ];
    assert_eq!(lines(&text), wanted, "{text}");
    // `base.Step(n)` runs the base method itself.
    let text = run(STUBBED, &["callers", "Twice::Step"])?;
    assert_eq!(lines(&text), ["0 callers", "through Plain::Step, which Twice::Step overrides: 0 callers"], "{text}");
    Ok(())
}

#[test]
fn a_call_in_generic_code_reaches_the_method_of_a_closed_type() -> Result<(), Box<dyn Error>> {
    let text = run(SLOTS, &["callers", "Shelf.Shelf::Put"])?;
    let wanted = [
        "0 callers",
        "through Shelf.IStore<int>::Put, which Shelf.Shelf::Put implements (a call may reach another implementation):",
        "0x1000236e Shelf.P::Fill  callvirt Shelf.IStore<T>::Put",
        "1 callers",
    ];
    assert_eq!(lines(&text), wanted, "{text}");
    // `IStore<string>` and `IStore<List<T>>` never are `IStore<int>`.
    assert!(!text.contains("Words") && !text.contains("Lists"), "{text}");
    let text = run(SLOTS, &["callers", "Shelf.Letter::Print"])?;
    assert!(
        text.contains("through Shelf.Report<string>::Print, which Shelf.Letter::Print overrides (a call"),
        "{text}"
    );
    assert!(text.contains("Shelf.Report<T>::Run  callvirt Shelf.Report<T>::Print\n1 callers\n"), "{text}");
    let text = run(SLOTS, &["callers", "Shelf.ByLength::Compare"])?;
    let through =
        "through System.Collections.Generic.IComparer<string>::Compare, which Shelf.ByLength::Compare implements";
    assert!(text.contains(through), "{text}");
    assert!(text.contains("Shelf.P::Sorted  callvirt System.Collections.Generic.IComparer<T>::Compare"), "{text}");
    Ok(())
}

#[test]
fn an_override_has_the_interfaces_of_its_base_types() -> Result<(), Box<dyn Error>> {
    let text = run(SLOTS, &["callers", "Zoo.Puppy::Sound"])?;
    let wanted = [
        "0 callers",
        "through Zoo.IAnimal::Sound, which Zoo.Puppy::Sound implements (a call may reach another implementation):",
        "0x100022eb Zoo.P::Hear  callvirt Zoo.IAnimal::Sound",
        "1 callers",
        "through Zoo.Dog::Sound, which Zoo.Puppy::Sound overrides: 0 callers",
    ];
    assert_eq!(lines(&text), wanted, "{text}");
    // However many base classes are in between.
    let text = run(SLOTS, &["callers", "Zoo.Pug::Sound"])?;
    assert!(text.contains("through Zoo.IAnimal::Sound, which Zoo.Pug::Sound implements (a call"), "{text}");
    // An interface that only another derived class has.
    let text = run(SLOTS, &["callers", "Kennel.Puppy::Sound"])?;
    assert_eq!(
        lines(&text),
        ["0 callers", "through Kennel.Dog::Sound, which Kennel.Puppy::Sound overrides: 0 callers"]
    );
    // Above a `new virtual` method.
    let text = run(SLOTS, &["callers", "Lab.Puppy::Sound"])?;
    assert_eq!(lines(&text), ["0 callers", "through Lab.Robot::Sound, which Lab.Puppy::Sound overrides: 0 callers"]);
    Ok(())
}

#[test]
fn callers_takes_the_generic_names_that_xref_prints() -> Result<(), Box<dyn Error>> {
    let text = run(SLOTS, &["callers", "Report<string>::Print"])?;
    assert!(text.contains("Names.Report<T>::Run  callvirt Names.Report<T>::Print\n"), "{text}");
    let text = run(SLOTS, &["callers", "System.Collections.Generic.IComparer<T>::Compare"])?;
    assert!(
        text.contains("Names.Pair<T>::Sorted  callvirt System.Collections.Generic.IComparer<T>::Compare\n"),
        "{text}"
    );
    // The name 0.14.5 printed still works.
    let text = run(SLOTS, &["callers", "IComparer<T0>::Compare"])?;
    assert!(text.ends_with("2 callers\n"), "{text}");
    let text = run(SLOTS, &["callers", "Names.P::Show<bool>"])?;
    assert_eq!(lines(&text), ["0x100021d7 Names.P::Main  call Names.P::Show<bool>", "1 callers"], "{text}");
    Ok(())
}

#[test]
fn refs_lists_the_uses_of_a_field_or_method_given_by_name() -> Result<(), Box<dyn Error>> {
    let uses = [
        "0x10002146 Pantry.Jar::Eat  ldfld Pantry.Jar::cookies",
        "0x10002146 Pantry.Jar::Eat  stfld Pantry.Jar::cookies",
        "0x10002156 Pantry.Jar::Main  ldfld Pantry.Jar::cookies",
        "0x1000216e Pantry.Jar::.ctor  stfld Pantry.Jar::cookies",
        "4 hits",
    ];
    for name in ["cookies", "Jar::cookies"] {
        let text = run(SLOTS, &["refs", name])?;
        let mut wanted =
            vec![format!("user string {name:?} not found"), "field 0x04000002  Pantry.Jar::cookies".into()];
        wanted.extend(uses.map(String::from));
        assert_eq!(lines(&text), wanted, "{text}");
    }
    let text = run(SLOTS, &["refs", "Eat"])?;
    assert!(text.ends_with("Pantry.Jar::Main  callvirt Pantry.Jar::Eat\n1 hits\n"), "{text}");
    Ok(())
}

#[test]
fn a_slot_of_another_assembly_is_named() -> Result<(), Box<dyn Error>> {
    let text = run(SLOTS, &["callers", "Fruit.Same::Equals"])?;
    let note = "Fruit.Same implements System.Collections.Generic.IEqualityComparer<string> of mscorlib: \
                calls through it in other files are not listed";
    assert_eq!(lines(&text), ["0 callers", note], "{text}");
    // A struct's base type is in mscorlib, and its chain ends at `object`.
    let text = run(SLOTS, &["callers", "Fruit.Weight::ToString"])?;
    let wanted = [
        "0 callers",
        "through object::ToString, which Fruit.Weight::ToString overrides (a call may reach another override):",
        "0x100020ad Fruit.P::Show  callvirt object::ToString",
        "1 callers",
    ];
    assert_eq!(lines(&text), wanted, "{text}");
    Ok(())
}
