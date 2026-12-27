/*
 * XRef — the values left on the IL stack where basic blocks join (#370, #447)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A value on the stack at a join gets one temporary that every edge assigns, unless every edge
//! hands over the same plain name. An edge assigns them from the bottom of the stack up, as IL
//! computed them: a value never reads the temporary of a slot below it that changed, because the
//! code had to pop the value first to change that slot.

use std::collections::BTreeMap;

use super::flow::Flow;
use super::idioms::is_temp;
use super::order::Value;
use super::{Lifter, is_simple};

/// The value every edge into a join hands over in one slot, when it is the same plain name.
pub(super) fn unchanged(values: BTreeMap<String, Value>) -> Option<Value> {
    let single = values.len() == 1;
    // A temporary of the first pass has another number in the second.
    values.into_values().next().filter(|value| single && is_simple(&value.text) && !is_temp(&value.text))
}

impl Lifter<'_> {
    /// The stack at the start of the block at `offset`. When only later code jumps there with values
    /// on the stack, the first pass has seen how many.
    pub(super) fn entered_with(&mut self, offset: u32) -> Vec<Value> {
        if !self.entry.contains_key(&offset)
            && let Some(same) = self.same.get(&offset).cloned()
        {
            let slots = same.into_iter().map(|slot| slot.unwrap_or_else(|| self.temp().into())).collect();
            self.entry.insert(offset, slots);
        }
        self.entry.get(&offset).cloned().unwrap_or_default()
    }

    /// Hand the values on the stack to the block at `target`: as they are when this block is
    /// the only one falling into it, else in the temporaries every edge into it assigns.
    pub(super) fn hand_over(&mut self, flow: &Flow<'_>, target: u32, fall: bool) {
        if self.stack.is_empty() {
            return;
        }
        if fall && flow.preds.get(&target) == Some(&1) && !self.entry.contains_key(&target) {
            let values = std::mem::take(&mut self.stack);
            self.entry.insert(target, values);
            return;
        }
        self.settle_stack(0);
        let seen = self.seen.entry(target).or_default();
        seen.resize_with(seen.len().max(self.stack.len()), BTreeMap::new);
        for (slot, value) in self.stack.iter().enumerate() {
            seen[slot].entry(value.text.clone()).or_insert_with(|| value.clone());
        }
        let same = self.same.get(&target).cloned().unwrap_or_default();
        let slots = if let Some(slots) = self.entry.get(&target) {
            slots.clone()
        } else {
            let slots: Vec<Value> = (0..self.stack.len())
                .map(|slot| same.get(slot).cloned().flatten().unwrap_or_else(|| self.temp().into()))
                .collect();
            self.entry.insert(target, slots.clone());
            slots
        };
        for (name, value) in slots.iter().zip(&self.stack) {
            if is_temp(&name.text) && self.is_real(value) {
                self.temp_types.insert(name.text.clone(), "double".to_owned());
            }
        }
        for (slot, (name, value)) in slots.iter().zip(&mut self.stack).enumerate() {
            if name.text != value.text && same.get(slot).is_none_or(Option::is_none) {
                self.out.push(format!("{} = {};", name.text, value.text));
            }
            // What stays on this side of the edge: a plain value as it is, else its temporary.
            if !is_simple(&value.text) {
                value.clone_from(name);
            }
        }
        self.stack.truncate(slots.len());
    }
}
