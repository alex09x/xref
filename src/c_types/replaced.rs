/*
 * XRef — where the type of a value counts
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A `u32` sum that turns out to be a quotient of an `int` reads `((i32)x / 7)`. The bits are the same, the
//! type is not: `((i32)x / 7) - 2 < 0x31` holds for every `x` below 14, and a `u64` that takes the sum gets
//! its sign. A quotient of 32 bits that stands for 64 makes the product around it shorter, and one of 64 bits
//! that stands for 32 makes the difference around it longer. This finds the places that need a cast.

use std::ops::Range;

use super::{Kind, TESTS, Types};

/// Where an expression around a place starts or ends.
const LIMITS: [&str; 5] = [" ? ", " : ", " = ", ", ", "return "];
const ORDERS: [&str; 4] = [" < ", " > ", " <= ", " >= "];
const EQUAL: [&str; 2] = [" == ", " != "];

/// How many bytes in front of the end of `left` belong to the operand that ends there.
fn back(left: &str, limits: &[&[&str]]) -> usize {
    let mut depth = 0;
    let open = (0..left.len()).rev().find(|&at| {
        let byte = left.as_bytes()[at];
        depth += i32::from(matches!(byte, b')' | b']')) - i32::from(matches!(byte, b'(' | b'['));
        let ends = |limit: &&str| left[..=at].ends_with(*limit);
        depth < 0 || depth == 0 && left.is_char_boundary(at + 1) && limits.iter().copied().flatten().any(ends)
    });
    left.len() - open.map_or(0, |at| at + 1)
}

/// How many bytes of `right` belong to the operand that starts there.
fn ahead(right: &str, limits: &[&[&str]]) -> usize {
    let mut depth = 0;
    let close = right.char_indices().find(|&(at, letter)| {
        depth += i32::from(matches!(letter, '(' | '[')) - i32::from(matches!(letter, ')' | ']'));
        let starts = |limit: &&str| right[at..].starts_with(*limit);
        depth < 0 || depth == 0 && (letter == ';' || limits.iter().copied().flatten().any(starts))
    });
    close.map_or(right.len(), |(at, _)| at)
}

fn starts<'a>(text: &str, operators: &[&'a str]) -> Option<&'a str> {
    operators.iter().copied().find(|operator| text.starts_with(operator))
}

fn ends<'a>(text: &str, operators: &[&'a str]) -> Option<&'a str> {
    operators.iter().copied().find(|operator| text.ends_with(operator))
}

/// The operators whose result can have more bits than their operands, or other ones above them.
const GROWS: [&str; 6] = [" + ", " - ", " * ", " << ", " ^ ", " | "];

/// A part of a line and what stands in its place.
struct Place<'a> {
    line: &'a str,
    part: Range<usize>,
    after: String,
    /// The part has arithmetic around the value itself.
    computed: bool,
}

impl<'a> Place<'a> {
    fn left(&self) -> &'a str {
        &self.line[..self.part.start]
    }

    fn right(&self) -> &'a str {
        &self.line[self.part.end..]
    }

    /// The same place with more of the line around it.
    fn widen(&mut self, before: usize, behind: usize) {
        let whole = self.part.start - before..self.part.end + behind;
        let (left, right) = (&self.line[whole.start..self.part.start], &self.line[self.part.end..whole.end]);
        self.computed |= GROWS.iter().any(|operator| left.contains(operator) || right.contains(operator));
        self.computed |= left.ends_with(['~', '-']);
        self.after = [left, &self.after, right].concat();
        self.part = whole;
    }
}

/// What the type of a replacement changes.
#[derive(Clone, Copy)]
#[allow(clippy::struct_excessive_bools)] // Each one is a question of its own.
struct Change {
    /// The value had no sign and now it has one, and can be below 0.
    sign: bool,
    /// It has a sign now and is not below 0: `((i32)x / 7 & 7) - 5` can be.
    turned: bool,
    /// It had 64 bits and now it has 32.
    shorter: bool,
    /// The arithmetic around it had 32 bits and now it has 64.
    longer: bool,
    was: Kind,
}

impl Types {
    /// The function returns values of the type `ty`.
    pub fn returning(mut self, ty: &'static str) -> Self {
        self.declare("return".to_owned(), ty);
        self
    }

    /// The bits of the cast without a sign that `replacement` needs to stand for the part `group` of `text`,
    /// which has the same value in another type; none when `text` computes the same without a cast.
    pub fn cast_for(&self, text: &str, group: Range<usize>, replacement: &str) -> Option<u8> {
        let start = text[..group.start].rfind('\n').map_or(0, |at| at + 1);
        let end = text[group.end..].find('\n').map_or(text.len(), |at| group.end + at);
        let bits = if self.kind(&text[group.clone()])?.long { 64 } else { 32 };
        let part = group.start - start..group.end - start;
        let mut place = Place { line: &text[start..end], part, after: replacement.to_owned(), computed: false };
        loop {
            let (was, is) = (self.kind(&place.line[place.part.clone()])?, self.kind(&place.after)?);
            let (sign, shorter) = (!was.signed && is.signed && is.negative, was.long && !is.long);
            let turned = !was.signed && is.signed && !is.negative;
            if !sign && !shorter && !turned && (was.long || !is.long) {
                return None;
            }
            let change = Change { sign, turned, shorter, longer: !was.long && is.long && place.computed, was };
            if let Some(counts) = self.counts(&mut place, change) {
                return counts.then_some(bits);
            }
        }
    }

    /// Whether `change` counts at `place`; none when that depends on what stands around, which `place` has then.
    fn counts(&self, place: &mut Place<'_>, change: Change) -> Option<bool> {
        let Change { sign, shorter, longer, was, .. } = change;
        if shorter && self.is_cut(&place.after) {
            return Some(true);
        }
        let (left, right) = (place.left(), place.right());
        if let Some(places) = right.strip_prefix(" >> ") {
            let digits = places.bytes().take_while(u8::is_ascii_digit).count();
            let small = places[..digits].parse::<u8>().is_ok_and(|places| places < 32);
            return Some(sign || longer || (shorter && !small));
        }
        let quotient = [" / ", " % "];
        let divides = starts(right, &quotient).is_some() || ends(left, &quotient).is_some();
        if divides && (sign || longer) {
            return Some(true);
        }
        let names = |text: &str| text.ends_with(|c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | ']'));
        if names(left) {
            // The brackets of a call: a parameter of 64 bits takes the sign of a number that had none.
            return Some(sign && !was.long);
        }
        // The arithmetic that it is a part of.
        let (before, behind) = (back(left, &[&TESTS, &LIMITS]), ahead(right, &[&TESTS, &LIMITS]));
        if (before, behind) != (0, 0) {
            // A cast in front of it.
            if left.ends_with(')') {
                return Some((sign || longer) && Self::cast_counts(left, was));
            }
            place.widen(before, behind);
            let shifted = super::terms(&right[..behind], &[" >> "]).len() > 1;
            let shifted = shifted && (sign || shorter || place.computed);
            return ((sign || longer) && self.is_longer_now(place, was) || shifted).then_some(true);
        }
        // The other side of a comparison without a sign decides for both.
        let tests = [&ORDERS[..], &EQUAL[..]].concat();
        if let Some(operator) = starts(right, &tests) {
            let other = &right[operator.len()..];
            return Some(self.compares(operator, &other[..ahead(other, &[&TESTS, &LIMITS])], change));
        }
        if let Some(operator) = ends(left, &tests) {
            let other = &left[..left.len() - operator.len()];
            return Some(self.compares(operator, &other[other.len() - back(other, &[&TESTS, &LIMITS])..], change));
        }
        if ends(left, &[" ? ", " : "]).is_some() {
            let choice = [", ", " = ", "return "];
            place.widen(back(left, &[&choice]), ahead(right, &[&choice]));
            // Next to a `u32` a value below 0 loses its sign.
            let loses = sign && shorter && self.kind(&place.after).is_some_and(|kind| !kind.long && !kind.signed);
            return (sign && self.is_longer_now(place, was) || loses).then_some(true);
        }
        // One of several arguments.
        let open = &left[..left.len() - back(left, &[])];
        if (left.ends_with(", ") || right.starts_with(", ")) && open.strip_suffix('(').is_some_and(names) {
            return Some(sign && !was.long);
        }
        if let (Some(outside), true) = (left.strip_suffix('('), right.starts_with(')')) {
            place.widen(1, 1);
            return names(outside).then_some(sign && !was.long);
        }
        let target = left.strip_suffix(" = ").or_else(|| (left.trim() == "return").then_some("return"));
        Some((sign || longer) && !was.long && target.is_some_and(|target| self.takes_long(target)))
    }

    /// Whether the line has 64 bits at `place` and had 32 there before it was widened.
    fn is_longer_now(&self, place: &Place<'_>, was: Kind) -> bool {
        !was.long && self.kind(&place.line[place.part.clone()]).is_some_and(|kind| kind.long)
    }

    /// Whether a comparison by `operator` with `other` changes with the type of the value beside it.
    fn compares(&self, operator: &str, other: &str, change: Change) -> bool {
        let Change { sign, turned, shorter, longer, was } = change;
        if longer {
            return true;
        }
        let Some(other) = self.kind(other) else { return sign };
        if turned && other.negative && ORDERS.contains(&operator) {
            return true;
        }
        let differs = if other.long { !was.long } else { shorter && !other.signed };
        // An `i64` beside a `u32` keeps its sign.
        let keeps = other.signed || was.long && !shorter && !other.long;
        sign && (differs || ORDERS.contains(&operator) && keeps)
    }

    /// Whether the cast at the end of `left` makes a number of 64 bits, or a real one, of a value like `was`.
    fn cast_counts(left: &str, was: Kind) -> bool {
        let ty = left.rfind('(').map_or("", |open| left[open + 1..].trim_end_matches(')'));
        matches!(ty, "f32" | "f64") || Kind::of(ty).is_some_and(|kind| kind.long && !was.long)
    }

    /// Whether the place `target` holds 64 bits.
    fn takes_long(&self, target: &str) -> bool {
        let name = target.trim().rsplit(' ').next().unwrap_or_default();
        let ty = self.0.get(name).map(|declared| declared.ty).or_else(|| Self::accessed(target.trim()));
        ty.and_then(Kind::of).is_some_and(|kind| kind.long)
    }
}

#[cfg(test)]
mod tests {
    use crate::c_types::{Declared, Types};

    #[test]
    fn a_quotient_keeps_its_sign_from_places_that_had_none() {
        let types = [("u", "u32"), ("n", "i32"), ("w", "i64"), ("x", "u64")];
        let types: Types = types.into_iter().map(|(name, ty)| (name.to_owned(), Declared { ty, bits: 64 })).collect();
        let types = types.returning("u64");
        for (line, counts) in [
            ("if ((u) - 2 < 0x31) {", true),
            ("if (0x31 > (u)) {", true),
            ("if ((u) < u) {", false),
            ("if ((u) == 5) {", false),
            ("if ((u) == x) {", true),
            ("  n = ((u) + 1) >> 3;", true),
            ("  n = 7 / (u);", true),
            ("  n = ((u) + 1) * 3;", false),
            ("  x = (u);", true),
            ("  x = (u) + u;", false),
            ("  u64 x = (n < 0 ? 5 : (u));", true),
            ("  *(u32 *)(x + 8) = (u);", false),
            ("  *(u64 *)(x + 8) = (u);", true),
            ("  return n < 5 ? x : (u);", true),
            ("  return (u);", true),
            ("  u = n < 5 ? x : (u);", true),
            ("  u = n < 5 ? 7 : (u);", false),
            ("  f((u));", true),
            ("  f(u);", true),
            ("  f((u), 5);", true),
            ("  f(5, (u));", true),
            ("  f(x[5], (u) + 1, 5);", true),
            ("  n = (u64)(u);", true),
            ("  n = (u8)((u) + 1);", false),
            ("  x = w + ((u) + 1);", true),
            ("  x = ((n < 0 ? 5 : (u)) + 1) * 8;", true),
            // Not below 0 behind the mask, and below 0 again behind the difference.
            ("  if (((u) & 7) - 5 < 2) {", true),
            ("  if (((u) & 7) < 2) {", false),
            ("  if (((u) & 7) < n) {", true),
        ] {
            let at = line.find("(u)").unwrap_or_default();
            let cast = types.cast_for(line, at..at + 3, "((i32)u / 7)");
            assert_eq!(cast, counts.then_some(32), "{line}");
        }
        // The same with 64 bits (#624).
        for (line, counts) in [
            ("  if (((x) & 3) - 1 < 2) {", true),
            ("  if (((x) & 3) < 2) {", false),
            ("  if (w - (x) * 13 > u) {", true),
            ("  if (w - (x) * 13 > x) {", false),
            ("  if (w - (x) * 13 == u) {", false),
        ] {
            let at = line.find("(x)").unwrap_or_default();
            assert_eq!(types.cast_for(line, at..at + 3, "(w / 7)"), counts.then_some(64), "{line}");
        }
    }

    /// `eax = x / 3; eax -= n; cmp eax, u` wraps at 32 bits.
    #[test]
    fn the_arithmetic_around_a_quotient_keeps_its_32_bits() {
        let types = [("u", "u32"), ("n", "i32"), ("x", "u64")];
        let types: Types = types.into_iter().map(|(name, ty)| (name.to_owned(), Declared { ty, bits: 64 })).collect();
        for (line, counts) in [
            ("  if (((u) - n) < 5) {", true),
            ("  if ((u) < 5) {", false),
            ("  if (((u) >> 3) == u) {", false),
            ("  u = (((u) + 1) >> 3);", true),
            ("  x = ((u) * 7);", true),
            ("  u = ((u) * 7);", false),
            ("  x = (u);", false),
            ("  u = (n < 5 ? ((u) - 1) : 7) / 5;", true),
            ("  n = (u8)((u) - 1);", false),
            ("  f(((u) - 1), 5);", false),
            ("  x = x * (2 - ((u) & 7));", true),
            ("  x = x + ((u) & 7);", false),
        ] {
            let at = line.find("(u)").unwrap_or_default();
            assert_eq!(types.cast_for(line, at..at + 3, "(x / 3)"), counts.then_some(32), "{line}");
        }
    }

    #[test]
    fn a_quotient_keeps_the_64_bits_of_the_product_it_was_made_of() {
        let types = [("u", "u32"), ("n", "i32"), ("x", "u64")];
        let types: Types = types.into_iter().map(|(name, ty)| (name.to_owned(), Declared { ty, bits: 64 })).collect();
        for (line, quotient, counts) in [
            ("  u = ((x) & 0xff) * 0x24924925;", "(u / 3)", true),
            ("  u = ((x) + 1) >> 3;", "(u / 3)", true),
            ("  u = ((x) & 7) >> 32;", "(u / 3)", true),
            ("  u = ((x) & 7) >> 3;", "(u / 3)", false),
            ("  u = (x);", "(u / 3)", false),
            ("  u = (x) < u;", "(u / 3)", false),
            ("  u = (x) < u;", "(n / 3)", true),
            ("  u = (x) < 5;", "(n / 3)", true),
            ("  u = (x) == 5;", "(n / 3)", false),
            ("  x = n < 5 ? u : (x);", "(n / 3)", true),
            ("  x = n < 5 ? u : (x);", "(u / 3)", false),
        ] {
            let at = line.rfind("(x)").unwrap_or_default();
            assert_eq!(types.cast_for(line, at..at + 3, quotient), counts.then_some(64), "{line} {quotient}");
        }
    }
}
