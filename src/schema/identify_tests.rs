/*
 * XRef — tests of reading serde's field identifier
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use std::collections::{BTreeMap, BTreeSet};

use iced_x86::{Instruction, InstructionInfoFactory};

use super::{read, resolve};

#[path = "identify_join_tests.rs"]
mod join;

const NAMES: [&[u8]; 4] = [b"displayName", b"quoteToken", b"updater", b"extension"];

/// `quoteToken` as two numbers xored with the key, then `mov bpl, 1; jmp`.
const QUOTE_TOKEN: &[u8] = &[
    0x49, 0x8b, 0x07, // mov rax, [r15]
    0x48, 0xb9, 0x71, 0x75, 0x6f, 0x74, 0x65, 0x54, 0x6f, 0x6b, // mov rcx, "quoteTok"
    0x48, 0x31, 0xc8, // xor rax, rcx
    0x41, 0x0f, 0xb7, 0x4f, 0x08, // movzx ecx, word ptr [r15+8]
    0x48, 0x81, 0xf1, 0x65, 0x6e, 0x00, 0x00, // xor rcx, "en"
    0x48, 0x09, 0xc1, // or rcx, rax
    0x75, 0x00, // jne
    0x40, 0xb5, 0x01, // mov bpl, 1
    0xeb, 0x00, // jmp
];

/// `updater` as two overlapping four-byte numbers, then `mov bpl, 2; jmp`.
const UPDATER: &[u8] = &[
    0xb8, 0x75, 0x70, 0x64, 0x61, // mov eax, "upda"
    0x41, 0x33, 0x07, // xor eax, [r15]
    0xb9, 0x61, 0x74, 0x65, 0x72, // mov ecx, "ater"
    0x41, 0x33, 0x4f, 0x03, // xor ecx, [r15+3]
    0x09, 0xc1, // or ecx, eax
    0x75, 0x00, // jne
    0x40, 0xb5, 0x02, // mov bpl, 2
    0xeb, 0x00, // jmp
];

/// `extension`, the index set before its last byte is compared.
const EXTENSION: &[u8] = &[
    0x48, 0x8b, 0x06, // mov rax, [rsi]
    0x48, 0xb9, 0x65, 0x78, 0x74, 0x65, 0x6e, 0x73, 0x69, 0x6f, // mov rcx, "extensio"
    0x48, 0x31, 0xc8, // xor rax, rcx
    0x75, 0x00, // jne
    0xb0, 0x03, // mov al, 3
    0x80, 0x7e, 0x08, 0x6e, // cmp byte ptr [rsi+8], 'n'
    0x75, 0x00, // jne
    0xeb, 0x00, // jmp
];

/// No name matched: the index past the last field, `__ignore`.
const IGNORED: &[u8] = &[
    0x40, 0xb5, 0x04, // mov bpl, 4
    0xeb, 0x00, // jmp
];

/// `movzx ecx, bpl; movzx edx, al`: where the runs go, the code that takes the index.
const TAKES: [u8; 7] = [0x40, 0x0f, 0xb6, 0xcd, 0x0f, 0xb6, 0xd0];

/// `pieces` one after another, the jump each ends with going to [`TAKES`] after the last.
fn joined(pieces: &[&[u8]]) -> Vec<u8> {
    let mut code = Vec::new();
    let mut ends = Vec::new();
    for piece in pieces {
        code.extend_from_slice(piece);
        ends.push(code.len());
    }
    for end in ends {
        code[end - 1] = (code.len() - end).to_le_bytes()[0];
    }
    code.extend(TAKES);
    code
}

fn decoded(bytes: &[u8]) -> Vec<Instruction> {
    let mut listing = Vec::new();
    crate::scan::decode(bytes, 0x1000, |ins| listing.push(*ins));
    listing
}

/// What `bytes` give, closed by a `ret` that the last jump of the code lands on.
fn given(bytes: &[u8], count: usize) -> Vec<(usize, usize)> {
    let code = [bytes, &[0xc3]].concat();
    read(&decoded(&code), &NAMES, count, &mut InstructionInfoFactory::new())
}

#[test]
fn schema_identifier_runs_give_the_index_of_the_name_they_compare() {
    let code = joined(&[QUOTE_TOKEN, UPDATER, EXTENSION, IGNORED]);
    let found = given(&code, 4);
    assert_eq!(found, [(1, 1), (2, 2), (3, 3)]);
    // The one name compared nowhere takes the index left over.
    let mut seen: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for (name, value) in found {
        seen.entry(name).or_default().insert(value);
    }
    assert_eq!(resolve(&seen, 4, 4), (vec![Some(0), Some(1), Some(2), Some(3)], vec![]));
}

#[test]
fn schema_identifier_reads_a_byte_by_byte_compare() {
    let mut code = Vec::new();
    for (offset, byte) in (0u8..).zip(NAMES[0]) {
        // cmp byte ptr [rsi+offset], byte; jne
        code.extend(if offset == 0 { vec![0x80, 0x3e, *byte] } else { vec![0x80, 0x7e, offset, *byte] });
        code.extend([0x75, 0x00]);
    }
    code.extend([0x31, 0xc0, 0xc3]); // xor eax, eax; ret
    assert_eq!(given(&code, 4), [(0, 0)]);
}

#[test]
fn schema_identifier_ignores_a_number_set_before_a_call() {
    // lea rdi, [name]; mov esi, 11; call missing_field; jmp: a report, not an index.
    let code = [0x48, 0x8d, 0x3d, 0, 0, 0, 0, 0xbe, 0x0b, 0, 0, 0, 0xe8, 0, 0, 0, 0, 0xeb, 0x00];
    assert_eq!(given(&code, 16), []);
}

#[test]
fn schema_identifier_leaves_out_names_given_a_shared_or_a_second_index() {
    let shared = BTreeMap::from([(0, BTreeSet::from([1])), (1, BTreeSet::from([1]))]);
    assert_eq!(resolve(&shared, 4, 4), (vec![None; 4], vec![0, 1]));
    let twice = BTreeMap::from([(0, BTreeSet::from([0, 2])), (1, BTreeSet::from([1]))]);
    assert_eq!(resolve(&twice, 4, 4), (vec![None, Some(1), None, None], vec![0]));
}

#[test]
fn schema_identifier_reads_nothing_from_the_way_a_failed_compare_goes() {
    // cmp dword ptr [rsi], "upda"; je matched; xor eax, eax; ret: 0 is set for any other key.
    let code = [0x81, 0x3e, 0x75, 0x70, 0x64, 0x61, 0x74, 0x00, 0x31, 0xc0, 0xc3];
    assert_eq!(given(&code, 4), []);
}

#[test]
fn schema_identifier_reads_nothing_from_two_numbers_either_of_which_may_be_the_index() {
    // The arm of `updater` sets 2 and then clears another register: either may be the tag.
    let mut code = UPDATER[..UPDATER.len() - 2].to_vec();
    code.extend([0x31, 0xc9, 0xeb, 0x00]); // xor ecx, ecx; jmp
    assert_eq!(given(&code, 4), []);
}

#[test]
fn schema_identifier_ignores_text_that_is_stored_and_never_compared() {
    let code = [
        0xb9, 0x75, 0x70, 0x64, 0x61, // mov ecx, "upda"
        0x89, 0x4c, 0x24, 0x08, // mov [rsp+8], ecx
        0xb9, 0x61, 0x74, 0x65, 0x72, // mov ecx, "ater"
        0x89, 0x4c, 0x24, 0x0c, // mov [rsp+12], ecx
        0x40, 0xb5, 0x02, // mov bpl, 2
        0xeb, 0x00, // jmp
    ];
    assert_eq!(given(&code, 4), []);
}

#[test]
fn schema_identifier_leaves_out_a_name_whose_index_an_unclear_name_also_has() {
    let mixed = BTreeMap::from([(0, BTreeSet::from([0, 1])), (1, BTreeSet::from([1]))]);
    assert_eq!(resolve(&mixed, 4, 4), (vec![None; 4], vec![0, 1]));
}

#[test]
fn schema_identifier_reads_nothing_from_the_code_of_a_field_it_jumps_to() {
    // A reader that jumps from the compare straight into the field: it reads the value (a call)
    // and sets the tag of its own result.
    let mut code = QUOTE_TOKEN[..QUOTE_TOKEN.len() - 5].to_vec();
    code.extend([0xe8, 0, 0, 0, 0]); // call
    code.extend([0xb8, 0x01, 0, 0, 0, 0xeb, 0x00]); // mov eax, 1; jmp
    assert_eq!(given(&code, 4), []);
}

#[test]
fn schema_identifier_reads_nothing_past_a_call_that_reads_the_value() {
    let code = [
        0x41, 0x81, 0x3e, 0x75, 0x70, 0x64, 0x61, // cmp dword ptr [r14], "upda"
        0x41, 0x81, 0x7e, 0x03, 0x61, 0x74, 0x65, 0x72, // cmp dword ptr [r14+3], "ater"
        0x75, 0x00, // jne
        0xe8, 0, 0, 0, 0, // call: reads the value
        0x48, 0x83, 0xf8, 0xff, // cmp rax, -1
        0x75, 0x00, // jne
        0x40, 0xb6, 0x01, // mov sil, 1
        0xeb, 0x00, // jmp
    ];
    assert_eq!(given(&code, 4), []);
}

#[test]
fn schema_identifier_reads_nothing_past_a_call_between_two_compares() {
    let code = [
        0x41, 0x81, 0x3e, 0x75, 0x70, 0x64, 0x61, // cmp dword ptr [r14], "upda"
        0x75, 0x00, // jne
        0xe8, 0, 0, 0, 0, // call: reads the value
        0x41, 0x81, 0x7e, 0x03, 0x61, 0x74, 0x65, 0x72, // cmp dword ptr [r14+3], "ater"
        0x75, 0x00, // jne
        0xb8, 0x02, 0, 0, 0, // mov eax, 2
    ];
    assert_eq!(given(&code, 4), []);
}

#[test]
fn schema_identifier_reads_nothing_from_a_number_set_for_a_key_compared_before() {
    let code = [
        0x31, 0xc0, // xor eax, eax: the index of `displayName`
        0x81, 0x3e, 0x64, 0x69, 0x73, 0x70, // cmp dword ptr [rsi], "disp"
        0x74, 0x00, // je: returns 0
        0x81, 0x3e, 0x75, 0x70, 0x64, 0x61, // cmp dword ptr [rsi], "upda"
        0x81, 0x7e, 0x03, 0x61, 0x74, 0x65, 0x72, // cmp dword ptr [rsi+3], "ater"
        0x75, 0x00, // jne
        0xeb, 0x00, // jmp: sets nothing for `updater`
    ];
    assert_eq!(given(&code, 4), []);
}

#[test]
fn schema_identifier_reads_nothing_from_a_number_passed_to_another_function() {
    let code = [
        0x81, 0x3e, 0x75, 0x70, 0x64, 0x61, // cmp dword ptr [rsi], "upda"
        0x81, 0x7e, 0x03, 0x61, 0x74, 0x65, 0x72, // cmp dword ptr [rsi+3], "ater"
        0x75, 0x00, // jne
        0xbe, 0x02, 0, 0, 0, // mov esi, 2
        0xe9, 0x00, 0x10, 0, 0, // jmp: a function far from this one
    ];
    assert_eq!(given(&code, 4), []);
}

#[test]
fn schema_identifier_gives_the_index_left_over_with_no_index_read_only_to_a_lone_field() {
    assert_eq!(resolve(&BTreeMap::new(), 1, 1), (vec![Some(0)], vec![]));
    assert_eq!(resolve(&BTreeMap::new(), 2, 2), (vec![None, None], vec![]));
}

#[test]
fn schema_identifier_reads_no_name_from_a_test_of_its_bits() {
    let code = [
        0xf7, 0x06, 0x75, 0x70, 0x64, 0x61, // test dword ptr [rsi], "upda"
        0xf7, 0x46, 0x03, 0x61, 0x74, 0x65, 0x72, // test dword ptr [rsi+3], "ater"
        0x75, 0x00, // jne
        0xb8, 0x02, 0, 0, 0, // mov eax, 2
    ];
    assert_eq!(given(&code, 4), []);
}

#[test]
fn schema_identifier_reads_nothing_from_compares_it_does_not_branch_on() {
    let code = [
        0x81, 0x3e, 0x75, 0x70, 0x64, 0x61, // cmp dword ptr [rsi], "upda"
        0x81, 0x7e, 0x03, 0x61, 0x74, 0x65, 0x72, // cmp dword ptr [rsi+3], "ater"
        0xb8, 0x02, 0, 0, 0, // mov eax, 2
    ];
    assert_eq!(given(&code, 4), []);
}
