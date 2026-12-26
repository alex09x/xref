/*
 * XRef — C# branches and the cached-delegate `??` read back from structured .NET pseudo-C# (#370)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Starting with v0.13.1 the structured lines of a .NET method get the C# shapes back: labels
//! as `IL_xxxx`, `switch` cases with `default:`, four spaces a level, a value joined from two
//! arms as `?:`, nested `else { if` as `else if`, a cached delegate as
//! `cache ?? (cache = new F(...))`, and the loops `loops` reads back.

use std::fmt::Write as _;

use super::literals::CaseNames;

/// The lines of `lift_body` as C#; `names` are those of the cases of its `switch`es on enums.
pub(super) fn finish(lines: Vec<String>, names: &[CaseNames]) -> Vec<String> {
    let mut lines: Vec<String> = cases(lines, names).iter().map(|line| reindent(&labels(line))).collect();
    copies(&mut lines);
    coalesce(&mut lines);
    ternaries(&mut lines);
    super::temps::shorten(&mut lines);
    else_ifs(&mut lines);
    super::loops::read_back(&mut lines);
    unreachable_returns(&mut lines);
    lines
}

/// Drops a `return;` right after a `return value;` at the same depth: an async method's
/// `SetResult(v)` reads as `return v;` before the `ret` that ends `MoveNext` (#415).
fn unreachable_returns(lines: &mut Vec<String>) {
    let mut index = 1;
    while index < lines.len() {
        let previous = &lines[index - 1];
        if lines[index].trim() == "return;"
            && previous.trim_start().starts_with("return ")
            && pad(previous) == pad(&lines[index])
        {
            lines.remove(index);
        } else {
            index += 1;
        }
    }
}

pub(super) fn pad(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// Two spaces a level as four.
fn reindent(line: &str) -> String {
    format!("{}{}", "    ".repeat(pad(line) / 2), line.trim_start())
}

pub(super) const fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// `L_1f` labels and gotos as `IL_001f`.
fn labels(line: &str) -> String {
    let mut out = String::with_capacity(line.len() + 8);
    let mut rest = line;
    while let Some(at) = rest.find("L_") {
        let before = rest[..at].chars().next_back().or_else(|| out.chars().next_back());
        let tail = &rest[at + 2..];
        let digits = tail.len() - tail.trim_start_matches(|c: char| c.is_ascii_hexdigit()).len();
        let after = tail[digits..].chars().next();
        out.push_str(&rest[..at]);
        if digits > 0
            && !before.is_some_and(is_word)
            && !after.is_some_and(is_word)
            && let Ok(offset) = u32::from_str_radix(&tail[..digits], 16)
        {
            let _ = write!(out, "IL_{offset:04x}");
            rest = &tail[digits..];
        } else {
            out.push_str("L_");
            rest = tail;
        }
    }
    out.push_str(rest);
    out
}

/// `switch (v) { // table 0xN` with `case k (0xk):` labels as C#: case N is the default; the high
/// half of N says which of `names` the cases have.
fn cases(lines: Vec<String>, names: &[CaseNames]) -> Vec<String> {
    let mut open: Vec<(usize, u64, Option<&CaseNames>)> = Vec::new();
    let mut out = Vec::with_capacity(lines.len());
    for line in lines {
        let indent = pad(&line);
        let text = line.trim_start();
        if text.starts_with("switch (")
            && let Some((head, count)) = text.rsplit_once(" // table 0x")
        {
            let count = u64::from_str_radix(count, 16).unwrap_or(u64::MAX);
            let members = usize::try_from(count >> 32).ok().and_then(|at| names.get(at.checked_sub(1)?));
            open.push((indent, if count == u64::MAX { count } else { count & 0xffff_ffff }, members));
            out.push(format!("{}{head}", &line[..indent]));
            continue;
        }
        if open.last().is_some_and(|&(at, ..)| at == indent) && text == "}" {
            open.pop();
        }
        if let Some(&(_, default, members)) = open.last()
            && text.starts_with("case ")
        {
            out.push(format!("{}{}", &line[..indent], case_labels(text, default, members)));
            continue;
        }
        out.push(line);
    }
    out
}

fn case_labels(mut text: &str, default: u64, names: Option<&CaseNames>) -> String {
    let mut out = String::new();
    while let Some(rest) = text.strip_prefix("case ")
        && let Some((number, after)) = rest.split_once(" (0x")
        && let Ok(case) = number.parse::<u64>()
        && let Some((_, after)) = after.split_once("):")
    {
        if case == default {
            out.push_str("default:");
        } else {
            let label = names.map_or_else(|| case.to_string(), |names| names.of(case));
            let _ = write!(out, "case {label}:");
        }
        text = after.strip_prefix(' ').unwrap_or(after);
        if !text.starts_with("case ") && !text.is_empty() {
            out.push(' ');
        }
    }
    out.push_str(text);
    out
}

/// Whether `word` stands in `text` as a whole name.
pub(super) fn has_word(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(at, _)| {
        !text[..at].chars().next_back().is_some_and(is_word)
            && !text[at + word.len()..].chars().next().is_some_and(is_word)
    })
}

/// `name = value;` with a plain name.
pub(super) fn assignment(line: &str) -> Option<(&str, &str)> {
    let (name, value) = line.trim().strip_suffix(';')?.split_once(" = ")?;
    (!name.is_empty() && name.chars().all(is_word)).then_some((name, value))
}

/// The line closing the block opened at `open`.
pub(super) fn closing(lines: &[String], open: usize) -> Option<usize> {
    let indent = pad(&lines[open]);
    (open + 1..lines.len()).find(|&at| pad(&lines[at]) <= indent).filter(|&at| lines[at].trim_start().starts_with('}'))
}

/// The name and value of a `name = value;` or `var name = value;` line.
pub(super) fn assigned(line: &str) -> Option<(&str, &str, bool)> {
    let text = line.trim();
    let declared = text.starts_with("var ");
    assignment(text.strip_prefix("var ").unwrap_or(text)).map(|(name, value)| (name, value, declared))
}

/// `line` with every stand-alone `from` as `to`.
fn replace_word(line: &str, from: &str, to: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut last = 0;
    for (at, _) in line.match_indices(from) {
        let whole = !line[..at].chars().next_back().is_some_and(is_word)
            && !line[at + from.len()..].chars().next().is_some_and(is_word);
        if whole && at >= last {
            out.push_str(&line[last..at]);
            out.push_str(to);
            last = at + from.len();
        }
    }
    out.push_str(&line[last..]);
    out
}

/// A temporary that only ever takes a copy of another temporary assigned once (`t2 = t1;` on
/// every edge into a join, a value left under the joined ones on the stack) is that temporary:
/// its copies go and its uses read the other.
fn copies(lines: &mut Vec<String>) {
    loop {
        let mut names: Vec<&str> = lines.iter().filter_map(|line| assigned(line)).map(|(name, ..)| name).collect();
        names.sort_unstable();
        names.dedup();
        let found = names.into_iter().filter(|name| is_temp(name)).find_map(|temp| {
            let values: Vec<(&str, bool)> = (lines.iter().filter_map(|line| assigned(line)))
                .filter(|(name, ..)| *name == temp)
                .map(|(_, value, declared)| (value, declared))
                .collect();
            let (source, _) = *values.first()?;
            let copies_only = values.iter().all(|&(value, declared)| value == source && !declared);
            let once = lines.iter().filter_map(|line| assigned(line)).filter(|(name, ..)| *name == source).count() == 1;
            (copies_only && is_temp(source) && source != temp && once).then(|| (temp.to_owned(), source.to_owned()))
        });
        let Some((temp, source)) = found else { return };
        let copy = format!("{temp} = {source};");
        lines.retain(|line| line.trim() != copy);
        for line in lines.iter_mut() {
            *line = replace_word(line, &temp, &source);
        }
    }
}

/// `t = cache; if (cache == null) { var u = new F(...); cache = u; t = u; } use(t)` as
/// `use(cache ?? (cache = new F(...)))`.
fn coalesce(lines: &mut Vec<String>) {
    let mut at = 0;
    while at + 6 < lines.len() {
        let indent = pad(&lines[at]);
        let shape = (|| {
            let (temp, cache) = assignment(&lines[at])?;
            let cond = lines[at + 1].trim().strip_prefix("if (")?.strip_suffix(") {")?;
            let tests = [format!("!{cache}"), format!("!({cache})"), format!("{cache} == null")];
            if !tests.iter().any(|test| test == cond) || pad(&lines[at + 1]) != indent {
                return None;
            }
            let (made, value) = assignment(lines[at + 2].trim().strip_prefix("var ")?)?;
            let stored = format!("{cache} = {made};");
            let joined = format!("{temp} = {made};");
            if lines[at + 3].trim() != stored || lines[at + 4].trim() != joined || lines[at + 5].trim() != "}" {
                return None;
            }
            let uses = lines.iter().filter(|line| has_word(line, temp)).count();
            (uses == 3 && has_word(&lines[at + 6], temp))
                .then(|| (temp.to_owned(), format!("{cache} ?? ({cache} = {value})")))
        })();
        if let Some((temp, value)) = shape {
            let line = &lines[at + 6];
            let found = line.match_indices(&temp).find(|(index, _)| {
                !line[..*index].chars().next_back().is_some_and(is_word)
                    && !line[index + temp.len()..].chars().next().is_some_and(is_word)
            });
            if let Some((index, _)) = found {
                lines[at + 6] = format!("{}{value}{}", &line[..index], &line[index + temp.len()..]);
                lines.drain(at..at + 6);
                continue;
            }
        }
        at += 1;
    }
}

/// `use` with the one stand-alone `name` in it as `value`.
pub(super) fn substitute(line: &str, name: &str, value: &str) -> Option<String> {
    let mut found = line.match_indices(name).filter(|(at, _)| {
        !line[..*at].chars().next_back().is_some_and(is_word)
            && !line[at + name.len()..].chars().next().is_some_and(is_word)
    });
    let (at, _) = found.next()?;
    found.next().is_none().then(|| format!("{}{value}{}", &line[..at], &line[at + name.len()..]))
}

/// A value joined from two arms, `if (c) { t = a; } else { t = b; } use(t)` or with the use in
/// both arms, as `use((c ? a : b))`.
fn ternaries(lines: &mut Vec<String>) {
    let mut at = 0;
    while at + 4 < lines.len() {
        let indent = pad(&lines[at]);
        let shape = (|| {
            let cond = lines[at].trim().strip_prefix("if (")?.strip_suffix(") {")?;
            let (temp, first) = assignment(&lines[at + 1])?;
            if !is_temp(temp) {
                return None;
            }
            let (second, used) = if lines[at + 2].trim() == "} else {" {
                let (other, second) = assignment(&lines[at + 3])?;
                (other == temp && lines[at + 4].trim() == "}").then_some((second, at + 5))?
            } else {
                // The use repeated in both arms: `if (c) { t = a; use(t); } t = b; use(t);`
                let (other, second) = assignment(lines.get(at + 4)?)?;
                let same = lines[at + 2].trim() == lines.get(at + 5)?.trim();
                (other == temp && lines[at + 3].trim() == "}" && same && pad(&lines[at + 4]) == indent)
                    .then_some((second, at + 5))?
            };
            let use_line = lines.get(used)?;
            let count = lines.iter().filter(|line| has_word(line, temp)).count();
            let expected = if used == at + 5 && lines[at + 2].trim() != "} else {" { 4 } else { 3 };
            if count != expected || pad(use_line) != indent {
                return None;
            }
            let joined = substitute(use_line, temp, &format!("({cond} ? {first} : {second})"))?;
            Some((used, joined))
        })();
        if let Some((used, joined)) = shape {
            lines[used] = joined;
            lines.drain(at..used);
            continue;
        }
        at += 1;
    }
}

/// Whether `value` is a `tN` temporary of the lifter.
pub(super) fn is_temp(value: &str) -> bool {
    value.strip_prefix('t').is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
}

/// `} else { if (c) { ... } }` with nothing else in the else as `} else if (c) { ... }`.
fn else_ifs(lines: &mut Vec<String>) {
    let mut at = 0;
    while at + 2 < lines.len() {
        let indent = pad(&lines[at]);
        let shape = (|| {
            if lines[at].trim() != "} else {" || !lines[at + 1].trim().starts_with("if (") {
                return None;
            }
            let end = closing(lines, at)?;
            let inner = pad(&lines[at + 1]);
            // Only the if chain at the inner level: its own `} else` lines and its last `}`.
            let alone = lines[at + 2..end].iter().all(|line| pad(line) > inner || line.trim_start().starts_with('}'));
            (alone && lines[end - 1].trim() == "}" && pad(&lines[end - 1]) == inner).then_some(end)
        })();
        if let Some(end) = shape {
            lines.remove(end);
            for line in &mut lines[at + 1..end] {
                *line = line[4.min(pad(line))..].to_owned();
            }
            let head = lines.remove(at + 1);
            lines[at] = format!("{}}} else {}", " ".repeat(indent), head.trim_start());
            continue;
        }
        at += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::finish;

    #[test]
    fn a_dictionary_built_with_cached_lambdas_reads_as_one_value() {
        // The dictionary stays on the stack under each cached delegate: every join copies it.
        let lines: Vec<String> = [
            "var t1 = new Dictionary<int, Func<int>>();",
            "t2 = t1;",
            "t3 = t1;",
            "t4 = C.cache0;",
            "if (!C.cache0) {",
            "  var t5 = new Func<int>(C.instance, &C::Make0);",
            "  C.cache0 = t5;",
            "  t2 = t1;",
            "  t3 = t1;",
            "  t4 = t5;",
            "}",
            "t3.Add(39, t4);",
            "t2.Add(58, 1);",
        ]
        .map(str::to_owned)
        .to_vec();
        assert_eq!(
            finish(lines, &[]),
            [
                "var t1 = new Dictionary<int, Func<int>>();",
                "t1.Add(39, C.cache0 ?? (C.cache0 = new Func<int>(C.instance, &C::Make0)));",
                "t1.Add(58, 1);",
            ]
        );
    }
}
