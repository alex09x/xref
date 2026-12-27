/*
 * XRef Code — Label and goto dependencies in slices
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The lines of a slice: those that decide whether a line of it runs, and those that set a value it
//! reads, along every way through the function, the ways through the loops included (#477).

use std::collections::{HashMap, HashSet};

use super::control::{Control, returned, without_value};
use super::copies::without_effect;
use super::depend::deciding;
use super::effects::{Effects, Stack, effects};
use super::flow::{Flow, behind_case};
use crate::slice_parse::{build_block_spans, decl_ident, extract_idents, strip_comment};

pub(super) struct Closed {
    /// The first line of the body.
    first: usize,
    /// The `return` lines whose value the slice does not explain.
    pub(super) without_result: HashSet<usize>,
    /// The objects on the stack that its calls get and that may go on behind the part it counts.
    pub(super) objects: Vec<String>,
}

/// What each line does with the variables that some line sets, by number.
struct Values<'l> {
    of_name: HashMap<&'l str, usize>,
    sets: Vec<Vec<usize>>,
    may_set: Vec<Vec<usize>>,
    reads: Vec<Vec<usize>>,
    count: usize,
}

impl<'l> Values<'l> {
    fn new(lines: &'l [Effects]) -> Self {
        let mut numbers: HashMap<&str, usize> = HashMap::new();
        for name in lines.iter().flat_map(|line| line.sets.iter().chain(&line.may_set)) {
            let number = numbers.len();
            numbers.entry(name).or_insert(number);
        }
        let of = |names: &[String]| {
            let mut found: Vec<usize> = names.iter().filter_map(|name| numbers.get(name.as_str()).copied()).collect();
            found.sort_unstable();
            found.dedup();
            found
        };
        Self {
            sets: lines.iter().map(|line| of(&line.sets)).collect(),
            may_set: lines.iter().map(|line| of(&line.may_set)).collect(),
            reads: lines.iter().map(|line| of(&line.reads)).collect(),
            count: numbers.len(),
            of_name: numbers,
        }
    }

    /// The numbers of the values that each of `lines` reads.
    fn numbers(&self, lines: &[Effects]) -> Vec<Vec<usize>> {
        let of =
            |line: &Effects| line.reads.iter().filter_map(|name| self.of_name.get(name.as_str()).copied()).collect();
        lines.iter().map(of).collect()
    }
}

/// The lines that set a value which `line` reads, on all ways to it. `seen` has the lines behind which
/// each value is looked for already.
fn sources(
    values: &Values<'_>,
    before: &[Vec<usize>],
    reads: &[usize],
    line: usize,
    seen: &mut [Vec<bool>],
) -> Vec<usize> {
    let mut found = Vec::new();
    for &value in reads {
        let seen = &mut seen[value];
        seen.resize(before.len(), false);
        let mut ways = vec![line];
        while let Some(at) = ways.pop() {
            for &from in &before[at] {
                if std::mem::replace(&mut seen[from], true) {
                    continue;
                }
                let sets = values.sets[from].contains(&value);
                if sets || values.may_set[from].contains(&value) {
                    found.push(from);
                }
                if !sets {
                    ways.push(from);
                }
            }
        }
    }
    found
}

impl Closed {
    /// Adds to `keep` all that its lines depend on.
    pub(super) fn new(control: &Control, signature: usize, keep: &mut [bool]) -> Self {
        let first = signature + 1;
        let code: Vec<&str> = (0..control.len()).map(|index| control.code(index)).collect();
        let spans = build_block_spans(&code, signature);
        let flow = Flow::new(control, &spans, first);
        let deciding = deciding(&flow);
        let stack = Stack::of(code[first..].iter().copied());
        let is_code = |index: usize| index >= first && index + 1 < code.len() && control.label(index).is_none();
        // A `return` that is no target only ends the run.
        let results: Vec<Effects> = (0..code.len())
            .map(|index| {
                let value = returned(code[index]).filter(|_| is_code(index) && !keep[index]);
                value.map(|value| effects(&code[index][value], &stack)).unwrap_or_default()
            })
            .collect();
        let mut lines: Vec<Effects> = (0..code.len())
            .map(|index| {
                if !is_code(index) {
                    return Effects::default();
                }
                let line = code[index];
                let ends =
                    returned(line).filter(|_| !keep[index]).map(|value| format!("{};", line[..value.start].trim_end()));
                let line = ends.as_deref().unwrap_or(line);
                effects(behind_case(line).unwrap_or(line), &stack)
            })
            .collect();
        let mut before = vec![Vec::new(); code.len()];
        for (line, next) in flow.next.iter().enumerate() {
            for &to in next {
                before[to].push(line);
            }
        }
        for line in without_effect(&code, &lines, &before).into_iter().filter(|&line| !keep[line]) {
            lines[line] = Effects::default();
        }
        let values = Values::new(&lines);
        let mut open: Vec<usize> = (first..code.len() - 1).filter(|&line| keep[line]).collect();
        // A brace or a label does nothing: when it runs does not matter, unless it is the target.
        let mut decided = keep.to_vec();
        for (line, code) in code.iter().enumerate() {
            decided[line] |= !["}", "} else {", "do {"].contains(code) && control.label(line).is_none();
        }
        let mut seen: Vec<Vec<bool>> = vec![Vec::new(); values.count];
        while let Some(line) = open.pop() {
            let found = sources(&values, &before, &values.reads[line], line, &mut seen);
            let deciding = deciding[line].iter().filter(|_| decided[line]);
            for &other in flow.needs[line].iter().chain(deciding).chain(&found) {
                if !std::mem::replace(&mut keep[other], true) {
                    open.push(other);
                }
            }
        }
        let numbers = values.numbers(&results);
        let half_known = (first..code.len() - 1).filter(|&line| {
            let mut seen = vec![Vec::new(); values.count];
            keep[line] && sources(&values, &before, &numbers[line], line, &mut seen).iter().any(|&from| !keep[from])
        });
        let without_result = half_known.collect();
        let objects = stack.bounds((first..code.len() - 1).filter(|&line| keep[line]).map(|line| code[line]));
        Self { first, without_result, objects }
    }

    /// Adds the declarations of the variables in `keep` and the comments right above its lines. Returns
    /// the lines that a slice has for a type only: nothing in it reads the value they give.
    pub(super) fn finish(&self, lines: &[&str], keep: &mut [bool]) -> Vec<usize> {
        let body = self.first..lines.len() - 1;
        let kept = body.clone().filter(|&line| keep[line]);
        let names = |line: usize| {
            let line =
                if self.without_result.contains(&line) { without_value(lines[line]) } else { lines[line].to_owned() };
            extract_idents(strip_comment(&line))
        };
        let used: HashSet<String> = kept.flat_map(names).collect();
        let mut types_only = Vec::new();
        let mut typed: HashSet<String> = HashSet::new();
        for line in body.clone() {
            let code = strip_comment(lines[line]);
            let Some(name) = decl_ident(code).filter(|name| used.contains(name)) else { continue };
            if !keep[line] && !typed.contains(&name) {
                let again =
                    |&other: &usize| keep[other] && decl_ident(strip_comment(lines[other])).as_ref() == Some(&name);
                if code.contains(" = ") && (line + 1..body.end).any(|other| again(&other)) {
                    continue;
                }
                keep[line] = true;
                types_only.push(line);
            }
            typed.insert(name);
        }
        for line in body {
            if keep[line] && !types_only.contains(&line) {
                let is_note = |line: &&str| line.trim_start().starts_with("/* ") && line.trim_end().ends_with("*/");
                let notes = lines[self.first..line].iter().rev().take_while(|line| is_note(line)).count();
                keep[line - notes..line].fill(true);
            }
        }
        types_only
    }
}
