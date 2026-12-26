/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The lines of structured pseudo-C: labels, blocks and the statements at one level.

pub fn parse_label(line: &str) -> Option<u64> {
    u64::from_str_radix(line.trim().strip_prefix("L_")?.strip_suffix(':')?, 16).ok()
}

pub fn strip_trailing_continue_label(body: &mut Vec<String>) {
    while let Some(addr) = body.last().and_then(|s| parse_label(s)) {
        crate::loops::rewrite_continues(body, addr);
        if crate::loops::stmt_gotos(body).contains(&addr) {
            break;
        }
        body.pop();
    }
}

/// Whether `line` opens a block: a `switch` has a note about its table behind the brace.
pub fn opens_block(line: &str) -> bool {
    let text = line.trim();
    text.ends_with('{') || text.starts_with("switch (")
}

pub fn split_top_stmts(seq: &[String]) -> Option<Vec<(usize, usize)>> {
    let (mut out, mut i) = (Vec::new(), 0);
    while i < seq.len() {
        let pad = &seq[i][..seq[i].len() - seq[i].trim_start().len()];
        let trim = seq[i].trim();
        if opens_block(trim) {
            let j = (i + 1..seq.len()).find(|&j| {
                &seq[j][..seq[j].len() - seq[j].trim_start().len()] == pad
                    && seq[j].trim().starts_with('}')
                    && !seq[j].trim().ends_with('{')
            })?;
            out.push((i, j + 1));
            i = j + 1;
        } else {
            if trim.starts_with('}') {
                return None;
            }
            out.push((i, i + 1));
            i += 1;
        }
    }
    Some(out)
}
