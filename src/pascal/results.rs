/*
 * XRef — objects returned by Free Pascal functions and taken from dynamic arrays, typed (#408)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A direct call to a function whose DWARF returns an object (`TItems.ItemByName(...)`, a
//! `TItem`) gives the temporary it is assigned to that object's class: `ptr_1->Price` rather than
//! `*(u64 *)(ptr_1 + 16)`, and `TItem *ptr_1` declared. An element of a dynamic array of objects,
//! `((u64 *)arg_0->FList)[v_2]`, reads `arg_0->FList[v_2]` and is an object of the element class.

use std::collections::HashMap;

use super::Classes;
use super::access::{chain_len, is_word};
use crate::image::Image;

/// The class each function returns an object of, by VMT, by the name the pseudo-C calls it by.
pub fn by_name(image: &Image, classes: &Classes) -> HashMap<String, u64> {
    classes
        .results()
        .iter()
        .filter_map(|(&start, &vmt)| Some((crate::names::at(image, start)?.to_owned(), vmt)))
        .collect()
}

/// The class of the object `value`, a whole call `name(...)` to a function `results` names, is.
pub fn call_result(value: &str, results: &HashMap<String, u64>) -> Option<u64> {
    let open = value.find('(')?;
    let callee = value[..open].trim_start_matches('$');
    if callee.is_empty() || !callee.bytes().all(|b| is_word(b) || b".$<>,".contains(&b)) {
        return None;
    }
    let known = results.get(callee).or_else(|| results.get(&value[..open])).copied();
    known.filter(|_| is_whole_call(value))
}

/// Whether the first parenthesis of `value` closes at its end: one call, not `f(a) + g(b)`.
pub(super) fn is_whole_call(value: &str) -> bool {
    let mut depth = 0_usize;
    value.find('(').is_some_and(|open| {
        value.bytes().enumerate().skip(open).all(|(at, byte)| {
            depth = match byte {
                b'(' => depth + 1,
                b')' if depth > 0 => depth - 1,
                b')' => return false,
                _ => depth,
            };
            depth > 0 || at + 1 == value.len()
        })
    })
}

/// `line` with every `((u64 *)CHAIN)[INDEX]` whose CHAIN `is_array` says is a dynamic array of
/// objects read as `CHAIN[INDEX]`; none when nothing changes.
pub fn index_elements(line: &str, mut is_array: impl FnMut(&str) -> bool) -> Option<String> {
    const CAST: &str = "((u64 *)";
    let mut out = String::new();
    let mut copied = 0;
    let mut from = 0;
    while let Some(found) = line[from..].find(CAST) {
        let start = from + found;
        from = start + CAST.len();
        let rest = &line[from..];
        let chain = &rest[..chain_len(rest)];
        let Some(after) = rest[chain.len()..].strip_prefix(")[") else { continue };
        let index = after.bytes().take_while(|&b| is_word(b)).count();
        if chain.is_empty() || index == 0 || after.as_bytes().get(index) != Some(&b']') || !is_array(chain) {
            continue;
        }
        out.push_str(&line[copied..start]);
        out.push_str(chain);
        out.push('[');
        out.push_str(&after[..=index]);
        copied = from + chain.len() + 2 + index + 1;
        from = copied;
    }
    (copied > 0).then(|| {
        out.push_str(&line[copied..]);
        out
    })
}

/// `text` with each `void *var = CALL;` whose CALL `class_of` says returns an object declared with
/// the object's class: `TItem *var = CALL;`.
pub fn declare(text: &str, class_of: impl Fn(&str) -> Option<u64>, classes: &Classes) -> String {
    const VOID: &str = "void *";
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let body = line.trim_start();
        let class = body
            .strip_prefix(VOID)
            .and_then(|_| super::flow::assignment(line))
            .and_then(|(_, value)| class_of(value))
            .and_then(|vmt| classes.at(vmt));
        match class {
            Some(class) => {
                out.push_str(&line[..line.len() - body.len()]);
                out.push_str(&class.name);
                out.push_str(" *");
                out.push_str(&body[VOID.len()..]);
            }
            None => out.push_str(line),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::{call_result, index_elements};

    #[test]
    fn a_whole_call_to_a_typed_function_is_an_object() {
        let results: HashMap<String, u64> = [("TItems.ItemByName".to_owned(), 0x200)].into();
        assert_eq!(call_result("TItems.ItemByName(*(u64 *)(0x4302b0), arg_0)", &results), Some(0x200));
        assert_eq!(call_result("TItems.ItemByName(a) + f(b)", &results), None);
        assert_eq!(call_result("TItems.Add(a)", &results), None);
        assert_eq!(call_result("(TItems.ItemByName)(a)", &results), None);
    }

    #[test]
    fn an_element_of_a_dynamic_array_of_objects_is_indexed() {
        let line = "  x = f(*(u64 *)(((u64 *)arg_0->FList)[v_2] + 8), ((u64 *)v_9)[v_2]);";
        assert_eq!(
            index_elements(line, |chain| chain == "arg_0->FList").as_deref(),
            Some("  x = f(*(u64 *)(arg_0->FList[v_2] + 8), ((u64 *)v_9)[v_2]);")
        );
        assert_eq!(index_elements(line, |_| false), None);
    }
}
