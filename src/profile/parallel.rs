/*
 * XRef — Binary analysis
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
use super::aggregate::{Aggregate, Frame};
use super::resolve::MappingIndex;
use super::types::{Header, Sample};
use super::unwind::Unwinder;
use crate::image::Image;
use rayon::prelude::*;
use std::collections::{BTreeMap, BTreeSet};

pub struct FrameBatch<'a, 'image> {
    index: &'a MappingIndex,
    image: &'image Image,
    header: &'a Header,
    unwinders: &'a BTreeMap<(u32, i64), Unwinder<'image>>,
    within: &'a BTreeSet<u64>,
    aggregate: &'a mut Aggregate,
    warnings: &'a mut BTreeSet<String>,
    ignored: &'a mut u64,
    unresolved: &'a mut u64,
    pending: Vec<Sample>,
    bytes: usize,
    /// Return addresses are checked against call instructions when the base was supplied.
    check_base: bool,
    sites: super::hints::ReturnSites,
    select: Option<Select<'a>>,
}

/// Selection of samples by the names of their frames, inline frames counted.
pub struct Select<'a> {
    pub options: &'a super::focus::SampleOptions,
    pub names: &'a std::cell::RefCell<super::focus::Names<'a>>,
    /// Samples `--exclude` dropped.
    pub excluded: &'a mut u64,
    /// The counts of `--of FN`.
    pub focus: &'a mut super::focus::Focus,
}

impl<'a> Select<'a> {
    /// A selection when `options` reads frame names; none otherwise.
    pub fn new(
        options: &'a super::focus::SampleOptions,
        names: &'a std::cell::RefCell<super::focus::Names<'a>>,
        excluded: &'a mut u64,
        focus: &'a mut super::focus::Focus,
    ) -> Option<Self> {
        options.reads_names().then_some(Self { options, names, excluded, focus })
    }
}

struct Resolved {
    frames: Vec<Frame>,
    period: u64,
    tid: u32,
    warnings: BTreeSet<String>,
    sites: (u64, u64),
}

impl<'a, 'image> FrameBatch<'a, 'image> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        index: &'a MappingIndex,
        image: &'image Image,
        header: &'a Header,
        unwinders: &'a BTreeMap<(u32, i64), Unwinder<'image>>,
        within: &'a BTreeSet<u64>,
        aggregate: &'a mut Aggregate,
        warnings: &'a mut BTreeSet<String>,
        ignored: &'a mut u64,
        unresolved: &'a mut u64,
        select: Option<Select<'a>>,
    ) -> Self {
        Self {
            index,
            image,
            header,
            unwinders,
            within,
            aggregate,
            warnings,
            ignored,
            unresolved,
            pending: Vec::new(),
            bytes: 0,
            check_base: super::hints::checks_base(header, image),
            sites: super::hints::ReturnSites::default(),
            select,
        }
    }

    pub fn push(&mut self, sample: Sample) {
        let size = sample
            .user_stack
            .len()
            .saturating_add(sample.registers.len() * 8)
            .saturating_add(sample.callchain.len() * 8)
            .saturating_add(sample.branches.len() * 24)
            .saturating_add(128);
        if !self.pending.is_empty()
            && (self.pending.len() >= 2048 || self.bytes.saturating_add(size) > 16 * 1024 * 1024)
        {
            self.flush();
        }
        self.bytes = self.bytes.saturating_add(size);
        self.pending.push(sample);
    }

    pub fn lost(&mut self, count: u64) {
        self.flush();
        self.aggregate.add_lost(count);
    }
    /// The return-address checks made over the batch's samples.
    pub fn finish(mut self) -> super::hints::ReturnSites {
        self.flush();
        self.sites
    }

    fn flush(&mut self) {
        let resolve = |sample: &Sample| {
            let mut warnings = BTreeSet::new();
            let frames = super::analyze::sample_frames(
                self.index,
                self.image,
                self.header,
                sample,
                self.unwinders,
                &mut warnings,
            );
            let user = !matches!(sample.cpu_mode, 1 | 3 | 4);
            let sites = if self.check_base && user { super::hints::return_sites(self.image, &frames) } else { (0, 0) };
            Resolved { frames, period: sample.period, tid: sample.tid, warnings, sites }
        };
        let resolved: Vec<_> = if self.header.callchain == "dwarf" && self.pending.len() >= 512 {
            self.pending.par_iter().map(resolve).collect()
        } else {
            self.pending.iter().map(resolve).collect()
        };
        for item in resolved {
            self.warnings.extend(item.warnings);
            let by_address = || {
                item.frames.iter().any(|frame| {
                    frame.function.module == 1 && frame.function.start.is_some_and(|start| self.within.contains(&start))
                })
            };
            let kept = match &mut self.select {
                Some(select) => {
                    // Matched per frame once, not per sample: a long recording repeats few frames.
                    let verdict = select.names.borrow_mut().select(&item.frames, select.options);
                    if verdict.excluded {
                        *select.excluded = select.excluded.saturating_add(1);
                        continue;
                    }
                    let filtered = !self.within.is_empty() || !select.options.within.is_empty();
                    let kept = !filtered || by_address() || verdict.within;
                    // Only a sample through an `--of` function is named frame by frame.
                    if kept
                        && verdict.of
                        && let Some(mode) = select.options.mode
                    {
                        let frames = select.names.borrow_mut().expand(&item.frames);
                        select.focus.add(&select.options.of, mode, &frames, item.period);
                    }
                    kept
                }
                None => self.within.is_empty() || by_address(),
            };
            if !kept {
                *self.ignored = self.ignored.saturating_add(1);
                continue;
            }
            self.sites.add(item.sites);
            *self.unresolved = self.unresolved.saturating_add(
                u64::try_from(item.frames.iter().filter(|frame| frame.function.start.is_none()).count())
                    .unwrap_or(u64::MAX),
            );
            self.aggregate.add(&item.frames, item.period);
            self.aggregate.add_thread(item.tid, item.frames.first().map(|frame| frame.function), item.period);
        }
        self.pending.clear();
        self.bytes = 0;
    }
}
