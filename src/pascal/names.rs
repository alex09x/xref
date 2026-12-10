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

/// `(address, name)` of every function the RTTI names, sorted.
pub fn rtti_names(image: &Image) -> Vec<(u64, String)> {
    let Some(classes) = super::classes(image) else { return Vec::new() };
    let mut published = Vec::new();
    let mut slots: HashMap<u64, Vec<String>> = HashMap::new();
    let (_, standard_names) = super::slot_layout(image);
    for class in classes.iter() {
        published.extend(class.published.iter().map(|(name, address)| (*address, format!("{}.{name}", class.name))));
        let inherited =
            class.parent.and_then(|parent| classes.at(parent)).map_or(&[][..], |parent| &parent.methods[..]);
        for (slot, &target) in class.methods.iter().enumerate() {
            if inherited.get(slot) == Some(&target) {
                continue;
            }
            let method = standard_names.get(slot).map_or_else(|| format!("virtual{slot}"), |name| (*name).to_owned());
            slots.entry(target).or_default().push(format!("{}.{method}", class.name));
        }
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
