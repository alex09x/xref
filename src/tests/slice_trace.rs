/*
 * XRef Code — Label and goto dependencies in slices
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A slice does the same to its target as the whole function: the target runs as often and with the
//! same arguments. Random programs with values run whole and as a slice.

use std::collections::HashMap;
use std::fmt::Write as _;

use super::structure_trace::program::{Op, from_text, mix};
use crate::slice::slice_rendered_c;

/// An object at `slot_20` ends before `slot_38`.
const SLOTS: [&str; 3] = ["slot_20", "slot_28", "slot_38"];

struct Random(u64);

impl Random {
    fn below(&mut self, limit: u64) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        mix(self.0) % limit
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[usize::try_from(self.below(from.len() as u64)).unwrap_or(0)]
    }

    fn value(&mut self) -> String {
        match self.below(9) {
            0..=5 => format!("v_{}", self.below(6)),
            6 => format!("arg_{}", self.below(2)),
            7 => self.pick(&SLOTS).to_owned(),
            _ => self.below(4).to_string(),
        }
    }

    fn cond(&mut self) -> String {
        let (a, b) = (self.value(), self.value());
        match self.below(4) {
            0 => format!("{a} == {}", self.below(4)),
            1 => format!("{a} < {b}"),
            2 => format!("{a} != {b}"),
            _ => format!("fn_{}({a}) != 0", self.below(3)),
        }
    }
}

/// Where a generated line stands.
#[derive(Clone, Copy)]
struct Place {
    depth: usize,
    in_loop: bool,
    in_switch: bool,
}

struct Writer {
    random: Random,
    lines: Vec<String>,
    labels: u64,
}

impl Writer {
    fn line(&mut self, place: Place, text: &str) {
        self.lines.push(format!("{}{text}", "  ".repeat(place.depth)));
    }

    fn plain(&mut self) -> String {
        let (name, a, b) = (self.random.below(6), self.random.value(), self.random.value());
        let slot = self.random.pick(&SLOTS);
        match self.random.below(11) {
            0..=2 => format!("v_{name} = ({a} + {b});"),
            3 => format!("u64 v_{name} = {a};"),
            4 => format!("v_{name} = fn_{}({a}, {b});", self.random.below(3)),
            5 => format!("{slot} = {a};"),
            6 => format!("fn_7(&{slot}, {a});"),
            7 => format!("v_{name} = fn_8(ptr_9, {a});"),
            8 => format!("skip_{} = {};", self.random.below(2), self.random.below(2)),
            9 if self.random.below(2) == 0 => {
                // A register goes to the stack and comes back.
                let (v, s) = (format!("v_{}", self.random.below(2)), self.random.pick(&SLOTS));
                if self.random.below(2) == 0 { format!("{s} = {v};") } else { format!("{v} = {s};") }
            }
            _ => format!("target({a}, {b});"),
        }
    }

    fn jump(&mut self, place: Place) -> String {
        match self.random.below(5) {
            0 | 1 if place.in_loop || place.in_switch => "break;".to_owned(),
            2 if place.in_loop => "continue;".to_owned(),
            3 if self.labels > 0 => format!("goto L_{};", self.random.below(self.labels)),
            4 => format!("return {};", self.random.value()),
            _ => self.plain(),
        }
    }

    fn block(&mut self, place: Place, most: u64) {
        for _ in 0..=self.random.below(most) {
            self.statement(place);
        }
    }

    fn statement(&mut self, place: Place) {
        let inner = Place { depth: place.depth + 1, ..place };
        let looped = Place { in_loop: true, in_switch: false, ..inner };
        let kind = self.random.below(if place.depth > 4 { 9 } else { 17 });
        let cond = self.random.cond();
        match kind {
            0..=6 => {
                let text = self.plain();
                self.line(place, &text);
            }
            7 => {
                let text = self.jump(place);
                self.line(place, &format!("if ({cond}) {text}"));
            }
            8 => {
                let text = self.jump(place);
                self.line(place, &text);
            }
            9..=11 => {
                self.line(place, &format!("if ({cond}) {{"));
                self.block(inner, 3);
                if kind == 9 {
                    self.line(place, "} else {");
                    self.block(inner, 3);
                }
                self.line(place, "}");
            }
            12 | 13 => {
                self.line(place, &if kind == 12 { format!("while ({cond}) {{") } else { "while (1) {".to_owned() });
                self.block(looped, 5);
                self.line(place, "}");
            }
            14 | 15 => {
                self.line(place, "do {");
                self.block(looped, 5);
                self.line(place, &format!("}} while ({cond});"));
            }
            _ => {
                let value = self.random.value();
                self.line(place, &format!("switch ({value}) {{"));
                for arm in 0..=self.random.below(4) {
                    let label = format!("  case {arm} ({arm:#x}):");
                    if self.random.below(4) == 0 {
                        let text = self.jump(Place { in_switch: true, ..inner });
                        self.line(place, &format!("{label} {text}"));
                        continue;
                    }
                    self.line(place, &label);
                    let body = Place { depth: inner.depth + 1, in_switch: true, ..inner };
                    self.block(body, 3);
                    if self.random.below(4) != 0 {
                        self.line(body, "break;");
                    }
                }
                self.line(place, "}");
            }
        }
    }

    fn program(seed: u64) -> Vec<String> {
        let mut writer = Self { random: Random(mix(seed)), lines: Vec::new(), labels: 0 };
        writer.labels = writer.random.pick(&[0, 0, 0, 2]);
        let top = Place { depth: 1, in_loop: false, in_switch: false };
        writer.line(top, "ptr_9 = &slot_38;");
        writer.block(top, 9);
        for label in 0..writer.labels {
            let at = 1 + writer.random.below(writer.lines.len() as u64);
            writer.lines.insert(usize::try_from(at).unwrap_or(1), format!("L_{label}:"));
        }
        writer.line(top, "return v_1;");
        writer.lines
    }
}

/// Runs a program: the arguments of each call of the target, and whether it came to its end.
struct Machine {
    values: HashMap<String, u64>,
    calls: Vec<(u64, u64)>,
}

fn name_hash(name: &str) -> u64 {
    name.bytes().fold(7, |hash, byte| mix(hash ^ u64::from(byte)))
}

impl Machine {
    fn value(&self, text: &str) -> u64 {
        let text = text.trim();
        if let Some((a, b)) = text.strip_prefix('(').and_then(|rest| rest.strip_suffix(')')?.split_once(" + ")) {
            return self.value(a).wrapping_add(self.value(b)) % 5;
        }
        // An unset variable has a value of its own: a line that is missing shows.
        text.parse().unwrap_or_else(|_| self.values.get(text).copied().unwrap_or_else(|| name_hash(text) % 5))
    }

    /// The result of `name(a, b)`.
    fn call(&mut self, text: &str) -> u64 {
        let Some((name, args)) = text.trim_end_matches(')').split_once('(') else { return self.value(text) };
        let args: Vec<&str> = args.split(", ").collect();
        if name == "target" {
            self.calls.push((self.value(args[0]), self.value(args[1])));
            return 0;
        }
        let object: &[&str] = match args[0] {
            "&slot_20" => &["slot_20", "slot_28"],
            "&slot_28" => &["slot_28", "slot_38"],
            "&slot_38" | "ptr_9" => &["slot_38"],
            _ => &[],
        };
        let mut result = name_hash(name);
        for text in object.iter().chain(args.iter().filter(|text| !text.starts_with(['&', 'p']))) {
            result = mix(result ^ self.value(text));
        }
        for (at, slot) in object.iter().enumerate() {
            // Some calls leave a part of the object alone.
            if result >> at & 2 != 0 {
                self.values.insert((*slot).to_owned(), mix(result ^ at as u64) % 5);
            }
        }
        result % 5
    }

    fn holds(&mut self, cond: &str) -> bool {
        for (op, is) in [(" == ", u64::eq as fn(&u64, &u64) -> bool), (" != ", u64::ne), (" < ", u64::lt)] {
            if let Some((a, b)) = cond.split_once(op) {
                return is(&self.call(a), &self.value(b));
            }
        }
        cond == "1"
    }

    fn run(ops: &[Op], input: u64, steps: usize) -> (Vec<(u64, u64)>, bool) {
        let mut machine = Self { values: HashMap::new(), calls: Vec::new() };
        for (name, value) in [("arg_0", input % 5), ("arg_1", mix(input) % 5)] {
            machine.values.insert(name.to_owned(), value);
        }
        let mut at = 0;
        for _ in 0..steps {
            match ops.get(at) {
                None | Some(Op::End(_)) => return (machine.calls, true),
                Some(Op::Stmt(text)) => {
                    let text = text.trim_end_matches(';').trim_start_matches("u64 ");
                    match text.split_once(" = ") {
                        Some((name, value)) if !value.starts_with('&') => {
                            let value = if value.starts_with('(') { machine.value(value) } else { machine.call(value) };
                            machine.values.insert(name.to_owned(), value);
                        }
                        Some(_) => {}
                        None => {
                            machine.call(text);
                        }
                    }
                    at += 1;
                }
                Some(Op::Unless(cond, other)) => at = if machine.holds(cond) { at + 1 } else { *other },
                Some(Op::Jump(to)) => at = *to,
                Some(Op::Switch(value, arms, other)) => {
                    at = arms.get(&machine.value(value)).copied().unwrap_or(*other);
                }
            }
        }
        (machine.calls, false)
    }
}

fn slice(lines: &[String]) -> Result<Vec<String>, String> {
    let text = format!("u64 demo(u64 arg_0, u64 arg_1) {{\n{}\n}}\n", lines.join("\n"));
    let mut out = Vec::new();
    slice_rendered_c(&(0x1000..0x1100), "target(", &["target(".to_owned()], &text, &mut out)
        .map_err(|error| error.to_string())?;
    let text = String::from_utf8(out).map_err(|error| error.to_string())?;
    let body: Vec<String> = text.lines().skip(2).map(|line| line.replace(": ;", ":")).collect();
    Ok(body[..body.len() - 1].to_vec())
}

/// What differs between the program and its slice, if anything does.
fn difference(lines: &[String], cut: &[String]) -> Option<String> {
    let (whole, part) = match (from_text(lines), from_text(cut)) {
        (Ok(whole), Ok(part)) => (whole, part),
        (whole, part) => return whole.err().or_else(|| part.err()),
    };
    (0..12).find_map(|input| {
        let ((expected, ended), (got, _)) = (Machine::run(&whole, input, 600), Machine::run(&part, input, 6000));
        // A program that is stopped has the calls so far: the slice comes to them sooner.
        let same = if ended { expected == got } else { got.starts_with(&expected) };
        (!same).then(|| format!("input {input}:\n{expected:?}\n{got:?}"))
    })
}

#[test]
fn a_slice_calls_its_target_as_the_whole_function_does() {
    let programs: u64 = std::env::var("XREF_TRACE_PROGRAMS").ok().and_then(|n| n.parse().ok()).unwrap_or(1500);
    let first: u64 = std::env::var("XREF_TRACE_FIRST").ok().and_then(|n| n.parse().ok()).unwrap_or(0);
    let (mut wrong, mut report, mut all, mut kept) = (0, String::new(), 0, 0);
    for seed in first..first + programs {
        let lines = Writer::program(seed);
        if !lines.iter().any(|line| line.contains("target(")) {
            continue;
        }
        let cut = slice(&lines).unwrap_or_default();
        (all, kept) = (all + lines.len(), kept + cut.len());
        if let Some(error) = difference(&lines, &cut) {
            wrong += 1;
            if report.is_empty() || lines.len() < report.lines().count() / 2 {
                report = format!("seed {seed}: {error}\n{}\n--- slice\n{}", lines.join("\n"), cut.join("\n"));
            }
        }
    }
    let _ = write!(report, "\n{wrong} of {programs} programs; {kept} of {all} lines");
    assert!(wrong == 0, "{report}");
    // The slices leave lines out.
    assert!(kept * 10 < all * 9, "{report}");
}
