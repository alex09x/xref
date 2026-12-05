/*
 * XRef — Rows of `errors`: the message template of every arm of a jump table
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! One row per jump-table index: the template the arm loads. A table without a range check is
//! read until its entries leave the function, so its last entries can point at shared code
//! entered by fall-through, which no `match` arm starts at; those are dropped from the end. A
//! table whose length a range check gave keeps every entry.

use std::collections::HashSet;
use std::ops::Range;

use iced_x86::{FlowControl, Instruction, Mnemonic};

use super::{Enum, Form, Row, template};
use crate::image::Image;
use crate::scan::decode;
use crate::tables::{Table, tables};

/// The function's instructions in address order.
pub fn listing(image: &Image, function: &Range<u64>) -> Vec<Instruction> {
    let mut listing = Vec::new();
    if let Some(code) = image.code(function) {
        decode(code, function.start, |instruction| listing.push(*instruction));
    }
    listing
}

/// A function decoded once: its listing, its jump tables with at least one arm (each once) and
/// every arm address of them, sorted.
pub struct Scan {
    pub function: Range<u64>,
    pub listing: Vec<Instruction>,
    pub tables: Vec<Table>,
    arms: Vec<u64>,
}

impl Scan {
    pub fn new(image: &Image, function: &Range<u64>) -> Self {
        let mut seen = HashSet::new();
        let tables: Vec<Table> =
            tables(image, function).into_iter().filter(|t| !t.arms.is_empty() && seen.insert(t.base)).collect();
        let mut arms: Vec<u64> = tables.iter().flat_map(|t| t.arms.iter().copied()).collect();
        arms.sort_unstable();
        arms.dedup();
        Self { function: function.clone(), listing: listing(image, function), tables, arms }
    }

    /// Where the arm at `arm` ends by layout: the next arm address of any table, or the function end.
    fn layout_end(&self, arm: u64) -> u64 {
        let next = self.arms.partition_point(|&a| a <= arm);
        self.arms.get(next).copied().unwrap_or(self.function.end).min(self.function.end)
    }

    /// Listing indices of the straight-line block the arm at `arm` runs: up to and including its
    /// first jump, return or trap, and never past the next arm.
    pub fn block(&self, arm: u64) -> Range<usize> {
        let end = self.layout_end(arm);
        let first = self.listing.partition_point(|i| i.ip() < arm);
        let limit = self.listing.partition_point(|i| i.ip() < end);
        let stop = self.listing[first..limit].iter().position(ends_block).map_or(limit, |k| first + k + 1);
        first..stop
    }

    /// Whether the instruction at `ip` runs in the block of the arm at `arm`.
    pub fn in_block(&self, arm: u64, ip: u64) -> bool {
        self.listing.get(self.block(arm)).is_some_and(|block| block.iter().any(|i| i.ip() == ip))
    }

    /// Whether an arm address can start a `match` arm: an instruction that the one before it does
    /// not run into.
    fn starts_block(&self, arm: u64) -> bool {
        let Ok(at) = self.listing.binary_search_by_key(&arm, Instruction::ip) else { return false };
        at.checked_sub(1).and_then(|k| self.listing.get(k)).is_none_or(ends_block)
    }

    /// The rows of the jump table at `base`.
    pub fn of_jump_table(&self, image: &Image, base: u64) -> Option<Enum> {
        let table = self.tables.iter().find(|t| t.base == base)?;
        let kept = if table.bounded {
            table.arms.len()
        } else {
            table.arms.len() - table.arms.iter().rev().take_while(|&&arm| !self.starts_block(arm)).count()
        };
        let rows = table.arms[..kept]
            .iter()
            .enumerate()
            .map(|(index, &arm)| {
                let found = template::of_arm(image, &self.listing, self.block(arm));
                Row {
                    index,
                    placeholders: found.as_ref().map_or(0, |(_, n)| *n),
                    template: found.map(|(text, _)| text),
                }
            })
            .collect();
        Some(Enum {
            function: self.function.clone(),
            table: base,
            form: Form::JumpTable,
            rows,
            dropped: table.arms.len() - kept,
        })
    }
}

/// An instruction the next one is not reached from by fall-through.
fn ends_block(i: &Instruction) -> bool {
    matches!(
        i.flow_control(),
        FlowControl::UnconditionalBranch | FlowControl::IndirectBranch | FlowControl::Return | FlowControl::Interrupt
    ) || i.mnemonic() == Mnemonic::Ud2
}

/// Every jump table and data table of `function`, read as enums.
pub fn all_in(image: &Image, function: &Range<u64>) -> Vec<Enum> {
    let scan = Scan::new(image, function);
    let mut out: Vec<Enum> = scan.tables.iter().filter_map(|t| scan.of_jump_table(image, t.base)).collect();
    out.extend(super::lookup::data_tables(image, function, &scan.listing));
    out
}
