/*
 * XRef — what the code in front of a jump leaves for a jump table
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The tables are read in the order of the addresses, and the code runs in another one: an arm starts with the
//! registers of the jump through its table, and the head of a loop with those of the loop's end.

use std::collections::{HashMap, HashSet};

use iced_x86::{FlowControl, Instruction, InstructionInfoFactory, OpAccess, OpKind, Register, UsedRegister};

use super::by_address::{ByAddress, Entries};
use super::by_distance::{self, ByDistance, Loaded};
use super::checks::Checks;
use super::{Table, is_kept_by_calls};

/// What the reader of a listing knows: the addresses of tables, the entries by address and by distance, the checks.
type Known<'r, 'a> = (&'r mut ByDistance, &'r mut ByAddress<'a>, &'r mut Loaded, &'r mut Checks);

/// The addresses in the registers at the jumps to a place.
type Addresses = HashMap<u64, HashMap<Register, u64>>;

/// What one round over a listing finds.
#[derive(Default)]
pub struct Seen {
    pub tables: Vec<Table>,
    /// The addresses at the jumps back: a round knows them behind the place that they go to.
    pub back: Addresses,
    /// The loads of the entries that registers still have there.
    pub left: Addresses,
}

/// Follows the jumps of a listing forward, and the loops.
pub struct Ways<'l> {
    listing: &'l [Instruction],
    /// What was found before: the arms of the tables are places that the code jumps to.
    seen: &'l Seen,
    /// What is loaded in front of a jump forward, for the code there: a loop can start in its middle.
    ahead: HashMap<u64, Vec<(Loaded, Entries)>>,
    /// The registers that the code since the last such jump has changed: it goes on to the same place.
    changed: HashSet<Register>,
    /// The addresses at the jumps forward to a place, and at those back.
    addresses: Addresses,
    back: Addresses,
    left: Addresses,
    /// The masks that all jumps forward to a place agree on.
    masks: HashMap<u64, HashMap<Register, u64>>,
    /// Whether the code goes on to the next instruction. What stands behind a jump, up to the next place that another one
    /// leads to, does not run: padding.
    goes_on: bool,
    /// The loops: the place where each starts and the last jump back to it.
    loops: HashMap<u64, usize>,
    factory: InstructionInfoFactory,
}

impl<'l> Ways<'l> {
    pub fn new(listing: &'l [Instruction], seen: &'l Seen) -> Self {
        let back = |(at, ins): (usize, &Instruction)| {
            crate::scan::branch_target(ins).filter(|&target| target <= ins.ip()).map(|target| (target, at))
        };
        Self {
            listing,
            seen,
            ahead: HashMap::new(),
            changed: HashSet::new(),
            addresses: HashMap::new(),
            back: HashMap::new(),
            left: HashMap::new(),
            masks: HashMap::new(),
            goes_on: true,
            loops: listing.iter().enumerate().filter_map(back).collect(),
            factory: InstructionInfoFactory::new(),
        }
    }

    /// What this round has found with the `tables`.
    pub fn seen(self, tables: Vec<Table>) -> Seen {
        Seen { tables, back: self.back, left: self.left }
    }

    /// Whether the code between the instructions `first` and `last` gives `register` another value.
    fn changes(&mut self, (first, last): (usize, usize), register: Register) -> bool {
        self.listing[first..=last].iter().any(|ins| {
            let calls = matches!(ins.flow_control(), FlowControl::Call | FlowControl::IndirectCall);
            let writes = |used: &UsedRegister| {
                used.register().full_register() == register
                    && !matches!(used.access(), OpAccess::None | OpAccess::Read | OpAccess::CondRead)
            };
            calls && !is_kept_by_calls(register) || self.factory.info(ins).used_registers().iter().any(writes)
        })
    }

    /// Comes to the instruction `at` with what the jumps to it know, and leaves the same for where it jumps to. `loads`
    /// has the address of each dispatch.
    pub fn enter(
        &mut self,
        at: usize,
        (by_distance, by_address, loaded, checks): Known<'_, '_>,
        loads: &dyn Fn(usize) -> Option<u64>,
    ) {
        let instruction = &self.listing[at];
        let ip = instruction.ip();
        let reached = self.addresses.contains_key(&ip) || self.seen.back.contains_key(&ip);
        let back = self.seen.back.get(&instruction.ip()).filter(|_| !self.goes_on);
        if let Some(addresses) = back {
            by_distance.enter(addresses.clone(), false);
        }
        let left = self.seen.left.get(&instruction.ip()).filter(|_| !self.goes_on);
        loaded.left.extend(left.into_iter().flatten());
        if let Some(addresses) = self.addresses.remove(&instruction.ip()) {
            by_distance.enter(addresses, self.goes_on);
        }
        if let Some(masks) = self.masks.remove(&instruction.ip()) {
            checks.join(masks, self.goes_on);
        }
        if let Some(&last) = self.loops.get(&instruction.ip()) {
            checks.enter_loop(&mut |register| self.changes((at, last), register));
        }
        let flow = instruction.flow_control();
        self.goes_on = (self.goes_on || reached)
            && matches!(
                flow,
                FlowControl::Next | FlowControl::ConditionalBranch | FlowControl::Call | FlowControl::IndirectCall
            );
        for (entries, addresses) in self.ahead.remove(&instruction.ip()).into_iter().flatten() {
            loaded.enter(&entries, &self.changed);
            by_address.enter(addresses, &self.changed);
        }
        let jumps = matches!(flow, FlowControl::UnconditionalBranch | FlowControl::IndirectBranch);
        if jumps || flow == FlowControl::Return {
            self.changed.clear();
        } else if instruction.op0_kind() == OpKind::Register && !by_distance::reads_only(instruction) {
            self.changed.insert(instruction.op0_register().full_register());
        }
        let through = self.seen.tables.iter().filter(|table| table.jump == Some(instruction.ip()));
        let targets = through.flat_map(|table| &table.arms).copied().chain(crate::scan::branch_target(instruction));
        for target in targets {
            let ahead = target > instruction.ip();
            let known = if ahead { &mut self.addresses } else { &mut self.back }.entry(target).or_default();
            for (register, address) in by_distance.addresses() {
                known.entry(register).or_insert(address);
            }
            if !ahead {
                self.left.entry(target).or_default().extend(loaded.in_arm(loads).left);
                continue;
            }
            let agreed = self.masks.entry(target).or_insert_with(|| checks.masks().clone());
            agreed.retain(|register, mask| checks.masks().get(register) == Some(mask));
            // Another jump can go through the same entry behind a check, and in the arms of the first one.
            let whole = flow == FlowControl::UnconditionalBranch;
            let loaded = if whole { loaded.clone() } else { loaded.in_arm(loads) };
            self.ahead.entry(target).or_default().push((loaded, by_address.leave()));
        }
    }
}
