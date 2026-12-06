/*
 * XRef — Flag and edge-semantics tests of the `run` interpreter
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use super::super::alu::{AF, CF, OF, PF, SF, Shift, ZF, add, double_shift, shift, sub};
use super::super::muldiv::{divide, multiply};
use super::{DATA, case, rax, run};

#[test]
fn add_and_sub_set_all_six_flags() {
    assert_eq!(add(0x7f, 1, false, 8), (0x80, OF | SF | AF));
    assert_eq!(add(0xff, 1, false, 8), (0, CF | ZF | AF | PF));
    assert_eq!(add(u64::MAX, 0, true, 64), (0, CF | ZF | AF | PF));
    assert_eq!(sub(0, 1, false, 64), (u64::MAX, CF | SF | AF | PF));
    assert_eq!(sub(0x80, 1, false, 8), (0x7f, OF | AF));
    assert_eq!(sub(0, 0, true, 32), (0xffff_ffff, CF | SF | AF | PF));
    assert_eq!(sub(5, 5, false, 16), (0, ZF | PF));
}

#[test]
fn shifts_follow_the_count_mask_and_leave_flags_on_zero() {
    assert_eq!(shift(Shift::Shl, 0x80, 1, 8), (0, CF | OF | ZF | PF, 0x8d5));
    // A masked count of zero changes neither the value nor any flag.
    assert_eq!(shift(Shift::Shl, 5, 32, 32), (5, 0, 0));
    assert_eq!(shift(Shift::Shr, 5, 64, 64), (5, 0, 0));
    // An 8-bit operand shifted by its width moves its low bit into CF; beyond it CF is clear.
    assert_eq!(shift(Shift::Shl, 1, 8, 8).0, 0);
    assert_eq!(shift(Shift::Shl, 1, 8, 8).1 & CF, CF);
    assert_eq!(shift(Shift::Shl, 1, 9, 8).1 & CF, 0);
    assert_eq!(shift(Shift::Shr, 0x81, 1, 8), (0x40, CF | OF, 0x8d5));
    assert_eq!(shift(Shift::Sar, 0x80, 7, 8).0, 0xff);
    assert_eq!(shift(Shift::Sar, 0x80, 7, 8).1 & CF, 0);
    assert_eq!(shift(Shift::Sar, 0x80, 31, 8), (0xff, CF | SF | PF, 0x8d5));
    assert_eq!(shift(Shift::Rol, 0x81, 1, 8), (0x03, CF | OF, CF | OF));
    assert_eq!(shift(Shift::Ror, 0x01, 1, 8), (0x80, CF | OF, CF | OF));
    // An 8-bit rotate by 8 keeps the value but still sets CF from it.
    assert_eq!(shift(Shift::Rol, 0x81, 8, 8), (0x81, CF, CF | OF));
}

#[test]
fn double_shifts_carry_the_last_bit_out() {
    assert_eq!(double_shift(true, 0x8000_0000, 0xffff_ffff, 1, 32), Some((1, CF | OF, 0x8d5)));
    assert_eq!(double_shift(false, 1, 0, 1, 64), Some((0, CF | ZF | PF, 0x8d5)));
    assert_eq!(double_shift(true, 1, 0, 0, 64), Some((1, 0, 0)));
    assert_eq!(double_shift(true, 1, 0, 17, 16), None);
}

#[test]
fn multiply_overflow_and_divide_faults() {
    assert_eq!(multiply(u64::MAX, 2, 64, false), (u64::MAX - 1, 1, true));
    assert_eq!(multiply(u64::MAX, u64::MAX, 64, true), (1, 0, false));
    assert!(multiply(i64::MIN.cast_unsigned(), u64::MAX, 64, true).2);
    assert_eq!(multiply(0x10, 0x10, 8, false), (0, 1, true));
    assert_eq!(divide(0, 7, 0, 64, false), None);
    assert_eq!(divide(1, 0, 1, 64, false), None);
    assert_eq!(divide(u64::MAX, i64::MIN.cast_unsigned(), u64::MAX, 64, true), None);
    assert_eq!(divide(u64::MAX, (-7i64).cast_unsigned(), 2, 64, true), Some(((-3i64).cast_unsigned(), u64::MAX)));
    assert_eq!(divide(0, 0xffff_ffff, 0x10, 32, false), Some((0x0fff_ffff, 0xf)));
}

#[test]
fn adc_and_sbb_chain_through_the_carry() {
    // add rax, rcx; adc rdx, 0; ret  (rax = MAX, rcx = 1: the carry reaches rdx)
    let code = [0x48, 0x01, 0xc8, 0x48, 0x83, 0xd2, 0x00, 0xc3];
    let returned = run(&code, &case(&["rax=-1", "rcx=1", "rdx=5"])).returned.expect("returned");
    assert_eq!((returned.rax, returned.rdx), (0, 6));
    // cmp rdi, rsi; sbb eax, eax; ret  (all ones when rdi < rsi)
    let code = [0x48, 0x39, 0xf7, 0x19, 0xc0, 0xc3];
    assert_eq!(rax(&run(&code, &case(&["rdi=1", "rsi=2"]))), 0xffff_ffff);
    assert_eq!(rax(&run(&code, &case(&["rdi=2", "rsi=1"]))), 0);
}

#[test]
fn xadd_gives_the_old_value_to_its_source_and_the_sum_to_its_destination() {
    // xadd rcx, rax; mov rdx, rcx; ret
    let code = [0x48, 0x0f, 0xc1, 0xc1, 0x48, 0x89, 0xca, 0xc3];
    let returned = run(&code, &case(&["rax=5", "rcx=7"])).returned.expect("returned");
    assert_eq!((returned.rax, returned.rdx), (7, 12));
    // xadd qword ptr [rax], rax; ret: the sum is stored where rax pointed before it changed.
    let mut seeded = case(&[&format!("rax={DATA:#x}")]);
    seeded.mem(&format!("{DATA:#x}=0500000000000000")).unwrap();
    let outcome = run(&[0x48, 0x0f, 0xc1, 0x00, 0xc3], &seeded);
    assert_eq!(outcome.writes, vec![(DATA, (DATA + 5).to_le_bytes().to_vec())]);
    assert_eq!(rax(&outcome), 5);
    // xadd dword ptr [rax], eax; ret: four bytes stored, and eax zero-extends into rax.
    let mut seeded = case(&[&format!("rax={DATA:#x}")]);
    seeded.mem(&format!("{DATA:#x}=05000000ffffffff")).unwrap();
    let outcome = run(&[0x0f, 0xc1, 0x00, 0xc3], &seeded);
    let sum = u32::try_from(DATA + 5).unwrap().to_le_bytes().to_vec();
    assert_eq!((rax(&outcome), outcome.writes), (5, vec![(DATA, sum)]));
}

#[test]
fn cmpxchg_stores_on_equal_and_loads_the_accumulator_otherwise() {
    // lock cmpxchg qword ptr [rdi], rcx; sete dl; ret  (the quadword at DATA is zero)
    let code = [0xf0, 0x48, 0x0f, 0xb1, 0x0f, 0x0f, 0x94, 0xc2, 0xc3];
    let at = format!("rdi={DATA:#x}");
    let stored = run(&code, &case(&[&at, "rax=0", "rcx=9"]));
    let returned = stored.returned.expect("returned");
    assert_eq!((returned.rax, returned.rdx), (0, 1));
    assert_eq!(stored.writes, vec![(DATA, vec![9, 0, 0, 0, 0, 0, 0, 0])]);
    let loaded = run(&code, &case(&[&at, "rax=3", "rcx=9"]));
    let returned = loaded.returned.expect("returned");
    assert_eq!((returned.rax, returned.rdx), (0, 0), "the accumulator takes the destination");
    assert_eq!(loaded.writes, vec![(DATA, vec![0; 8])], "the destination is written back as it was");
    // cmpxchg ecx, edx; ret: a 32-bit load zero-extends rax, a 32-bit store leaves it whole.
    let code = [0x0f, 0xb1, 0xd1, 0xc3];
    assert_eq!(rax(&run(&code, &case(&["rax=0xffffffff00000001", "rcx=2", "rdx=7"]))), 2);
    assert_eq!(rax(&run(&code, &case(&["rax=0xffffffff00000002", "rcx=2", "rdx=7"]))), 0xffff_ffff_0000_0002);
    // cmpxchg ecx, edx; mov rax, rcx; ret: a miss leaves the destination register whole, a hit
    // writes its low half and clears the rest.
    let code = [0x0f, 0xb1, 0xd1, 0x48, 0x89, 0xc8, 0xc3];
    let whole = "rcx=0x1111222200000002";
    assert_eq!(rax(&run(&code, &case(&["rax=1", whole, "rdx=7"]))), 0x1111_2222_0000_0002);
    assert_eq!(rax(&run(&code, &case(&["rax=2", whole, "rdx=7"]))), 7);
}

#[test]
fn signed_conditions_read_sign_and_overflow() {
    // cmp rdi, rsi; setl al; ret
    let code = [0x48, 0x39, 0xf7, 0x0f, 0x9c, 0xc0, 0xc3];
    assert_eq!(rax(&run(&code, &case(&["rdi=0x8000000000000000", "rsi=1"]))), 1);
    assert_eq!(rax(&run(&code, &case(&["rdi=0x7fffffffffffffff", "rsi=-1"]))), 0);
}
