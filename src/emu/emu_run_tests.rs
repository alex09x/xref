/*
 * XRef — Unit tests of the `run` interpreter on hand-assembled code
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod flags;
mod memory_edges;
mod panics;
mod review;
mod sse;

use std::collections::HashMap;

use super::case::{Case, StubKey, StubRet};
use super::exec::Emulator;
use super::mapping::{IMPORT_BASE, Mapping, Region};
use super::stop::{Frame, Outcome, Reason};

const CODE: u64 = 0x1000;
const RODATA: u64 = 0x3000;
const DATA: u64 = 0x4000;
const GOT: u64 = 0x5000;
const USER: u64 = 0x5000_0000_0000;

/// Run `code` (at 0x1000) with a read-only page at 0x3000, a writable one at 0x4000 and a GOT
/// slot for `getpid` at 0x5000; the location at 0x3000 is a panic location.
fn run_with(code: &[u8], case: &Case, max_steps: u64) -> Outcome {
    let region = Region::owned;
    let mapping = Mapping::from_regions(
        vec![
            region(CODE, code.to_vec(), false, true),
            region(RODATA, vec![7; 0x1000], false, false),
            region(DATA, vec![0; 0x100], true, false),
            region(GOT, IMPORT_BASE.to_le_bytes().to_vec(), true, false),
        ],
        vec![(GOT, "getpid".to_owned())],
    );
    let locations = HashMap::from([(RODATA, "src/lib.rs:3:5".to_owned())]);
    Emulator::from_mapping(mapping, locations).run(CODE, case, max_steps)
}

fn run(code: &[u8], case: &Case) -> Outcome {
    run_with(code, case, 1000)
}

fn case(args: &[&str]) -> Case {
    let mut case = Case::default();
    for arg in args {
        case.arg(arg).unwrap();
    }
    case
}

fn rax(outcome: &Outcome) -> u64 {
    outcome.returned.unwrap_or_else(|| panic!("stopped: {:?}", outcome.stop)).rax
}

fn reason(outcome: &Outcome) -> Reason {
    outcome.stop.as_ref().expect("a stop").fault.reason
}

#[test]
fn partial_register_writes_merge_and_32_bit_writes_zero_extend() {
    // mov rax, -1; mov al, 0x12; mov ah, 0x34; ret
    let code = [0x48, 0xc7, 0xc0, 0xff, 0xff, 0xff, 0xff, 0xb0, 0x12, 0xb4, 0x34, 0xc3];
    assert_eq!(rax(&run(&code, &Case::default())), 0xffff_ffff_ffff_3412);
    // mov rax, -1; mov eax, 5; ret
    let code = [0x48, 0xc7, 0xc0, 0xff, 0xff, 0xff, 0xff, 0xb8, 5, 0, 0, 0, 0xc3];
    assert_eq!(rax(&run(&code, &Case::default())), 5);
}

#[test]
fn a_false_cmov_still_zero_extends_its_32_bit_destination() {
    // mov rax, -1; xor ecx, ecx; cmovne eax, ecx; ret
    let code = [0x48, 0xc7, 0xc0, 0xff, 0xff, 0xff, 0xff, 0x31, 0xc9, 0x0f, 0x45, 0xc1, 0xc3];
    assert_eq!(rax(&run(&code, &Case::default())), 0xffff_ffff);
}

#[test]
fn bsf_of_zero_keeps_the_destination() {
    // mov eax, 5; xor ecx, ecx; bsf rax, rcx; ret
    let code = [0xb8, 5, 0, 0, 0, 0x31, 0xc9, 0x48, 0x0f, 0xbc, 0xc1, 0xc3];
    assert_eq!(rax(&run(&code, &Case::default())), 5);
}

#[test]
fn a_zero_divisor_is_a_divide_fault_at_the_div() {
    // xor edx, edx; mov eax, 1; xor ecx, ecx; div ecx; ret
    let code = [0x31, 0xd2, 0xb8, 1, 0, 0, 0, 0x31, 0xc9, 0xf7, 0xf1, 0xc3];
    let outcome = run(&code, &Case::default());
    assert_eq!(reason(&outcome), Reason::DivideFault);
    let stop = outcome.stop.unwrap();
    assert_eq!((stop.address, stop.instruction.as_str()), (CODE + 9, "div ecx"));
}

#[test]
fn memory_faults_name_their_kind() {
    // mov dword ptr [rdi], eax; ret
    let store = [0x89, 0x07, 0xc3];
    assert_eq!(reason(&run(&store, &case(&["rdi=0x3000"]))), Reason::WriteToReadonly);
    assert_eq!(reason(&run(&store, &case(&["rdi=0x9000"]))), Reason::UnmappedWrite);
    // mov rax, qword ptr [rdi]; ret
    let load = [0x48, 0x8b, 0x07, 0xc3];
    assert_eq!(reason(&run(&load, &case(&["rdi=0x9000"]))), Reason::UnmappedRead);
    assert_eq!(rax(&run(&load, &case(&["rdi=0x3000"]))), 0x0707_0707_0707_0707);
}

#[test]
fn writes_outside_the_stack_are_merged_and_stack_writes_are_not_reported() {
    // mov dword ptr [rdi], 0x11223344; mov dword ptr [rdi+4], eax; push rax; pop rcx; ret
    let code = [0xc7, 0x07, 0x44, 0x33, 0x22, 0x11, 0x89, 0x47, 0x04, 0x50, 0x59, 0xc3];
    for base in [DATA, USER] {
        let mut case = case(&[&format!("rdi={base:#x}"), "eax=0xaabbccdd"]);
        case.mem(&format!("{USER:#x}=00")).unwrap();
        let outcome = run(&code, &case);
        assert_eq!(rax(&outcome), 0xaabb_ccdd);
        assert_eq!(outcome.writes, vec![(base, vec![0x44, 0x33, 0x22, 0x11, 0xdd, 0xcc, 0xbb, 0xaa])]);
    }
}

#[test]
fn mem_bytes_are_readable_through_a_pointer_argument() {
    // movzx eax, byte ptr [rdi]; add rax, qword ptr [rdi+8]; ret
    let code = [0x0f, 0xb6, 0x07, 0x48, 0x03, 0x47, 0x08, 0xc3];
    let mut case = case(&[&format!("rdi={USER:#x}")]);
    case.mem(&format!("{USER:#x}=05000000000000000a00000000000000")).unwrap();
    assert_eq!(rax(&run(&code, &case)), 15);
}

/// call 0x1010; ret; (nops); 0x1010: call qword ptr [rip -> 0x5000]; ret
fn import_caller() -> Vec<u8> {
    let mut code = vec![0xe8, 0x0b, 0, 0, 0, 0xc3];
    code.resize(0x10, 0x90);
    code.extend_from_slice(&[0xff, 0x15]);
    code.extend_from_slice(&u32::try_from(GOT - 0x1016).unwrap().to_le_bytes());
    code.push(0xc3);
    code
}

#[test]
fn an_unstubbed_import_stops_with_its_name_slot_and_call_stack() {
    let outcome = run(&import_caller(), &Case::default());
    let stop = outcome.stop.expect("a stop");
    assert_eq!(stop.fault.reason, Reason::UnstubbedCall);
    assert_eq!((stop.fault.detail.as_deref(), stop.fault.target), (Some("getpid"), Some(GOT)));
    assert_eq!(stop.address, 0x1010);
    let frames = vec![Frame { function: 0x1010, call_site: Some(CODE) }, Frame { function: CODE, call_site: None }];
    assert_eq!(stop.frames, frames);
}

#[test]
fn a_stub_by_name_or_slot_answers_the_import() {
    for key in [StubKey::Name("getpid".to_owned()), StubKey::Addr(GOT)] {
        let case = Case { stubs: vec![(key, StubRet::Int(42))], ..Case::default() };
        let outcome = run(&import_caller(), &case);
        assert_eq!(rax(&outcome), 42);
        assert_eq!(outcome.steps, 4);
    }
}

#[test]
fn a_noreturn_call_passing_a_panic_location_is_a_panic() {
    // mov rdx, 0x3000; call 0x1020; ud2; ... 0x1020: ret
    let mut code = vec![0x48, 0xc7, 0xc2, 0x00, 0x30, 0, 0, 0xe8, 0x14, 0, 0, 0, 0x0f, 0x0b];
    code.resize(0x20, 0x90);
    code.push(0xc3);
    let stop = run(&code, &Case::default()).stop.expect("a stop");
    assert_eq!((stop.fault.reason, stop.address), (Reason::Panic, CODE + 7));
    assert_eq!(stop.fault.detail.as_deref(), Some("src/lib.rs:3:5"));
    // Without the location the call returns and the `ud2` itself is the panic.
    code[3] = 0x10;
    let stop = run(&code, &Case::default()).stop.expect("a stop");
    assert_eq!((stop.fault.reason, stop.address), (Reason::Panic, CODE + 12));
}

#[test]
fn repeated_comparisons_end_at_what_they_look_for() {
    // xor eax, eax; mov rcx, -1; repne scasb; mov rax, -2; sub rax, rcx; ret
    let length = [
        0x31, 0xc0, 0x48, 0xc7, 0xc1, 0xff, 0xff, 0xff, 0xff, 0xf2, 0xae, 0x48, 0xc7, 0xc0, 0xfe, 0xff, 0xff, 0xff,
        0x48, 0x29, 0xc8, 0xc3,
    ];
    let mut text = case(&["rdi=0x4000"]);
    text.mem("0x4000=61626300").unwrap();
    assert_eq!(rax(&run(&length, &text)), 3);
    // Nothing there is 0: the step limit ends the search.
    assert_eq!(reason(&run_with(&length, &case(&["rdi=0x3000"]), 100)), Reason::StepLimit);
    // xor eax, eax; repe cmpsb; setne al; add rax, rcx; ret
    let differs = [0x31, 0xc0, 0xf3, 0xa6, 0x0f, 0x95, 0xc0, 0x48, 0x01, 0xc8, 0xc3];
    let mut same = case(&["rdi=0x4000", "rsi=0x4010", "rcx=4"]);
    same.mem("0x4000=61626364").unwrap();
    same.mem("0x4010=61626364").unwrap();
    assert_eq!(rax(&run(&differs, &same)), 0);
    let mut other = case(&["rdi=0x4000", "rsi=0x4010", "rcx=4"]);
    other.mem("0x4000=61626364").unwrap();
    other.mem("0x4010=61006364").unwrap();
    // 1 for the difference, and 2 of 4 bytes are left.
    assert_eq!(rax(&run(&differs, &other)), 3);
    // lodsb; ret
    let mut byte = case(&["rsi=0x4000", "rax=0x1200"]);
    byte.mem("0x4000=7f").unwrap();
    assert_eq!(rax(&run(&[0xac, 0xc3], &byte)), 0x127f);
}

#[test]
fn rep_stosb_fills_and_counts_each_element() {
    // rep stosb; ret
    let outcome = run(&[0xf3, 0xaa, 0xc3], &case(&["rdi=0x4000", "rcx=5", "al=0xab"]));
    assert_eq!(outcome.writes, vec![(DATA, vec![0xab; 5])]);
    assert_eq!(outcome.steps, 6);
    let limited = run_with(&[0xf3, 0xaa, 0xc3], &case(&["rdi=0x4000", "rcx=500"]), 100);
    assert_eq!(reason(&limited), Reason::StepLimit);
}

#[test]
fn control_flow_stops() {
    // jmp rax
    assert_eq!(reason(&run(&[0xff, 0xe0], &case(&["rax=0x4000"]))), Reason::IndirectTargetUnknown);
    // jmp $
    assert_eq!(reason(&run_with(&[0xeb, 0xfe], &Case::default(), 50)), Reason::StepLimit);
    // vaddsd xmm0, xmm0, xmm1 (VEX)
    assert_eq!(reason(&run(&[0xc5, 0xfb, 0x58, 0xc1], &Case::default())), Reason::UnsupportedInstruction);
    // syscall
    assert_eq!(reason(&run(&[0x0f, 0x05], &Case::default())), Reason::Syscall);
}

#[test]
fn bt_with_a_register_offset_addresses_beyond_the_operand() {
    // bt dword ptr [rdi], esi; setc al; ret
    let code = [0x0f, 0xa3, 0x37, 0x0f, 0x92, 0xc0, 0xc3];
    let mut set = case(&["rdi=0x4000", "esi=40"]);
    set.mem("0x4005=01").unwrap();
    assert_eq!(rax(&run(&code, &set)), 1);
    assert_eq!(rax(&run(&code, &case(&["rdi=0x4000", "esi=8"]))), 0);
}

#[test]
fn xmm_moves_round_trip_through_the_stack() {
    // movq xmm1, rdi; movups [rsp-16], xmm1; movq rax, xmm1; mov rdx, [rsp-16]; ret
    let code = [
        0x66, 0x48, 0x0f, 0x6e, 0xcf, 0x0f, 0x11, 0x4c, 0x24, 0xf0, 0x66, 0x48, 0x0f, 0x7e, 0xc8, 0x48, 0x8b, 0x54,
        0x24, 0xf0, 0xc3,
    ];
    let returned = run(&code, &case(&["rdi=0x1122334455667788"])).returned.expect("returned");
    assert_eq!((returned.rax, returned.rdx), (0x1122_3344_5566_7788, 0x1122_3344_5566_7788));
}

#[test]
fn case_values_parse_with_their_widths() {
    let parsed = case(&["edi=-1", "rsi=0x10", "xmm0=1.5", "xmm1=f32:1.5", "xmm2=bits:0x7"]);
    assert_eq!(parsed.gprs, vec![(7, 0xffff_ffff), (6, 0x10)]);
    assert_eq!(parsed.xmms, vec![(0, u128::from(1.5f64.to_bits())), (1, u128::from(1.5f32.to_bits())), (2, 7)]);
    assert!(Case::default().arg("rsp=1").is_err());
    assert!(Case::default().arg("al=256").is_err());
    assert!(Case::default().arg("eax=-2147483649").is_err());
    let mut stubbed = Case::default();
    stubbed.stub("0x1030=xmm0:2.5").unwrap();
    stubbed.stub("getpid=-1").unwrap();
    assert_eq!(stubbed.stubs[0], (StubKey::Addr(0x1030), StubRet::Xmm(u128::from(2.5f64.to_bits()))));
    assert_eq!(stubbed.stubs[1], (StubKey::Name("getpid".to_owned()), StubRet::Int(u64::MAX)));
}
