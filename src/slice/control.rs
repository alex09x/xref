/*
 * XRef Code — Label and goto dependencies in slices
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use std::ops::Range;

const fn quoted_end(bytes: &[u8], start: usize) -> usize {
    let (quote, mut i) = (bytes[start], start + 1);
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i = if i + 2 <= bytes.len() { i + 2 } else { bytes.len() };
        } else if bytes[i] == quote {
            return i + 1;
        } else {
            i += 1;
        }
    }
    bytes.len()
}

fn executable(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut masked = bytes.to_vec();
    let mut i = 0;
    while i < bytes.len() {
        let end = if matches!(bytes[i], b'"' | b'\'') {
            quoted_end(bytes, i)
        } else if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'/') {
            bytes[i..].iter().position(|&b| b == b'\n').map_or(bytes.len(), |n| i + n)
        } else if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'*') {
            bytes[i + 2..].windows(2).position(|w| w == b"*/").map_or(bytes.len(), |n| i + 2 + n + 2)
        } else {
            i += 1;
            continue;
        };
        for byte in &mut masked[i..end] {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
        i = end;
    }
    String::from_utf8_lossy(&masked).into_owned()
}

fn identifier(text: &str) -> bool {
    let mut chars = text.chars();
    chars.next().is_some_and(|ch| ch.is_ascii_alphabetic() || ch == '_')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn label(line: &str) -> Option<String> {
    let code = executable(line);
    let name = code.trim().trim_end_matches(';').trim_end().strip_suffix(':')?.trim();
    (identifier(name) && name != "case").then(|| name.to_owned())
}

/// The value of `return value;`, alone or behind a condition or a `case`, as a range of `code`.
pub(super) fn returned(code: &str) -> Option<Range<usize>> {
    let from = code.match_indices("return ").map(|(at, _)| at).find(|&at| at == 0 || code[..at].ends_with(' '))? + 7;
    Some(from..from + code[from..].rfind(';')?)
}

/// `line` with the value it returns in a comment: the slice does not say where that comes from.
pub(super) fn without_value(line: &str) -> String {
    let Some(value) = returned(&executable(line)) else { return line.to_owned() };
    let text = Some(&line[value.clone()]).filter(|text| !text.contains("/*")).unwrap_or("...");
    format!("{}/* {text} */{}", &line[..value.start], &line[value.end..])
}

/// The lines of a listing without comments and literals, and the labels among them.
pub(super) struct Control {
    code: Vec<String>,
    labels: Vec<Option<String>>,
}

impl Control {
    pub(super) fn new(lines: &[&str]) -> Self {
        let code: Vec<String> = executable(&lines.join("\n")).split('\n').map(|line| line.trim().to_owned()).collect();
        let labels = code.iter().map(|line| label(line)).collect();
        Self { code, labels }
    }

    pub(super) const fn len(&self) -> usize {
        self.code.len()
    }

    pub(super) fn code(&self, index: usize) -> &str {
        &self.code[index]
    }

    pub(super) fn label(&self, index: usize) -> Option<&str> {
        self.labels[index].as_deref()
    }

    pub(super) fn terminate_sink(&self, lines: &[&str], keep: &[bool], index: usize, clean: String) -> String {
        let code = executable(&clean);
        if self.labels[index].is_none() || code.trim_end().ends_with(';') {
            return clean;
        }
        let closes = (index + 1..lines.len())
            .filter(|&i| keep[i])
            .find_map(|i| {
                let code = self.code[i].as_str();
                (!code.is_empty()).then_some(code)
            })
            .is_none_or(|code| code.starts_with('}'));
        if !closes {
            return clean;
        }
        let Some(colon) = code.find(':') else {
            return clean;
        };
        format!("{} ;{}", &clean[..=colon], &clean[colon + 1..])
    }
}
