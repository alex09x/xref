/*
 * XRef — `live sched` capture tests: waits, system calls and losses in time order
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use super::{Applier, Event, PERF_RECORD_LOST, PERF_RECORD_THROTTLE, Timed, loss_gap};

fn sample(ts: u64) -> Box<super::Sample> {
    Box::new(super::Sample {
        timestamp_ns: ts,
        pid: 1,
        tid: 7,
        cpu_mode: 2,
        ip: 0x1000,
        period: 1,
        registers_mask: 0,
        registers: Vec::new(),
        user_stack: Vec::new(),
        callchain: Vec::new(),
        branches: Vec::new(),
    })
}

fn at(ts: u64, order: u8, event: Event) -> Timed {
    Timed { ts, tid: 7, order, event }
}

#[test]
fn off_cpu_intervals_weigh_the_stack_and_count_wakeups_and_preemptions() {
    let mut a = Applier::new();
    let events = vec![
        at(100, 1, Event::Stack(sample(100))),
        at(100, 2, Event::SwitchOut { preempted: false }),
        at(600, 2, Event::SwitchIn),
        at(700, 1, Event::Stack(sample(700))),
        at(700, 2, Event::SwitchOut { preempted: true }),
        at(750, 2, Event::SwitchIn),
        at(800, 3, Event::Enter { number: 7 }),
        at(900, 3, Event::Exit { number: 7 }),
        at(950, 3, Event::Exit { number: 0 }),
    ];
    // Arrival order does not matter: records are applied by time.
    for timed in events.into_iter().rev() {
        a.push(timed);
    }
    a.settle(true);
    let stats = &a.threads[&7];
    assert_eq!((stats.off_cpu_ns, stats.voluntary_switches, stats.involuntary_switches), (550, 1, 1));
    assert_eq!((stats.wakeups, stats.syscalls), (1, 1), "a preemption is not a wakeup; an unmatched exit is dropped");
    assert_eq!(a.completed.iter().map(|s| s.period).collect::<Vec<_>>(), vec![500, 50]);
    assert_eq!((a.syscalls[&7].entered, a.syscalls[&7].latency.max), (1, 100));
}

#[test]
fn open_waits_end_at_the_capture_end_or_the_thread_exit_and_gaps_break_pairs() {
    let mut a = Applier::new();
    a.push(at(10, 1, Event::Stack(sample(10))));
    a.push(at(10, 2, Event::SwitchOut { preempted: false }));
    a.settle(true);
    a.close(1010, |_| true);
    assert_eq!(a.threads[&7].off_cpu_ns, 1000);
    assert_eq!(a.completed[0].period, 1000);
    // A thread that exits while switched out stops waiting at its exit.
    let mut b = Applier::new();
    for timed in [at(10, 2, Event::SwitchOut { preempted: false }), at(60, 4, Event::ThreadExit)] {
        b.push(timed);
    }
    b.settle(true);
    b.close(5000, |_| true);
    assert_eq!(b.threads[&7].off_cpu_ns, 50);
    // A gap between an entry and an exit of the same call: no latency.
    let mut c = Applier::new();
    for timed in [at(10, 3, Event::Enter { number: 1 }), at(20, 0, Event::Gap), at(30, 3, Event::Exit { number: 1 })] {
        c.push(timed);
    }
    c.settle(true);
    assert_eq!((c.syscalls[&1].entered, c.syscalls[&1].latency.count), (1, 0));
    // The gap sits right after the newest record read before the loss: call A's exit and call
    // B's entry were lost, and B's exit does not pair with A's entry.
    let mut d = Applier::new();
    for timed in [at(10, 3, Event::Enter { number: 1 }), at(10, 5, Event::Gap), at(90, 3, Event::Exit { number: 1 })] {
        d.push(timed);
    }
    d.settle(true);
    assert_eq!(d.syscalls[&1].latency.count, 0);
}

#[test]
fn a_thread_sleeping_when_attached_counts_its_observed_wait() {
    let mut a = Applier::new();
    for timed in [at(100, 0, Event::Attached { sleeping: true }), at(400, 2, Event::SwitchIn)] {
        a.push(timed);
    }
    a.settle(true);
    assert_eq!((a.threads[&7].off_cpu_ns, a.waits_started_before_attach, a.threads[&7].wakeups), (300, 1, 1));
    // Asleep for the whole capture: the wait counts to the end.
    let mut b = Applier::new();
    b.push(at(100, 0, Event::Attached { sleeping: true }));
    b.settle(true);
    b.close(1100, |_| true);
    assert_eq!((b.threads[&7].off_cpu_ns, b.waits_started_before_attach), (1000, 1));
    // Woken unseen before the sampler was enabled and running at the end: not charged.
    let mut w = Applier::new();
    w.push(at(100, 0, Event::Attached { sleeping: true }));
    w.settle(true);
    w.close(1100, |_| false);
    assert_eq!((w.threads.get(&7).map_or(0, |t| t.off_cpu_ns), w.waits_started_before_attach), (0, 1));
    // Running when attached: no wait until it switches out.
    let mut c = Applier::new();
    c.push(at(100, 0, Event::Attached { sleeping: false }));
    c.settle(true);
    c.close(1100, |_| true);
    assert_eq!(c.threads[&7].off_cpu_ns, 0);
}

#[test]
fn records_after_the_capture_end_are_not_applied() {
    let mut a = Applier::new();
    for timed in [at(10, 2, Event::SwitchOut { preempted: false }), at(500, 2, Event::SwitchIn)] {
        a.push(timed);
    }
    a.settle_until(100);
    a.close(100, |_| true);
    assert_eq!((a.threads[&7].off_cpu_ns, a.threads[&7].wakeups), (90, 0));
}

/// A synthetic `PERF_RECORD_LOST` body with its `sample_id` trailer (pid, tid, time).
fn lost_record(tid: u32, count: u64, ts: u64) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&3_u64.to_le_bytes());
    bytes.extend_from_slice(&count.to_le_bytes());
    bytes.extend_from_slice(&1_u32.to_le_bytes());
    bytes.extend_from_slice(&tid.to_le_bytes());
    bytes.extend_from_slice(&ts.to_le_bytes());
    bytes
}

#[test]
fn a_loss_breaks_the_stream_at_its_own_time_between_records_of_other_rings() {
    // The syscall exit ring read its last record at 10, then lost 2 records; the loss is written
    // at 30. The switch ring holds a wait from 5 to 20 that ends before the loss, and one from 25
    // to 60 that spans it.
    let (count, gap) = loss_gap(PERF_RECORD_LOST, &lost_record(7, 2, 30), 7, 10);
    assert_eq!((count, gap.ts), (2, 30));
    let mut a = Applier::new();
    for timed in [
        at(5, 2, Event::SwitchOut { preempted: false }),
        at(20, 2, Event::SwitchIn),
        at(25, 2, Event::SwitchOut { preempted: false }),
        at(60, 2, Event::SwitchIn),
        gap,
    ] {
        a.push(timed);
    }
    a.settle(true);
    assert_eq!(
        (a.threads[&7].off_cpu_ns, a.threads[&7].wakeups),
        (15, 1),
        "the wait that ended before the loss counts; the one across it does not"
    );
    // A throttle record carries its time in the trailer after time, id and stream id.
    let mut throttle = vec![0_u8; 24];
    throttle.extend_from_slice(&lost_record(7, 0, 45)[16..]);
    assert_eq!(loss_gap(PERF_RECORD_THROTTLE, &throttle, 7, 10).1.ts, 45);
    // Without a trailer, the gap falls back to the ring's newest record.
    let (count, gap) = loss_gap(PERF_RECORD_LOST, &lost_record(7, 2, 30)[..16], 7, 10);
    assert_eq!((count, gap.ts), (2, 10));
}
