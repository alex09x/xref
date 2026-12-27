/*
 * XRef Code — Label and goto dependencies in slices
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Where a listing goes on behind each line, and which lines a line of a slice needs to read right.

use std::collections::HashMap;

use super::control::Control;
use crate::slice_parse::{BlockSpan, split_single_line_if};

pub(super) struct Flow {
    /// The lines that can run next. The last line stands for the end of the function.
    pub(super) next: Vec<Vec<usize>>,
    /// Where the listing would go on if the line were left out. `break;` or `case 3 (0x3):` decides
    /// what runs as a condition does.
    pub(super) without: Vec<Vec<usize>>,
    /// The lines that open and close the block of a line, its `else`, its `case`, the `break;` at the
    /// end of a `case`, and the label of a `goto`.
    pub(super) needs: Vec<Vec<usize>>,
}

enum Jump<'c> {
    Break,
    Continue,
    Goto(&'c str),
    Return,
}

fn jump(statement: &str) -> Option<Jump<'_>> {
    match statement {
        "break;" => Some(Jump::Break),
        "continue;" => Some(Jump::Continue),
        "return;" | "unreachable();" => Some(Jump::Return),
        _ if statement.starts_with("return ") || statement.starts_with("return(") => Some(Jump::Return),
        _ => Some(Jump::Goto(statement.strip_prefix("goto ")?.strip_suffix(';')?.trim())),
    }
}

/// The text behind `case 3 (0x3): case 4 (0x4):` or `default:`.
pub(super) fn behind_case(mut code: &str) -> Option<&str> {
    let mut found = None;
    while code.starts_with("case ") || code.starts_with("default:") {
        let mut depth = 0;
        let colon = code.char_indices().find(|&(_, c)| {
            depth += i32::from(c == '(') - i32::from(c == ')');
            c == ':' && depth == 0
        })?;
        code = code[colon.0 + 1..].trim();
        found = Some(code);
    }
    found
}

fn is_loop(open: &str) -> bool {
    ["while ", "do {", "for "].iter().any(|word| open.starts_with(word))
}

fn is_switch(open: &str) -> bool {
    open.starts_with("switch ")
}

/// The blocks around each line.
struct Blocks<'c> {
    code: Vec<&'c str>,
    spans: &'c [BlockSpan],
    /// The innermost block a line stands in. The lines that open and close one stand around it.
    inside: Vec<Option<usize>>,
    /// Behind each `else` line the end of its `if`: the block in front of it goes on there.
    behind: HashMap<usize, usize>,
}

impl<'c> Blocks<'c> {
    fn new(control: &'c Control, spans: &'c [BlockSpan]) -> Self {
        let code: Vec<&str> = (0..control.len()).map(|index| control.code(index)).collect();
        let mut inside = vec![None; code.len()];
        // Inner blocks come before outer ones.
        for (index, span) in spans.iter().enumerate() {
            for place in &mut inside[span.open + 1..span.close] {
                if place.is_none() {
                    *place = Some(index);
                }
            }
        }
        let elses = spans.iter().flat_map(|span| span.elses.iter().map(|&other| (other, span.close)));
        Self { code, spans, inside, behind: elses.collect() }
    }

    /// The line that runs behind `line` when nothing jumps.
    fn after(&self, line: usize) -> usize {
        self.behind.get(&(line + 1)).copied().unwrap_or(line + 1)
    }

    /// Where the `else` at the line `other` starts: its condition, or the line behind `} else {`.
    fn enter(&self, other: usize) -> usize {
        if self.code[other] == "} else {" { other + 1 } else { other }
    }

    /// The innermost block around `line` that opens with what `is` accepts.
    fn around(&self, line: usize, is: impl Fn(&str) -> bool) -> Option<&BlockSpan> {
        let mut at = self.inside[line];
        while let Some(span) = at.map(|index| &self.spans[index]) {
            if is(self.code[span.open]) {
                return Some(span);
            }
            at = self.inside[span.open];
        }
        None
    }

    /// The `switch` whose arm `line` stands in, not deeper.
    fn switch_of(&self, line: usize) -> Option<&BlockSpan> {
        self.inside[line].map(|index| &self.spans[index]).filter(|span| is_switch(self.code[span.open]))
    }

    fn cases(&self, switch: &BlockSpan) -> impl Iterator<Item = usize> {
        let own = self.inside[switch.open + 1..switch.close]
            .iter()
            .zip(switch.open + 1..)
            .filter(|(place, _)| place.is_some_and(|index| self.spans[index].open == switch.open));
        own.map(|(_, line)| line).filter(|&line| behind_case(self.code[line]).is_some())
    }

    fn target(&self, line: usize, jump: &Jump<'_>, labels: &HashMap<&str, usize>) -> usize {
        let end = self.code.len() - 1;
        let place = match jump {
            Jump::Break => {
                self.around(line, |open| is_loop(open) || is_switch(open)).map(|span| self.after(span.close))
            }
            Jump::Continue => self.around(line, is_loop).map(|span| {
                // The condition of `do` stands behind its block.
                if self.code[span.open].starts_with("do {") { span.close } else { span.open }
            }),
            Jump::Goto(label) => labels.get(label).copied(),
            Jump::Return => None,
        };
        place.unwrap_or(end).min(end)
    }

    /// The line behind the `switch` when `line` is the last one of an arm that only its `case` leads
    /// to: the arm goes with its `break;`. A label in the `switch` can lead to any of them.
    fn ends_arm(&self, line: usize, labels: &HashMap<&str, usize>) -> Option<usize> {
        let switch = self.switch_of(line)?;
        let behind = (line + 1..=switch.close).find(|&index| !self.code[index].is_empty())?;
        let last = behind == switch.close || behind_case(self.code[behind]).is_some();
        let inside = switch.open..switch.close;
        (last && !labels.values().any(|label| inside.contains(label))).then(|| self.after(switch.close))
    }
}

impl Flow {
    /// The lines from `first` on; the lines before it are no code.
    pub(super) fn new(control: &Control, spans: &[BlockSpan], first: usize) -> Self {
        let blocks = Blocks::new(control, spans);
        let count = blocks.code.len();
        let labels: HashMap<&str, usize> =
            (first..count).filter_map(|line| Some((control.label(line)?, line))).collect();
        let empty = || vec![Vec::new(); count];
        let mut flow = Self { next: empty(), without: empty(), needs: empty() };
        for line in first..count - 1 {
            flow.statement(&blocks, line, &labels);
        }
        for span in spans {
            flow.block(&blocks, span);
        }
        flow
    }

    fn statement(&mut self, blocks: &Blocks<'_>, line: usize, labels: &HashMap<&str, usize>) {
        let code = blocks.code[line];
        let (case, statement) = behind_case(code).map_or((false, code), |rest| (true, rest));
        let next = &mut self.next[line];
        if let Some(jump) = jump(statement) {
            next.push(blocks.target(line, &jump, labels));
            self.without[line].push(blocks.ends_arm(line, labels).unwrap_or_else(|| blocks.after(line)));
        } else {
            if let Some(jump) = split_single_line_if(statement).and_then(|(_, then)| jump(then)) {
                next.push(blocks.target(line, &jump, labels));
            }
            next.push(blocks.after(line));
        }
        if let Some(label) = statement.rsplit("goto ").next().and_then(|rest| rest.strip_suffix(';')) {
            self.needs[line].extend(labels.get(label.trim()));
        }
        let Some(span) = blocks.inside[line].map(|index| &blocks.spans[index]) else { return };
        self.needs[line].extend([span.open, span.close]);
        self.needs[line].extend(span.elses.iter().filter(|&&other| other < line).max());
        if is_switch(blocks.code[span.open]) {
            if case {
                // Without its label a value goes on behind the `switch`.
                self.without[line].push(blocks.after(span.close));
            } else {
                let case = blocks.cases(span).take_while(|&case| case < line).last();
                self.needs[line].extend(case);
                if let Some(case) =
                    case.filter(|_| jump(statement).is_some() && blocks.ends_arm(line, labels).is_some())
                {
                    self.needs[case].push(line);
                }
            }
        }
    }

    fn block(&mut self, blocks: &Blocks<'_>, span: &BlockSpan) {
        let (open, close) = (blocks.code[span.open], blocks.code[span.close]);
        self.needs[span.open].push(span.close);
        self.needs[span.close].push(span.open);
        let ways = span.elses.iter().map(|&other| blocks.enter(other)).chain([span.close]);
        for &other in &span.elses {
            // Nothing runs `} else {`, and only the condition above leads to `} else if (x) {`.
            self.next[other] = if blocks.enter(other) == other { vec![other + 1] } else { Vec::new() };
        }
        let conditions = std::iter::once(span.open).chain(span.elses.iter().copied());
        for (condition, no) in conditions.zip(ways).filter(|&(line, _)| blocks.code[line].contains("if ")) {
            self.next[condition].push(no);
        }
        if open.starts_with("if ") {
            // Its ways are set above.
        } else if is_switch(open) {
            let cases: Vec<usize> = blocks.cases(span).collect();
            for (&case, &behind) in cases.iter().zip(cases.iter().skip(1)) {
                // An arm that goes on into the next one takes it along, up to its `break;`.
                let last = blocks.code[case..behind].iter().rfind(|code| !code.is_empty()).copied().unwrap_or("");
                if jump(behind_case(last).unwrap_or(last)).is_none() {
                    self.needs[case].push(behind);
                }
            }
            let default = cases.iter().any(|&case| blocks.code[case].contains("default:"));
            self.next[span.open] = cases;
            if !default {
                self.next[span.open].push(span.close);
            }
        } else if is_loop(open) {
            let (from, cond) = if open.starts_with("do {") { (span.close, close) } else { (span.open, open) };
            self.next[span.close] = vec![span.open];
            // `while (1)` ends for the sake of the lines behind it.
            let ends = if cond.contains("while (1)") { &mut self.without } else { &mut self.next };
            ends[from].push(blocks.after(span.close));
        }
    }
}
