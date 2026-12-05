/*
 * XRef — Unit tests of `run` memory at the edges: the address space end, protection and reports
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use std::borrow::Cow;
use std::collections::HashMap;

use super::super::case::{Case, StubKey};
use super::super::exec::Emulator;
use super::super::filled::{Fill, Filled};
use super::super::mapping::{Mapping, Region, overlap, owned_len};
use super::super::memory::STACK_TOP;
use super::super::stop::{Outcome, Reason};
use super::sse::call_import;
use super::{CODE, DATA, GOT, case, rax, reason, run};

const LAST: u64 = u64::MAX;

fn with_mem(args: &[&str], mem: &[&str]) -> Case {
    let mut parsed = case(args);
    for text in mem {
        parsed.mem(text).unwrap();
    }
    parsed
}

fn run_regions(regions: Vec<Region<'static>>, case: &Case) -> Outcome {
    Emulator::from_mapping(Mapping::from_regions(regions, Vec::new()), HashMap::new()).run(CODE, case, 100)
}

#[test]
fn emu_run_mem_and_stub_flags_reject_malformed_input() {
    assert!(Case::default().mem("0x1000=+a").is_err(), "`+` is not a hex digit");
    assert!(Case::default().mem("0x1000=0g").is_err());
    assert!(Case::default().mem("0xffffffffffffffff=0000").is_err(), "the second byte is past the end");
    assert!(Case::default().mem("0xffffffffffffffff=00").is_ok());
    assert!(Case::default().mem("0xffffffffffffffff=").is_ok(), "an empty range touches nothing");
    assert!(Case::default().stub("0x123g=0").is_err(), "a malformed address is not an import name");
    assert!(Case::default().stub("=0").is_err());
    assert!(Case::default().stub(" =0").is_err());
    let mut upper = Case::default();
    upper.stub("0X10=0").unwrap();
    assert_eq!(upper.stubs[0].0, StubKey::Addr(0x10), "an upper-case prefix is an address too");
}

#[test]
fn emu_run_a_relocation_far_into_a_zero_tail_is_refused_instead_of_allocated() {
    const MEMORY: u64 = 1 << 30;
    assert_eq!(owned_len(0x1000, MEMORY, 0), Ok(0x1000));
    assert_eq!(owned_len(0x1000, MEMORY, 0x1008), Ok(0x1008));
    assert!(owned_len(0x1000, MEMORY, 0x1000 + (64 << 20)).is_ok());
    assert!(owned_len(0x1000, MEMORY, 0x1001 + (64 << 20)).is_err());
}

#[test]
fn emu_run_a_malformed_image_is_refused_instead_of_half_mapped() {
    // A relocated slot that starts in its segment and ends past it.
    assert_eq!(owned_len(0x1000, 0x1000, 0x1000), Ok(0x1000));
    assert!(owned_len(0x1000, 0x1000, 0x1004).unwrap_err().contains("past its segment"));
    // Two segments over one address.
    let region = |start: u64, size: usize| Region::owned(start, vec![0; size], false, false);
    assert_eq!(overlap(&[region(0x1000, 0x1000), region(0x2000, 0x10)]), None);
    assert_eq!(overlap(&[region(0x1000, 0x1001), region(0x2000, 0x10)]), Some((0x1000, 0x2000)));
}

#[test]
fn emu_run_32_bit_addressing_stops_before_anything_changes() {
    // lea rax, [eip]; ret
    let stop = run(&[0x67, 0x48, 0x8d, 0x05, 0, 0, 0, 0, 0xc3], &case(&["rax=7"])).stop.expect("a stop");
    assert_eq!(stop.fault.reason, Reason::UnsupportedInstruction);
    // movs dword ptr [edi], dword ptr [esi]; ret: the string move, not the SSE one.
    let stop = run(&[0x67, 0xa5, 0xc3], &Case::default()).stop.expect("a stop");
    assert_eq!(stop.fault.reason, Reason::UnsupportedInstruction);
    assert!(stop.fault.detail.unwrap_or_default().contains("string"));
}

#[test]
fn emu_run_a_branch_with_an_operand_size_prefix_is_not_executed() {
    // `66 ret` and `66 je`: a 64-bit operand on Intel processors, a 16-bit one on AMD's.
    for code in [&[0x66, 0xc3][..], &[0x66, 0x0f, 0x84, 0, 0, 0, 0, 0xc3][..]] {
        let stop = run(code, &Case::default()).stop.expect("a stop");
        assert_eq!(stop.fault.reason, Reason::UnsupportedInstruction, "{code:x?}");
        assert!(stop.fault.detail.unwrap_or_default().contains("operand-size"), "{code:x?}");
    }
    // A REX.W that another prefix follows is ignored, so neither of these returns is 64-bit for sure.
    for code in [&[0x66, 0x48, 0x40, 0xc3][..], &[0x48, 0x66, 0xc3][..]] {
        let stop = run(code, &Case::default()).stop.expect("a stop");
        assert!(stop.fault.detail.unwrap_or_default().contains("operand-size"), "{code:x?}");
    }
    // data16 rex64 call +1; ret; ret: REX.W settles the operand size, as in a thread-local access.
    let outcome = run(&[0x66, 0x48, 0xe8, 1, 0, 0, 0, 0xc3, 0xc3], &Case::default());
    assert!(outcome.returned.is_some(), "{:?}", outcome.stop);
    // movq mm0, qword ptr [rdi]; ret: an MMX move stops as unsupported before it reads memory.
    let stop = run(&[0x0f, 0x6f, 0x07, 0xc3], &case(&["rdi=0x10"])).stop.expect("a stop");
    assert_eq!(stop.fault.reason, Reason::UnsupportedInstruction);
}

#[test]
fn emu_run_a_stack_page_over_an_image_segment_starts_zeroed() {
    // mov rax, qword ptr [rsp - 0x10]; ret: the page the return address was pushed to.
    let code = vec![0x48, 0x8b, 0x44, 0x24, 0xf0, 0xc3];
    let under = Region::owned(STACK_TOP - 0x2000, vec![0xaa; 0x2000], true, false);
    let outcome = run_regions(vec![Region::owned(CODE, code, false, true), under], &Case::default());
    assert_eq!(rax(&outcome), 0);
}

#[test]
fn emu_run_accesses_at_the_end_of_the_address_space_stop_without_wrapping() {
    let last = format!("rdi={LAST:#x}");
    let seeded = format!("{LAST:#x}=2a");
    // mov al, byte ptr [rdi]; ret
    assert_eq!(rax(&run(&[0x8a, 0x07, 0xc3], &with_mem(&[&last], &[&seeded]))), 0x2a);
    assert_eq!(reason(&run(&[0x8a, 0x07, 0xc3], &case(&[&last]))), Reason::UnmappedRead);
    // Seven of the eight bytes are past the end. Page zero is mapped, so a load that wrapped
    // around would succeed: mov rax, qword ptr [rdi]; ret, then movsd xmm0, qword ptr [rdi]; ret.
    let around = with_mem(&[&last], &[&seeded, "0x0=0000000000000000"]);
    for code in [&[0x48, 0x8b, 0x07, 0xc3][..], &[0xf2, 0x0f, 0x10, 0x07, 0xc3][..]] {
        let outcome = run(code, &around);
        assert_eq!(reason(&outcome), Reason::UnmappedRead, "{code:x?}");
        assert_eq!(outcome.stop.unwrap().fault.target, Some(LAST), "{code:x?}");
    }
    // mov byte ptr [rdi], al; ret: the last byte is written and reported.
    let outcome = run(&[0x88, 0x07, 0xc3], &with_mem(&[&last, "al=5"], &[&seeded]));
    assert_eq!(outcome.writes, vec![(LAST, vec![5])]);
    // mov dword ptr [rdi], eax; ret
    assert_eq!(reason(&run(&[0x89, 0x07, 0xc3], &with_mem(&[&last], &[&seeded]))), Reason::UnmappedWrite);
}

#[test]
fn emu_run_memory_helpers_at_the_end_of_the_address_space_fault_or_touch_nothing() {
    let last = format!("rdi={LAST:#x}");
    for name in ["memcpy", "memmove", "memset"] {
        let outcome = call_import(name, &case(&[&last, &format!("rsi={LAST:#x}"), "rdx=0"]));
        assert_eq!((rax(&outcome), outcome.writes), (LAST, Vec::new()), "{name} of zero bytes");
        let outcome = call_import(name, &with_mem(&[&last, "rsi=0x3000", "rdx=2"], &[&format!("{LAST:#x}=00")]));
        assert_eq!(reason(&outcome), Reason::UnmappedWrite, "{name} past the end");
    }
    let outcome = call_import("memcmp", &with_mem(&[&last, "rsi=0x3000", "rdx=2"], &[&format!("{LAST:#x}=73")]));
    assert_eq!(reason(&outcome), Reason::UnmappedRead);
    let outcome = call_import("strlen", &with_mem(&[&last], &[&format!("{LAST:#x}=41")]));
    assert_eq!(reason(&outcome), Reason::UnmappedRead);
    // An unmapped destination stops at once, whatever the length.
    let outcome = call_import("memset", &case(&["rdi=0x9000", "rsi=0", "rdx=0x10000000"]));
    assert_eq!(reason(&outcome), Reason::UnmappedWrite);
}

#[test]
fn emu_run_a_mem_page_shared_with_a_read_only_segment_keeps_the_segment_read_only() {
    let regions = || {
        vec![
            Region::owned(CODE, vec![0x88, 0x07, 0xc3], false, true),
            Region::owned(0x3000, vec![7; 0x10], false, false),
        ]
    };
    // mov byte ptr [rdi], al; ret
    let outcome = run_regions(regions(), &with_mem(&["rdi=0x3000"], &["0x3800=00"]));
    assert_eq!(reason(&outcome), Reason::WriteToReadonly);
    let outcome = run_regions(regions(), &with_mem(&["rdi=0x3800", "al=9"], &["0x3800=00"]));
    assert_eq!(outcome.writes, vec![(0x3800, vec![9])]);
}

#[test]
fn emu_run_writes_to_code_or_a_got_slot_stop_as_unsupported() {
    // mov byte ptr [rdi], al; ret, in a writable executable segment.
    let code = vec![0x88, 0x07, 0xc3];
    let outcome = run_regions(vec![Region::owned(CODE, code, true, true)], &case(&[&format!("rdi={CODE:#x}")]));
    let stop = outcome.stop.expect("a stop");
    assert_eq!(stop.fault.reason, Reason::UnsupportedInstruction);
    assert!(stop.fault.detail.unwrap_or_default().contains("executable"));
    // The same store into code that is not writable is a write to read-only memory.
    let outcome = run(&[0x88, 0x07, 0xc3], &case(&[&format!("rdi={CODE:#x}")]));
    assert_eq!(reason(&outcome), Reason::WriteToReadonly);
    // mov dword ptr [rdi], eax; ret
    let store = [0x89, 0x07, 0xc3];
    for at in [GOT, GOT + 4] {
        let outcome = run(&store, &case(&[&format!("rdi={at:#x}")]));
        let stop = outcome.stop.expect("a stop");
        assert_eq!((stop.fault.reason, stop.fault.target), (Reason::UnsupportedInstruction, Some(GOT)));
    }
    assert_eq!(run(&store, &case(&[&format!("rdi={DATA:#x}")])).writes.len(), 1);
}

#[test]
fn emu_run_a_store_across_the_stack_boundary_reports_only_its_bytes_outside_the_stack() {
    // mov qword ptr [rdi], rax; ret
    let at = STACK_TOP - 4;
    let parsed = with_mem(&[&format!("rdi={at:#x}"), "rax=0x1122334455667788"], &[&format!("{STACK_TOP:#x}=00000000")]);
    let outcome = run(&[0x48, 0x89, 0x07, 0xc3], &parsed);
    assert_eq!(outcome.writes, vec![(STACK_TOP, vec![0x44, 0x33, 0x22, 0x11])]);
}

#[test]
fn emu_run_a_large_zero_tail_is_mapped_without_being_allocated() {
    let base = 0x10_0000_0000u64;
    let bss = Region { start: base, bytes: Cow::Owned(vec![1]), stored: 1, size: 3 << 30, writable: true, exec: false };
    // mov rax, qword ptr [rdi]; mov qword ptr [rdi], rsi; ret
    let code = vec![0x48, 0x8b, 0x07, 0x48, 0x89, 0x37, 0xc3];
    let at = base + (2 << 30);
    let outcome = run_regions(
        vec![Region::owned(CODE, code, false, true), bss],
        &case(&[&format!("rdi={at:#x}"), "rsi=9", "rax=5"]),
    );
    assert_eq!(rax(&outcome), 0);
    assert_eq!(outcome.writes, vec![(at, vec![9, 0, 0, 0, 0, 0, 0, 0])]);
}

#[test]
fn emu_run_a_read_of_a_value_the_loader_fills_stops_unless_the_case_gives_it() {
    // `stdout` copied in at DATA + 0x10, at DATA + 0x20 a value computed from `table`, and at
    // DATA + 0x30 what an IFUNC resolver returns.
    let filled = vec![
        Filled { start: DATA + 0x10, end: DATA + 0x18, name: "stdout".to_owned(), fill: Fill::Copy },
        Filled { start: DATA + 0x20, end: DATA + 0x28, name: "table".to_owned(), fill: Fill::Value },
        Filled { start: DATA + 0x30, end: DATA + 0x38, name: String::new(), fill: Fill::Resolver },
    ];
    let run_copied = |code: Vec<u8>, case: &Case| {
        let regions = vec![Region::owned(CODE, code, false, true), Region::owned(DATA, vec![0; 0x100], true, false)];
        let mapping = Mapping::from_regions(regions, Vec::new()).with_filled(filled.clone());
        Emulator::from_mapping(mapping, HashMap::new()).run(CODE, case, 100)
    };
    // mov rax, qword ptr [rdi]; ret
    let load = vec![0x48, 0x8b, 0x07, 0xc3];
    let said = [
        (DATA + 0x10, "`stdout`, which the loader copies"),
        (DATA + 0x14, "`stdout`, which the loader copies"),
        (DATA + 0x0c, "`stdout`, which the loader copies"),
        (DATA + 0x20, "computes from `table`"),
        (DATA + 0x30, "IFUNC resolver"),
    ];
    for (at, text) in said {
        let stop = run_copied(load.clone(), &case(&[&format!("rdi={at:#x}")])).stop.expect("a stop");
        assert_eq!(stop.fault.reason, Reason::UnsupportedInstruction, "{at:#x}");
        assert!(stop.fault.detail.unwrap_or_default().contains(text), "{at:#x}");
    }
    // The bytes before it read as the file has them.
    assert_eq!(rax(&run_copied(load.clone(), &case(&[&format!("rdi={DATA:#x}")]))), 0);
    // Given by the case, or written by the function first, the object reads back.
    let given = with_mem(&[&format!("rdi={:#x}", DATA + 0x10)], &[&format!("{:#x}=0102030405060708", DATA + 0x10)]);
    assert_eq!(rax(&run_copied(load, &given)), 0x0807_0605_0403_0201);
    // mov qword ptr [rdi], rsi; mov rax, qword ptr [rdi]; ret
    let store_load = vec![0x48, 0x89, 0x37, 0x48, 0x8b, 0x07, 0xc3];
    assert_eq!(rax(&run_copied(store_load, &case(&[&format!("rdi={:#x}", DATA + 0x10), "rsi=9"]))), 9);
}

#[test]
fn emu_run_a_write_over_two_got_slots_names_the_first() {
    // movdqu xmmword ptr [rdi], xmm0; ret over slots at GOT and GOT + 8, from GOT and from GOT + 4.
    let regions = || {
        vec![
            Region::owned(CODE, vec![0xf3, 0x0f, 0x7f, 0x07, 0xc3], false, true),
            Region::owned(GOT, vec![0; 0x20], true, false),
        ]
    };
    let imports = vec![(GOT, "first".to_owned()), (GOT + 8, "second".to_owned())];
    for at in [GOT, GOT + 4] {
        let mapping = Mapping::from_regions(regions(), imports.clone());
        let outcome = Emulator::from_mapping(mapping, HashMap::new()).run(CODE, &case(&[&format!("rdi={at:#x}")]), 100);
        let stop = outcome.stop.expect("a stop");
        assert_eq!((stop.fault.reason, stop.fault.target), (Reason::UnsupportedInstruction, Some(GOT)), "{at:#x}");
    }
}
