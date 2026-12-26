/*
 * XRef — temporaries of the .NET listing that say no more than their one use (#447)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A value goes into a temporary when a statement comes between its load and its use. Where the
//! statement turned out to be part of the same expression (the arms of a `?:`), the temporary
//! stands right before its only use, and the use reads the value again. `x ?? y` compiles to a
//! copy, a test and a second value.
//!
//! What stands left of the use was on the stack below the temporary's value. Had computing that
//! value changed what it reads, it would be in a temporary of its own (`super::order`), so the use
//! can take the value back without changing what the line gives.

use super::idioms::{assigned, assignment, closing, has_word, is_temp, is_word, pad, substitute};

/// Temporaries used once on the next line go into it, and `??` reads back.
pub(super) fn shorten(lines: &mut Vec<String>) {
    let mut at = lines.len();
    while at > 0 {
        at -= 1;
        // A fold may leave the line before with its own use next.
        while fold_coalesce(lines, at) || fold_next(lines, at) {}
    }
}

/// Where `name` stands in `line` as a whole word.
fn whole_word(line: &str, name: &str) -> Option<usize> {
    line.match_indices(name).map(|(index, _)| index).find(|&index| {
        !line[..index].chars().next_back().is_some_and(is_word)
            && !line[index + name.len()..].chars().next().is_some_and(is_word)
    })
}

/// How many lines read or store `name`.
fn uses(lines: &[String], name: &str) -> usize {
    lines.iter().filter(|line| has_word(line, name)).count()
}

/// `var t = v;` before the only line using `t`, once: the line with `v` in its place.
fn fold_next(lines: &mut Vec<String>, at: usize) -> bool {
    let joined = (|| {
        let (temp, value, declared) = assigned(&lines[at])?;
        let next = lines.get(at + 1)?;
        let text = next.trim_start();
        // A loop's head runs again; a `case` or a closing brace belongs to other code.
        let once = !["while (", "for (", "foreach (", "do {", "}", "case ", "default:"]
            .iter()
            .any(|head| text.starts_with(head));
        if !declared || !is_temp(temp) || !once || pad(next) != pad(&lines[at]) || uses(lines, temp) != 2 {
            return None;
        }
        let place = whole_word(next, temp)?;
        if !first_to_run(&next[..place]) {
            return None;
        }
        // A cast, a sum or a `new` keeps its own parentheses; an `as`, `await` or `??` needs some.
        let bare = value.contains(' ') && !value.ends_with(')') && !value.starts_with(['(', '"']);
        let whole = next[place + temp.len()..].starts_with(';') || next[place + temp.len()..].starts_with([',', ')']);
        let value = if bare && !whole { format!("({value})") } else { value.to_owned() };
        substitute(next, temp, &value)
    })();
    let Some(joined) = joined else { return false };
    lines[at] = joined;
    lines.remove(at + 1);
    true
}

/// Whether nothing in `before`, the part of a line left of a value, runs code or decides whether
/// the value is computed.
fn first_to_run(before: &str) -> bool {
    if [" ? ", " && ", " || ", " ?? "].iter().any(|op| before.contains(op)) {
        return false;
    }
    // A closed parenthesis of a call: `f(x)`, `new T<U>(x)`; a cast's or a sum's follows no name.
    let mut open = Vec::new();
    let mut quoted = false;
    let mut previous = ' ';
    for c in before.chars() {
        match c {
            '"' if previous != '\\' => quoted = !quoted,
            '(' if !quoted => open.push(is_word(previous) || previous == '>'),
            ')' if !quoted && open.pop() == Some(true) => return false,
            _ => {}
        }
        previous = c;
    }
    true
}

/// `var a = x; t = a; if (!a) { t = y; } use(t)` as `use((x ?? y))`.
fn fold_coalesce(lines: &mut Vec<String>, at: usize) -> bool {
    let joined = (|| {
        let (first, value, declared) = assigned(&lines[at])?;
        let (temp, copy) = assignment(lines.get(at + 1)?)?;
        let cond = lines.get(at + 2)?.trim().strip_prefix("if (")?.strip_suffix(") {")?;
        if !declared || !is_temp(first) || !is_temp(temp) || copy != first {
            return None;
        }
        if cond.strip_prefix('!') != Some(first) && cond.strip_suffix(" == null") != Some(first) {
            return None;
        }
        let (stored, other) = assignment(lines.get(at + 3)?)?;
        let level = pad(&lines[at]);
        let next = lines.get(at + 5)?;
        let shape = stored == temp
            && closing(lines, at + 2) == Some(at + 4)
            && lines[at + 4].trim() == "}"
            && [at + 1, at + 2, at + 5].iter().all(|&line| pad(&lines[line]) == level)
            && uses(lines, first) == 3
            && uses(lines, temp) == 3
            && !next.trim_start().starts_with("while (");
        if !shape {
            return None;
        }
        // A condition before it (`a && (x ?? y)`) decides whether it is computed at all.
        whole_word(next, temp).filter(|&place| first_to_run(&next[..place]))?;
        substitute(next, temp, &format!("({value} ?? {other})"))
    })();
    let Some(joined) = joined else { return false };
    lines[at] = joined;
    lines.drain(at + 1..=at + 5);
    true
}

#[cfg(test)]
mod tests {
    use super::shorten;

    fn shortened(lines: &[&str]) -> Vec<String> {
        let mut lines: Vec<String> = lines.iter().map(|&line| line.to_owned()).collect();
        shorten(&mut lines);
        lines
    }

    #[test]
    fn a_dotnet_temporary_goes_back_into_the_next_line_only_when_nothing_runs_before_it() {
        assert_eq!(
            shortened(&["var t1 = this.x;", "var t2 = this.y;", "this.Add(t1, t2, (this.Ok() ? 1 : 2));"]),
            ["this.Add(this.x, this.y, (this.Ok() ? 1 : 2));"]
        );
        // A call before it, a branch around it, a loop, a second use, a statement in between.
        for kept in [
            ["var t1 = this.x;", "this.Next().Add(t1);"].as_slice(),
            &["var t1 = this.x;", "y = (a ? t1 : 2);"],
            &["var t1 = this.x;", "while (t1 > 0) {", "}"],
            &["var t1 = this.x;", "f(t1, t1);", "g(t1);"],
            &["var t1 = this.x;", "this.x = 0;", "return t1;"],
        ] {
            assert_eq!(shortened(kept), kept);
        }
    }

    #[test]
    fn a_dotnet_null_coalescing_reads_back() {
        assert_eq!(
            shortened(&["var t1 = this.Name;", "t2 = t1;", "if (!t1) {", "    t2 = \"none\";", "}", "this.Show(t2);"]),
            ["this.Show((this.Name ?? \"none\"));"]
        );
        let kept = ["var t1 = this.Name;", "t2 = t1;", "if (!t1) {", "    t2 = \"none\";", "}", "f(t2);", "g(t2);"];
        assert_eq!(shortened(&kept), kept);
        let kept = ["var t1 = Get();", "t2 = t1;", "if (!t1) {", "    t2 = other;", "}", "if (flag && Use(t2)) {", "}"];
        assert_eq!(shortened(&kept), kept);
    }
}
