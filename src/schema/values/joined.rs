/*
 * XRef — serde type shapes: one answer from what several copies of a visitor show of a value
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A type is read by one copy of its visitor per input format, and each copy shows its own part.
//! A format that refuses the value before it looks inside names the outermost visitor only
//! (`option`, `a sequence`); another reads a list without ever naming one, but shows what is in
//! it. Two answers are parts of one when neither says what the other cannot be.

use crate::schema::value::Value;

/// A list read in a loop whose visitor is not named: a `seq`, a `map` or the like.
pub const LIST: &str = "list";
/// A struct of one unnamed field: on the wire it is the field.
pub const NEWTYPE: &str = "newtype";

fn elements(a: &[Value], b: &[Value]) -> Option<Vec<Value>> {
    let (long, short) = if a.len() >= b.len() { (a, b) } else { (b, a) };
    let both = long.iter().zip(short).map(|(one, other)| joined(one, other));
    let mut of: Vec<Value> = both.collect::<Option<_>>()?;
    of.extend_from_slice(&long[short.len()..]);
    Some(of)
}

/// The key and the value of a map, when one answer shows only one of the two.
fn entries(a: &[Value], b: &[Value]) -> Option<Vec<Value>> {
    let (long, short) = if a.len() >= b.len() { (a, b) } else { (b, a) };
    if let ([key, value], [one]) = (long, short) {
        // JSON reads its keys without a visitor: the one seen is the value.
        let value_known = joined(value, one).map(|value| vec![key.clone(), value]);
        return value_known.or_else(|| Some(vec![joined(key, one)?, value.clone()]));
    }
    elements(a, b)
}

fn first<'v>(a: &'v Value, b: &'v Value, kind: &str) -> Option<(&'v Value, &'v Value)> {
    if a.kind == kind { Some((a, b)) } else { (b.kind == kind).then_some((b, a)) }
}

/// The value both `a` and `b` show a part of; `None` when they cannot be the same.
pub fn joined(a: &Value, b: &Value) -> Option<Value> {
    if a == b {
        return Some(a.clone());
    }
    let with = |value: &Value, of: Vec<Value>| Value { of, ..value.clone() };
    if let Some((outer, other)) = first(a, b, NEWTYPE) {
        let other = if other.kind == NEWTYPE && !other.of.is_empty() { &other.of[0] } else { other };
        let inner = outer.of.first().map_or_else(|| Some(other.clone()), |inner| joined(inner, other))?;
        return Some(with(outer, if inner.kind == NEWTYPE { inner.of } else { vec![inner] }));
    }
    if let Some((outer, other)) = first(a, b, "option") {
        let other = if other.kind == "option" { other.of.first() } else { Some(other) };
        let inner = match (outer.of.first(), other) {
            (Some(one), Some(other)) => Some(joined(one, other)?),
            (one, other) => one.or(other).cloned(),
        };
        return Some(with(outer, inner.into_iter().collect()));
    }
    if let Some((named, other)) = first(a, b, "other") {
        let inside = match other.kind {
            "other" => return None,
            LIST | "seq" | "map" if named.arity() > 0 => &other.of,
            "tuple" if named.arity() > 0 => std::slice::from_ref(other),
            LIST | "seq" | "map" | "tuple" | "array" | "string" | "bytes" => return Some(named.clone()),
            _ => return None,
        };
        // What the program's own visitor reads is a detail: its text is the answer.
        return Some(elements(&named.of, inside).map_or_else(|| named.clone(), |of| with(named, of)));
    }
    if let Some((bytes, other)) = first(a, b, "bytes") {
        return matches!(other.kind, LIST | "seq" | "array").then(|| bytes.clone());
    }
    if let Some((list, other)) = first(a, b, LIST) {
        return match other.kind {
            "map" => Some(with(other, entries(&list.of, &other.of)?)),
            LIST | "seq" | "array" => Some(with(other, elements(&list.of, &other.of)?)),
            _ => None,
        };
    }
    // An enum the binary names only in one format is listed by its first variants.
    if let ("type", "type", Some(one), Some(other)) = (a.kind, b.kind, &a.name, &b.name)
        && one.starts_with('{') != other.starts_with('{')
    {
        return Some(if one.starts_with('{') { a.clone() } else { b.clone() });
    }
    // A variant that carries nothing is read as a unit.
    if let Some((named, other)) = first(a, b, "type")
        && other.kind == "unit"
    {
        return Some(named.clone());
    }
    if a.kind != b.kind || a.len != b.len || a.name != b.name {
        return None;
    }
    let of = if a.kind == "map" { entries(&a.of, &b.of)? } else { elements(&a.of, &b.of)? };
    Some(Value { nonzero: a.nonzero || b.nonzero, ..with(a, of) })
}

/// The value two copies of one visitor show together. A format may read a short list element by
/// element, and no loop shows then that it is one: another copy does.
pub fn together(a: &Value, b: &Value) -> Option<Value> {
    joined(a, b).or_else(|| unrolled(a, b))
}

fn unrolled(a: &Value, b: &Value) -> Option<Value> {
    let lists = [LIST, "seq", "array"];
    let (list, one) = lists.iter().find_map(|kind| first(a, b, kind))?;
    let single = !lists.contains(&one.kind) && !matches!(one.kind, "map" | "option");
    let element = list.of.first().map_or_else(|| Some(one.clone()), |of| joined(of, one));
    Some(Value { of: vec![element.filter(|_| single)?], ..list.clone() })
}

/// The value without the newtypes around its parts: a newtype nothing was seen in keeps its name.
/// A unit is no answer: a variant that carries nothing is read as one, and its enum is not known.
fn plain(value: Value) -> Option<Value> {
    match value.kind {
        "unit" => None,
        NEWTYPE => match value.of.into_iter().next() {
            Some(inner) => plain(inner),
            None => Some(Value { name: value.name, ..Value::new("type") }),
        },
        _ => {
            let of = value.of.into_iter().map_while(plain).collect();
            Some(Value { of, ..value })
        }
    }
}

/// What the answers in `found` say together: the parts of one value that most of them show.
/// `None` when as many show another.
pub fn agreed(found: &[Value]) -> Option<Value> {
    let mut distinct: Vec<(&Value, usize)> = Vec::new();
    for value in found {
        match distinct.iter_mut().find(|(known, _)| *known == value) {
            Some((_, count)) => *count += 1,
            None => distinct.push((value, 1)),
        }
    }
    // The order the copies come in says nothing: the most frequent first, then by the text.
    distinct.sort_by_cached_key(|(value, count)| (usize::MAX - count, value.label()));
    let mut parts: Vec<(Value, usize)> = Vec::new();
    for (value, count) in distinct {
        // One copy of many that shows a list, where the rest show one value, is no reason to call it one.
        let even = |weight: usize| count.min(weight) * 2 >= count.max(weight);
        let known = parts.iter_mut().find_map(|(part, weight)| {
            let whole = joined(part, value).or_else(|| unrolled(part, value).filter(|_| even(*weight)))?;
            Some((whole, part, weight))
        });
        match known {
            Some((whole, part, weight)) => {
                *part = whole;
                *weight += count;
            }
            None => parts.push((value.clone(), count)),
        }
    }
    parts.sort_by_key(|(_, weight)| usize::MAX - weight);
    match parts.as_slice() {
        [(best, weight), (_, next), ..] if weight > next => plain(best.clone()),
        [(only, _)] => plain(only.clone()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(kind: &'static str, inner: &[Value]) -> Value {
        Value { of: inner.to_vec(), ..Value::new(kind) }
    }

    fn join(a: &Value, b: &Value) -> Option<String> {
        let (one, other) = (joined(a, b), joined(b, a));
        assert_eq!(one, other, "{a:?} {b:?}");
        one.and_then(plain).map(|value| value.label())
    }

    #[test]
    fn schema_parts_of_one_value_are_put_together() {
        let (number, text) = (Value::new("u64"), Value::new("string"));
        let wrapped = Value { name: Some("Amount".to_owned()), ..Value::new(NEWTYPE) };
        for (a, b, whole) in [
            (of("option", &[]), number.clone(), "option<u64>"),
            (of("seq", &[]), of(LIST, std::slice::from_ref(&number)), "seq<u64>"),
            (of("map", &[]), of(LIST, &[text.clone(), number.clone()]), "map<string, u64>"),
            (of("map", std::slice::from_ref(&number)), of("map", &[text.clone(), number.clone()]), "map<string, u64>"),
            (wrapped.clone(), number.clone(), "u64"),
            (of("option", &[]), of("seq", std::slice::from_ref(&text)), "option<seq<string>>"),
            (Value::new("bytes"), of(LIST, &[Value::new("u8")]), "bytes"),
        ] {
            assert_eq!(join(&a, &b).as_deref(), Some(whole), "{a:?} {b:?}");
        }
        assert_eq!(plain(wrapped).map(|value| value.label()).as_deref(), Some("Amount"));
        assert_eq!(plain(Value::new("unit")), None);
    }

    #[test]
    fn schema_values_that_differ_are_not_put_together() {
        let named = |name: &str| Value::named(name);
        for (a, b) in [
            (Value::new("u32"), Value::new("u64")),
            (named("Order"), named("Cancel")),
            (of("seq", &[Value::new("u32")]), of("seq", &[Value::new("u64")])),
            (Value::new("string"), of(LIST, &[Value::new("u64")])),
        ] {
            assert_eq!(join(&a, &b), None, "{a:?} {b:?}");
        }
        assert_eq!(agreed(&[Value::new("u32"), Value::new("u64")]), None);
        let most = [Value::new("u32"), Value::new("u64"), Value::new("u64")];
        assert_eq!(agreed(&most).map(|value| value.kind), Some("u64"));
    }
}
