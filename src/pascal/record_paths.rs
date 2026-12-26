/*
 * XRef — the name of an offset inside a Pascal record, through the records it holds
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A record may hold other records in place, so an offset in it reads as a path of fields
//! (`Content.Price`).

use super::Classes;
use super::rtti::Record;
use super::typed::Value;

/// The most records nested in one another that a name follows.
const MAX_NESTING: usize = 8;

/// The name of a place in an object or record.
pub(super) struct Name {
    pub text: String,
    /// Bytes of the field, when its type says.
    pub width: Option<u64>,
    /// Bytes up to the next field.
    pub room: u64,
}

impl Name {
    /// Whether an access of `width` bytes is one of the field alone: a wider one takes the next
    /// fields too, and a narrower one a part of it (#458).
    pub fn is_whole(&self, width: Option<u64>) -> bool {
        width.is_none_or(|width| self.width.map_or(width <= self.room, |field| width == field))
    }

    fn below(mut self, name: &str) -> Self {
        self.text = format!("{name}.{}", self.text);
        self
    }
}

/// The name of `offset` in `record`: its field there, through nested records; `f_<offset>` when no
/// field starts there; none past the record.
pub(super) fn record_path(classes: &Classes, record: &Record, offset: u64, depth: usize) -> Option<Name> {
    if offset >= record.size {
        return None;
    }
    let field = record.fields.iter().filter(|field| field.offset <= offset).max_by_key(|field| field.offset);
    let next = record.fields.iter().map(|field| field.offset).filter(|&at| at > offset).min();
    let room = next.unwrap_or(record.size).min(record.size) - offset;
    if let Some(field) = field {
        let nested = field.type_info.and_then(|type_info| classes.record(type_info)).filter(|_| depth < MAX_NESTING);
        if let Some(path) = nested.and_then(|nested| record_path(classes, nested, offset - field.offset, depth + 1)) {
            return Some(path.below(&field.name));
        }
        if field.offset == offset {
            let width = if field.class.is_some() { Some(8) } else { classes.width(field.type_info) };
            return Some(Name { text: field.name.clone(), width, room });
        }
    }
    Some(Name { text: format!("f_{offset:x}"), width: None, room })
}

/// The field of `record` starting at `offset`, the outermost one (`sc`, not its first field), and
/// the record it holds in place; none when no field starts there.
pub(super) fn record_address(
    classes: &Classes,
    record: &Record,
    offset: u64,
    depth: usize,
) -> Option<(String, Option<Value>)> {
    let field = record.fields.iter().filter(|field| field.offset <= offset).max_by_key(|field| field.offset)?;
    let nested = field.type_info.filter(|&type_info| classes.record(type_info).is_some());
    if field.offset == offset {
        return Some((field.name.clone(), nested.map(Value::Record)));
    }
    let inner = classes.record(nested?).filter(|_| depth < MAX_NESTING)?;
    let (path, value) = record_address(classes, inner, offset - field.offset, depth + 1)?;
    Some((format!("{}.{path}", field.name), value))
}
