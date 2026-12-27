/*
 * XRef — whether a store of a static constructor runs on every way through it (#506)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A field a static constructor stores one constant into holds that constant only when the store
//! runs before every `ret`. A store in an `if`, behind an early `return` or after code in a `try`
//! whose `catch` goes on leaves the field at its default on some way (#506). A way that throws out
//! of the constructor does not count: the type then never initializes.

use std::collections::HashMap;

use super::Analysis;
use crate::dotnet::il::{Clause, Handler, Instruction, Operand};

impl Analysis<'_> {
    /// Whether the instruction at IL offset `offset` of `MethodDef` row `row` runs on every way
    /// through it to a `ret`.
    pub(super) fn always(&self, row: u32, offset: u32) -> bool {
        let code = self.code(row);
        let Some(at) = code.iter().position(|instruction| instruction.offset == offset) else { return false };
        let clauses = self
            .assembly
            .methods
            .get(row.wrapping_sub(1) as usize)
            .and_then(|method| method.body.as_ref())
            .map_or(&[][..], |(_, body)| body.clauses.as_slice());
        on_every_way(code, clauses, at)
    }
}

/// Whether instruction `at` of `code` runs on every way from its entry to a `ret`.
pub fn on_every_way(code: &[Instruction], clauses: &[Clause], at: usize) -> bool {
    let index: HashMap<u32, usize> = code.iter().enumerate().map(|(i, instruction)| (instruction.offset, i)).collect();
    let mut seen = vec![false; code.len()];
    let mut work = vec![0_usize];
    while let Some(i) = work.pop() {
        if i == at || i >= code.len() || seen[i] {
            continue;
        }
        seen[i] = true;
        let instruction = &code[i];
        // Anything in a protected range may throw into its handler, which can go on to a `ret`.
        for clause in clauses.iter().filter(|clause| clause.try_range.contains(&instruction.offset)) {
            if let Handler::Filter(filter) = clause.handler {
                work.extend(index.get(&filter));
            }
            work.extend(index.get(&clause.handler_range.start));
        }
        match instruction.name {
            "ret" => return false,
            "throw" | "rethrow" | "endfinally" | "endfilter" | "jmp" => continue,
            _ => {}
        }
        match &instruction.operand {
            Operand::Target(target) => work.extend(index.get(target)),
            Operand::Targets(targets) => work.extend(targets.iter().filter_map(|target| index.get(target))),
            _ => {}
        }
        if !matches!(instruction.name, "br" | "br.s" | "leave" | "leave.s") {
            work.push(i + 1);
        }
    }
    true
}
