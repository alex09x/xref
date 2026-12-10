/*
 * XRef — function names from Free Pascal RTTI when a binary has neither .symtab nor DWARF (#276)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A Free Pascal binary stripped of every symbol still names some of its code: the method table
//! of a class names its published methods, and the VMT slots say which class brings each virtual
//! method. A slot method a class overrides is `TClass.Destroy` for the `TObject` slots and
//! `TClass.virtual13` past them; one code address in the slots of unrelated classes (the abstract
//! error stub) gets no name from them.

use std::collections::HashMap;

use crate::image::Image;

/// Delphi run-time library classes whose virtual methods are declared in a known order: unit,
/// class name (a generic's name up to `<`), the methods by slot, and the slots that are abstract.
/// A class's slots take these names only when its own VMT holds the abstract error stub in exactly
/// those slots, which a different version or layout would not (#401).
const RTL_VIRTUALS: &[(&str, &str, &[&str], &[usize])] = &[
    ("System.Classes", "TThread", &["DoTerminate", "TerminatedSet", "Execute"], &[2]),
    ("System.Generics.Collections", "TEnumerator<", &["DoGetCurrent", "DoMoveNext"], &[0, 1]),
    ("System.Generics.Collections", "TEnumerable<", &["DoGetEnumerator", "ToArray"], &[0]),
];

/// The code address most VMT slots that no class inherits share: the abstract error stub, when
/// at least three slots of different classes hold it.
fn abstract_stub(classes: &super::Classes) -> Option<u64> {
    let mut counts: HashMap<u64, usize> = HashMap::new();
    for class in classes.iter() {
        let inherited =
            class.parent.and_then(|parent| classes.at(parent)).map_or(&[][..], |parent| &parent.methods[..]);
        for (slot, &target) in class.methods.iter().enumerate() {
            if inherited.get(slot) != Some(&target) {
                *counts.entry(target).or_default() += 1;
            }
        }
    }
    counts
        .into_iter()
        .filter(|&(_, count)| count >= 3)
        .max_by_key(|&(at, count)| (count, std::cmp::Reverse(at)))
        .map(|(at, _)| at)
}

/// The name of virtual slot `slot` of `class` when a run-time library class of `RTL_VIRTUALS`
/// brings it and its own VMT has the declared abstract slots.
fn rtl_slot(classes: &super::Classes, class: &super::Class, slot: usize, stub: Option<u64>) -> Option<&'static str> {
    let stub = stub?;
    // The class that brings the slot: the topmost ancestor that has it.
    let mut introducer = class;
    for _ in 0..64 {
        match introducer.parent.and_then(|parent| classes.at(parent)) {
            Some(parent) if parent.methods.len() > slot => introducer = parent,
            _ => break,
        }
    }
    let (_, _, names, abstracts) = RTL_VIRTUALS.iter().find(|(unit, name, ..)| {
        introducer.unit.as_deref() == Some(*unit)
            && (introducer.name == *name || (name.ends_with('<') && introducer.name.starts_with(name)))
    })?;
    let layout = (0..names.len()).all(|at| (introducer.methods.get(at) == Some(&stub)) == abstracts.contains(&at));
    layout.then(|| names.get(slot).copied()).flatten()
}

/// `(address, name)` of every function the RTTI names, sorted.
pub fn rtti_names(image: &Image) -> Vec<(u64, String)> {
    let Some(classes) = super::classes(image) else { return Vec::new() };
    let mut published = Vec::new();
    let mut slots: HashMap<u64, Vec<String>> = HashMap::new();
    let (_, standard_names) = super::slot_layout(image);
    let stub = abstract_stub(classes);
    let mut stub_confirmed = false;
    for class in classes.iter() {
        published.extend(class.published.iter().map(|(name, address)| (*address, format!("{}.{name}", class.name))));
        let inherited =
            class.parent.and_then(|parent| classes.at(parent)).map_or(&[][..], |parent| &parent.methods[..]);
        for (slot, &target) in class.methods.iter().enumerate() {
            if inherited.get(slot) == Some(&target) {
                continue;
            }
            let rtl = standard_names.get(slot).is_none().then(|| rtl_slot(classes, class, slot, stub)).flatten();
            stub_confirmed |= rtl.is_some();
            let method =
                standard_names.get(slot).copied().or(rtl).map_or_else(|| format!("virtual{slot}"), ToOwned::to_owned);
            slots.entry(target).or_default().push(format!("{}.{method}", class.name));
        }
    }
    // A layout check passed, so the shared stub is the abstract error routine.
    if let Some(stub) = stub.filter(|_| stub_confirmed) {
        published.push((stub, "System.@AbstractError".to_owned()));
    }
    let by_name: std::collections::HashSet<u64> = published.iter().map(|(address, _)| *address).collect();
    let mut names = published;
    names.extend(
        slots
            .into_iter()
            .filter(|(address, owners)| owners.len() == 1 && !by_name.contains(address))
            .filter_map(|(address, mut owners)| Some((address, owners.pop()?))),
    );
    names.sort_unstable();
    names.dedup();
    names
}

#[cfg(test)]
mod tests {
    use super::super::{Class, Classes};
    use super::{abstract_stub, rtl_slot};

    const STUB: u64 = 0x40_d3c0;

    fn class(vmt: u64, name: &str, parent: Option<u64>, unit: &str, methods: &[u64]) -> Class {
        Class {
            vmt,
            name: name.to_owned(),
            instance_size: 0x10,
            parent,
            unit: Some(unit.to_owned()),
            type_info: 0,
            properties: Vec::new(),
            fields: Vec::new(),
            methods: methods.to_vec(),
            published: Vec::new(),
        }
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn rtl_slots_are_named_when_the_abstract_ones_are_where_the_declaration_puts_them() {
        let classes = Classes::from_classes(vec![
            class(0x100, "TObject", None, "System", &[]),
            class(0x200, "TThread", Some(0x100), "System.Classes", &[0xa0, 0xa1, STUB, 0xa3]),
            class(0x300, "TEnumerator<Foo>", Some(0x100), "System.Generics.Collections", &[STUB, STUB]),
            class(0x400, "TWorker", Some(0x200), "Workers", &[0xa0, 0xa1, 0xb2, 0xa3]),
        ]);
        let stub = abstract_stub(&classes);
        assert_eq!(stub, Some(STUB));
        let at = |vmt: u64| classes.at(vmt).expect("class");
        // The override of the abstract `Execute` in a user class, and TThread's own slots.
        assert_eq!(rtl_slot(&classes, at(0x400), 2, stub), Some("Execute"));
        assert_eq!(rtl_slot(&classes, at(0x200), 0, stub), Some("DoTerminate"));
        assert_eq!(rtl_slot(&classes, at(0x200), 1, stub), Some("TerminatedSet"));
        // A slot past the declared ones keeps its number.
        assert_eq!(rtl_slot(&classes, at(0x400), 3, stub), None);
        assert_eq!(rtl_slot(&classes, at(0x300), 1, stub), Some("DoMoveNext"));
        // Another layout (the abstract slot elsewhere) names nothing.
        let older = Classes::from_classes(vec![
            class(0x100, "TObject", None, "System", &[]),
            class(0x200, "TThread", Some(0x100), "System.Classes", &[0xa0, STUB, 0xa2]),
            class(0x300, "TEnumerator<Foo>", Some(0x100), "System.Generics.Collections", &[STUB, STUB]),
        ]);
        let stub = abstract_stub(&older);
        assert_eq!(rtl_slot(&older, older.at(0x200).expect("class"), 0, stub), None);
        // A user class named TThread in another unit is not the library's.
        let user = Classes::from_classes(vec![
            class(0x100, "TObject", None, "System", &[]),
            class(0x200, "TThread", Some(0x100), "MyThreads", &[0xa0, 0xa1, STUB]),
            class(0x300, "TEnumerator<Foo>", Some(0x100), "System.Generics.Collections", &[STUB, STUB]),
        ]);
        assert_eq!(rtl_slot(&user, user.at(0x200).expect("class"), 2, abstract_stub(&user)), None);
    }
}
