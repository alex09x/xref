/*
 * XRef — C# `while`, `for` and `foreach` loops read back from structured .NET pseudo-C# (#370)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Starting with v0.13.1 the loops the structurer prints as `while (1)` with an exit test first
//! get their condition into the head, and the shapes the C# compiler emits for `for` and
//! `foreach` print as those loops again.

use super::idioms::{assignment, closing, has_word, pad};

/// The loops of `lines` as C# writes them.
pub(super) fn read_back(lines: &mut Vec<String>) {
    loop_heads(lines);
    for_loops(lines);
    foreach_arrays(lines);
    foreach_enumerators(lines);
}

/// The opposite of a condition.
fn invert(cond: &str) -> String {
    let balanced = |text: &str| {
        let mut depth = 0_i32;
        text.chars().all(|c| {
            depth += match c {
                '(' => 1,
                ')' => -1,
                _ => 0,
            };
            depth >= 0
        }) && depth == 0
    };
    if let Some(inner) = cond.strip_prefix("!(").and_then(|rest| rest.strip_suffix(')'))
        && balanced(inner)
    {
        return inner.to_owned();
    }
    if let Some(inner) = cond.strip_prefix('!')
        && !inner.contains(' ')
        && !inner.starts_with('(')
    {
        return inner.to_owned();
    }
    if !cond.contains(" && ") && !cond.contains(" || ") {
        for (op, opposite) in
            [(" >= ", " < "), (" <= ", " > "), (" == ", " != "), (" != ", " == "), (" < ", " >= "), (" > ", " <= ")]
        {
            let tops: Vec<usize> =
                cond.match_indices(op).map(|(at, _)| at).filter(|&at| balanced(&cond[..at])).collect();
            if let [at] = tops[..] {
                return format!("{}{opposite}{}", &cond[..at], &cond[at + op.len()..]);
            }
        }
    }
    format!("!({cond})")
}

/// `while (1) { if (c) { exit; } ... }` as `while (!c) { ... } exit;` when nothing else leaves
/// the loop.
fn loop_heads(lines: &mut Vec<String>) {
    let mut at = 0;
    while at + 1 < lines.len() {
        let indent = pad(&lines[at]);
        let shape = (|| {
            if lines[at].trim() != "while (1) {" {
                return None;
            }
            let end = closing(lines, at)?;
            let first = lines[at + 1].trim();
            let (cond, last, mut exit) =
                if let Some(cond) = first.strip_prefix("if (").and_then(|rest| rest.strip_suffix(") break;")) {
                    (cond, at + 1, Vec::new())
                } else {
                    let cond = first.strip_prefix("if (")?.strip_suffix(") {")?;
                    let close = closing(lines, at + 1)?;
                    let exit: Vec<String> =
                        lines[at + 2..close].iter().map(|line| line[8.min(pad(line))..].to_owned()).collect();
                    let tail = exit.last()?.trim();
                    if !(tail.starts_with("return") || tail.starts_with("throw") || tail == "break;") {
                        return None;
                    }
                    (cond, close, exit)
                };
            if exit.last().is_some_and(|line| line.trim() == "break;") {
                exit.pop();
            }
            let leaves = |line: &String| line.trim() == "break;" || line.ends_with(" break;");
            // With nothing to do on the way out, another `break` goes to the same place.
            if (!exit.is_empty() && lines[last + 1..end].iter().any(leaves))
                || exit.iter().any(leaves)
                || exit.iter().any(|l| l.contains("continue;"))
            {
                return None;
            }
            Some((end, last, format!("{}while ({}) {{", " ".repeat(indent), invert(cond)), exit))
        })();
        if let Some((end, last, head, exit)) = shape {
            lines.splice(end + 1..=end, exit);
            lines.drain(at + 1..=last);
            lines[at] = head;
        }
        at += 1;
    }
}

/// A label at the end of the body of the loop `at..end`, right before the step of a `for`: a `goto`
/// there from the body is `continue;`. A loop inside has its own.
fn continues(lines: &mut Vec<String>, at: usize, end: usize) {
    let Some(name) = lines[end - 1].trim().strip_suffix(':').filter(|name| name.starts_with("IL_")) else { return };
    let jump = format!("goto {name};");
    let mut inner = 0;
    for index in at + 1..end - 1 {
        let text = lines[index].trim_start();
        let looped = ["while (", "for (", "foreach (", "do {"].iter().any(|head| text.starts_with(head));
        if index >= inner && looped {
            inner = closing(lines, index).unwrap_or(end);
        }
        if index >= inner
            && let Some(before) = lines[index].strip_suffix(&jump)
        {
            lines[index] = format!("{before}continue;");
        }
    }
    if !lines.iter().any(|line| line.ends_with(&jump)) {
        lines.remove(end - 1);
    }
}

/// `i = a; while (i < n) { ...; i = (i + 1); }` as `for (i = a; i < n; i++) { ... }`.
fn for_loops(lines: &mut Vec<String>) {
    let mut at = 1;
    while at < lines.len() {
        let indent = pad(&lines[at]);
        let shape = (|| {
            let cond = lines[at].trim().strip_prefix("while (")?.strip_suffix(") {")?;
            let (index, start) = assignment(&lines[at - 1])?;
            if pad(&lines[at - 1]) != indent || !has_word(cond, index) {
                return None;
            }
            let end = closing(lines, at)?;
            let (name, value) = assignment(lines.get(end - 1)?)?;
            if name != index || end - 1 == at || lines[at + 1..end].iter().any(|line| line.contains("continue;")) {
                return None;
            }
            let step = value.strip_prefix(&format!("({index} "))?.strip_suffix(')')?;
            let step = match step.split_once(' ')? {
                ("+", "1") => format!("{index}++"),
                ("-", "1") => format!("{index}--"),
                (op @ ("+" | "-"), amount) => format!("{index} {op}= {amount}"),
                _ => return None,
            };
            Some((end, format!("{}for ({index} = {start}; {cond}; {step}) {{", " ".repeat(indent))))
        })();
        if let Some((end, head)) = shape {
            lines.remove(end - 1);
            continues(lines, at, end - 1);
            lines[at] = head;
            lines.remove(at - 1);
            continue;
        }
        at += 1;
    }
}

/// `for (i = 0; i < ((int)a.Length); i++) { x = a[i]; ... }` as `foreach (x in a) { ... }`.
fn foreach_arrays(lines: &mut Vec<String>) {
    let mut at = 0;
    while at + 1 < lines.len() {
        let indent = pad(&lines[at]);
        let shape = (|| {
            let head = lines[at].trim().strip_prefix("for (")?.strip_suffix(") {")?;
            let mut parts = head.split("; ");
            let (index, start) = parts.next()?.split_once(" = ")?;
            let cond = parts.next()?;
            if start != "0" || parts.next()? != format!("{index}++") {
                return None;
            }
            let bound = cond.strip_prefix(&format!("{index} < "))?;
            let bound = bound.strip_prefix("((int)").and_then(|b| b.strip_suffix(')')).unwrap_or(bound);
            let array = bound.strip_suffix(".Length")?.to_owned();
            let (item, element) = assignment(&lines[at + 1])?;
            let end = closing(lines, at)?;
            let used = lines[at + 2..end].iter().any(|line| has_word(line, index));
            (element == format!("{array}[{index}]") && !used).then(|| (item.to_owned(), array))
        })();
        if let Some((item, mut array)) = shape {
            // The compiler's copy of the array, when nothing else reads it.
            if at > 0
                && pad(&lines[at - 1]) == indent
                && let Some((copy, source)) = assignment(&lines[at - 1])
                && copy == array
                && lines.iter().filter(|line| has_word(line, copy)).count() == 3
            {
                source.clone_into(&mut array);
                lines.remove(at - 1);
                at -= 1;
            }
            lines[at] = format!("{}foreach ({item} in {array}) {{", " ".repeat(indent));
            lines.remove(at + 1);
        }
        at += 1;
    }
}

/// `e = s.GetEnumerator(); try { while (e.MoveNext()) { x = e.Current; ... } } finally { e.Dispose(); }`
/// as `foreach (x in s) { ... }`.
fn foreach_enumerators(lines: &mut Vec<String>) {
    let mut at = 0;
    while at + 3 < lines.len() {
        let indent = pad(&lines[at]);
        let shape = (|| {
            let (enumerator, call) = assignment(&lines[at])?;
            let source = call.strip_suffix(".GetEnumerator()")?;
            if lines[at + 1].trim() != "try {" || pad(&lines[at + 1]) != indent {
                return None;
            }
            if lines[at + 2].trim() != format!("while ({enumerator}.MoveNext()) {{") {
                return None;
            }
            let (item, current) = assignment(&lines[at + 3])?;
            if current != format!("{enumerator}.Current") {
                return None;
            }
            let end = closing(lines, at + 2)?;
            if lines.get(end + 1)?.trim() != "} finally {" || pad(&lines[end + 1]) != indent {
                return None;
            }
            let last = closing(lines, end + 1)?;
            let disposes = lines[end + 2..last]
                .iter()
                .all(|line| line.trim() == "}" || (has_word(line, enumerator) && !line.contains(" = ")));
            let used = lines[at + 4..end].iter().any(|line| has_word(line, enumerator));
            (disposes && !used).then(|| (end, last, format!("{}foreach ({item} in {source}) {{", " ".repeat(indent))))
        })();
        if let Some((end, last, head)) = shape {
            let body: Vec<String> = lines[at + 4..end].iter().map(|line| line[4.min(pad(line))..].to_owned()).collect();
            let close = format!("{}}}", " ".repeat(indent));
            lines.splice(at..=last, std::iter::once(head).chain(body).chain(std::iter::once(close)));
        }
        at += 1;
    }
}
