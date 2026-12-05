/*
 * XRef — Unit tests of `run` instruction forms, calls, returns and case input
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use std::collections::HashMap;

use super::super::batch;
use super::super::case::{Case, StubKey, StubRet};
use super::super::exec::Emulator;
use super::super::mapping::{IMPORT_BASE, Mapping, Region};
use super::super::memory::STACK_TOP;
use super::super::stop::{Frame, Reason};
use super::{CODE, DATA, GOT, case, rax, reason, run, run_with};

fn unsupported(code: &[u8], args: &[&str]) {
    let outcome = run(code, &case(args));
    let stop = outcome.stop.expect("a stop");
    assert_eq!((stop.fault.reason, stop.address), (Reason::UnsupportedInstruction, CODE), "{code:02x?}");
    assert_eq!(outcome.steps, 1, "{code:02x?}");
}

#[test]
fn emu_run_16_bit_stack_forms_and_eip_addressing_stop_before_running() {
    // push word 5; push word ptr [rdi]; pop word ptr [rdi]; leave (16-bit)
    for code in [&[0x66, 0x6a, 0x05][..], &[0x66, 0xff, 0x37], &[0x66, 0x8f, 0x07], &[0x66, 0xc9]] {
        unsupported(code, &["rdi=0x4000"]);
    }
    // mov eax, dword ptr [eip]
    unsupported(&[0x67, 0x8b, 0x05, 0, 0, 0, 0, 0xc3], &[]);
    // fs movsq
    unsupported(&[0x64, 0x48, 0xa5, 0xc3], &["rsi=0x4000", "rdi=0x4008"]);
    // A displacement alone addressed with 32 bits has no register to tell by: mov eax, [0x4000]
    // in its SIB and moffs forms, bt dword ptr [0x4000], esi and lea rax, [0x4000], each with
    // 0x67, stop although 0x4000 is mapped.
    let absolute_32: [&[u8]; 4] = [
        &[0x67, 0x8b, 0x04, 0x25, 0x00, 0x40, 0x00, 0x00, 0xc3],
        &[0x67, 0xa1, 0x00, 0x40, 0x00, 0x00, 0xc3],
        &[0x67, 0x0f, 0xa3, 0x34, 0x25, 0x00, 0x40, 0x00, 0x00, 0xc3],
        &[0x67, 0x48, 0x8d, 0x04, 0x25, 0x00, 0x40, 0x00, 0x00, 0xc3],
    ];
    for code in absolute_32 {
        unsupported(code, &["esi=1"]);
    }
    // The same forms with 64-bit addressing run: mov dword ptr [0x4000], 7, then each read.
    let store = [0xc7, 0x04, 0x25, 0x00, 0x40, 0x00, 0x00, 0x07, 0x00, 0x00, 0x00];
    let sib = [&store[..], &[0x8b, 0x04, 0x25, 0x00, 0x40, 0x00, 0x00, 0xc3]].concat();
    let moffs = [&store[..], &[0xa1, 0x00, 0x40, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xc3]].concat();
    assert_eq!((rax(&run(&sib, &Case::default())), rax(&run(&moffs, &Case::default()))), (7, 7));
    assert_eq!(rax(&run(&[0x48, 0x8d, 0x04, 0x25, 0x00, 0x40, 0x00, 0x00, 0xc3], &Case::default())), 0x4000);
    // push 5; pop rax; ret
    assert_eq!(rax(&run(&[0x6a, 0x05, 0x58, 0xc3], &Case::default())), 5);
    // fs stosq; ret: the destination is always es.
    assert_eq!(run(&[0x64, 0x48, 0xab, 0xc3], &case(&["rdi=0x4008", "rax=1"])).writes.len(), 1);
}

#[test]
fn emu_run_a_faulting_rep_element_counts_only_the_elements_attempted() {
    // rep movsq; ret, with an unmapped source.
    let outcome = run(&[0xf3, 0x48, 0xa5, 0xc3], &case(&["rsi=0x9000", "rdi=0x4000", "rcx=10"]));
    assert_eq!((reason(&outcome), outcome.steps), (Reason::UnmappedRead, 1));
}

#[test]
fn emu_run_shifts_by_a_count_masking_to_zero_still_zero_extend_32_bit_registers() {
    // mov rax, -1; mov cl, COUNT; shl eax/al/rax, cl; ret
    let shl = |op: &[u8], count: u8| {
        let mut code = vec![0x48, 0xc7, 0xc0, 0xff, 0xff, 0xff, 0xff, 0xb1, count];
        code.extend_from_slice(op);
        code.push(0xc3);
        rax(&run(&code, &Case::default()))
    };
    assert_eq!(shl(&[0xd3, 0xe0], 32), 0xffff_ffff);
    assert_eq!(shl(&[0xd2, 0xe0], 32), u64::MAX);
    assert_eq!(shl(&[0x48, 0xd3, 0xe0], 64), u64::MAX);
}

#[test]
fn emu_run_16_bit_double_shifts_by_16_move_the_source_in() {
    // shld/shrd ax, dx, cl; setc dl; ret
    let double = |op: u8, ax: &str| {
        let code = [0x66, 0x0f, op, 0xd0, 0x0f, 0x92, 0xc2, 0xc3];
        run(&code, &case(&[&format!("ax={ax}"), "dx=0xabcd", "cl=16"])).returned.expect("returned")
    };
    for (op, ax, carry) in [(0xa5, "0x1235", 1), (0xa5, "0x9234", 0), (0xad, "0x9234", 1), (0xad, "0x1235", 0)] {
        let returned = double(op, ax);
        assert_eq!((returned.rax & 0xffff, returned.rdx & 0xff), (0xabcd, carry), "{op:#x} {ax}");
    }
    let code = [0x66, 0x0f, 0xa5, 0xd0, 0xc3];
    assert_eq!(reason(&run(&code, &case(&["cl=17"]))), Reason::UnsupportedInstruction);
}

#[test]
fn emu_run_sse_compare_predicates_use_their_low_three_bits() {
    // cmpsd xmm0, xmm1, PREDICATE; ret
    let compare = |predicate: u8, a: &str, b: &str| {
        let code = [0xf2, 0x0f, 0xc2, 0xc1, predicate, 0xc3];
        let xmm0 = run(&code, &case(&[&format!("xmm0={a}"), &format!("xmm1={b}")])).returned.expect("returned").xmm0;
        xmm0 & u128::from(u64::MAX)
    };
    let ones = u128::from(u64::MAX);
    assert_eq!((compare(8, "1.5", "1.5"), compare(8, "1.5", "2.5")), (ones, 0));
    assert_eq!((compare(13, "2.5", "1.5"), compare(13, "1.5", "2.5")), (ones, 0));
}

#[test]
fn emu_run_an_exhausted_budget_wins_over_undecodable_bytes() {
    // nop; then 0x06 (push es), invalid in 64-bit mode
    assert_eq!(reason(&run_with(&[0x90, 0x06], &Case::default(), 1)), Reason::StepLimit);
    assert_eq!(reason(&run_with(&[0x90, 0x06], &Case::default(), 2)), Reason::UnsupportedInstruction);
}

#[test]
fn emu_run_a_bad_return_address_stops_with_the_returning_frame() {
    // call 0x1010; ret; ... 0x1010: mov qword ptr [rsp], 0x4000; ret
    let mut code = vec![0xe8, 0x0b, 0, 0, 0, 0xc3];
    code.resize(0x10, 0x90);
    code.extend_from_slice(&[0x48, 0xc7, 0x04, 0x24, 0x00, 0x40, 0, 0, 0xc3]);
    let stop = run(&code, &Case::default()).stop.expect("a stop");
    assert_eq!((stop.fault.reason, stop.address), (Reason::IndirectTargetUnknown, CODE + 0x18));
    let frames =
        vec![Frame { function: CODE + 0x10, call_site: Some(CODE) }, Frame { function: CODE, call_site: None }];
    assert_eq!(stop.frames, frames);
}

/// `OPCODE 0x1020` (a call `e8` followed by `ret`, or a tail jump `e9` followed by `ud2`, which
/// a stubbed jump must not reach); at 0x1020 a PLT stub of `getpid`.
fn plt_caller(opcode: u8) -> Vec<u8> {
    let after: &[u8] = if opcode == 0xe9 { &[0x0f, 0x0b] } else { &[0xc3] };
    let mut code = [&[opcode, 0x1b, 0, 0, 0][..], after].concat();
    code.resize(0x20, 0x90);
    code.extend_from_slice(&[0xff, 0x25]);
    code.extend_from_slice(&u32::try_from(GOT - (CODE + 0x26)).unwrap().to_le_bytes());
    code
}

const PLT: u64 = CODE + 0x20;

#[test]
fn emu_run_a_tail_jump_to_a_plt_stub_is_an_import_call() {
    for opcode in [0xe8, 0xe9] {
        let stop = run(&plt_caller(opcode), &Case::default()).stop.expect("a stop");
        assert_eq!((stop.fault.reason, stop.fault.target), (Reason::UnstubbedCall, Some(PLT)), "{opcode:#x}");
        for key in [StubKey::Addr(PLT), StubKey::Addr(GOT), StubKey::Name("getpid".to_owned())] {
            let stubbed = Case { stubs: vec![(key.clone(), StubRet::Int(42))], ..Case::default() };
            assert_eq!(rax(&run(&plt_caller(opcode), &stubbed)), 42, "{opcode:#x} {key:?}");
        }
    }
}

fn emulator(code: Vec<u8>) -> Emulator<'static> {
    let regions = vec![
        Region::owned(CODE, code, false, true),
        Region::owned(GOT, IMPORT_BASE.to_le_bytes().to_vec(), true, false),
    ];
    Emulator::from_mapping(Mapping::from_regions(regions, vec![(GOT, "getpid".to_owned())]), HashMap::new())
}

/// The `(case, status, rax)` of every line `input` prints, and the number of malformed lines.
fn cases(code: Vec<u8>, defaults: &Case, input: &[u8]) -> (Vec<(u64, String, Option<String>)>, usize) {
    let mut out = Vec::new();
    let failed = batch::run(&mut emulator(code), CODE, defaults, &mut &input[..], 100, &mut out).unwrap();
    let lines = String::from_utf8(out).unwrap();
    let summary = lines
        .lines()
        .map(|line| {
            let value: serde_json::Value = serde_json::from_str(line).unwrap();
            let rax = value["rax"].as_str().map(str::to_owned);
            (value["case"].as_u64().unwrap(), value["status"].as_str().unwrap().to_owned(), rax)
        })
        .collect();
    (summary, failed)
}

#[test]
fn emu_run_a_case_stub_wins_over_a_default_stub_of_another_alias() {
    let defaults = Case { stubs: vec![(StubKey::Addr(PLT), StubRet::Int(1))], ..Case::default() };
    let (summary, _) = cases(plt_caller(0xe8), &defaults, b"{\"stubs\": [\"getpid=2\"]}\n{}\n");
    let rax: Vec<_> = summary.into_iter().map(|(_, _, rax)| rax).collect();
    assert_eq!(rax, [Some("0x2".to_owned()), Some("0x1".to_owned())]);
    // In a list the first stub that answers the call wins, whichever alias it names.
    let input = b"{\"stubs\": [\"getpid=1\", \"0x5000=2\"]}\n{\"stubs\": [\"0x5000=2\", \"getpid=1\"]}\n";
    let (summary, _) = cases(plt_caller(0xe8), &Case::default(), input);
    let rax: Vec<_> = summary.into_iter().map(|(_, _, rax)| rax).collect();
    assert_eq!(rax, [Some("0x1".to_owned()), Some("0x2".to_owned())]);
}

#[test]
fn emu_run_two_got_slots_of_one_import_are_two_calls_in_a_case_object() {
    // A pointer slot and a PLT slot of `getpid`: a key on each answers different calls, while
    // the name answers both.
    let regions = vec![Region::owned(CODE, vec![0xc3], false, true), Region::owned(GOT, vec![0; 0x10], true, false)];
    let imports = vec![(GOT, "getpid".to_owned()), (GOT + 8, "getpid".to_owned())];
    let mut emulator = Emulator::from_mapping(Mapping::from_regions(regions, imports), HashMap::new());
    let input = b"{\"stubs\": {\"0x5000\": 1, \"0x5008\": 2}}\n{\"stubs\": {\"getpid\": 1, \"0x5008\": 2}}\n";
    let mut out = Vec::new();
    let failed = batch::run(&mut emulator, CODE, &Case::default(), &mut &input[..], 100, &mut out).unwrap();
    let text = String::from_utf8(out).unwrap();
    assert_eq!(failed, 1, "{text}");
    assert!(text.lines().nth(1).is_some_and(|line| line.contains("names one call twice")), "{text}");
}

#[test]
fn emu_run_a_case_line_that_is_not_utf8_is_an_error_line() {
    let (summary, failed) = cases(vec![0xc3], &Case::default(), b"{}\n\xff\n{}\n");
    let statuses: Vec<_> = summary.into_iter().map(|(index, status, _)| (index, status)).collect();
    assert_eq!(statuses, [(0, "returned".to_owned()), (1, "error".to_owned()), (2, "returned".to_owned())]);
    assert_eq!(failed, 1);
}

fn statuses(summary: Vec<(u64, String, Option<String>)>) -> Vec<(u64, String)> {
    summary.into_iter().map(|(index, status, _)| (index, status)).collect()
}

#[test]
fn emu_run_mem_bytes_over_code_or_a_got_slot_are_refused() {
    let emulator = emulator(vec![0xc3]);
    let mem = |text: String| {
        let mut case = Case::default();
        case.mem(&text).unwrap();
        emulator.check(&case)
    };
    assert!(mem(format!("{CODE:#x}=90")).unwrap_err().contains("code"));
    assert!(mem(format!("{:#x}=0000", CODE - 1)).is_err(), "the second byte is code");
    assert!(mem(format!("{:#x}=00", GOT + 7)).unwrap_err().contains("getpid"));
    assert!(mem(format!("{:#x}=00", GOT + 8)).is_ok());
    // The entry's return address is pushed after the bytes are written, over the 8 bytes below
    // the caller's stack: bytes there would not be what the function sees.
    let slot = STACK_TOP - 0x1008;
    assert!(mem(format!("{:#x}=0000", slot - 1)).unwrap_err().contains("return address"));
    assert!(mem(format!("{:#x}=00", slot + 7)).unwrap_err().contains("return address"));
    assert!(mem(format!("{:#x}=00", slot + 8)).is_ok() && mem(format!("{:#x}=00", slot - 1)).is_ok());
    // In a batch the case gets an error line and the next one runs.
    let lines = format!("{{\"mem\": [\"{CODE:#x}=90\"]}}\n{{}}\n");
    let (summary, failed) = cases(vec![0xc3], &Case::default(), lines.as_bytes());
    assert_eq!(statuses(summary), [(0, "error".to_owned()), (1, "returned".to_owned())]);
    assert_eq!(failed, 1);
}

#[test]
fn emu_run_a_mem_value_written_as_a_number_is_an_error_line() {
    let input = b"{\"mem\": {\"0x9000\": 1234}}\n{\"mem\": {\"0x9000\": \"1234\"}}\n";
    let (summary, failed) = cases(vec![0xc3], &Case::default(), input);
    assert_eq!(statuses(summary), [(0, "error".to_owned()), (1, "returned".to_owned())]);
    assert_eq!(failed, 1);
}

#[test]
fn emu_run_an_xmm_number_and_its_string_give_the_same_bits() {
    // movq rax, xmm0; ret
    let code = vec![0x66, 0x48, 0x0f, 0x7e, 0xc0, 0xc3];
    let input = b"{\"args\": {\"xmm0\": 1.0000000000000003}}\n{\"args\": [\"xmm0=1.0000000000000003\"]}\n";
    let (summary, _) = cases(code, &Case::default(), input);
    let expected = format!("{:#x}", "1.0000000000000003".parse::<f64>().unwrap().to_bits());
    let rax: Vec<_> = summary.into_iter().map(|(_, _, rax)| rax).collect();
    assert_eq!(rax, [Some(expected.clone()), Some(expected)]);
}

#[test]
fn emu_run_an_object_key_holding_an_equals_sign_is_an_error_line() {
    // The key would move the split: `getpid=xmm0:` and `1` are not a stub of `getpid`.
    let input = b"{\"stubs\": {\"getpid=xmm0:\": \"1\"}}\n{\"args\": {\"rax=1\": 2}}\n{\"args\": {\"rax\": 2}}\n";
    let (summary, failed) = cases(vec![0xc3], &Case::default(), input);
    assert_eq!(statuses(summary), [(0, "error".to_owned()), (1, "error".to_owned()), (2, "returned".to_owned())]);
    assert_eq!(failed, 2);
}

#[test]
fn emu_run_a_json_minus_zero_is_read_as_the_flag_reads_it() {
    // movq rax, xmm0; ret: the sign of an XMM zero is kept.
    let code = vec![0x66, 0x48, 0x0f, 0x7e, 0xc0, 0xc3];
    let (summary, failed) = cases(code, &Case::default(), b"{\"args\": {\"xmm0\": -0}}\n");
    assert_eq!((summary[0].2.as_deref(), failed), (Some("0x8000000000000000"), 0));
    // An integer register takes `-0` as zero, as `--arg rax=-0` does.
    let (summary, failed) = cases(vec![0xc3], &Case::default(), b"{\"args\": {\"rax\": -0}}\n");
    assert_eq!((summary[0].2.as_deref(), failed), (Some("0x0"), 0));
}

#[test]
fn emu_run_a_plt_stub_with_an_operand_size_prefix_is_not_an_import() {
    // call 0x1020; ret; at 0x1020: data16 jmp qword ptr [rip + GOT]
    let mut code = vec![0xe8, 0x1b, 0, 0, 0, 0xc3];
    code.resize(0x20, 0x90);
    code.extend_from_slice(&[0x66, 0xff, 0x25]);
    code.extend_from_slice(&u32::try_from(GOT - (CODE + 0x27)).unwrap().to_le_bytes());
    let stubbed = Case { stubs: vec![(StubKey::Name("getpid".to_owned()), StubRet::Int(42))], ..Case::default() };
    let stop = run(&code, &stubbed).stop.expect("a stop");
    assert_eq!((stop.fault.reason, stop.address), (Reason::UnsupportedInstruction, PLT));
}

#[test]
fn emu_run_a_taken_branch_out_of_the_code_stops_at_the_branch() {
    // xor eax, eax; jz far outside the image; ret
    let code = [0x31, 0xc0, 0x0f, 0x84, 0, 0, 0x10, 0, 0xc3];
    let stop = run(&code, &Case::default()).stop.expect("a stop");
    assert_eq!((stop.fault.reason, stop.address), (Reason::IndirectTargetUnknown, CODE + 2));
    assert_eq!(stop.fault.target, Some(CODE + 8 + 0x10_0000));
    assert!(!stop.instruction.is_empty(), "the branch is shown");
    // With the budget spent on the branch the bad target is still what is reported.
    assert_eq!(reason(&run_with(&code, &Case::default(), 2)), Reason::IndirectTargetUnknown);
    // xor eax, eax; jnz the same place; ret: a branch not taken is not judged.
    assert_eq!(rax(&run(&[0x31, 0xc0, 0x0f, 0x85, 0, 0, 0x10, 0, 0xc3], &Case::default())), 0);
}

#[test]
fn emu_run_a_jump_into_the_zero_filled_rest_of_a_code_segment_leaves_the_code() {
    // jmp 0x1080 and jmp 0x10c0 in a code segment of 0x100 bytes in memory and 5 in the file,
    // its copy grown to 0x88 bytes as for a relocated slot in its tail: no code is fetched past
    // the file bytes, so each jump stops at the jump, inside the grown copy or past it.
    for (offset, target) in [(0x7b_u8, 0x1080), (0xbb, 0x10c0)] {
        let mut bytes = vec![0xe9, offset, 0, 0, 0];
        bytes.resize(0x88, 0);
        let code = Region { start: CODE, bytes: bytes.into(), stored: 5, size: 0x100, writable: false, exec: true };
        let mapping = Mapping::from_regions(vec![code], Vec::new());
        let outcome = Emulator::from_mapping(mapping, HashMap::new()).run(CODE, &Case::default(), 100);
        let stop = outcome.stop.expect("a stop");
        assert_eq!(
            (stop.fault.reason, stop.address, stop.fault.target),
            (Reason::IndirectTargetUnknown, CODE, Some(target))
        );
    }
}

#[test]
fn emu_run_a_shift_by_zero_of_read_only_memory_faults_as_on_the_processor() {
    // shl dword ptr [rdi], cl and shl dword ptr [rdi], 0 with cl = 0: the processor checks the
    // write although the value stays, so a read-only destination faults; writable memory is
    // left as it was and nothing is reported written.
    for code in [&[0xd3, 0x27, 0xc3][..], &[0xc1, 0x27, 0x00, 0xc3]] {
        assert_eq!(reason(&run(code, &case(&["rdi=0x3000"]))), Reason::WriteToReadonly);
        let outcome = run(code, &case(&[&format!("rdi={DATA:#x}")]));
        assert!(outcome.stop.is_none() && outcome.writes.is_empty(), "{:?}", outcome.writes);
    }
}

#[test]
fn emu_run_a_case_object_that_names_one_destination_twice_is_an_error_line() {
    // The keys of an object have no order: `rax` and `eax` are one register, `16` and `0x10`
    // one stub, `getpid` and its GOT slot one call, and two byte ranges that overlap one byte.
    // A key written twice is seen although `Value` keeps one of the two, and so is a field
    // written twice. The list forms apply in order; an empty `mem` entry writes no byte.
    let lines = [
        ("{\"args\": {\"rax\": 1, \"eax\": 2}}", "error"),
        ("{\"stubs\": {\"16\": 1, \"0x10\": 2}}", "error"),
        ("{\"stubs\": {\"getpid\": 1, \"0x5000\": 2}}", "error"),
        ("{\"mem\": {\"0x9000\": \"0011\", \"0x9001\": \"22\"}}", "error"),
        ("{\"args\": {\"rax\": 1, \"rax\": 2}}", "error"),
        ("{\"args\": [\"rax=1\"], \"args\": [\"rax=2\"]}", "error"),
        ("{\"args\": [\"rax=1\", \"eax=2\"]}", "returned"),
        ("{\"stubs\": [\"getpid=1\", \"0x5000=2\"]}", "returned"),
        ("{\"args\": {\"rax\": 1, \"xmm0\": 2}, \"mem\": {\"0x9000\": \"00\", \"0x9001\": \"22\"}}", "returned"),
        ("{\"mem\": {\"0x9000\": \"0011\", \"0x9001\": \"\"}}", "returned"),
    ];
    let input = lines.iter().map(|(line, _)| *line).collect::<Vec<_>>().join("\n");
    let (summary, failed) = cases(vec![0xc3], &Case::default(), input.as_bytes());
    let expected: Vec<(u64, String)> =
        lines.iter().enumerate().map(|(at, (_, status))| (at as u64, (*status).to_owned())).collect();
    assert_eq!(statuses(summary), expected);
    assert_eq!(failed, 6);
    // The error line says which field and what to do instead.
    let mut out = Vec::new();
    let line = b"{\"args\": {\"rax\": 1, \"eax\": 2}}\n";
    batch::run(&mut emulator(vec![0xc3]), CODE, &Case::default(), &mut &line[..], 100, &mut out).unwrap();
    let text = String::from_utf8(out).unwrap();
    assert!(text.contains("`args` names one register twice; give a list"), "{text}");
}

#[test]
fn emu_run_stub_keys_clash_only_on_a_route_one_call_can_take() {
    // The PLT stub at 0x1020 and the GOT slot at 0x5000 both answer a call through the stub; the
    // stub and the slot's synthetic address never answer the same call.
    let lines = [
        ("{\"stubs\": {\"0x1020\": 1, \"0x5000\": 2}}", "error"),
        ("{\"stubs\": {\"0x1020\": 1, \"0xfffff00000000000\": 2}}", "returned"),
        ("\u{a0}", "error"),
    ];
    let input = lines.iter().map(|(line, _)| *line).collect::<Vec<_>>().join("\n");
    let (summary, failed) = cases(plt_caller(0xe8), &Case::default(), input.as_bytes());
    let expected: Vec<(u64, String)> =
        lines.iter().enumerate().map(|(at, (_, status))| (at as u64, (*status).to_owned())).collect();
    assert_eq!((statuses(summary), failed), (expected, 2));
}

#[test]
fn emu_run_a_call_out_of_the_image_with_a_location_in_hand_is_no_panic() {
    // mov edi, 0x3000 (a panic location); call far outside the image; ud2
    let code = [0xbf, 0x00, 0x30, 0x00, 0x00, 0xe8, 0x00, 0x00, 0x10, 0x00, 0x0f, 0x0b];
    let stop = run(&code, &Case::default()).stop.expect("a stop");
    assert_eq!((stop.fault.reason, stop.address), (Reason::IndirectTargetUnknown, CODE + 5));
}
