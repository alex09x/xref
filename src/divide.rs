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

use std::ops::Range;

use defs::Defs;
pub use expr::group_len;
use expr::{Expr, parse};

/// The numbers that a dividend can be, and the width and the sign it is divided with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Domain {
    bits: u8,
    signed: bool,
    min: i128,
    max: i128,
}

impl Domain {
    fn new(bits: u8, signed: bool) -> Self {
        match (bits, signed) {
            (32, true) => Self { bits, signed, min: i128::from(i32::MIN), max: i128::from(i32::MAX) },
            (_, true) => Self { bits, signed, min: i128::from(i64::MIN), max: i128::from(i64::MAX) },
            // An unsigned 64-bit dividend is sampled below 2^63: products of larger ones pass 128 bits. `divisor` asks
            // for a few of those apart.
            (64, false) => Self { bits, signed, min: 0, max: i128::from(i64::MAX) },
            (_, false) => Self { bits, signed, min: 0, max: (1 << bits) - 1 },
        }
    }
}

/// Asks how the second text stands for a part of the first one.
type Replaced<'a> = dyn Fn(&str, Range<usize>, &str) -> Option<u8> + 'a;

/// What the pass asks about the variables of the function.
pub struct Variables<'a> {
    /// A variable as a number of some bits with or without a sign: with a cast where its type says
    /// something else (#523).
    pub number: &'a dyn Fn(&str, bool, u8) -> String,
    /// How many low bits it can have set, 0 for a number in floating point.
    pub bits: &'a dyn Fn(&str) -> u32,
    /// Whether it can be below 0.
    pub negative: &'a dyn Fn(&str) -> bool,
    /// The bits of the cast that the second text needs to stand for a part of the first one, when its type
    /// is another one.
    pub cast: &'a Replaced<'a>,
}

/// `text` with every division and remainder by a constant that it can prove written as one.
pub fn simplify(text: &str, variables: &Variables<'_>) -> String {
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
        let (next, used) = rewrite(&text, &Defs::new(&text), variables);
        consumed.extend(used);
        if next == text {
            break;
        }
        text = next;
    }
    remove_dead(&text, &consumed)
}

/// The right side of the assignment in `line`, or the value that it returns.
fn side(line: &str) -> Option<Range<usize>> {
    let start = line.find(" = ").map(|at| at + 3).or_else(|| line.find("return ").map(|at| at + 7))?;
    Some(start..line.strip_suffix(';')?.len()).filter(|side| side.start < side.end)
}

/// The sides in `text` that have no brackets around all of them: `lea rax, [rdx+rcx]` prints without (#560).
fn bare_sides(text: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    let mut start = 0;
    let lines = text.split_inclusive('\n').map(move |line| {
        start += line.len();
        (start - line.len(), line.trim_end_matches('\n'))
    });
    lines.filter_map(|(start, line)| {
        let side = side(line)?;
        let whole = crate::brackets::trim_parens(&line[side.clone()]).len() < side.len();
        (!whole).then(|| start + side.start..start + side.end)
    })
}

/// [`simplify`] of a text where no right side and no value of a `return` has brackets around all of it.
pub fn simplify_sides(text: &str, variables: &Variables<'_>) -> String {
    let bare = |line: &str| {
        let trimmed =
            |side: Range<usize>| format!("{}{};", &line[..side.start], crate::brackets::trim_parens(&line[side]));
        side(line).map_or_else(|| line.to_owned(), trimmed)
    };
    simplify(text, variables).lines().map(bare).collect::<Vec<_>>().join("\n")
}

/// One pass over every parenthesized group and every whole side of an assignment: quotients, then
/// remainders, outermost first. Returns the text and the temporaries the rewritten groups read.
fn rewrite(text: &str, defs: &Defs<'_>, variables: &Variables<'_>) -> (String, Vec<String>) {
    let mut out = String::with_capacity(text.len());
    let mut used = Vec::new();
    let mut copied = 0;
    let bytes = text.as_bytes();
    let (mut at, mut line, mut counted) = (0, 0, 0);
    let mut sides = bare_sides(text).peekable();
    // The groups that start at `at` and still have to be looked at: a whole side, and the first of its brackets.
    let mut side_done = false;
    while at < bytes.len() {
        while sides.next_if(|side| side.start < at).is_some() {}
        let side = sides.peek().filter(|side| side.start == at && !side_done).map(Range::len);
        let group = || (bytes[at] == b'(').then(|| expr::group_len(&text[at..])).flatten();
        let Some(length) = side.or_else(group) else {
            (at, side_done) = (at + 1, false);
            continue;
        };
        line += text[counted..at].bytes().filter(|&b| b == b'\n').count();
        counted = at;
        let group = &text[at..at + length];
        // What stands behind the group can depend on the sign of its type: a shift, a comparison.
        let orders = [" < ", " > ", " <= ", " >= ", " / ", " % "];
        let behind = &text[at + length..];
        let ordered = behind.starts_with(" >> ")
            || orders.into_iter().any(|order| behind.starts_with(order) || text[..at].ends_with(order));
        let low = low_bits(behind);
        if let Some((mut replacement, reads)) = recognize(group, line, defs, variables, (ordered, low)) {
            // The line with what stands in it by now: two quotients of 32 bits have a difference of 32 bits.
            let since = &text[copied..at];
            let before = since.rsplit_once('\n').map_or_else(
                || [out.rsplit('\n').next().unwrap_or_default(), since].concat(),
                |(_, line)| line.to_owned(),
            );
            let now = [&before, text[at..].split('\n').next().unwrap_or_default()].concat();
            if let Some(bits) = (variables.cast)(&now, before.len()..before.len() + length, &replacement) {
                replacement.insert_str(0, &format!("(u{bits})"));
            }
            // The brackets around the arguments of a call stay: `f((u32)(x / 13))`.
            let calls = text[..at].ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_');
            if calls && expr::group_len(&replacement) != Some(replacement.len()) {
                replacement = format!("({replacement})");
            }
            out.push_str(&text[copied..at]);
            out.push_str(&replacement);
            used.extend(reads);
            copied = at + length;
            (at, side_done) = (copied, false);
        } else if side.is_some() {
            side_done = true;
        } else {
            (at, side_done) = (at + 1, false);
        }
    }
    out.push_str(&text[copied..]);
    (out, used)
}

/// `(x / N)` or `(x % N)` for a group that computes it, with the temporaries it read.
fn recognize(
    group: &str,
    line: usize,
    defs: &Defs<'_>,
    variables: &Variables<'_>,
    behind: (bool, Option<u32>),
) -> Option<(String, Vec<String>)> {
    if !group.contains(" >> ") && !group.contains(" - ") {
        return None;
    }
    let read = |stops: Stops<'_>| divided(read_through(group, line, (defs, stops), variables)?, variables, behind);
    // A dividend can be what is left of a longer value in a byte: `slot = (x >> 7); (slot * 0x28f5c29) >> 32`.
    let short = |name: &str, value: &str| (variables.bits)(value) > (variables.bits)(name);
    read(&|_, _| false).or_else(|| read(&short)).or_else(|| read(&|_, value| value.contains(" / ")))
}

/// How many parts an expression that divides can have.
const LONGEST: usize = 300;

/// Whether a temporary with a value is a dividend itself.
type Stops<'a> = &'a dyn Fn(&str, &str) -> bool;

/// The same for the expression `tree` that is made of the temporaries `reads`.
fn divided(
    (tree, reads): (Expr, Vec<String>),
    variables: &Variables<'_>,
    (ordered, low): (bool, Option<u32>),
) -> Option<(String, Vec<String>)> {
    // The code of a division has a few operations, and each candidate is computed for thousands of numbers.
    if tree.is_longer(LONGEST) {
        return None;
    }
    if let Some((cut, x, n, half)) = remainder(&tree, variables) {
        return Some((format!("{cut}({half}{x} % {n})"), reads));
    }
    let x = tree.single_variable()?;
    let negative = (variables.negative)(&x);
    // One more has the sign.
    let bits = (variables.bits)(&x) + u32::from(negative);
    let domain = domain(&tree, bits, negative)?;
    if domain.signed && bits >= u32::from(domain.bits) && tree.divides_unsigned(variables.negative) {
        // `x / 1000` of a `u64`, and then a division with a sign: a large `x` is no number below 0 in the first one.
        return None;
    }
    let n = divisor(&tree, &x, domain, bits).or_else(|| masked_divisor(&tree, &x, domain, low?))?;
    let bits = if domain.bits > 32 { 64 } else { 32 };
    let quotient = format!("({} / {n})", (variables.number)(&x, domain.signed, bits));
    let sign_lost = ordered && domain.signed && tree.is_unsigned(variables.negative);
    Some((if sign_lost { format!("(u{bits}){quotient}") } else { quotient }, reads))
}

/// `group` with its temporaries followed, and their names. A variable that stays in it holds the same
/// value here as where it was read: a temporary that leads to another one is not followed, and neither is one that
/// `stops` names.
fn read_through(
    group: &str,
    line: usize,
    (defs, stops): (&Defs<'_>, Stops<'_>),
    variables: &Variables<'_>,
) -> Option<(Expr, Vec<String>)> {
    // `u64 v = w;` of an `i64` divides another number than `w`.
    let drops_sign = |name: &str, value: &str| {
        let bits = (variables.bits)(name);
        let copy = value.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
        copy && !(variables.negative)(name) && (variables.negative)(value) && (variables.bits)(value) + 1 == bits
    };
    // `slot = v;` of a byte divides another number than `v`.
    let cuts = |name: &str, value: &str| {
        let number = value.starts_with(|first: char| first.is_ascii_digit());
        let copy = value.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
        !number && (copy && (variables.bits)(value) > (variables.bits)(name) || stops(name, value))
    };
    // `slot = (i32)fp_1;` is another number than `fp_1`.
    let converts = |value: &str| {
        let names = value.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'));
        names.filter(|name| name.contains('_')).any(|name| (variables.bits)(name) == 0)
    };
    let width = |name: &str| {
        let bits = (variables.bits)(name) + u32::from((variables.negative)(name));
        let Some(bits) = [8, 16, 32].into_iter().find(|&most| (1..=most).contains(&bits)) else {
            return (bits > 32).then(|| if (variables.negative)(name) { "i64" } else { "u64" }.to_owned());
        };
        Some(format!("{}{bits}", if (variables.negative)(name) { "i" } else { "u" }))
    };
    let mut whole: Vec<String> = Vec::new();
    loop {
        let mut reads: Vec<(String, usize)> = Vec::new();
        let mut moved = None;
        let tree = parse(group, line, &mut |name, at, deep| {
            let found = defs.reaching(at, name).filter(|_| !deep && !whole.iter().any(|known| known == name));
            let found =
                found.filter(|(_, value, _)| !drops_sign(name, value) && !cuts(name, value) && !converts(value));
            // `slot = (x >> 7);` of a byte keeps 8 bits.
            let found = found.map(|(ty, value, from)| (ty.or_else(|| width(name)), value, from));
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

/// The dividend's width: the sign fix (`x >> 31`, `x >> 63`, or the same of the product) says signed; a
/// 128-bit product says 64 bits. `bits` are those that the variable can have, and `negative` says that it
/// can be below 0.
fn domain(tree: &Expr, bits: u32, negative: bool) -> Option<Domain> {
    if !tree.multiplies_by_constant() {
        return None;
    }
    let wide = tree.has_cast(128) || tree.shifts_variable_by(63);
    let signed =
        tree.shifts_by(31) || tree.shifts_by(63) || tree.has_signed_cast(128) || negative && !tree.drops_sign();
    let width = if wide { 64 } else { 32 };
    // The samples of 64 bits have no sign bit.
    if wide && !signed && tree.has_signed_cast(64) {
        return None;
    }
    // A word in an `int` is not below 0, also where the code asks for its sign.
    let short = u8::try_from(bits).ok().filter(|&bits| !negative && bits < width && bits > 0);
    Some(short.map_or_else(|| Domain::new(width, signed), |bits| Domain::new(bits, false)))
}

/// The `N` for which `tree` is `x / N` for every sample of `domain`.
fn divisor(tree: &Expr, x: &str, domain: Domain, bits: u32) -> Option<u64> {
    // `(u32)(x / 5) / 7` and `(u32)(x >> 8) / 7` have more of a longer `x` than its low half, and so has a
    // product that nothing has cut `x` for.
    let whole_read = !domain.signed && tree.reads_whole() || tree.divides() || tree.cuts_a_part();
    let longer = domain.bits <= 32 && bits > 32 && whole_read;
    // A `u32` has the low half of a quotient below 0.
    let whole = domain.bits != 32 || !domain.signed || tree.is_long(bits);
    let result = |value: i128| tree.eval(x, value).map(|got| if whole { got } else { expr::truncate(got, 32, true) });
    let largest = domain.max;
    let top = result(largest)?;
    if top <= 0 {
        return None;
    }
    // `top = largest / N` rounded down: N is between these.
    let (low, high) = (largest / (top + 1) + 1, largest / top);
    (low.max(2)..=high.min(low + 64))
        // The upper bit of a product is the sign fix alone: no compiler divides by a power of two this way.
        .filter(|n| n & (n - 1) != 0)
        // The quotients of small numbers are 0 for every large `n`: those come last.
        .find(|&n| steps(domain, n).chain(samples(domain)).all(|value| result(value) == Some(value / n)))
        .filter(|n| {
            let with = |half: i128| tree.eval(x, half << 32 | 0x5678_9abc) == Some(0x5678_9abc / n);
            !longer || [1, 2, 7].into_iter().all(with)
        })
        .and_then(|n| u64::try_from(n).ok())
        .filter(|&n| domain.bits != 64 || domain.signed || bits < 64 || divides_largest(tree, x, n))
}

/// Whether `tree` is `x / n` for the numbers with the highest of 64 bits: `(x + x) >> 3` has lost it.
fn divides_largest(tree: &Expr, x: &str, n: u64) -> bool {
    let largest = [1 << 63, (1 << 63) + 12_345, u64::MAX / 3 * 2, u64::MAX / n * n, u64::MAX - 1, u64::MAX];
    largest.into_iter().all(|value| {
        let found = tree.eval_unsigned(x, u128::from(value));
        found.is_none_or(|found| found == u128::from(value / n))
    })
}

/// The values a candidate is checked on: small ones, the ends of the range, and spread values.
fn samples(domain: Domain) -> impl Iterator<Item = i128> {
    let Domain { min, max, .. } = domain;
    let small = (-2000_i128..=2000).filter(move |v| *v >= min);
    let spread = (0..=64_u32).flat_map(move |bit| {
        let power = 1_i128 << bit.min(126);
        [power - 1, power, power + 1, -power, -power + 1, max - power, min + power]
    });
    small.chain(spread).chain([min, max, max / 3, min / 3, max - 1]).filter(move |v| *v >= min && *v <= max)
}

/// The casts in front of a variable: `(u32)(i8)x` divides another number than `(i8)x`.
fn casts(value: &Expr) -> String {
    let Expr::Cast(bits, signed, inner) = value else { return String::new() };
    format!("({}{bits}){}", if *signed { "i" } else { "u" }, casts(inner))
}

/// The number that `text` starts with, and what stands behind it.
fn leading_number(text: &str) -> Option<(u64, &str)> {
    let (word, rest) = text.split_at(text.find([')', ' ', ';'])?);
    let value = word.strip_prefix("0x").map_or_else(|| word.parse().ok(), |hex| u64::from_str_radix(hex, 16).ok());
    Some((value?, rest))
}

/// How many low bits of a value count when `behind` follows it: `& 3`, also of a sum with a constant, takes no
/// others.
fn low_bits(behind: &str) -> Option<u32> {
    if let Some(sum) = behind.strip_prefix(" + ").or_else(|| behind.strip_prefix(" - ")) {
        return low_bits(leading_number(sum)?.1.strip_prefix(')')?);
    }
    let (mask, _) = leading_number(behind.strip_prefix(" & ")?)?;
    Some(64 - mask.leading_zeros()).filter(|bits| (1..32).contains(bits))
}

/// The `N` for which `tree` has the low `bits` of `x / N`: `shr edx, 5; and edx, 3` takes them from the low
/// half of the product.
fn masked_divisor(tree: &Expr, x: &str, domain: Domain, bits: u32) -> Option<u64> {
    let whole = tree.uncut();
    let n = divisor(&whole, x, domain, 64)?;
    let low = |value: i128| expr::truncate(value, bits, false);
    let same = |value| tree.eval(x, value).is_some_and(|got| low(got) == low(value / i128::from(n)));
    steps(domain, n.into()).chain(samples(domain)).all(same).then_some(n)
}

/// The values around the multiples of `n`, where a quotient changes: `(x >> 22) / 3` rounds down below 0, and
/// `x / 0xc00000` does not.
fn steps(domain: Domain, n: i128) -> impl Iterator<Item = i128> {
    let last = domain.max / n;
    let multiples = [1, 2, 3, 5, last / 3, last - 1, last].into_iter().flat_map(move |count| [count * n, -count * n]);
    let around = multiples.flat_map(|value| [value - 1, value, value + 1]);
    around.filter(move |value| *value >= domain.min && *value <= domain.max)
}

/// `x - (x / N) * N` (casts and order aside) as `(x, N)` between the cast that leaves a part of it and the casts of the
/// dividend.
fn remainder(tree: &Expr, variables: &Variables<'_>) -> Option<(String, String, u64, String)> {
    let (mut whole, mut least) = (tree, 32);
    while let Expr::Cast(bits, _, inner) = whole {
        (whole, least) = (&**inner, least.min(*bits));
    }
    let Expr::Sub(left, right) = tree.uncast() else { return None };
    let Expr::Var(x) = left.uncast() else { return None };
    let Expr::Mul(a, b) = right.uncast() else { return None };
    let (quotient, factor) = match (a.uncast(), b.uncast()) {
        (Expr::Const(n), other) | (other, Expr::Const(n)) => (other, *n),
        _ => return None,
    };
    let Expr::Div(dividend, divisor) = quotient else { return None };
    let Expr::Var(name) = dividend.uncast() else { return None };
    // Both are the same number, in as many bits as C computes the difference in, for all that the variable can be.
    let bits = (variables.bits)(x);
    let fits = |value: &i128| bits > 63 || (variables.negative)(x) || (0..1 << bits).contains(value);
    let width = if tree.is_long(bits) { 64 } else { 32 };
    let low = |value: &Expr, x: &str, of| value.eval(x, of).map(|value| expr::truncate(value, width, false));
    let same = [0x7f, 0x80, 0xff, 0x8000, 0xffff, 0x8000_0000, 0x1_0000_0000, -1];
    if same.into_iter().filter(fits).any(|of| low(left, x, of) != low(dividend, x, of)) {
        return None;
    }
    // `(u8)(x % 1000)` is a part of the remainder.
    let small = !(variables.negative)(x) && factor < 1 << (least - 1);
    let all = small || least == 32 && factor <= 1 << 32;
    let cut = if all { String::new() } else { casts(tree) };
    (name == x && u128::from(*divisor) == factor).then(|| (cut, x.clone(), *divisor, casts(dividend)))
}

/// `text` without the lines defining `consumed` temporaries that nothing reads any more.
fn remove_dead(text: &str, consumed: &[String]) -> String {
    if consumed.is_empty() {
        return text.to_owned();
    }
    let mut lines: Vec<&str> = text.split_inclusive('\n').collect();
    // A temporary read only by another dead one goes on a later round.
    for var in consumed.iter().chain(consumed.iter()) {
        // `u64 v_2;` at the top is no reader, and `return v_2;` is one.
        let declaring = |line: &str| {
            let words = line.trim().strip_suffix(';').and_then(|line| line.split_once(' '));
            words.is_some_and(|(ty, name)| name == var && expr::int_type(ty).is_some())
        };
        let defining = |line: &str| {
            line.trim().split_once(" = ").is_some_and(|(lhs, _)| lhs.split_whitespace().last() == Some(var.as_str()))
        };
        // Only arithmetic goes: an assignment that calls something keeps its call.
        let pure = |line: &str| {
            line.trim()
                .split_once(" = ")
                .and_then(|(_, rhs)| rhs.strip_suffix(';'))
                .is_some_and(|rhs| parse(rhs, 0, &mut |_, _, _| None).is_some())
        };
        let reads = lines.iter().filter(|line| !defining(line) && !declaring(line) && expr::mentions(line, var));
        let reads = reads.count();
        if reads == 0 && lines.iter().filter(|line| defining(line)).all(|line| pure(line)) {
            lines.retain(|line| !defining(line) && !declaring(line));
        }
    }
    lines.concat()
}

#[cfg(test)]
mod tests;
