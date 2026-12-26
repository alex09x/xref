/*
 * XRef — random control flow runs the same as blocks and as the structured listing
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The structured text as a program that runs: it reads the lines `crate::cfg::structure` prints and
//! gives the statements in the order they run in, with an answer for every condition.

use std::collections::HashMap;

use crate::cfg::{Block, Term};

/// One step of a program.
#[derive(Clone, Debug)]
pub enum Op {
    Stmt(String),
    /// Goes on when the condition holds, else to the second place.
    Unless(String, usize),
    Jump(usize),
    /// By the value of the expression; the last place for any other value.
    Switch(String, HashMap<u64, usize>, usize),
    End(String),
}

/// A program while it is put together: places are numbers that get an address later.
#[derive(Default)]
struct Code {
    ops: Vec<Op>,
    places: Vec<Option<usize>>,
}

impl Code {
    fn place(&mut self) -> usize {
        self.places.push(None);
        self.places.len() - 1
    }

    fn here(&mut self, place: usize) {
        self.places[place] = Some(self.ops.len());
    }

    fn finish(self) -> Result<Vec<Op>, String> {
        let at = |place: usize| self.places[place].ok_or_else(|| format!("no place {place}"));
        self.ops
            .into_iter()
            .map(|op| {
                Ok(match op {
                    Op::Unless(cond, to) => Op::Unless(cond, at(to)?),
                    Op::Jump(to) => Op::Jump(at(to)?),
                    Op::Switch(value, arms, other) => {
                        let arms = arms.into_iter().map(|(k, to)| Ok((k, at(to)?))).collect::<Result<_, String>>()?;
                        Op::Switch(value, arms, at(other)?)
                    }
                    op => op,
                })
            })
            .collect()
    }
}

pub fn mix(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// The answers to the conditions: the nth question about one variable gets the same answer in
/// every program run with the same seed.
struct Answers {
    seed: u64,
    asked: HashMap<String, u64>,
    flags: HashMap<String, u64>,
}

impl Answers {
    fn value(&mut self, name: &str) -> u64 {
        if let Some(&value) = self.flags.get(name) {
            return value;
        }
        let count = self.asked.entry(name.to_owned()).or_default();
        *count += 1;
        let name = name.bytes().fold(7_u64, |hash, byte| mix(hash ^ u64::from(byte)));
        mix(self.seed ^ name ^ (*count << 40))
    }

    /// `a != 0`, `a == 0`, `flag`, `!x`, `(x)`, `x && y`, `x || y`, `1`.
    fn holds(&mut self, cond: &str) -> bool {
        let cond = cond.trim();
        for (op, stop) in [(" || ", true), (" && ", false)] {
            if let Some((left, right)) = split(cond, op) {
                return if self.holds(left) == stop { stop } else { self.holds(right) };
            }
        }
        if let Some(rest) = cond.strip_prefix('!') {
            return !self.holds(rest);
        }
        if let Some(inner) = cond.strip_prefix('(').and_then(|rest| rest.strip_suffix(')')) {
            return self.holds(inner);
        }
        if let Some(name) = cond.strip_suffix(" != 0") {
            return self.value(name) & 1 != 0;
        }
        if let Some(name) = cond.strip_suffix(" == 0") {
            return self.value(name) & 1 == 0;
        }
        cond == "1" || self.flags.get(cond).is_some_and(|&value| value != 0)
    }
}

/// `cond` at the first `op` outside parentheses.
fn split<'c>(cond: &'c str, op: &str) -> Option<(&'c str, &'c str)> {
    let mut depth = 0;
    for (at, byte) in cond.bytes().enumerate() {
        match byte {
            b'(' => depth += 1,
            b')' => depth -= 1,
            _ if depth == 0 && cond[at..].starts_with(op) => return Some((&cond[..at], &cond[at + op.len()..])),
            _ => {}
        }
    }
    None
}

const STEPS: usize = 400;

/// The statements `ops` runs, at most `STEPS` steps of it, and whether it ended.
pub fn run(ops: &[Op], seed: u64) -> (Vec<String>, bool) {
    let mut answers = Answers { seed, asked: HashMap::new(), flags: HashMap::new() };
    let mut trace = Vec::new();
    let mut at = 0;
    for _ in 0..STEPS * 8 {
        if trace.len() >= STEPS {
            break;
        }
        match ops.get(at) {
            None => return (trace, true),
            Some(Op::Stmt(text)) => {
                at += 1;
                let assigned = text.trim_end_matches(';').trim_start_matches("u8 ").split_once(" = ");
                match assigned {
                    Some((name, value)) if name.starts_with("skip_") => {
                        answers.flags.insert(name.to_owned(), value.parse().unwrap_or(0));
                    }
                    Some((name @ "sw_idx", value)) => {
                        let value = answers.value(value);
                        answers.flags.insert(name.to_owned(), value);
                    }
                    _ => trace.push(text.clone()),
                }
            }
            Some(Op::Unless(cond, other)) => at = if answers.holds(cond) { at + 1 } else { *other },
            Some(Op::Jump(to)) => at = *to,
            Some(Op::Switch(value, arms, other)) => {
                let value = answers.value(value) % (arms.len() as u64).max(1);
                at = arms.get(&value).copied().unwrap_or(*other);
            }
            Some(Op::End(text)) => {
                trace.push(text.clone());
                return (trace, true);
            }
        }
    }
    (trace, false)
}

/// Where `break;` and `continue;` go.
#[derive(Clone, Copy, Default)]
struct Loops {
    out: Option<usize>,
    next: Option<usize>,
}

struct Text<'t> {
    lines: &'t [String],
    code: Code,
    labels: HashMap<String, usize>,
}

impl Text<'_> {
    fn label(&mut self, name: &str) -> usize {
        if let Some(&place) = self.labels.get(name) {
            return place;
        }
        let place = self.code.place();
        self.labels.insert(name.to_owned(), place);
        place
    }

    /// One statement without a block of its own.
    fn simple(&mut self, text: &str, loops: Loops) -> Result<(), String> {
        let jump = |place: Option<usize>| place.map(Op::Jump).ok_or_else(|| format!("`{text}` outside a loop"));
        let op = match text {
            "break;" => jump(loops.out)?,
            "continue;" => jump(loops.next)?,
            _ => match text.strip_prefix("goto ").and_then(|rest| rest.strip_suffix(';')) {
                Some(label) => Op::Jump(self.label(label)),
                None if text.starts_with("return") => Op::End(text.to_owned()),
                None => Op::Stmt(text.to_owned()),
            },
        };
        self.code.ops.push(op);
        Ok(())
    }

    /// The lines from `at` to the one closing the block, which is returned.
    fn block(&mut self, mut at: usize, loops: Loops) -> Result<usize, String> {
        while let Some(line) = self.lines.get(at) {
            let text = line.trim();
            if text.starts_with('}') {
                return Ok(at);
            }
            at = self.statement(at, text, loops)?;
        }
        Ok(at)
    }

    fn statement(&mut self, at: usize, text: &str, loops: Loops) -> Result<usize, String> {
        if let Some(name) = text.strip_suffix(':').filter(|name| name.starts_with("L_")) {
            let place = self.label(name);
            self.code.here(place);
            return Ok(at + 1);
        }
        if let Some(cond) = text.strip_prefix("if (").and_then(|rest| rest.strip_suffix(") {")) {
            let (other, end) = (self.code.place(), self.code.place());
            self.code.ops.push(Op::Unless(cond.to_owned(), other));
            let mut close = self.block(at + 1, loops)?;
            self.code.ops.push(Op::Jump(end));
            self.code.here(other);
            if self.lines.get(close).is_some_and(|line| line.trim() == "} else {") {
                close = self.block(close + 1, loops)?;
            }
            self.code.here(end);
            return self.closed(close);
        }
        if let Some((cond, then)) = text.strip_prefix("if (").and_then(|rest| rest.rsplit_once(") ")) {
            let other = self.code.place();
            self.code.ops.push(Op::Unless(cond.to_owned(), other));
            self.simple(then, loops)?;
            self.code.here(other);
            return Ok(at + 1);
        }
        if let Some(cond) = text.strip_prefix("while (").and_then(|rest| rest.strip_suffix(") {")) {
            let (head, end) = (self.code.place(), self.code.place());
            self.code.here(head);
            self.code.ops.push(Op::Unless(cond.to_owned(), end));
            let close = self.block(at + 1, Loops { out: Some(end), next: Some(head) })?;
            self.code.ops.push(Op::Jump(head));
            self.code.here(end);
            return self.closed(close);
        }
        if text == "try {" {
            // Nothing throws here: the statement is its try block.
            let close = self.block(at + 1, loops)?;
            return self.closed(close);
        }
        if text == "do {" {
            let (head, again, end) = (self.code.place(), self.code.place(), self.code.place());
            self.code.here(head);
            let close = self.block(at + 1, Loops { out: Some(end), next: Some(again) })?;
            let last = self.lines.get(close).map(|line| line.trim()).unwrap_or_default();
            let cond = last.strip_prefix("} while (").and_then(|rest| rest.strip_suffix(");")).ok_or("no do end")?;
            self.code.here(again);
            self.code.ops.push(Op::Unless(cond.to_owned(), end));
            self.code.ops.push(Op::Jump(head));
            self.code.here(end);
            return Ok(close + 1);
        }
        if let Some((value, _)) = text.strip_prefix("switch (").and_then(|rest| rest.split_once(") {")) {
            return self.switch(at, value, loops);
        }
        self.simple(text, loops)?;
        Ok(at + 1)
    }

    fn closed(&self, at: usize) -> Result<usize, String> {
        if self.lines.get(at).is_some_and(|line| line.trim() == "}") { Ok(at + 1) } else { Err(format!("line {at}")) }
    }

    fn switch(&mut self, at: usize, value: &str, loops: Loops) -> Result<usize, String> {
        let end = self.code.place();
        let head = self.code.ops.len();
        self.code.ops.push(Op::Jump(end));
        let inner = Loops { out: Some(end), ..loops };
        let mut arms = HashMap::new();
        let mut line = at + 1;
        loop {
            let text = self.lines.get(line).ok_or("no switch end")?.trim().to_owned();
            if text == "}" {
                break;
            }
            let Some(mut rest) = text.strip_prefix("case ") else {
                line = self.statement(line, &text, inner)?;
                continue;
            };
            let place = self.code.place();
            self.code.here(place);
            loop {
                let (number, after) = rest.split_once(" (").ok_or("case")?;
                arms.insert(number.parse::<u64>().map_err(|error| error.to_string())?, place);
                rest = after.split_once("):").ok_or("case")?.1.trim_start();
                let Some(next) = rest.strip_prefix("case ") else { break };
                rest = next;
            }
            if !rest.is_empty() {
                self.simple(rest, inner)?;
            }
            line += 1;
        }
        self.code.here(end);
        self.code.ops[head] = Op::Switch(value.to_owned(), arms, end);
        Ok(line + 1)
    }
}

/// The blocks as a program: the text of each behind its label, with the end of the block as jumps.
pub fn from_blocks(blocks: &[Block]) -> Result<Vec<Op>, String> {
    let mut lines = Vec::new();
    for block in blocks {
        lines.push(format!("L_{:x}:", block.start));
        lines.extend(block.stmts.iter().cloned());
        match &block.term {
            Term::Fall => {}
            Term::Jump(target) => lines.push(format!("goto L_{target:x};")),
            Term::Cond { cond, target, .. } => lines.push(format!("if ({cond}) goto L_{target:x};")),
            Term::Switch { idx, arms, .. } => {
                lines.push(format!("switch ({idx}) {{"));
                lines.extend((0..).zip(arms).map(|(k, arm)| format!("case {k} ({k:#x}): goto L_{arm:x};")));
                lines.push("}".to_owned());
            }
            Term::Return(text) => lines.push(text.clone()),
        }
    }
    from_text(&lines)
}

/// The structured text as a program.
pub fn from_text(lines: &[String]) -> Result<Vec<Op>, String> {
    let mut text = Text { lines, code: Code::default(), labels: HashMap::new() };
    let end = text.block(0, Loops::default())?;
    if end != lines.len() {
        return Err(format!("a stray `}}` at line {end}"));
    }
    text.code.finish()
}
