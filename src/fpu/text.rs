/*
 * XRef — the type of x87 values in the text of pseudo-C
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! C computes with two doubles as a double, the x87 unit with 80 bits. So a load that goes into an expression
//! has a cast, `((f80)*(f64 *)(p) * *(f64 *)(q))`, but where the other operand is a `long double` already.

use std::collections::{HashMap, HashSet};

use super::F80;
use crate::brackets::{bare, choice, operators, trim_parens};
use crate::c::{find_comment_outside_str, line_idents};

const CAST: &str = "(f80)";

/// The functions of `math.h` that the lifter writes: each only computes a `long double`.
const FUNCTIONS: [&str; 21] = [
    "fabsl",
    "sqrtl",
    "sinl",
    "cosl",
    "tanl",
    "expm1l",
    "ldexpl",
    "scalbl",
    "fmodl",
    "remainderl",
    "atan2l",
    "log2l",
    "log1pl",
    "rintl",
    "floorl",
    "ceill",
    "truncl",
    "logbl",
    "llrintl",
    "isnan",
    "fabs",
];

/// Whether `name` is a function that only computes.
pub fn is_function(name: &str) -> bool {
    FUNCTIONS.contains(&name)
}

fn is_name(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

/// The function that the call `text` calls.
fn called(text: &str) -> Option<&str> {
    let (name, _) = text.split_once('(')?;
    (is_name(name) && text.ends_with(')')).then_some(name)
}

/// Whether C computes `text` as a `long double`; `names` are variables of that type.
fn is_long(text: &str, names: &HashSet<String>) -> bool {
    let text = bare(text);
    if let Some((_, one, other)) = choice(text) {
        return is_long(one, names) || is_long(other, names);
    }
    let places: Vec<(usize, &str)> = operators(text).collect();
    if places.iter().any(|(_, operator)| !matches!(*operator, "+" | "-" | "*" | "/")) {
        return false;
    }
    if !places.is_empty() {
        let starts = std::iter::once(0).chain(places.iter().map(|(at, operator)| at + operator.len() + 2));
        let ends = places.iter().map(|&(at, _)| at).chain([text.len()]);
        return starts.zip(ends).any(|(start, end)| text.get(start..end).is_some_and(|part| is_long(part, names)));
    }
    let text = text.strip_prefix('-').map_or(text, bare);
    text.starts_with(CAST)
        || text.starts_with("*(f80 *)")
        || text.starts_with("((f80 *)")
        || names.contains(text)
        || text.starts_with(|first: char| first.is_ascii_digit()) && text.ends_with('L')
        || text.starts_with("M_") && text.ends_with('l')
        || called(text).is_some_and(|name| is_function(name) && name.ends_with('l') && name != "llrintl")
}

/// `value`, what a variable of the type `f80` has, for a place in another expression.
pub fn converted(value: &str) -> String {
    // A function of the program returns the 80 bits that it leaves in `st(0)`.
    let short = |name: &str| name.ends_with("_from_bits") || crate::sig::xmm::import_float_sig(name).is_some();
    let own = called(value).is_some_and(|name| !is_function(name) && !short(name));
    let names = line_idents(value).into_iter().filter(|name| name.starts_with("fp_") || name.starts_with("x87_"));
    if own || is_long(value, &names.collect()) {
        return value.to_owned();
    }
    if crate::brackets::is_one(value) { format!("{CAST}{value}") } else { format!("{CAST}({value})") }
}

/// Where the term that starts at `at` ends: casts and `*`, then a name, a number or brackets, and what is
/// called or indexed behind it.
fn term_end(text: &str, mut at: usize) -> usize {
    let bytes = text.as_bytes();
    let closing = |at: usize| {
        let mut depth = 0;
        let end = bytes[at..].iter().position(|byte| {
            depth += i32::from(matches!(byte, b'(' | b'[')) - i32::from(matches!(byte, b')' | b']'));
            depth == 0
        });
        end.map_or(bytes.len(), |end| at + end + 1)
    };
    let word = |byte: &u8| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.');
    while matches!(bytes.get(at), Some(b'*' | b'-' | b'&')) {
        at += 1;
    }
    if bytes.get(at) == Some(&b'(') {
        let end = closing(at);
        // A cast has the rest of the term behind it.
        if bytes.get(end).is_some_and(|byte| word(byte) || matches!(byte, b'(' | b'*' | b'-' | b'&')) {
            return term_end(text, end);
        }
        at = end;
    }
    loop {
        match bytes.get(at) {
            Some(b'(' | b'[') => at = closing(at),
            Some(byte) if word(byte) => at += 1,
            _ => return at,
        }
    }
}

/// Whether the cast at `at` in `code` changes nothing: the value goes into a variable, memory or a call, or the
/// other operand is a `long double`.
fn is_idle(code: &str, at: usize, names: &HashSet<String>) -> bool {
    let (before, end) = (&code[..at], term_end(code, at + CAST.len()));
    let after = &code[end..];
    // A number that is cast to an integer keeps its value on the way.
    let whole = |text: &str| ["*(i", "*(u", "((i", "((u", "(i", "(u"].iter().any(|start| text.starts_with(start));
    if ["(i16)", "(i32)", "(i64)"].iter().any(|cast| before.ends_with(cast)) && !whole(&code[at + CAST.len()..]) {
        return true;
    }
    if after.starts_with(';') {
        return before.ends_with(" = ") || before.ends_with("return ");
    }
    // The brackets around the operation, or those of a call.
    let mut depth = 0;
    let open = before.bytes().rposition(|byte| {
        depth += i32::from(matches!(byte, b')' | b']')) - i32::from(matches!(byte, b'(' | b'['));
        depth < 0
    });
    let Some(open) = open else { return false };
    let inside = &code[open..term_end(code, open)];
    let start = before[..open].rfind(|last: char| !last.is_ascii_alphanumeric() && last != '_').map_or(0, |at| at + 1);
    let name = &before[start..open];
    if !name.is_empty() {
        // Only the functions of `math.h` say here what type they take.
        return is_function(name) && (before.ends_with('(') || before.ends_with(", ")) && after.starts_with([')', ',']);
    }
    let whole = trim_parens(inside);
    let mut places = operators(whole);
    let (Some((place, operator)), None) = (places.next(), places.next()) else { return false };
    let first = at == open + 1;
    let other = if first { &whole[place + operator.len() + 2..] } else { &whole[..place] };
    matches!(operator, "+" | "-" | "*" | "/") && is_long(other, names)
}

/// Drops the casts that change nothing; `declared` are the lines with other variables.
pub fn drop_casts<'a>(lines: &mut [String], declared: impl Iterator<Item = &'a String>) {
    let of_line = |line: &str| -> Vec<String> {
        let names = line.match_indices("f80 ").map(|(at, ty)| &line[at + ty.len()..]);
        let end = |rest: &str| rest.find(|c: char| !c.is_ascii_alphanumeric() && c != '_').unwrap_or(rest.len());
        names.map(|rest| rest[..end(rest)].to_owned()).filter(|name| !name.is_empty()).collect()
    };
    let own = lines.iter().flat_map(|line| of_line(line));
    let names: HashSet<String> = own.chain(declared.flat_map(|line| of_line(line))).collect();
    for line in lines.iter_mut().filter(|line| line.contains(CAST)) {
        let mut from = 0;
        loop {
            let end = find_comment_outside_str(line).unwrap_or(line.len());
            let Some(at) = line.get(from..end).and_then(|code| code.find(CAST)).map(|at| from + at) else { break };
            if is_idle(&line[..end], at, &names) {
                line.replace_range(at..at + CAST.len(), "");
            } else {
                from = at + CAST.len();
            }
        }
    }
}

/// Drops the values that nothing reads: `fstp st(0)` throws them away. The call that has made one stays.
pub fn drop_unread(lines: &mut Vec<String>) {
    let mut uses: HashMap<String, usize> = HashMap::new();
    for name in lines.iter().flat_map(|line| line_idents(line)).filter(|name| name.starts_with("fp_")) {
        *uses.entry(name).or_default() += 1;
    }
    let mut gone = vec![false; lines.len()];
    for (at, line) in lines.iter_mut().enumerate().rev() {
        let body = line.trim_start();
        let indent = line.len() - body.len();
        let parsed = body.strip_prefix(F80).and_then(|rest| rest.trim_start().split_once(" = "));
        let Some((name, value)) = parsed.filter(|(name, _)| uses.get(*name) == Some(&1)) else { continue };
        let _ = name;
        if crate::float_inline::has_call(value) {
            *line = format!("{}{value}", &line[..indent]);
            continue;
        }
        for name in line_idents(value) {
            if let Some(count) = uses.get_mut(&name) {
                *count -= 1;
            }
        }
        gone[at] = true;
    }
    let mut kept = gone.iter().map(|gone| !gone);
    lines.retain(|_| kept.next().unwrap_or(true));
}

#[cfg(test)]
mod tests {
    use super::{drop_casts, drop_unread};

    fn cleaned(line: &str) -> String {
        let mut lines = vec!["  f80 fp_1 = 0.0;".to_owned(), format!("  {line}")];
        drop_casts(&mut lines, std::iter::empty());
        lines.pop().unwrap_or_default().trim_start().to_owned()
    }

    #[test]
    fn a_cast_stays_where_c_would_compute_with_doubles() {
        for (from, to) in [
            ("return (f80)*(f64 *)(p);", "return *(f64 *)(p);"),
            ("f80 fp_2 = ((f80)*(f64 *)(p) * fp_1);", "f80 fp_2 = (*(f64 *)(p) * fp_1);"),
            ("f80 fp_2 = (fp_1 + (f80)*(f32 *)(p));", "f80 fp_2 = (fp_1 + *(f32 *)(p));"),
            ("*(f64 *)(q) = ((f80)*(f64 *)(p) * 2.0);", "*(f64 *)(q) = ((f80)*(f64 *)(p) * 2.0);"),
            ("return ((f80)*(f64 *)(p) * *(f64 *)(q));", "return ((f80)*(f64 *)(p) * *(f64 *)(q));"),
            ("return sqrtl((f80)*(f64 *)(p));", "return sqrtl(*(f64 *)(p));"),
            ("return (((f80)*(f64 *)(p) * a) + (f80)b);", "return (((f80)*(f64 *)(p) * a) + b);"),
            ("return ((f80)a / 3.0L);", "return (a / 3.0L);"),
        ] {
            assert_eq!(cleaned(from), to);
        }
    }

    #[test]
    fn what_nothing_reads_goes() {
        let lines = ["  f80 fp_1 = *(f64 *)(p);", "  f80 fp_2 = (fp_1 * 2.0);", "  f80 fp_3 = f(p);", "  return;"];
        let mut lines: Vec<String> = lines.map(str::to_owned).to_vec();
        drop_unread(&mut lines);
        assert_eq!(lines, ["  f(p);", "  return;"]);
    }
}
