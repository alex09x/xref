/*
 * XRef — pseudo-C of Free Pascal methods: fields by property, class references by class (#276)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! In a method named `TClass.Method`, `arg_0` is the object (`Self`): its fields, and those of the
//! objects it reaches, read by the names the RTTI gives them (`crate::pascal::typed`). A call through
//! a VMT slot says what the slot holds, and a VMT address reads as its class (`TShape`).

use std::collections::HashMap;

use super::receiver::Receiver;
use super::typed::Value;
use crate::image::Image;

/// What the code says of a call through a slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotCall {
    pub receiver: Receiver,
    /// How many of its arguments, the last ones, are in xmm registers.
    pub floats: Option<usize>,
}

/// By the object and the offset of a slot, as [`slot_call`] gives them.
pub type Receivers = HashMap<(String, u64), SlotCall>;

/// The pseudo-C `text` of the function at `start` with Free Pascal fields and classes named, those
/// of the variables whose class is `stated` too.
/// `receivers` says of the calls through a slot, by the object and the offset as they print, whether they
/// pass the object.
pub fn rewrite(image: &Image, start: u64, text: String, stated: &[(String, String)], receivers: &Receivers) -> String {
    let Some(classes) = super::classes(image) else { return text };
    // A static IL2CPP method's first argument is no object.
    let method = crate::names::at(image, start)
        .and_then(|name| super::method_class(classes, name))
        .filter(|_| crate::il2cpp::il2cpp(image).is_none_or(|il2cpp| !il2cpp.is_static_at(start)));
    // Outside a method, the objects a cast with `as` gives still read their fields by name.
    // A call to a function whose DWARF returns an object gives an object of its class (#408).
    let calls = super::constructors::Calls::of(image, classes, start);
    // What the reader states with `--type`, checked before the listing was made.
    let types = super::stated::resolve(image, stated).unwrap_or_default();
    let mut notes = super::stated::notes(&text, stated);
    let receiver = |line: &str| {
        let (object, offset) = slot_call(line)?;
        receivers.get(&(object.to_owned(), offset)).copied()
    };
    let by_line: Vec<_> = text.lines().map(receiver).collect();
    let slot_note = |offset, object: Option<Value>, line: usize| {
        let call = by_line.get(line).copied().flatten();
        let receiver = call.map_or(Receiver::Passed, |call| call.receiver);
        if receiver == Receiver::Absent {
            return None;
        }
        let note = if object.is_some() {
            super::slot_note(image, classes, offset, object)?
        } else {
            super::receiver_note(image, classes, offset, receiver)?
        };
        let floats = call.and_then(|call| call.floats);
        Some(super::SlotNote {
            most_args: note.most_args.zip(floats).map(|(most, floats)| most + floats),
            floats,
            ..note
        })
    };
    let object = method.map(|class| class.vmt);
    let mut text = super::typed::name_typed(&text, classes, object, &calls, &types, &slot_note);
    notes.extend(super::stated::hints(&text, classes));
    if let Some(class) = method {
        let source = if crate::il2cpp::il2cpp(image).is_some() { "the IL2CPP metadata" } else { "its RTTI" };
        notes.insert(0, format!("self: arg_0, a {}; fields named by {source}", class.name));
    }
    for line in notes.iter().rev() {
        text = note(&text, line);
    }
    // A VMT reads as its class, and a type's RTTI as `TypeInfo(Name)` (#342).
    name_classes(&text, |va| super::address_note(image, va))
}

/// The object and OFF of a statement calling through `*(u64 *)(*(u64 *)(object) + OFF)`, the slot at
/// OFF of the object's VMT.
pub fn slot_call(line: &str) -> Option<(&str, u64)> {
    const VMT_SLOT: &str = "*(u64 *)(*(u64 *)(";
    let rest = &line[line.find(VMT_SLOT)? + VMT_SLOT.len()..];
    let (object, rest) = rest.split_once(") + ")?;
    let (offset, _) = rest.split_once(")(")?;
    Some((object, parse_offset(offset)?))
}

/// `line` with at most `most` arguments in its call through a slot, of which the last `floats` stay: they
/// are in xmm registers. None when nothing changes, or an argument that would go runs something itself.
pub(super) fn with_args(line: &str, most: usize, floats: usize) -> Option<String> {
    let (object, _) = slot_call(line)?;
    let behind = format!("({object}) + ");
    let offset = line.find(&behind)? + behind.len();
    let open = offset + line[offset..].find(")(")? + 2;
    let (mut depth, mut quoted, mut parts, mut from, mut close) = (0i32, false, Vec::new(), open, None);
    let mut escaped = false;
    for (at, byte) in line.bytes().enumerate().skip(open) {
        match byte {
            _ if std::mem::take(&mut escaped) => {}
            b'\\' if quoted => escaped = true,
            b'"' => quoted = !quoted,
            _ if quoted => {}
            b'(' | b'[' => depth += 1,
            b')' if depth == 0 => {
                parts.push(&line[from..at]);
                close = Some(at);
                break;
            }
            b')' | b']' => depth -= 1,
            b',' if depth == 0 => {
                parts.push(&line[from..at]);
                from = at + 1;
            }
            _ => {}
        }
    }
    let close = close?;
    let parts: Vec<&str> = parts.into_iter().map(str::trim).collect();
    let (integers, most) = (parts.len().checked_sub(floats)?, most.checked_sub(floats)?);
    if integers <= most || parts[most..integers].iter().any(|part| crate::cond::has_call(part)) {
        return None;
    }
    let kept: Vec<&str> = parts[..most].iter().chain(&parts[integers..]).copied().collect();
    Some(format!("{}{}{}", &line[..open], kept.join(", "), &line[close..]))
}

/// `0x1c48` or `16`.
pub(super) fn parse_offset(text: &str) -> Option<u64> {
    text.strip_prefix("0x").map_or_else(|| text.parse().ok(), |hex| u64::from_str_radix(hex, 16).ok())
}

/// `text` with `line` in its header: whose object `arg_0` is, or what the reader stated.
fn note(text: &str, line: &str) -> String {
    // The first header line names the function: the note follows it.
    let Some(end) = text.strip_prefix("/*\n").and_then(|rest| rest.find('\n')).map(|at| at + 3) else {
        return text.to_owned();
    };
    format!("{}\n *   {line}{}", &text[..end], &text[end..])
}

/// Every `0x...` in `text` that `name` knows as a class's VMT, as the class.
fn name_classes(text: &str, name: impl Fn(u64) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let bytes = text.as_bytes();
    let mut copied = 0;
    let mut i = 0;
    while let Some(found) = text[i..].find("0x") {
        let start = i + found;
        let digits = text[start + 2..].bytes().take_while(u8::is_ascii_hexdigit).count();
        let end = start + 2 + digits;
        let bounded = (start == 0 || !is_word(bytes[start - 1])) && bytes.get(end).is_none_or(|&b| !is_word(b));
        if digits > 0
            && bounded
            && let Ok(value) = u64::from_str_radix(&text[start + 2..end], 16)
            && let Some(class) = name(value)
        {
            out.push_str(&text[copied..start]);
            out.push_str(&class);
            copied = end;
        }
        i = end.max(start + 2);
    }
    out.push_str(&text[copied..]);
    out
}

const fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

#[cfg(test)]
mod tests {
    use super::{name_classes, note, slot_call, with_args};

    #[test]
    fn a_call_through_a_vmt_slot_gives_its_object_and_offset() {
        assert_eq!(
            slot_call("  *(u64 *)(*(u64 *)(((u64 *)arg_0)[v_1]) + 200)(v_2);"),
            Some(("((u64 *)arg_0)[v_1]", 200))
        );
        assert_eq!(
            slot_call("  v = *(u64 *)(*(u64 *)(arg_0->Owner) + 0x120)(arg_0->Owner, 1);"),
            Some(("arg_0->Owner", 0x120))
        );
        assert_eq!(slot_call("  x = *(u64 *)(arg_0 + 200);"), None);
    }

    #[test]
    fn a_method_gets_as_many_arguments_as_it_reads() {
        let call = "  v_1 = *(u64 *)(*(u64 *)(arg_0) + 200)(arg_0, \"a\\\", b\", v_2[1], fp_12, 0.5);";
        assert_eq!(
            with_args(call, 3, 2).as_deref(),
            Some("  v_1 = *(u64 *)(*(u64 *)(arg_0) + 200)(arg_0, fp_12, 0.5);")
        );
        assert_eq!(
            with_args(call, 4, 2).as_deref(),
            Some("  v_1 = *(u64 *)(*(u64 *)(arg_0) + 200)(arg_0, \"a\\\", b\", fp_12, 0.5);")
        );
        assert_eq!(with_args(call, 5, 2), None);
        // What an argument runs stays.
        assert_eq!(with_args("  *(u64 *)(*(u64 *)(arg_0) + 200)(arg_0, next(v_1));", 1, 0), None);
    }

    #[test]
    fn vmt_addresses_read_as_their_class_and_the_header_names_self() {
        let named = name_classes("v = f(0x426560, 0x4265601, a0x426560, 0x426560);", |va| {
            (va == 0x42_6560).then(|| "TShape".to_owned())
        });
        assert_eq!(named, "v = f(TShape, 0x4265601, a0x426560, TShape);");
        let text = "/*\n * TShape.Signed — 0x10..0x20\n *   params:\n */";
        assert_eq!(
            note(text, "self: arg_0, a TShape; fields named by its RTTI"),
            "/*\n * TShape.Signed — 0x10..0x20\n *   self: arg_0, a TShape; fields named by its RTTI\n *   params:\n */"
        );
    }
}
