/*
 * XRef Code — structured operations on arm64 images
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `refs`, `calls`, `callers` and `asm` read arm64 code through [`crate::arm64::flow`] and give
//! the rows they give on x86-64. `info`, `strings`, `function`, `files`, `where`, `dependencies`
//! and `data` need no decoder of their own; `c`, `slice` and `card` answer from the AAPCS64
//! lifter. Every other operation interprets x86-64 code and is refused (`formats`).

use std::fmt::Write as _;
use std::ops::Range;

use super::{
    Analysis, ApiError, Cancellation, Output,
    callers::MAX_SCANNED_BYTES,
    clipped,
    paging::Rows,
    types::{CallRow, CallerRow, Data, InstructionRow, Page, PointerSlot, Query, ReferenceRow},
};
use crate::arm64::decode::Kind;
use crate::arm64::flow::{Fact, facts};
use crate::arm64::listing::{describe_branch, is_call};
use crate::arm64::text::format;
use crate::image::Slot;

impl Analysis {
    /// Whether `query` answers on an arm64 image, here or in the shared operation.
    pub(super) const fn reads_arm64(query: &Query) -> bool {
        matches!(
            query,
            Query::Info { .. }
                | Query::Strings { .. }
                | Query::Function { .. }
                | Query::Files { .. }
                | Query::Where { .. }
                | Query::Dependencies { .. }
                | Query::Data { .. }
                | Query::Card { .. }
                | Query::Refs { .. }
                | Query::Calls { .. }
                | Query::Callers { .. }
                | Query::Asm { .. }
                // The AAPCS64 lifter's pseudo-C and its statement slices (`render`).
                | Query::C { only_paths_to: None, fields: false, keep_gotos: false, .. }
                | Query::Slice { to: Some(_), to_field: None, fields: false, keep_gotos: false, .. }
        )
    }

    /// The answer to `query` on an arm64 image; `None` when the shared operation answers it.
    pub(super) fn arm64(&self, query: &Query, cancel: &Cancellation) -> Option<Output> {
        Some(match query {
            Query::Refs { address, back, page } => {
                Self::address(address).and_then(|address| self.arm64_refs(address, *back, page, cancel))
            }
            Query::Calls { address, page } => self.arm64_calls(address, page, cancel),
            Query::Callers { address, page } => self.arm64_callers(address, page, cancel),
            Query::Asm { address, page } => self.arm64_assembly(address, page, cancel),
            _ => return None,
        })
    }

    fn arm64_facts(&self, function: &Range<u64>) -> Result<Vec<Fact>, ApiError> {
        Ok(facts(self.code(function)?, function.start))
    }

    /// The function a call or jump reaches: its direct target, or the pointer in its slot.
    fn arm64_target(&self, fact: &Fact) -> Option<u64> {
        fact.target().or_else(|| match fact.via.and_then(|slot| self.image.slot(slot)) {
            Some(Slot::Pointer(target)) => Some(target),
            _ => None,
        })
    }

    fn arm64_call_row(&self, fact: &Fact) -> CallRow {
        let (description, description_truncated) = clipped(&describe_branch(&self.image, fact), 256);
        CallRow {
            address: format!("{:#x}", fact.ip),
            rva: format!("{:#x}", fact.ip.saturating_sub(self.base)),
            kind: match fact.kind {
                Kind::Call(_) => "direct_call",
                Kind::IndirectCall(_) => "indirect_call",
                _ => "tail_jump",
            },
            target: self.arm64_target(fact).map(|target| format!("{target:#x}")),
            description,
            description_truncated,
        }
    }

    fn arm64_refs(&self, address: u64, back: u64, page: &Page, cancel: &Cancellation) -> Output {
        if back > 64 {
            return Err(ApiError::new("invalid_window", "back must be at most 64 bytes"));
        }
        let mut rows = Rows::new(page)?;
        let asked = address.saturating_sub(back)..=address;
        let targets = crate::reach::reach(&self.image, std::iter::once(asked.clone()));
        let query = crate::scan::Query::Ref(targets.addresses);
        for function in &self.image.functions {
            cancel.checkpoint()?;
            let Some(code) = self.image.code(function) else {
                continue;
            };
            for fact in facts(code, function.start).iter().filter(|fact| crate::arm64::listing::matches(&query, fact)) {
                rows.insert(fact.ip, || ReferenceRow {
                    address: format!("{:#x}", fact.ip),
                    rva: format!("{:#x}", fact.ip.saturating_sub(self.base)),
                    function: self.function_info(function),
                    memory_address: format!("{:#x}", fact.memory.unwrap_or_default()),
                    access: (fact.access())
                        .filter(|_| fact.memory.is_some_and(|at| asked.contains(&at)))
                        .map(crate::data_access::Access::name),
                    text: format(fact),
                });
            }
        }
        let pointer_slots_truncated = targets.slots.len() > 100;
        let pointer_slots = (targets.slots.into_iter().take(100))
            .map(|(address, target)| PointerSlot { address: format!("{address:#x}"), target: format!("{target:#x}") })
            .collect();
        let (references, page) = rows.finish(page)?;
        let mut warnings = vec!["refs_exclude_direct_branch_operands"];
        if pointer_slots_truncated {
            warnings.push("pointer_slot_list_truncated");
        }
        Ok((Data::Refs { references, pointer_slots, pointer_slots_truncated }, Some(page), warnings))
    }

    fn arm64_calls(&self, address: &str, page: &Page, cancel: &Cancellation) -> Output {
        let function = self.function(address)?;
        let mut rows = Rows::new(page)?;
        let mut unresolved = 0;
        for fact in self.arm64_facts(&function)? {
            cancel.checkpoint()?;
            if is_call(&fact, &function) {
                rows.insert(fact.ip, || self.arm64_call_row(&fact));
            } else if matches!(fact.kind, Kind::IndirectJump(_)) {
                unresolved += 1;
            }
        }
        let (calls, page) = rows.finish(page)?;
        let mut warnings = vec!["fde_range_is_not_source_function"];
        if unresolved > 0 {
            warnings.push("indirect_branches_not_resolved_as_calls");
        }
        let function = self.function_info(&function);
        Ok((Data::Calls { function, calls, unresolved_indirect_branches: unresolved }, Some(page), warnings))
    }

    fn arm64_callers(&self, address: &str, page: &Page, cancel: &Cancellation) -> Output {
        let callee = self.function(address)?;
        let mut rows = Rows::new(page)?;
        let (mut unresolved, mut scanned, mut skipped) = (0, 0_u64, 0);
        for caller in &self.image.functions {
            cancel.checkpoint()?;
            let Some(code) = self.image.code(caller).filter(|_| caller.start >= self.base) else {
                continue;
            };
            if scanned.saturating_add(code.len() as u64) > MAX_SCANNED_BYTES {
                skipped += 1;
                continue;
            }
            scanned = scanned.saturating_add(code.len() as u64);
            for fact in facts(code, caller.start) {
                let reached = self.arm64_target(&fact).and_then(|target| self.image.function_at(target));
                match reached.filter(|_| is_call(&fact, caller)) {
                    Some(function) if function == callee => rows.insert(fact.ip, || CallerRow {
                        caller: self.function_info(caller),
                        call: self.arm64_call_row(&fact),
                    }),
                    Some(_) => {}
                    None => {
                        unresolved += usize::from(matches!(fact.kind, Kind::IndirectCall(_) | Kind::IndirectJump(_)));
                    }
                }
            }
        }
        let (callers, page) = rows.finish(page)?;
        let mut warnings = vec!["fde_range_is_not_source_function", "not_found_under_model_never_absence"];
        if unresolved > 0 {
            warnings.push("indirect_branches_not_resolved_as_calls");
        }
        if skipped > 0 {
            warnings.push("scan_budget_exceeded_functions_skipped");
        }
        let function = self.function_info(&callee);
        Ok((Data::Callers { function, callers, unresolved_indirect_edges: unresolved }, Some(page), warnings))
    }

    fn arm64_assembly(&self, address: &str, page: &Page, cancel: &Cancellation) -> Output {
        let function = self.function(address)?;
        let mut rows = Rows::new(page)?;
        for fact in self.arm64_facts(&function)? {
            cancel.checkpoint()?;
            rows.insert(fact.ip, || {
                let mut bytes = String::with_capacity(8);
                for byte in fact.word.to_le_bytes() {
                    let _ = write!(bytes, "{byte:02x}");
                }
                let text = format(&fact);
                InstructionRow {
                    address: format!("{:#x}", fact.ip),
                    rva: format!("{:#x}", fact.ip.saturating_sub(self.base)),
                    size_bytes: 4,
                    bytes,
                    valid: !text.starts_with(".word"),
                    text,
                    memory_address: fact.memory.map(|memory| format!("{memory:#x}")),
                    direct_branch_target: fact.target().map(|target| format!("{target:#x}")),
                }
            });
        }
        let (instructions, page) = rows.finish(page)?;
        let function = self.function_info(&function);
        Ok((Data::Asm { function, instructions }, Some(page), vec!["fde_range_is_not_source_function"]))
    }
}
