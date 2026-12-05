/*
 * XRef — Unit tests of `run`: calls that never return and the panic location they pass
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use std::collections::HashMap;
use std::ops::Range;

use super::super::case::Case;
use super::super::exec::Emulator;
use super::super::mapping::{IMPORT_BASE, Mapping, Region};
use super::super::stop::{Outcome, Reason};
use super::{CODE, GOT, RODATA, USER, case, rax, reason};

const CALLEE: u64 = CODE + 0x10;
/// A `ret` outside every function range of these tests.
const ELSEWHERE: u64 = CODE + 0x20;
/// The caller's range.
const CALLER: Range<u64> = CODE..CODE + 0x0d;

/// `lea rdi, [rip + RODATA]; call CALLEE; ret` (no `ud2` after the call), `callee` at
/// [`CALLEE`] and a `ret` at [`ELSEWHERE`]. The address [`RODATA`] is a panic location.
fn run_case(callee: &[u8], functions: &[Range<u64>], case: &Case) -> Outcome {
    let mut code = vec![0x48, 0x8d, 0x3d];
    code.extend_from_slice(&u32::try_from(RODATA - (CODE + 7)).unwrap().to_le_bytes());
    code.extend_from_slice(&[0xe8, 0x04, 0, 0, 0, 0xc3]);
    code.resize(0x10, 0x90);
    code.extend_from_slice(callee);
    code.resize(0x20, 0x90);
    code.push(0xc3);
    let regions = vec![Region::owned(CODE, code, false, true), Region::owned(RODATA, vec![7; 0x10], false, false)];
    let mapping = Mapping::from_regions(regions, Vec::new()).with_functions(functions);
    let locations = HashMap::from([(RODATA, "src/lib.rs:3:5".to_owned())]);
    Emulator::from_mapping(mapping, locations).run(CODE, case, 50)
}

fn run(callee: &[u8], functions: &[Range<u64>]) -> Outcome {
    run_case(callee, functions, &Case::default())
}

/// `call ELSEWHERE` as the whole callee: its last instruction is a call, so nothing follows it.
fn call_out() -> [u8; 5] {
    let mut code = [0xe8, 0, 0, 0, 0];
    code[1] = u8::try_from(ELSEWHERE - (CALLEE + 5)).unwrap();
    code
}

#[test]
fn emu_run_a_location_passed_to_a_function_with_no_way_back_is_a_panic() {
    // A trap alone, a call with nothing after it, and the same call before padding: none comes back.
    let padded = [&call_out()[..], &[0x90, 0x90][..]].concat();
    for callee in [&[0x0f, 0x0b][..], &call_out()[..], &padded[..]] {
        let size = u64::try_from(callee.len()).unwrap();
        let stop = run(callee, &[CALLER, CALLEE..CALLEE + size]).stop.expect("a stop");
        let fault = &stop.fault;
        assert_eq!(
            (fault.reason, fault.detail.as_deref(), fault.target),
            (Reason::Panic, Some("src/lib.rs:3:5"), Some(CALLEE)),
            "{callee:x?}"
        );
        assert_eq!(stop.address, CODE + 7, "the stop is at the call");
    }
    // Without unwind tables nothing says where the function ends, so it is executed.
    assert!(run(&call_out(), &[]).returned.is_some());
    // A range that starts elsewhere says nothing about a call into its middle.
    let both = CODE..CALLEE + 5;
    assert!(run(&call_out(), std::slice::from_ref(&both)).returned.is_some());
}

#[test]
fn emu_run_a_stub_on_the_function_called_is_asked_before_the_panic_rule() {
    let mut stubbed = Case::default();
    stubbed.stub(&format!("{CALLEE:#x}=5")).unwrap();
    assert_eq!(rax(&run_case(&call_out(), &[CALLER, CALLEE..CALLEE + 5], &stubbed)), 5);
}

#[test]
fn emu_run_a_function_with_a_way_back_is_executed_whatever_it_is_passed() {
    // A `ret`; a jump out of the function's range (to the `ret` at ELSEWHERE); two `nop`s that
    // run off the end of the range into the code after it.
    let jump_out = [0xeb, u8::try_from(ELSEWHERE - (CALLEE + 2)).unwrap()];
    for callee in [&[0xc3][..], &jump_out[..], &[0x90, 0x90][..]] {
        let size = u64::try_from(callee.len()).unwrap();
        let outcome = run(callee, &[CALLER, CALLEE..CALLEE + size]);
        assert!(outcome.returned.is_some(), "{callee:x?}: {:?}", outcome.stop);
    }
    // jmp rax with rax = 0: executed, and the stop is the bad target, not a panic.
    let outcome = run(&[0xff, 0xe0], &[CALLER, CALLEE..CALLEE + 2]);
    assert_eq!(reason(&outcome), Reason::IndirectTargetUnknown);
    // nop; jmp to the nop: a loop with no call and no trap is a function to execute.
    let outcome = run(&[0x90, 0xeb, 0xfd], &[CALLER, CALLEE..CALLEE + 3]);
    assert_eq!(reason(&outcome), Reason::StepLimit);
}

#[test]
fn emu_run_a_native_helper_before_a_trap_is_executed_not_called_a_panic() {
    // lea r8, [rip + RODATA]; call qword ptr [rip + GOT] (memset); ud2: a stale location in an
    // argument register memset does not read.
    let mut code = vec![0x4c, 0x8d, 0x05];
    code.extend_from_slice(&u32::try_from(RODATA - (CODE + 7)).unwrap().to_le_bytes());
    code.extend_from_slice(&[0xff, 0x15]);
    code.extend_from_slice(&u32::try_from(GOT - (CODE + 13)).unwrap().to_le_bytes());
    code.extend_from_slice(&[0x0f, 0x0b]);
    let regions = vec![
        Region::owned(CODE, code, false, true),
        Region::owned(RODATA, vec![7; 0x10], false, false),
        Region::owned(GOT, IMPORT_BASE.to_le_bytes().to_vec(), true, false),
    ];
    let mapping = Mapping::from_regions(regions, vec![(GOT, "memset".to_owned())]);
    let locations = HashMap::from([(RODATA, "src/lib.rs:3:5".to_owned())]);
    let mut filled = case(&[&format!("rdi={USER:#x}"), "rsi=0x2a", "rdx=4"]);
    filled.mem(&format!("{USER:#x}=00000000")).unwrap();
    let outcome = Emulator::from_mapping(mapping, locations).run(CODE, &filled, 50);
    assert_eq!(outcome.writes, vec![(USER, vec![0x2a; 4])]);
    let stop = outcome.stop.expect("the trap");
    assert_eq!(stop.address, CODE + 13, "the stop is at the trap, after the helper ran");
    assert_eq!(stop.fault.detail.as_deref(), Some("ud2"), "the trap is not given the stale location");
}
