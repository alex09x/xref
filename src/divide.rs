/*
 * XRef — division and remainder by a constant in pseudo-C (#282)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Compilers divide by a constant with a multiply by a "magic" number, shifts and a sign fix:
//! `(((x * 0x57619f1) >> 39) - (x >> 31))` is `x / 6000`. An expression of that shape, its
//! temporaries followed, is evaluated for many `x` of its width; when it equals `x / N` for every
//! one, it reads `(x / N)`. `x - (x / N) * N` then reads `(x % N)`, and the temporaries no line
//! uses any more go.

mod defs;
mod expr;

use defs::Defs;
use expr::{Expr, parse};

/// The widths a dividend has, by how its sign is fixed and what it is multiplied as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Domain {
    I32,
    U32,
    I64,
    U64,
}

/// `text` with every division and remainder by a constant that it can prove written as one. A dividend of
/// 32 bits keeps its cast where `wide` says that the variable can have more (#523).
pub fn simplify(text: &str, wide: &dyn Fn(&str) -> bool) -> String {
    // A magic number has seven hex digits or more (0x51eb851f, 0x57619f1): without one there is
    // nothing to find, and a long function is not parsed group by group.
    let magic =
        text.match_indices("0x").any(|(at, _)| text[at + 2..].bytes().take_while(u8::is_ascii_hexdigit).count() >= 7);
    if !magic || !text.contains(" >> ") {
        return text.to_owned();
    }
    let mut text = text.to_owned();
    let mut consumed: Vec<String> = Vec::new();
    // A remainder is found once the quotient it multiplies back is.
    for _ in 0..3 {
        let (next, used) = rewrite(&text, &Defs::new(&text), wide);
        consumed.extend(used);
        if next == text {
            break;
        }
        text = next;
    }
    remove_dead(&text, &consumed)
}

/// One pass over every parenthesized group: quotients, then remainders, outermost first. Returns
/// the text and the temporaries the rewritten groups read.
fn rewrite(text: &str, defs: &Defs<'_>, wide: &dyn Fn(&str) -> bool) -> (String, Vec<String>) {
    let mut out = String::with_capacity(text.len());
    let mut used = Vec::new();
    let mut copied = 0;
    let bytes = text.as_bytes();
    let (mut at, mut line, mut counted) = (0, 0, 0);
    while at < bytes.len() {
        if bytes[at] != b'(' {
            at += 1;
            continue;
        }
        let Some(length) = expr::group_len(&text[at..]) else {
            at += 1;
            continue;
        };
        line += text[counted..at].bytes().filter(|&b| b == b'\n').count();
        counted = at;
        let group = &text[at..at + length];
        if let Some((replacement, reads)) = recognize(group, line, defs, wide) {
            out.push_str(&text[copied..at]);
            out.push_str(&replacement);
            used.extend(reads);
            copied = at + length;
            at = copied;
        } else {
            at += 1;
        }
    }
    out.push_str(&text[copied..]);
    (out, used)
}

/// `(x / N)` or `(x % N)` for a group that computes it, with the temporaries it read.
fn recognize(group: &str, line: usize, defs: &Defs<'_>, wide: &dyn Fn(&str) -> bool) -> Option<(String, Vec<String>)> {
    if !group.contains(" >> ") && !group.contains(" - ") {
        return None;
    }
    let (tree, reads) = read_through(group, line, defs)?;
    if let Some((x, n, half)) = remainder(&tree) {
        return Some((format!("({half}{x} % {n})"), reads));
    }
    let x = tree.single_variable()?;
    let domain = domain(&tree)?;
    let n = divisor(&tree, &x, domain)?;
    let half = match domain {
        Domain::I32 if wide(&x) => "(i32)",
        Domain::U32 if wide(&x) => "(u32)",
        _ => "",
    };
    Some((format!("({half}{x} / {n})"), reads))
}

/// `group` with its temporaries followed, and their names. A variable that stays in it holds the same
/// value here as where it was read: a temporary that leads to another one is not followed.
fn read_through(group: &str, line: usize, defs: &Defs<'_>) -> Option<(Expr, Vec<String>)> {
    let mut whole: Vec<String> = Vec::new();
    loop {
        let mut reads: Vec<(String, usize)> = Vec::new();
        let mut moved = None;
        let tree = parse(group, line, &mut |name, at| {
            let found = defs.reaching(at, name).filter(|_| !whole.iter().any(|known| known == name));
            match &found {
                Some((_, _, from)) => reads.push((name.to_owned(), *from)),
                None if at != line && !defs.is_kept(name, at, line) => moved = Some(at),
                None => {}
            }
            found
        })?;
        let Some(at) = moved else { return Some((tree, reads.into_iter().map(|(name, _)| name).collect())) };
        let (name, _) = reads.into_iter().rfind(|(_, from)| *from == at)?;
        whole.push(name);
    }
}

/// The dividend's width: the sign fix (`x >> 31`, `x >> 63`) says signed; a 128-bit product says
/// 64 bits.
fn domain(tree: &Expr) -> Option<Domain> {
    let wide = tree.has_cast(128);
    let signed = tree.shifts_variable_by(31) || tree.shifts_variable_by(63);
    if !tree.multiplies_by_constant() {
        return None;
    }
    Some(match (wide || tree.shifts_variable_by(63), signed) {
        (false, true) => Domain::I32,
        (false, false) => Domain::U32,
        (true, true) => Domain::I64,
        (true, false) => Domain::U64,
    })
}

/// The `N` for which `tree` is `x / N` for every sample of `domain`.
fn divisor(tree: &Expr, x: &str, domain: Domain) -> Option<u64> {
    let largest: i128 = match domain {
        Domain::I32 => i128::from(i32::MAX),
        Domain::U32 => i128::from(u32::MAX),
        // An unsigned 64-bit dividend is sampled below 2^63: products of larger ones pass 128 bits.
        Domain::I64 | Domain::U64 => i128::from(i64::MAX),
    };
    let top = tree.eval(x, largest)?;
    if top <= 0 {
        return None;
    }
    // `top = largest / N` rounded down: N is between these.
    let (low, high) = (largest / (top + 1) + 1, largest / top);
    (low.max(2)..=high.min(low + 64))
        .find(|&n| samples(domain).all(|value| tree.eval(x, value) == Some(value / n)))
        .and_then(|n| u64::try_from(n).ok())
}

/// The values a candidate is checked on: small ones, the ends of the range, and spread values.
fn samples(domain: Domain) -> impl Iterator<Item = i128> {
    let (min, max): (i128, i128) = match domain {
        Domain::I32 => (i128::from(i32::MIN), i128::from(i32::MAX)),
        Domain::U32 => (0, i128::from(u32::MAX)),
        Domain::I64 => (i128::from(i64::MIN), i128::from(i64::MAX)),
        Domain::U64 => (0, i128::from(i64::MAX)),
    };
    let small = (-2000_i128..=2000).filter(move |v| *v >= min);
    let spread = (0..=64_u32).flat_map(move |bit| {
        let power = 1_i128 << bit.min(126);
        [power - 1, power, power + 1, -power, -power + 1, max - power, min + power]
    });
    small.chain(spread).chain([min, max, max / 3, min / 3, max - 1]).filter(move |v| *v >= min && *v <= max)
}

/// `x - (x / N) * N` (casts and order aside) as `(x, N)` and the cast of the dividend.
fn remainder(tree: &Expr) -> Option<(String, u64, &'static str)> {
    let Expr::Sub(left, right) = tree.uncast() else { return None };
    let Expr::Var(x) = left.uncast() else { return None };
    let Expr::Mul(a, b) = right.uncast() else { return None };
    let (quotient, factor) = match (a.uncast(), b.uncast()) {
        (Expr::Const(n), other) | (other, Expr::Const(n)) => (other, *n),
        _ => return None,
    };
    let Expr::Div(dividend, divisor) = quotient else { return None };
    let Expr::Var(name) = dividend.uncast() else { return None };
    let half = match **dividend {
        Expr::Cast(32, true, _) => "(i32)",
        Expr::Cast(32, false, _) => "(u32)",
        _ => "",
    };
    (name == x && u128::from(*divisor) == factor).then(|| (x.clone(), *divisor, half))
}

/// `text` without the lines defining `consumed` temporaries that nothing reads any more.
fn remove_dead(text: &str, consumed: &[String]) -> String {
    if consumed.is_empty() {
        return text.to_owned();
    }
    let mut lines: Vec<&str> = text.split_inclusive('\n').collect();
    // A temporary read only by another dead one goes on a later round.
    for var in consumed.iter().chain(consumed.iter()) {
        let defining = |line: &str| {
            line.trim().split_once(" = ").is_some_and(|(lhs, _)| lhs.split_whitespace().last() == Some(var.as_str()))
        };
        // Only arithmetic goes: an assignment that calls something keeps its call.
        let pure = |line: &str| {
            line.trim()
                .split_once(" = ")
                .and_then(|(_, rhs)| rhs.strip_suffix(';'))
                .is_some_and(|rhs| parse(rhs, 0, &mut |_, _| None).is_some())
        };
        let reads = lines.iter().filter(|line| !defining(line) && expr::mentions(line, var)).count();
        if reads == 0 && lines.iter().filter(|line| defining(line)).all(|line| pure(line)) {
            lines.retain(|line| !defining(line));
        }
    }
    lines.concat()
}

#[cfg(test)]
mod tests;
