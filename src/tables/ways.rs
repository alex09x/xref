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

/// Follows the jumps of a listing forward, and the loops.
pub struct Ways<'l> {
    listing: &'l [Instruction],
    /// The tables that were found before: their arms are places that the code jumps to.
    tables: &'l [Table],
    /// What is loaded in front of a jump forward, for the code there: a loop can start in its middle.
    ahead: HashMap<u64, Vec<(Loaded, Entries)>>,
    /// The registers that the code since the last such jump has changed: it goes on to the same place.
    changed: HashSet<Register>,
    /// The addresses in the registers at the jumps forward to a place.
    addresses: HashMap<u64, HashMap<Register, u64>>,
    /// Whether the code goes on to the next instruction.
    goes_on: bool,
    /// The loops: the place where each starts and the last jump back to it.
    loops: HashMap<u64, usize>,
    factory: InstructionInfoFactory,
}

impl<'l> Ways<'l> {
    pub fn new(listing: &'l [Instruction], tables: &'l [Table]) -> Self {
        let back = |(at, ins): (usize, &Instruction)| {
            crate::scan::branch_target(ins).filter(|&target| target <= ins.ip()).map(|target| (target, at))
        };
        Self {
            listing,
            tables,
            ahead: HashMap::new(),
            changed: HashSet::new(),
            addresses: HashMap::new(),
            goes_on: true,
            loops: listing.iter().enumerate().filter_map(back).collect(),
            factory: InstructionInfoFactory::new(),
        }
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

    /// Comes to the instruction `at` with what the jumps to it know, and leaves the same for where it jumps to.
    pub fn enter(&mut self, at: usize, (by_distance, by_address, loaded, checks): Known<'_, '_>) {
        let instruction = &self.listing[at];
        if let Some(&last) = self.loops.get(&instruction.ip()) {
            checks.enter_loop(&mut |register| self.changes((at, last), register));
        }
        if let Some(addresses) = self.addresses.remove(&instruction.ip()) {
            by_distance.enter(addresses, self.goes_on);
        }
        let flow = instruction.flow_control();
        self.goes_on = matches!(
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
        let through = self.tables.iter().filter(|table| table.jump == Some(instruction.ip()));
        let targets = through.flat_map(|table| &table.arms).copied().chain(crate::scan::branch_target(instruction));
        for target in targets.filter(|&target| target > instruction.ip()) {
            let known = self.addresses.entry(target).or_default();
            for (register, address) in by_distance.addresses() {
                known.entry(register).or_insert(address);
            }
            if jumps {
                // A loop can jump through the same entry again.
                let arm = flow == FlowControl::IndirectBranch;
                let loaded = if arm { loaded.in_arm() } else { loaded.clone() };
                self.ahead.entry(target).or_default().push((loaded, by_address.leave()));
            }
        }
    }
}
