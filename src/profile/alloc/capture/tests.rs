/*
 * XRef — `live alloc` capture tests: call pairing, losses and ring records
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use super::{Applier, Call, Counts, Hit, Ledger, Probe, on_record};

fn hit(tid: u32, call: Call, exit: bool, a0: u64, a1: u64, chain: u64) -> Hit {
    Hit {
        ts: 0,
        tid,
        // One entry per kind of call, as libc has.
        probe: Probe { call, exit, id: call as usize, args: (super::super::symbols::DI, super::super::symbols::SI) },
        a0,
        a1,
        chain: (!exit).then(|| vec![chain]),
        gap: false,
        block: None,
    }
}

#[test]
fn a_moving_realloc_does_not_free_a_block_another_thread_got_at_the_old_address() {
    let mut ledger = Ledger::default();
    ledger.apply(hit(1, Call::Malloc, false, 32, 0, 1));
    ledger.apply(hit(1, Call::Malloc, true, 0x1000, 0, 0));
    // Thread 1 reallocs 0x1000; inside, the block is freed and thread 2 is handed 0x1000
    // before thread 1's return is seen.
    ledger.apply(hit(1, Call::Realloc, false, 0x1000, 64, 3));
    ledger.apply(hit(2, Call::Malloc, false, 48, 0, 2));
    ledger.apply(hit(2, Call::Malloc, true, 0x1000, 0, 0));
    ledger.apply(hit(1, Call::Realloc, true, 0x3000, 0, 0));
    assert_eq!(ledger.live.get(&0x1000).map(|(size, _, _)| *size), Some(48), "thread 2's block stays");
    assert_eq!(ledger.live.get(&0x3000).map(|(size, _, _)| *size), Some(64));
}

#[test]
fn a_loss_drops_the_thread_s_open_calls() {
    let mut ledger = Ledger::default();
    ledger.apply(hit(1, Call::Malloc, false, 32, 0, 1));
    let mut gap = hit(1, Call::Malloc, true, 0, 0, 0);
    gap.gap = true;
    ledger.apply(gap);
    // Without the gap, the unmatched entry would make this call look nested and uncounted.
    ledger.apply(hit(1, Call::Malloc, false, 16, 0, 2));
    ledger.apply(hit(1, Call::Malloc, true, 0x2000, 0, 0));
    assert_eq!(ledger.stats.allocations, 1);
}

#[test]
fn calls_pair_by_thread_and_only_the_outermost_call_counts() {
    let mut ledger = Ledger::default();
    // malloc(32) -> 0x1000 from chain 1; calloc(4, 8) -> 0x2000 from chain 2.
    for h in [
        hit(1, Call::Malloc, false, 32, 0, 1),
        hit(1, Call::Malloc, true, 0x1000, 0, 0),
        hit(1, Call::Calloc, false, 4, 8, 2),
        hit(1, Call::Calloc, true, 0x2000, 0, 0),
    ] {
        ledger.apply(h);
    }
    // realloc(0x1000, 64) calls malloc and free inside: one move, counted once.
    for h in [
        hit(1, Call::Realloc, false, 0x1000, 64, 3),
        hit(1, Call::Malloc, false, 64, 0, 9),
        hit(1, Call::Malloc, true, 0x3000, 0, 0),
        hit(1, Call::Free, false, 0x1000, 0, 0),
        hit(1, Call::Realloc, true, 0x3000, 0, 0),
    ] {
        ledger.apply(h);
    }
    // free of the calloc block, and of a block from before the capture.
    ledger.apply(hit(1, Call::Free, false, 0x2000, 0, 0));
    ledger.apply(hit(1, Call::Free, false, 0x9999, 0, 0));
    let stats = &ledger.stats;
    assert_eq!((stats.allocations, stats.allocated_bytes), (3, 32 + 32 + 64));
    assert_eq!((stats.frees, stats.frees_of_earlier_blocks, stats.reallocations), (2, 1, 1));
    assert_eq!(ledger.live.len(), 1, "only the realloc'd block is live");
    assert_eq!(ledger.live.get(&0x3000).map(|(size, _, _)| *size), Some(64));
    let by_chain = |ip| ledger.chains.iter().find(|c| c.ips == vec![ip]).map(|c| (c.allocations, c.live_bytes));
    assert_eq!(by_chain(1), Some((1, 0)), "the malloc block was moved by realloc");
    assert_eq!(by_chain(3), Some((1, 64)));
    assert_eq!(by_chain(9), None, "malloc inside realloc is not counted");
}

#[test]
fn a_thread_s_calls_do_not_pair_with_another_thread_s() {
    let mut ledger = Ledger::default();
    ledger.apply(hit(1, Call::Malloc, false, 16, 0, 1));
    ledger.apply(hit(2, Call::Malloc, true, 0x5000, 0, 0));
    assert_eq!(ledger.stats.allocations, 0);
    ledger.apply(hit(1, Call::Malloc, true, 0x6000, 0, 0));
    assert_eq!(ledger.stats.allocations, 1);
}

/// A synthetic sample record: the hit's time, first argument and return value.
fn sample_record(ts: u64, value: u64) -> Vec<u8> {
    [ts, value].iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// A synthetic `PERF_RECORD_LOST` body with its `sample_id` trailer (pid, tid, time).
fn lost_record(tid: u32, count: u64, ts: u64) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&7_u64.to_le_bytes());
    bytes.extend_from_slice(&count.to_le_bytes());
    bytes.extend_from_slice(&1_u32.to_le_bytes());
    bytes.extend_from_slice(&tid.to_le_bytes());
    bytes.extend_from_slice(&ts.to_le_bytes());
    bytes
}

#[test]
fn a_loss_that_ends_one_ring_drops_open_calls_while_other_rings_go_on() {
    let tid = 1;
    let malloc_entry = Probe {
        call: Call::Malloc,
        exit: false,
        id: Call::Malloc as usize,
        args: (super::super::symbols::DI, super::super::symbols::SI),
    };
    let malloc_return = Probe {
        call: Call::Malloc,
        exit: true,
        id: Call::Malloc as usize,
        args: (super::super::symbols::DI, super::super::symbols::SI),
    };
    let calloc_entry = Probe {
        call: Call::Calloc,
        exit: false,
        id: Call::Calloc as usize,
        args: (super::super::symbols::DI, super::super::symbols::SI),
    };
    let calloc_return = Probe {
        call: Call::Calloc,
        exit: true,
        id: Call::Calloc as usize,
        args: (super::super::symbols::DI, super::super::symbols::SI),
    };
    // Per ring, in read order: malloc(32) enters at 10; its return is lost, and the loss record
    // written at 20 is the last record of the return ring. calloc(4, 8) then runs from 30 to 40.
    let rings = [
        (malloc_entry, vec![(9, sample_record(10, 32))]),
        (malloc_return, vec![(2, lost_record(tid, 1, 20))]),
        (calloc_entry, vec![(9, sample_record(30, 4))]),
        (calloc_return, vec![(9, sample_record(40, 0x2000))]),
    ];
    let mut applier = Applier { waiting: Vec::new(), newest_previous: 0, newest: 0, ledger: Ledger::default() };
    let mut counts = Counts::default();
    for (probe, records) in rings {
        let mut broken = false;
        for (ty, bytes) in records {
            on_record(ty, &bytes, (tid, probe), &mut broken, &mut applier, &mut counts, |bytes| {
                let word = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap_or_default());
                let (a0, a1) = if probe.exit { (word(8), 0) } else { (word(8), 8) };
                Ok(Some(Hit { ts: word(0), tid, probe, a0, a1, chain: None, gap: false, block: None }))
            });
        }
    }
    applier.settle(true);
    let stats = &applier.ledger.stats;
    assert_eq!(counts.lost, 1);
    assert_eq!(
        (stats.allocations, stats.allocated_bytes),
        (1, 32),
        "the calloc is a top-level call, not nested in the malloc whose return was lost"
    );
    assert!(applier.ledger.open.get(&tid).is_none_or(Vec::is_empty), "no entry is left open");
}
