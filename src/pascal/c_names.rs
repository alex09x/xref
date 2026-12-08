/*
 * XRef — pseudo-C of Free Pascal methods: fields by property, class references by class (#276)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! In a method named `TClass.Method`, `arg_0` is the object (`Self`): a read or write of a field
//! that a published property of the class or an ancestor reads or writes is named by the property
//! (`arg_0->Scale` for `*(f64 *)(arg_0 + 8)`). A VMT address reads as its class (`TShape`).

use std::collections::BTreeMap;

use crate::image::Image;

/// The pseudo-C `text` of the function at `start` with Free Pascal fields and classes named.
pub fn rewrite(image: &Image, start: u64, text: String) -> String {
    let Some(classes) = super::classes(image) else { return text };
    let mut text = text;
    if let Some(class) = crate::names::at(image, start).and_then(|name| super::method_class(classes, name)) {
        let fields = classes.fields(class.vmt);
        if !fields.is_empty() {
            text = name_fields(&text, &fields);
        }
        text = note_self(&text, &class.name);
    }
    let text = note_virtual_calls(&text, |offset| super::slot_note(image, classes, offset));
    name_classes(&text, |va| classes.at(va).map(|class| class.name.as_str()))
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

/// `*(T *)(arg_0 + OFF)` as `arg_0->Name` where `fields` names the field at OFF.
fn name_fields(text: &str, fields: &BTreeMap<u64, &str>) -> String {
    const NEEDLE: &str = "(arg_0 + ";
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(NEEDLE) {
        let (before, after) = (&rest[..at], &rest[at + NEEDLE.len()..]);
        let named = after.find(')').and_then(|close| {
            let offset = parse_offset(&after[..close])?;
            let name = fields.get(&offset)?;
            Some((deref_start(before)?, close, name))
        });
        if let Some((start, close, name)) = named {
            out.push_str(&before[..start]);
            out.push_str("arg_0->");
            out.push_str(name);
            rest = &after[close + 1..];
        } else {
            out.push_str(&rest[..at + NEEDLE.len()]);
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// Where `*(T *)` starts, when `before` ends with one (`T` a plain type name).
fn deref_start(before: &str) -> Option<usize> {
    let cast = before.strip_suffix(" *)")?;
    let open = cast.rfind("*(")?;
    let ty = &cast[open + 2..];
    (!ty.is_empty() && ty.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).then_some(open)
}

/// `0x1c48` or `16`.
fn parse_offset(text: &str) -> Option<u64> {
    text.strip_prefix("0x").map_or_else(|| text.parse().ok(), |hex| u64::from_str_radix(hex, 16).ok())
}

/// The header of a method says whose object `arg_0` is.
fn note_self(text: &str, class: &str) -> String {
    // The first header line names the function: the note follows it.
    let Some(end) = text.strip_prefix("/*\n").and_then(|rest| rest.find('\n')).map(|at| at + 3) else {
        return text.to_owned();
    };
    format!("{}\n *   self: arg_0, a {class}; fields named by its published properties{}", &text[..end], &text[end..])
}

/// Every `0x...` in `text` that `name` knows as a class's VMT, as the class.
fn name_classes<'a>(text: &str, name: impl Fn(u64) -> Option<&'a str>) -> String {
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
            out.push_str(class);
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
    use super::{name_classes, name_fields, note_self, note_virtual_calls};

    #[test]
    fn a_call_through_a_vmt_slot_says_what_the_slot_holds() {
        let text = "  x = 1;\n  *(u64 *)(*(u64 *)(((u64 *)arg_0)[v_1]) + 200)(v_2);\n  y = 2;\n";
        let noted = note_virtual_calls(text, |offset| (offset == 200).then(|| "virtual slot 13".to_owned()));
        assert_eq!(
            noted,
            "  x = 1;\n  *(u64 *)(*(u64 *)(((u64 *)arg_0)[v_1]) + 200)(v_2); /* virtual slot 13 */\n  y = 2;\n"
        );
    }
    use std::collections::BTreeMap;

    #[test]
    fn fields_of_self_take_their_property_names() {
        let fields = BTreeMap::from([(8, "Scale"), (0x1c48, "PriceDelta")]);
        let text = "f64 a = *(f64 *)(arg_0 + 8) * *(f64 *)(arg_0 + 0x1c48);\n*(u32 *)(arg_0 + 16) = 1;";
        assert_eq!(name_fields(text, &fields), "f64 a = arg_0->Scale * arg_0->PriceDelta;\n*(u32 *)(arg_0 + 16) = 1;");
        // Only `arg_0` itself, through a plain cast.
        let other = "x = *(f64 *)(ptr_1 + 8) + (arg_0 + 8) + *(const u8 *)(arg_0 + 8);";
        assert_eq!(name_fields(other, &fields), other);
    }

    #[test]
    fn vmt_addresses_read_as_their_class_and_the_header_names_self() {
        let named = name_classes("v = f(0x426560, 0x4265601, a0x426560, 0x426560);", |va| {
            (va == 0x42_6560).then_some("TShape")
        });
        assert_eq!(named, "v = f(TShape, 0x4265601, a0x426560, TShape);");
        let text = "/*\n * TShape.Signed — 0x10..0x20\n *   params:\n */";
        assert_eq!(
            note_self(text, "TShape"),
            "/*\n * TShape.Signed — 0x10..0x20\n *   self: arg_0, a TShape; fields named by its published properties\n *   params:\n */"
        );
    }
}
