/*
 * XRef — serde type shapes: the "expecting" texts serde's derive writes into a binary
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `#[derive(Deserialize)]` names every container in the texts it passes to `invalid_length`:
//! `struct Order with 3 elements`, `tuple variant Action::Move with 2 elements`. The text gives
//! the kind, the Rust name and the number of fields.

use super::model::Kind;

/// A parsed `... with N elements` text.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Expecting {
    pub kind: Kind,
    /// `Order`, or `Action::Move` for a variant.
    pub name: String,
    pub elements: usize,
}

pub fn is_path(name: &str) -> bool {
    !name.is_empty()
        && name.split("::").all(|part| {
            part.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_')
                && part.chars().all(|c| c.is_alphanumeric() || c == '_')
        })
}

/// Parse `KIND NAME with N element(s)`; `None` for any other text.
pub fn parse(text: &str) -> Option<Expecting> {
    const KINDS: [(&str, Kind); 4] = [
        ("struct variant ", Kind::StructVariant),
        ("tuple variant ", Kind::TupleVariant),
        ("tuple struct ", Kind::TupleStruct),
        ("struct ", Kind::Struct),
    ];
    let (rest, kind) = KINDS.iter().find_map(|(prefix, kind)| Some((text.strip_prefix(prefix)?, *kind)))?;
    let (name, count) = rest.split_once(" with ")?;
    let count = count.strip_suffix(" elements").or_else(|| count.strip_suffix(" element"))?;
    let elements: usize = count.parse().ok()?;
    let variant = matches!(kind, Kind::StructVariant | Kind::TupleVariant);
    if !is_path(name) || variant != name.contains("::") || elements > 4096 {
        return None;
    }
    let kind = if kind == Kind::TupleStruct && elements == 1 { Kind::NewtypeStruct } else { kind };
    Some(Expecting { kind, name: name.to_owned(), elements })
}

/// Letters and digits of a name in lower case: `appendSegment2`, `append_segment_2` and
/// `AppendSegment2` compare equal, whatever `rename_all` was used.
pub fn normalized(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_expecting_texts_give_kind_name_and_count() {
        let order = parse("struct Order with 3 elements");
        assert_eq!(order, Some(Expecting { kind: Kind::Struct, name: "Order".to_owned(), elements: 3 }));
        let one = parse("struct variant Action::Halt with 1 element");
        assert_eq!(one.as_ref().map(|e| (e.kind, e.elements)), Some((Kind::StructVariant, 1)));
        assert_eq!(one.map(|e| e.name), Some("Action::Halt".to_owned()));
        assert_eq!(parse("tuple struct Wrapper with 1 element").map(|e| e.kind), Some(Kind::NewtypeStruct));
        assert_eq!(parse("tuple struct Pair with 2 elements").map(|e| e.kind), Some(Kind::TupleStruct));
        assert_eq!(parse("tuple variant Action::Move with 2 elements").map(|e| e.kind), Some(Kind::TupleVariant));
    }

    #[test]
    fn schema_expecting_rejects_other_texts() {
        for text in [
            "struct Order",
            "struct Order with three elements",
            "struct  with 3 elements",
            "struct variant Halt with 1 element",
            "struct A::B with 2 elements",
            "a struct Order with 3 elements",
            "struct Order with 3 elementsstruct Next with 1 element",
        ] {
            assert_eq!(parse(text), None, "{text}");
        }
    }

    #[test]
    fn schema_normalized_names_ignore_case_and_separators() {
        assert_eq!(normalized("appendSegment2"), normalized("AppendSegment2"));
        assert_eq!(normalized("max_len"), normalized("maxLen"));
        assert_eq!(normalized("SCREAMING-KEBAB"), "screamingkebab");
    }
}
