/*
 * XRef — tests of Free Pascal classes (#276)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use super::{Class, Classes, Property, method_class};

fn class(vmt: u64, name: &str, parent: Option<u64>, properties: &[(&str, Option<u64>, Option<u64>)]) -> Class {
    Class {
        vmt,
        name: name.to_owned(),
        instance_size: 0x40,
        parent,
        unit: None,
        properties: properties
            .iter()
            .map(|&(name, read, write)| Property { name: name.to_owned(), read, write })
            .collect(),
        methods: Vec::new(),
    }
}

#[test]
fn fields_come_from_the_class_and_its_ancestors() {
    let classes = [
        class(0x100, "TShape", None, &[("Scale", Some(8), Some(8)), ("Limit", Some(0x10), None)]),
        class(0x200, "TCircle", Some(0x100), &[("Radius", Some(0x18), Some(0x18)), ("Size", None, Some(0x10))]),
    ];
    let by_name = classes.iter().map(|class| (class.name.clone(), class.vmt)).collect();
    let classes = Classes { by_vmt: classes.into_iter().map(|class| (class.vmt, class)).collect(), by_name };
    let fields = classes.fields(0x200);
    // The class's own property wins at a field an ancestor's also uses.
    assert_eq!(fields.into_iter().collect::<Vec<_>>(), [(8, "Scale"), (0x10, "Size"), (0x18, "Radius")]);
    assert_eq!(classes.lineage(0x200).map(|class| class.name.as_str()).collect::<Vec<_>>(), ["TCircle", "TShape"]);
    assert_eq!(method_class(&classes, "TCircle.Area").map(|class| class.vmt), Some(0x200));
    // A routine nested in a method gets the method's frame, not the object.
    assert!(method_class(&classes, "TCircle.Area.Inner").is_none());
    assert!(method_class(&classes, "Total").is_none());
}
