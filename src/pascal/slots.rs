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

use super::receiver::Receiver;
use super::typed::Value;
use super::{Class, Classes, METHOD_START};
use crate::image::Image;
use crate::image_format::Pascal;

/// The VMT offset of virtual slot 0 (`+0x60` in Free Pascal, `+0` in Delphi), and the names of
/// the slots every class has from `TObject` (Delphi keeps those at negative offsets).
pub fn slot_layout(image: &Image) -> (u64, &'static [&'static str]) {
    if image.metadata.pascal == Pascal::Delphi { (0, &[]) } else { (METHOD_START, &super::cli::TOBJECT_SLOTS) }
}

/// What a call through a slot of a VMT can reach.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotNote {
    pub text: String,
    /// The most integer arguments that one of the methods reads, when the class of the object is known and
    /// each method tells.
    pub most_args: Option<usize>,
    /// How many arguments the call has in xmm registers, which `most_args` counts too when it is known.
    pub floats: Option<usize>,
}

/// The most methods a virtual slot note names; the rest are counted.
const SHOWN_TARGETS: usize = 4;

fn distinct(mut targets: Vec<u64>) -> Vec<u64> {
    targets.sort_unstable();
    targets.dedup();
    targets
}

/// The methods other than `own` that the classes which inherit from `class` have in the slot `index`.
fn overrides(classes: &Classes, class: &Class, index: usize, own: u64) -> Vec<u64> {
    let inherits = |other: &&Class| other.vmt != class.vmt && classes.lineage(other.vmt).any(|c| c.vmt == class.vmt);
    let methods = classes.iter().filter(inherits).filter_map(|other| other.methods.get(index).copied());
    distinct(methods.filter(|&target| target != own).collect())
}

/// The methods that a call through the slot at `offset` can reach, of an object of the class at `class` or
/// of one that inherits from it, or of any class when none is known.
pub fn methods(image: &Image, classes: &Classes, offset: u64, class: Option<u64>) -> Vec<u64> {
    let (start, _) = slot_layout(image);
    let slot = offset.checked_sub(start).filter(|at| at % 8 == 0).and_then(|at| usize::try_from(at / 8).ok());
    let Some(index) = slot else { return Vec::new() };
    let method = |class: &Class| class.methods.get(index).copied();
    if let Some((class, own)) = class.and_then(|vmt| classes.at(vmt)).and_then(|class| Some((class, method(class)?))) {
        return overrides(classes, class, index, own).into_iter().chain([own]).collect();
    }
    distinct(classes.iter().filter_map(method).collect())
}

/// What a call through the VMT at `offset` reaches: `virtual slot 13 (+0xc8): TShape.Area,
/// TCircle.Area`, the methods of every class with that slot. When the object is of the class at
/// `object`, its own method and those of the classes that inherit from it and override it:
/// `virtual slot 13 (+0xc8) of TCircle: TCircle.Area, overridden by TRing.Area`. An object just made
/// is of no other class, so there the overrides are left out.
pub fn slot_note(image: &Image, classes: &Classes, offset: u64, object: Option<Value>) -> Option<SlotNote> {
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
    let standard = standard_names.get(index).map_or_else(String::new, |name| format!(", {name}"));
    let made = matches!(object, Some(Value::Made(_)));
    let known = object.and_then(|object| classes.at(object.class()?)).and_then(|class| Some((class, method(class)?)));
    if let Some((class, own)) = known {
        let overrides = if made { Vec::new() } else { overrides(classes, class, index, own) };
        let others =
            if overrides.is_empty() { String::new() } else { format!(", overridden by {}", named(&overrides)) };
        return Some(SlotNote {
            text: format!("virtual slot {slot} (+{offset:#x}{standard}) of {}: {}{others}", class.name, named(&[own])),
            // The object is an argument, whether the method reads it or not.
            most_args: crate::sig::most_args(image, overrides.into_iter().chain([own])).map(|most| most.max(1)),
            floats: None,
        });
    }
    let targets = distinct(classes.iter().filter_map(method).collect());
    (!targets.is_empty()).then(|| SlotNote {
        text: format!("virtual slot {slot} (+{offset:#x}{standard}): {}", named(&targets)),
        most_args: None,
        floats: None,
    })
}

/// The note of a call through a slot when nothing is known of the object but whether the call passes it.
/// A call that does not is not virtual (#529).
pub fn receiver_note(image: &Image, classes: &Classes, offset: u64, receiver: Receiver) -> Option<SlotNote> {
    let note = slot_note(image, classes, offset, None).filter(|_| receiver != Receiver::Absent)?;
    let text = if receiver == Receiver::Unknown { format!("if virtual, {}", &note.text[8..]) } else { note.text };
    Some(SlotNote { text, ..note })
}
