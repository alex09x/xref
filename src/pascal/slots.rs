/*
 * XRef — the virtual method slots of Pascal classes and what a call through one reaches (#276)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A virtual call loads the method from a slot of the object's VMT. The slot says which methods it
//! may reach: those of every class that has it, or, when the object's class is known, that class's
//! own and those of the classes inheriting from it.

use super::typed::Value;
use super::{Class, Classes, METHOD_START};
use crate::image::Image;
use crate::image_format::Pascal;

/// The VMT offset of virtual slot 0 (`+0x60` in Free Pascal, `+0` in Delphi), and the names of
/// the slots every class has from `TObject` (Delphi keeps those at negative offsets).
pub fn slot_layout(image: &Image) -> (u64, &'static [&'static str]) {
    if image.metadata.pascal == Pascal::Delphi { (0, &[]) } else { (METHOD_START, &super::cli::TOBJECT_SLOTS) }
}

/// The most methods a virtual slot note names; the rest are counted.
const SHOWN_TARGETS: usize = 4;

/// What a call through the VMT at `offset` reaches: `virtual slot 13 (+0xc8): TShape.Area,
/// TCircle.Area`, the methods of every class with that slot. When the object is of the class at
/// `object`, its own method and those of the classes that inherit from it and override it:
/// `virtual slot 13 (+0xc8) of TCircle: TCircle.Area, overridden by TRing.Area`. An object just made
/// is of no other class, so there the overrides are left out.
pub fn slot_note(image: &Image, classes: &Classes, offset: u64, object: Option<Value>) -> Option<String> {
    let (start, standard_names) = slot_layout(image);
    let slot = offset.checked_sub(start).filter(|at| at % 8 == 0)? / 8;
    let index = usize::try_from(slot).ok()?;
    let method = |class: &Class| class.methods.get(index).copied();
    let named = |targets: &[u64]| {
        let mut shown: Vec<String> = targets
            .iter()
            .take(SHOWN_TARGETS)
            .map(|&target| crate::names::at(image, target).map_or_else(|| format!("{target:#x}"), crate::names::shown))
            .collect();
        if targets.len() > SHOWN_TARGETS {
            shown.push(format!("{} more", targets.len() - SHOWN_TARGETS));
        }
        shown.join(", ")
    };
    let distinct = |mut targets: Vec<u64>| {
        targets.sort_unstable();
        targets.dedup();
        targets
    };
    let standard = standard_names.get(index).map_or_else(String::new, |name| format!(", {name}"));
    let made = matches!(object, Some(Value::Made(_)));
    let known = object.and_then(|object| classes.at(object.class()?)).and_then(|class| Some((class, method(class)?)));
    if let Some((class, own)) = known {
        let inherits =
            |other: &&Class| other.vmt != class.vmt && classes.lineage(other.vmt).any(|c| c.vmt == class.vmt);
        let overrides =
            classes.iter().filter(|_| !made).filter(inherits).filter_map(method).filter(|&target| target != own);
        let overrides = distinct(overrides.collect());
        let others =
            if overrides.is_empty() { String::new() } else { format!(", overridden by {}", named(&overrides)) };
        return Some(format!(
            "virtual slot {slot} (+{offset:#x}{standard}) of {}: {}{others}",
            class.name,
            named(&[own])
        ));
    }
    let targets = distinct(classes.iter().filter_map(method).collect());
    (!targets.is_empty()).then(|| format!("virtual slot {slot} (+{offset:#x}{standard}): {}", named(&targets)))
}
