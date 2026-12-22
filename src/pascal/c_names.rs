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

use crate::image::Image;

/// The pseudo-C `text` of the function at `start` with Free Pascal fields and classes named, those
/// of the variables whose class is `stated` too.
pub fn rewrite(image: &Image, start: u64, text: String, stated: &[(String, String)]) -> String {
    let Some(classes) = super::classes(image) else { return text };
    // A static IL2CPP method's first argument is no object.
    let method = crate::names::at(image, start)
        .and_then(|name| super::method_class(classes, name))
        .filter(|_| crate::il2cpp::il2cpp(image).is_none_or(|il2cpp| !il2cpp.is_static_at(start)));
    // Outside a method, the objects a cast with `as` gives still read their fields by name.
    // A call to a function whose DWARF returns an object gives an object of its class (#408).
    let results = super::results::by_name(image, classes);
    // What the reader states with `--type`, checked before the listing was made.
    let types = super::stated::resolve(image, stated).unwrap_or_default();
    let mut notes = super::stated::notes(&text, stated);
    let mut text = super::typed::name_typed(&text, classes, method.map(|class| class.vmt), &results, &types);
    notes.extend(super::stated::hints(&text, classes));
    if let Some(class) = method {
        let source = if crate::il2cpp::il2cpp(image).is_some() { "the IL2CPP metadata" } else { "its RTTI" };
        notes.insert(0, format!("self: arg_0, a {}; fields named by {source}", class.name));
    }
    for line in notes.iter().rev() {
        text = note(&text, line);
    }
    let text = note_virtual_calls(&text, |offset| super::slot_note(image, classes, offset));
    // A VMT reads as its class, and a type's RTTI as `TypeInfo(Name)` (#342).
    name_classes(&text, |va| super::address_note(image, va))
}

/// A statement calling through `*(u64 *)(*(u64 *)(object) + OFF)`, the slot at OFF of the object's
/// VMT, ends with what that slot holds.
fn note_virtual_calls(text: &str, note: impl Fn(u64) -> Option<String>) -> String {
    const VMT_SLOT: &str = "*(u64 *)(*(u64 *)(";
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let (body, newline) = line.strip_suffix('\n').map_or((line, ""), |body| (body, "\n"));
        let offset = body.find(VMT_SLOT).and_then(|at| {
            let rest = &body[at + VMT_SLOT.len()..];
            let plus = rest.find(") + ")?;
            let number = &rest[plus + 4..];
            let end = number.find(")(")?;
            parse_offset(&number[..end])
        });
        out.push_str(body);
        if let Some(text) = offset.and_then(&note) {
            out.push_str(" /* ");
            out.push_str(&text);
            out.push_str(" */");
        }
        out.push_str(newline);
    }
    out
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
    use super::{name_classes, note, note_virtual_calls};

    #[test]
    fn a_call_through_a_vmt_slot_says_what_the_slot_holds() {
        let text = "  x = 1;\n  *(u64 *)(*(u64 *)(((u64 *)arg_0)[v_1]) + 200)(v_2);\n  y = 2;\n";
        let noted = note_virtual_calls(text, |offset| (offset == 200).then(|| "virtual slot 13".to_owned()));
        assert_eq!(
            noted,
            "  x = 1;\n  *(u64 *)(*(u64 *)(((u64 *)arg_0)[v_1]) + 200)(v_2); /* virtual slot 13 */\n  y = 2;\n"
        );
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
