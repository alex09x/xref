/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A `goto` to a short block that returns, or to a block nothing else goes to, becomes the text of
//! that block. Inside a `try` only a plain `return` can stand for the `goto`: a call would run under
//! the handlers of the `try` and before its `finally`.

use std::collections::HashMap;

use crate::cfg::{Block, Term, can_fall, wrap_if};
use crate::cond::has_call;
use crate::goto_elim::{leading_pad, pad_lines};
use crate::loops::block_targets;
use crate::reduce::prune_unreachable;
use crate::text_lines::parse_label;

/// The lines a `goto` can be replaced with.
struct Stub {
    lines: Vec<String>,
    /// A single `return` of nothing or of a name, or a jump.
    plain: bool,
}

/// What a line stands in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Guard {
    None,
    /// A try block or a `catch`.
    Try,
    /// A `finally` or `fault` handler.
    Finally,
}

/// What each of `lines` stands in.
fn guards(lines: &[String]) -> Vec<Guard> {
    let mut scopes: Vec<Guard> = Vec::new();
    // Nothing leaves a `finally`, from a `try` inside it either.
    let around = |scopes: &[Guard]| {
        let holds = |wanted: Guard| scopes.contains(&wanted).then_some(wanted);
        holds(Guard::Finally).or_else(|| holds(Guard::Try))
    };
    let mut out = Vec::with_capacity(lines.len());
    for line in lines {
        let text = line.trim();
        let closed = if text.starts_with('}') { scopes.pop() } else { None };
        if text.ends_with('{') || text.starts_with("switch (") {
            scopes.push(match (text, closed) {
                ("} finally {" | "} fault {", _) => Guard::Finally,
                ("try {", _) | (_, Some(Guard::Try)) => Guard::Try,
                _ => Guard::None,
            });
        }
        out.push(around(&scopes).unwrap_or(Guard::None));
    }
    out
}

fn is_name(text: &str) -> bool {
    // A name, or a number with its sign.
    let text = text.strip_prefix('-').filter(|rest| rest.starts_with(|c: char| c.is_ascii_digit())).unwrap_or(text);
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn returned(line: &str) -> Option<&str> {
    line.strip_prefix("return ")?.strip_suffix(';').filter(|value| is_name(value))
}

fn is_plain(lines: &[String]) -> bool {
    matches!(lines, [line] if line == "return;" || line == "yield break;" || line.starts_with("goto L_") || returned(line).is_some())
}

/// Whether a `finally` in `lines` uses the name that `stub` returns: it may change it.
fn used_in_finally(lines: &[String], guarded: &[Guard], stub: &str) -> bool {
    returned(stub).is_some_and(|name| {
        lines.iter().zip(guarded).any(|(line, guard)| *guard == Guard::Finally && crate::idents::has_ident(line, name))
    })
}

pub fn inline_stmt_return_gotos(blocks: &mut Vec<Block>) -> bool {
    let mut ref_counts: HashMap<u64, usize> = HashMap::new();
    for (idx, b) in blocks.iter().enumerate() {
        for gt in block_targets(b) {
            *ref_counts.entry(gt).or_default() += 1;
        }
        if b.term == Term::Fall && idx + 1 < blocks.len() {
            *ref_counts.entry(blocks[idx + 1].start).or_default() += 1;
        }
    }
    let mut eligible: HashMap<u64, Stub> = HashMap::new();
    for (t, b) in blocks.iter().enumerate() {
        let is_single = t > 0 && !can_fall(blocks, t) && ref_counts.get(&b.start).copied() == Some(1);
        let term_line = match &b.term {
            Term::Return(ret) if !ret.is_empty() => ret.clone(),
            Term::Jump(j) if is_single && *j != b.start => format!("goto L_{j:x};"),
            _ => continue,
        };
        let is_short_stub = matches!(b.term, Term::Return(_))
            && b.stmts.len() <= 6
            && b.stmts.iter().all(|s| !s.trim_end().ends_with('{') && !has_call(s) && !s.contains("goto "));
        if !b.stmts.iter().any(|s| parse_label(s).is_some())
            && (is_short_stub || (is_single && !b.stmts.iter().any(|s| s.contains(&format!("L_{:x}", b.start)))))
        {
            let mut lines = b.stmts.clone();
            lines.push(term_line);
            eligible.insert(b.start, Stub { plain: is_plain(&lines), lines });
        }
    }
    if eligible.is_empty() {
        return false;
    }
    let mut changed = false;
    for b in blocks.iter_mut() {
        let mut new_stmts = Vec::with_capacity(b.stmts.len());
        let guarded = guards(&b.stmts);
        for (line, guard) in b.stmts.iter().zip(&guarded) {
            let (pad, trim) = (leading_pad(line), line.trim());
            let parsed = trim.strip_prefix("goto L_").and_then(|s| Some((None, s.strip_suffix(';')?))).or_else(|| {
                let (c, h) = trim.strip_prefix("if (")?.rsplit_once(") goto L_")?;
                Some((Some(c), h.strip_suffix(';')?))
            });
            if let Some((opt_cond, hex)) = parsed
                && let Ok(addr) = u64::from_str_radix(hex, 16)
                && addr != b.start
                && let Some(stub) = eligible.get(&addr)
                && match guard {
                    Guard::None => true,
                    Guard::Try => stub.plain && !used_in_finally(&b.stmts, &guarded, &stub.lines[0]),
                    // No statement leaves a `finally` before its end.
                    Guard::Finally => false,
                }
            {
                let lines = opt_cond.map_or_else(|| stub.lines.clone(), |c| wrap_if(c, &stub.lines, None));
                new_stmts.extend(pad_lines(pad, lines));
                changed = true;
                continue;
            }
            new_stmts.push(line.clone());
        }
        b.stmts = new_stmts;
    }
    if changed {
        prune_unreachable(blocks);
    }
    changed
}

#[cfg(test)]
mod tests {
    use crate::cfg::{Block, Term, structure};

    fn block(start: u64, stmts: &[&str], term: Term) -> Block {
        Block { start, stmts: stmts.iter().map(|line| (*line).to_owned()).collect(), term }
    }

    #[test]
    fn only_a_plain_return_moves_into_a_try_block() {
        let guarded = [
            "try {",
            "  if (a) goto L_20;",
            "  if (b) goto L_30;",
            "  if (c) goto L_40;",
            "} catch (E ex) {",
            "  goto L_50;",
            "} finally {",
            "  y = 1;",
            "}",
            "if (d) goto L_40;",
        ];
        let text = structure(vec![
            block(0x10, &guarded, Term::Jump(0x60)),
            block(0x20, &[], Term::Return("return x;".to_owned())),
            block(0x30, &[], Term::Return("return y;".to_owned())),
            block(0x40, &["z = 1;"], Term::Return("throw z;".to_owned())),
            block(0x50, &["log();"], Term::Jump(0x60)),
            block(0x60, &["end();"], Term::Return("return 0;".to_owned())),
        ])
        .join("\n");
        assert!(text.contains("if (a) {\n      return x;"), "{text}");
        for line in ["if (b) goto L_30;", "if (c) goto L_40;", "goto L_50;", "L_50:\n  log();"] {
            assert!(text.contains(line), "{line} is not in\n{text}");
        }
        assert!(text.contains("if (d) {\n    z = 1;\n    throw z;"), "{text}");
    }
}
