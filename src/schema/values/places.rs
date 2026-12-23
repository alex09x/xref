/*
 * XRef — serde type shapes: which element of a sequence each value read belongs to
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A positional visitor checks that an element is there and reads it, one element after another.
//! Where `next_element` is a function of its own, the read comes first and the check looks at
//! what it returned:
//!
//! ```text
//! call has_next; jne short(5); call <bool>::deserialize       ; element 5 is read after its check
//! call next_element::<char>;   je short(6)                    ; element 6 before it
//! call next_element::<u64>;    je short(7)
//! ```
//!
//! So a value read between the checks of two elements is one of the two. The values come in the
//! order of the elements either way, and how many there are tells which.

use std::ops::Range;

/// The values read after the check of the first element of `places` and before the check of the
/// one after its last.
pub struct Stretch<T> {
    pub places: Range<usize>,
    pub values: Vec<T>,
}

/// The values of a sequence of `count` elements by their place. `ahead` are the values read before
/// the first check. `ends` tells whether the code after the last check reads nothing but the last
/// elements; without it, `stretches` lacks what is read there.
pub fn placed<T: Clone>(ahead: &[T], stretches: &[Stretch<T>], count: usize, ends: bool) -> Vec<(usize, T)> {
    let in_order = |from: usize, values: &mut dyn Iterator<Item = &T>| -> Vec<(usize, T)> {
        values.enumerate().map(|(at, value)| (from + at, value.clone())).collect()
    };
    let Some(first) = stretches.first().map(|stretch| stretch.places.start) else { return Vec::new() };
    let all = || stretches.iter().flat_map(|stretch| &stretch.values);
    let held = all().count();
    let after_last = stretches.last().is_some_and(|last| last.places.end == count && !last.values.is_empty());
    if first == 0 && ends && held == count {
        return in_order(0, &mut all());
    }
    // Every element is read before its check: the first one before the first check.
    if first == 0 && ends && held + 1 == count && !after_last && !ahead.is_empty() {
        return in_order(0, &mut ahead.last().into_iter().chain(all()));
    }
    let fits = |stretch: &Stretch<T>| stretch.values.len() <= stretch.places.len();
    let after_checks = stretches.iter().all(fits) && if ends { after_last } else { ahead.is_empty() };
    if after_checks {
        let whole = stretches.iter().filter(|stretch| stretch.values.len() == stretch.places.len());
        return whole.flat_map(|stretch| in_order(stretch.places.start, &mut stretch.values.iter())).collect();
    }
    // Some elements are read before their checks and some after, and not every read was seen: only
    // a stretch with one value too many tells whose they are, and the stretch after it.
    let mut found: Vec<(usize, T)> = Vec::new();
    for stretch in stretches {
        let Range { start, end } = stretch.places;
        let taken = found.last().is_some_and(|(at, _)| *at == start);
        let wanted = end - start + usize::from(!taken);
        if stretch.values.len() == wanted && end < count {
            found.extend(in_order(end + 1 - wanted, &mut stretch.values.iter()));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::{Stretch, placed};
    type Kind = &'static str;

    fn stretch(start: usize, end: usize, kinds: &[Kind]) -> Stretch<Kind> {
        Stretch { places: start..end, values: kinds.to_vec() }
    }

    #[test]
    fn schema_values_read_after_their_checks_are_placed() {
        let stretches = [stretch(0, 1, &["u8"]), stretch(1, 2, &[]), stretch(2, 3, &["bool"])];
        assert_eq!(placed(&[], &stretches, 3, true), [(0, "u8"), (2, "bool")]);
        // A default has no check: two elements are read in one stretch, or neither is told.
        let stretches = [stretch(0, 2, &["u8", "u16"]), stretch(2, 4, &["bool"])];
        assert_eq!(placed(&[], &stretches, 4, true), [(0, "u8"), (1, "u16")]);
    }

    #[test]
    fn schema_values_read_before_their_checks_are_placed() {
        let stretches = [stretch(0, 1, &["bool", "char"]), stretch(1, 2, &["u64"]), stretch(2, 3, &[])];
        assert_eq!(placed(&[], &stretches, 3, true), [(0, "bool"), (1, "char"), (2, "u64")]);
        let stretches = [stretch(0, 1, &["char"]), stretch(1, 2, &["u64"]), stretch(2, 3, &[])];
        assert_eq!(placed(&["bool"], &stretches, 3, true), [(0, "bool"), (1, "char"), (2, "u64")]);
        // With one read not seen, only what is certain is placed.
        assert_eq!(placed(&[], &stretches, 3, true), Vec::<(usize, Kind)>::new());
        let stretches =
            [stretch(0, 1, &[]), stretch(1, 2, &["bool", "char"]), stretch(2, 3, &["u64"]), stretch(3, 4, &[])];
        assert_eq!(placed(&[], &stretches, 4, true), [(1, "bool"), (2, "char"), (3, "u64")]);
    }

    #[test]
    fn schema_values_of_an_inlined_visitor_are_placed_only_when_nothing_is_read_ahead() {
        let stretches = [stretch(0, 1, &["char"]), stretch(1, 2, &["u64"])];
        assert_eq!(placed(&[], &stretches, 3, false), [(0, "char"), (1, "u64")]);
        assert_eq!(placed(&["bool"], &stretches, 3, false), Vec::<(usize, Kind)>::new());
    }
}
