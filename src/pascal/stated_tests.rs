/*
 * XRef — tests of stated variable classes and of the class a parameter fits (#431)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use std::collections::HashMap;

use super::{hints, notes, parse};
use crate::pascal::constructors::Calls;
use crate::pascal::typed::{Value, name_typed};
use crate::pascal::{Class, Classes, Field};

fn class(vmt: u64, name: &str, parent: Option<u64>, fields: &[(&str, u64)]) -> Class {
    let field = |&(name, offset): &(&str, u64)| Field { name: name.to_owned(), offset, type_info: None, class: None };
    Class {
        vmt,
        name: name.to_owned(),
        instance_size: 0x80,
        parent,
        unit: None,
        type_info: vmt + 0x1000,
        properties: Vec::new(),
        fields: fields.iter().map(field).collect(),
        methods: Vec::new(),
        published: Vec::new(),
    }
}

/// `TSettings` and its heir `TExtra`, and `TOther` with fields at some of the same offsets.
fn classes() -> Classes {
    Classes::from_classes(vec![
        class(0x100, "TSettings", None, &[("Threshold", 8), ("Step", 0x18), ("Limit", 0x28)]),
        class(0x200, "TExtra", Some(0x100), &[("Bonus", 0x30)]),
        class(0x300, "TOther", None, &[("Left", 8), ("Right", 0x18)]),
    ])
}

const LISTING: &str = "/*
 * fn_1000 — 0x1000..0x1040
 */
  f64 a = *(f64 *)(arg_1 + 8) + *(f64 *)(arg_1 + 0x18);
  *(f64 *)(arg_1 + 0x28) = a;
  slot_80 = arg_2;
  f64 b = *(f64 *)(slot_80 + 0x18);
  f64 c = *(f64 *)(arg_0->Owner + 0x28);
";

#[test]
fn a_type_is_a_variable_or_a_member_and_a_class() {
    let pair = |var: &str, class: &str| Ok((var.to_owned(), class.to_owned()));
    assert_eq!(parse("arg_1=TSettings"), pair("arg_1", "TSettings"));
    assert_eq!(parse("arg_0->Owner = TForm"), pair("arg_0->Owner", "TForm"));
    assert!(parse("arg_1").is_err() && parse("arg_1=").is_err() && parse("=T").is_err() && parse("a + 1=T").is_err());
}

#[test]
fn stated_parameters_slots_and_members_read_their_fields_by_name() {
    let settings = Value::Object(0x100);
    let stated: HashMap<String, Value> =
        ["arg_1", "slot_80", "arg_0->Owner"].into_iter().map(|var| (var.to_owned(), settings)).collect();
    let named = name_typed(LISTING, &classes(), None, &Calls::default(), &stated, &|_, _, _| None);
    for line in [
        "f64 a = arg_1->Threshold + arg_1->Step;",
        "arg_1->Limit = a;",
        "f64 b = slot_80->Step;",
        "f64 c = arg_0->Owner->Limit;",
    ] {
        assert!(named.contains(line), "{line}\n{named}");
    }
    let stated = [("arg_1".to_owned(), "TSettings".to_owned()), ("arg_7".to_owned(), "TOther".to_owned())];
    assert_eq!(
        notes(LISTING, &stated),
        ["arg_1: a TSettings, stated with --type", "arg_7: stated with --type, but this function has no arg_7"]
    );
}

#[test]
fn a_parameter_whose_offsets_fit_one_class_gets_a_hint() {
    // TExtra inherits the three fields: the class that declares them is named.
    let fits = "arg_1: fits TSettings (3 of 3 offsets named); --type arg_1=TSettings names them";
    assert_eq!(hints(LISTING, &classes()), [fits]);
    // One offset no class has a field at, or two offsets only: nothing to say.
    let odd = LISTING.replace("arg_1 + 0x28", "arg_1 + 0x2c");
    assert_eq!(hints(&odd, &classes()), Vec::<String>::new());
    // Two unrelated classes with the same offsets name neither.
    let twins = Classes::from_classes(vec![
        class(0x100, "TOne", None, &[("A", 8), ("B", 0x18), ("C", 0x28)]),
        class(0x200, "TTwo", None, &[("X", 8), ("Y", 0x18), ("Z", 0x28)]),
    ]);
    assert_eq!(hints(LISTING, &twins), Vec::<String>::new());
}
