/*
 * XRef — serde type shapes: the model `schema` prints (types, fields, variants, confidence)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use serde::Serialize;

use super::value::Value;

/// How sure an answer is, in the terms the structured API uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    /// Guessed from an ABI or layout pattern that other code could also produce.
    Inferred,
    /// Derived from decoded instructions and relocated data that serde's derive emits.
    Derived,
}

impl Confidence {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Derived => "derived",
            Self::Inferred => "inferred",
        }
    }
}

/// What kind of serde container a type is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Struct,
    TupleStruct,
    NewtypeStruct,
    StructVariant,
    TupleVariant,
    Enum,
}

impl Kind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Struct => "struct",
            Self::TupleStruct => "tuple struct",
            Self::NewtypeStruct => "newtype struct",
            Self::StructVariant => "struct variant",
            Self::TupleVariant => "tuple variant",
            Self::Enum => "enum",
        }
    }
}

/// Whether a field may be left out of the input.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Presence {
    /// Leaving it out is an error.
    Required,
    /// Leaving it out takes a default (`#[serde(default)]`, or an `Option` read from a map).
    Optional,
    /// The code that would tell was not found.
    Unknown,
}

impl Presence {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Required => "required",
            Self::Optional => "optional",
            Self::Unknown => "unknown",
        }
    }
}

/// One field of a struct, a tuple struct or a variant.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Field {
    /// Position in declaration order, which is the position in a sequence encoding.
    pub index: usize,
    /// Name on the wire; `None` for tuple fields and for names the binary does not hold.
    pub name: Option<String>,
    /// Read positionally (`visit_seq`): an absent element is an error or takes the default.
    pub in_sequence: Presence,
    /// Read by key (`visit_map`): an absent key is an error or takes the default.
    pub in_map: Presence,
    /// Left out by the serializer under a condition (`skip_serializing_if`); `None` when no
    /// serializer of this type was found.
    pub skipped_on_serialize: Option<bool>,
    /// What its visitor reads; `None` when the code that reads it does not show it.
    pub value: Option<Value>,
    /// Functions that read the value, one per input format, where a function of its own does.
    #[serde(serialize_with = "addresses", skip_serializing_if = "Vec::is_empty")]
    pub read_by: Vec<u64>,
}

/// A field whose name is known but whose position is not.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Unplaced {
    pub name: String,
    pub in_map: Presence,
    pub skipped_on_serialize: Option<bool>,
    pub value: Option<Value>,
    #[serde(serialize_with = "addresses", skip_serializing_if = "Vec::is_empty")]
    pub read_by: Vec<u64>,
}

/// Where the order of the field names came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Order {
    /// The `FIELDS` array serde keeps for the type.
    FieldsArray,
    /// The text the type's derived `Debug` prints from: its field names in declaration order.
    DebugText,
    /// The index serde's field identifier gives each name it matches a key with.
    Identifier,
    /// The order in which a serializer of the type writes its keys.
    Serializer,
    /// Only the positions that their presence pins down.
    Presence,
    /// The binary reads the type positionally only: it holds no names.
    Positional,
    Unknown,
}

impl Order {
    pub const fn label(self) -> &'static str {
        match self {
            Self::FieldsArray => "the FIELDS array",
            Self::DebugText => "the text its derived Debug prints from",
            Self::Identifier => "the index the field identifier gives each name",
            Self::Serializer => "the order a serializer writes the keys in",
            Self::Presence => "presence only: the rest of the names are not placed",
            Self::Positional => "positions only: the binary holds no names for it",
            Self::Unknown => "unknown: the names are not placed",
        }
    }
}

/// How an enum marks its variant on the wire.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum Tagging {
    External,
    Internal { tag: Option<String> },
    Adjacent { tag: Option<String>, content: Option<String> },
    Untagged,
}

impl Tagging {
    pub fn label(&self) -> String {
        let quoted = |name: &Option<String>| name.as_ref().map_or_else(|| "?".to_owned(), |n| format!("{n:?}"));
        match self {
            Self::External => "externally tagged".to_owned(),
            Self::Internal { tag } => format!("internally tagged, tag = {}", quoted(tag)),
            Self::Adjacent { tag, content } => {
                format!("adjacently tagged, tag = {}, content = {}", quoted(tag), quoted(content))
            }
            Self::Untagged => "untagged".to_owned(),
        }
    }
}

/// What a variant carries.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Payload {
    /// No struct or tuple visitor names this variant: it is a unit or a newtype variant.
    UnitOrNewtype,
    /// `elements` is absent when the binary reads the variant by key only.
    Tuple {
        elements: Option<usize>,
    },
    Struct {
        fields: Option<usize>,
    },
}

impl Payload {
    pub fn label(&self) -> String {
        match self {
            Self::UnitOrNewtype => "unit or newtype".to_owned(),
            Self::Tuple { elements: Some(elements) } => format!("tuple, {elements} element{}", plural(*elements)),
            Self::Struct { fields: Some(fields) } => format!("struct, {fields} field{}", plural(*fields)),
            Self::Tuple { elements: None } => "tuple".to_owned(),
            Self::Struct { fields: None } => "struct".to_owned(),
        }
    }
}

pub const fn plural(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}

/// One variant of an enum.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Variant {
    /// Index the deserializer accepts for it; `None` when only the name is known.
    pub index: Option<usize>,
    /// Name on the wire; `None` when only the Rust identifier is known.
    pub name: Option<String>,
    /// The Rust identifier, from the variant's own visitor (`Enum::Ident`).
    pub ident: Option<String>,
    pub payload: Payload,
    /// Names of the types the variant's arm of the deserializer goes on to read: what a newtype
    /// variant carries.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reads: Vec<String>,
    /// For a unit or newtype variant: what serde's visitors that its arm of the deserializer
    /// reaches expect, in the order the arm's calls go (`a sequence`, `a tuple of size 2`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub expects: Vec<Expect>,
}

impl Variant {
    pub const fn new(index: Option<usize>, name: Option<String>, ident: Option<String>, payload: Payload) -> Self {
        Self { index, name, ident, payload, reads: Vec::new(), expects: Vec::new() }
    }
}

/// What one visitor reached from a variant's arm expects, with how many calls below the arm.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Expect {
    pub text: String,
    pub depth: usize,
}

/// Where a fact came from, as an address the reader can open with `asm` or `data`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Evidence {
    pub what: &'static str,
    #[serde(serialize_with = "hex")]
    pub address: u64,
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde's serialize_with passes a reference.
fn hex<S: serde::Serializer>(value: &u64, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&format!("{value:#x}"))
}

fn addresses<S: serde::Serializer>(values: &[u64], serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_seq(values.iter().map(|value| format!("{value:#x}")))
}

/// One type of the tree.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Type {
    pub kind: Kind,
    /// The Rust name the derive wrote into the binary (`Enum::Variant` for variants).
    pub name: String,
    pub confidence: Confidence,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<Field>,
    /// Where the order of the field names came from; `None` for an enum.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order: Option<Order>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unplaced: Vec<Unplaced>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tagging: Option<Tagging>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<Variant>,
    /// Names of the types its deserializer goes on to read.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reaches: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub evidence: Vec<Evidence>,
    /// What could not be read from the binary, and why a tier is lower.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

impl Type {
    pub fn new(kind: Kind, name: &str) -> Self {
        Self {
            kind,
            name: name.to_owned(),
            confidence: Confidence::Derived,
            fields: Vec::new(),
            order: None,
            unplaced: Vec::new(),
            tagging: None,
            variants: Vec::new(),
            reaches: Vec::new(),
            evidence: Vec::new(),
            notes: Vec::new(),
        }
    }

    /// Lower the tier to `to` (never raise it) and say why.
    pub fn doubt(&mut self, to: Confidence, why: String) {
        self.confidence = self.confidence.min(to);
        if !self.notes.contains(&why) {
            self.notes.push(why);
        }
    }
}
