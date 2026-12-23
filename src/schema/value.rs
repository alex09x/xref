/*
 * XRef — serde type shapes: what a field holds
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use serde::Serialize;

use super::expect::is_path;

/// What the visitor of a field reads. `kind` is `bool`, `char`, `string`, `bytes`, `u8` to
/// `u128`, `i8` to `i128`, `usize`, `isize`, `f32`, `f64`, `number`, `unit`; `option`, `seq`,
/// `map`, `tuple` or `array` of something; `type` for a type of the list; `other` for a visitor of
/// the program's own.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct Value {
    pub kind: &'static str,
    /// The visitor refuses 0.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub nonzero: bool,
    /// Elements of a tuple or an array.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub len: Option<usize>,
    /// The Rust name, for `type`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// What the visitor says it expects, for `other`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// What is read inside, in code order: the element of a `seq`, the key and the value of a
    /// `map`. Shorter than the kind asks for when the rest was not seen.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub of: Vec<Self>,
}

/// The kinds serde's visitors for std types name with one text.
const WHOLE: [(&str, &str); 29] = [
    ("unit", "unit"),
    ("a boolean", "bool"),
    ("a character", "char"),
    ("a string", "string"),
    ("a borrowed string", "string"),
    ("path string", "string"),
    ("os string", "string"),
    ("a byte array", "bytes"),
    ("a borrowed byte array", "bytes"),
    ("byte array", "bytes"),
    ("option", "option"),
    ("a sequence", "seq"),
    ("a map", "map"),
    ("a JSON number", "number"),
    ("i8", "i8"),
    ("i16", "i16"),
    ("i32", "i32"),
    ("i64", "i64"),
    ("i128", "i128"),
    ("isize", "isize"),
    ("u8", "u8"),
    ("u16", "u16"),
    ("u32", "u32"),
    ("u64", "u64"),
    ("u128", "u128"),
    ("usize", "usize"),
    ("f32", "f32"),
    ("f64", "f64"),
    ("an empty array", "array"),
];

impl Value {
    pub const fn new(kind: &'static str) -> Self {
        Self { kind, nonzero: false, len: None, name: None, text: None, of: Vec::new() }
    }

    /// A type of the list, or the enum a variant belongs to.
    pub fn named(name: &str) -> Self {
        let owner = name.split_once("::").map_or(name, |(owner, _)| owner);
        Self { name: Some(owner.to_owned()), ..Self::new("type") }
    }

    pub fn option_of(inner: Option<Self>) -> Self {
        Self { of: inner.into_iter().collect(), ..Self::new("option") }
    }

    /// What a visitor whose `expecting` writes `text` reads.
    pub fn from_text(text: &str) -> Self {
        let whole = |text: &str| WHOLE.iter().find(|(known, _)| *known == text).map(|(_, kind)| *kind);
        if let Some(kind) = whole(text) {
            return Self { len: (text == "an empty array").then_some(0), ..Self::new(kind) };
        }
        if let Some(kind) = text.strip_prefix("a nonzero ").and_then(whole) {
            return Self { nonzero: true, ..Self::new(kind) };
        }
        for (prefix, kind) in [("a tuple of size ", "tuple"), ("an array of length ", "array")] {
            if let Some(len) = text.strip_prefix(prefix).and_then(|len| len.parse().ok()) {
                return Self { len: Some(len), ..Self::new(kind) };
            }
        }
        let titled = ["struct variant ", "tuple variant ", "tuple struct ", "unit struct ", "struct ", "enum "];
        if let Some(name) = titled.iter().find_map(|prefix| text.strip_prefix(prefix)).filter(|name| is_path(name)) {
            return Self::named(name);
        }
        Self { text: Some(text.to_owned()), ..Self::new("other") }
    }

    /// How many values are read inside.
    pub fn arity(&self) -> usize {
        match self.kind {
            // `list` and `newtype` are a list no visitor names and a struct of one unnamed field.
            "option" | "seq" | "list" | "newtype" => 1,
            "map" => 2,
            "array" => usize::from(self.len != Some(0)),
            "tuple" => self.len.unwrap_or(0),
            "other" => usize::from(self.text.as_ref().is_some_and(|text| LISTS.iter().any(|list| text.contains(list)))),
            _ => 0,
        }
    }

    /// Whether `other` is read by the same visitor, whatever was seen inside.
    pub fn is_like(&self, other: &Self) -> bool {
        (self.kind, self.nonzero, self.len, &self.name, &self.text)
            == (other.kind, other.nonzero, other.len, &other.name, &other.text)
    }

    /// The value in one word, as the listing shows it: `option<u32>`, `seq<(string, u64)>`.
    pub fn label(&self) -> String {
        let inner = |at: usize| self.of.get(at).map_or_else(|| "?".to_owned(), Self::label);
        match self.kind {
            "option" | "seq" | "list" | "newtype" => format!("{}<{}>", self.kind, inner(0)),
            // One of the two was seen: which one is not known.
            "map" if self.of.len() == 1 => format!("map<? {}>", inner(0)),
            "map" => format!("map<{}, {}>", inner(0), inner(1)),
            "array" => format!("array<{}; {}>", inner(0), self.len.unwrap_or(0)),
            "tuple" => {
                let shown: Vec<String> = (0..self.arity().min(MAX_SHOWN)).map(inner).collect();
                let more = if self.arity() > MAX_SHOWN { ", .." } else { "" };
                format!("({}{more})", shown.join(", "))
            }
            "type" => self.name.clone().unwrap_or_default(),
            "other" => {
                let text = self.text.as_deref().unwrap_or_default();
                let of = self.of.first().map_or_else(String::new, |inner| format!("<{}>", inner.label()));
                format!("{text:?}{of}")
            }
            _ if self.nonzero => format!("nonzero {}", self.kind),
            _ => self.kind.to_owned(),
        }
    }
}

/// Words in the text of a visitor that reads more than one value.
const LISTS: [&str; 3] = ["map", "sequence", "list"];
/// Elements of a tuple shown in a listing.
const MAX_SHOWN: usize = 8;

#[cfg(test)]
mod tests {
    use super::Value;

    #[test]
    fn schema_values_follow_the_visitor_texts() {
        for (text, label) in [
            ("u32", "u32"),
            ("a boolean", "bool"),
            ("a nonzero u32", "nonzero u32"),
            ("a string", "string"),
            ("struct Order", "Order"),
            ("struct variant Action::Move", "Action"),
            ("an array of length 32", "array<?; 32>"),
            ("a tuple of size 2", "(?, ?)"),
            ("a hex text or a number", "\"a hex text or a number\""),
        ] {
            assert_eq!(Value::from_text(text).label(), label, "{text}");
        }
    }

    #[test]
    fn schema_values_nest_and_say_what_was_not_seen() {
        let pair = Value {
            of: vec![Value::new("string"), Value::from_text("a nonzero u32")],
            ..Value::from_text("a tuple of size 2")
        };
        let list = Value { of: vec![pair], ..Value::new("seq") };
        assert_eq!(list.label(), "seq<(string, nonzero u32)>");
        let map = Value { of: vec![Value::new("u64")], ..Value::new("map") };
        assert_eq!(map.label(), "map<? u64>");
    }
}
