/*
 * XRef — tests of where the index a field identifier sets is taken
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use super::{UPDATER, given, joined};

/// `updater` compared, `mov al, 2`, and a jump to the code after it: `join`.
fn in_al(join: &[u8]) -> Vec<u8> {
    let mut code = UPDATER[..UPDATER.len() - 5].to_vec();
    code.extend([0xb0, 0x02, 0xeb, 0x00]); // mov al, 2; jmp
    code.extend(join);
    code
}

#[test]
fn schema_identifier_reads_nothing_from_a_number_the_code_it_goes_to_drops() {
    // The jump lands on a write of the same register: mov ebp, 7.
    let overwritten = [UPDATER, &[0xbd, 0x07, 0, 0, 0]].concat();
    assert_eq!(given(&overwritten, 4), []);
    // The jump lands on a return, which hands back `rax` and `rdx`, not `rbp`.
    assert_eq!(given(UPDATER, 4), []);
    assert_eq!(given(&joined(&[UPDATER]), 4), [(2, 2)]);
}

#[test]
fn schema_identifier_follows_a_shared_last_compare_to_where_the_index_is_kept() {
    // `updater` sets 2 and jumps to the compare of the end it shares with another name: a key
    // that differs there gets `__ignore` (9), one that matches keeps 2 and stores it.
    let code = [
        0x81, 0x3e, 0x75, 0x70, 0x64, 0x61, // cmp dword ptr [rsi], "upda"
        0x80, 0x7e, 0x04, 0x74, // cmp byte ptr [rsi+4], 't'
        0x75, 0x00, // jne
        0x80, 0x7e, 0x05, 0x65, // cmp byte ptr [rsi+5], 'e'
        0x75, 0x00, // jne
        0xb0, 0x02, // mov al, 2
        0xeb, 0x00, // jmp to the shared end
        0x80, 0x7e, 0x06, 0x72, // cmp byte ptr [rsi+6], 'r'
        0x74, 0x02, // je: keep
        0xb0, 0x09, // mov al, 9
        0x88, 0x47, 0x01, // mov [rdi+1], al
    ];
    assert_eq!(given(&code, 4), [(2, 2)]);
}

#[test]
fn schema_identifier_takes_an_index_kept_on_the_stack_for_the_choice_of_the_field() {
    // `updater` stores 2 before the jump, and the code it jumps to loads it back and dispatches.
    let mut code = UPDATER[..UPDATER.len() - 2].to_vec();
    code.extend([0x40, 0x88, 0x6c, 0x24, 0x08, 0xeb, 0x00]); // mov [rsp+8], bpl; jmp
    code.extend([0x0f, 0xb6, 0x44, 0x24, 0x08]); // movzx eax, byte ptr [rsp+8]
    assert_eq!(given(&code, 4), [(2, 2)]);
}

#[test]
fn schema_identifier_tells_the_bytes_of_a_register_apart() {
    // mov ah, 0; movzx ecx, al: the index in `al` is untouched by `ah`, then read.
    assert_eq!(given(&in_al(&[0xb4, 0x00, 0x0f, 0xb6, 0xc8]), 4), [(2, 2)]);
    // movzx ecx, ah; mov eax, 5: `ah` is not the index, and the write throws it away.
    assert_eq!(given(&in_al(&[0x0f, 0xb6, 0xcc, 0xb8, 0x05, 0, 0, 0]), 4), []);
}

#[test]
fn schema_identifier_looks_at_both_ways_of_a_branch_side_by_side() {
    // cmp byte ptr [rsi+6], 'r'; je to a read of the index past a long way that never reads it.
    let mut join = vec![0x80, 0x7e, 0x06, 0x72, 0x74, 40];
    join.extend([0x90; 40]); // nop
    join.extend([0x40, 0x0f, 0xb6, 0xc5]); // movzx eax, bpl
    assert_eq!(given(&[UPDATER, &join].concat(), 4), [(2, 2)]);
}

#[test]
fn schema_identifier_takes_a_conditional_move_as_made_over_the_index_and_not_from_it() {
    // cmovne rbp, rcx and cmove rbp, rcx, then movzx eax, bpl: what is read may not be the index.
    for cmov in [0x45, 0x44] {
        let code = [UPDATER, &[0x48, 0x0f, cmov, 0xe9, 0x40, 0x0f, 0xb6, 0xc5]].concat();
        assert_eq!(given(&code, 4), []);
    }
    // cmovne ecx, ebp; mov ebp, 7: the index may never reach `ecx`, and is then thrown away.
    let from = [UPDATER, &[0x0f, 0x45, 0xcd, 0xbd, 0x07, 0, 0, 0]].concat();
    assert_eq!(given(&from, 4), []);
}

#[test]
fn schema_identifier_takes_an_index_only_where_its_low_byte_is_read() {
    // mov eax, 2, then jmp: movzx ecx, ah; mov eax, 5. `ah` does not hold the index.
    let mut read = UPDATER[..UPDATER.len() - 5].to_vec();
    read.extend([0xb8, 0x02, 0, 0, 0, 0xeb, 0x00, 0x0f, 0xb6, 0xcc, 0xb8, 0x05, 0, 0, 0]);
    assert_eq!(given(&read, 4), []);
    // mov eax, 2; mov [rsp+8], ah; jmp: mov eax, 5. Neither is the index stored.
    let mut stored = UPDATER[..UPDATER.len() - 5].to_vec();
    stored.extend([0xb8, 0x02, 0, 0, 0, 0x88, 0x64, 0x24, 0x08, 0xeb, 0x00, 0xb8, 0x05, 0, 0, 0]);
    assert_eq!(given(&stored, 4), []);
}

#[test]
fn schema_identifier_takes_an_index_read_before_a_conditional_write() {
    // cmpxchg [rdi], ecx compares with `eax` before it may write it: the index in `al` is read.
    assert_eq!(given(&in_al(&[0x0f, 0xb1, 0x0f]), 4), [(2, 2)]);
    // mov ecx, 2; jmp: loope reads and counts down `rcx` whatever the flags say.
    let mut code = UPDATER[..UPDATER.len() - 5].to_vec();
    code.extend([0xb9, 0x02, 0, 0, 0, 0xeb, 0x00, 0xe1, 0x00, 0xb9, 0x05, 0, 0, 0]);
    assert_eq!(given(&code, 4), [(2, 2)]);
}

#[test]
fn schema_identifier_takes_an_index_only_where_all_its_bits_are_read() {
    // mov eax, 300; jmp, with 400 fields, to a read of `al` or `ax` and then mov eax, 5: `al`
    // holds 44 of it, `ax` all of it.
    let wide = |read: [u8; 3]| {
        let mut code = UPDATER[..UPDATER.len() - 5].to_vec();
        code.extend([0xb8, 0x2c, 0x01, 0, 0, 0xeb, 0x00]);
        code.extend(read);
        code.extend([0xb8, 0x05, 0, 0, 0]);
        given(&code, 400)
    };
    assert_eq!(wide([0x0f, 0xb6, 0xc8]), []); // movzx ecx, al
    assert_eq!(wide([0x0f, 0xb7, 0xc8]), [(2, 300)]); // movzx ecx, ax
}

#[test]
fn schema_identifier_takes_no_index_from_a_test_of_one_of_its_bits() {
    // mov eax, 2; jmp: bt eax, 0; mov eax, 5.
    let mut code = UPDATER[..UPDATER.len() - 5].to_vec();
    code.extend([0xb8, 0x02, 0, 0, 0, 0xeb, 0x00, 0x0f, 0xba, 0xe0, 0x00, 0xb8, 0x05, 0, 0, 0]);
    assert_eq!(given(&code, 4), []);
}

#[test]
fn schema_identifier_takes_no_index_past_a_call_where_the_run_goes() {
    // mov bpl, 2; jmp: call; movzx eax, bpl.
    let code = [UPDATER, &[0xe8, 0, 0, 0, 0, 0x40, 0x0f, 0xb6, 0xc5]].concat();
    assert_eq!(given(&code, 4), []);
}

#[test]
fn schema_identifier_takes_a_stored_index_only_where_it_is_loaded_back() {
    // mov esi, 2; mov [rsp+8], esi; jmp: a function far from this one.
    let mut away = UPDATER[..UPDATER.len() - 5].to_vec();
    away.extend([0xbe, 0x02, 0, 0, 0, 0x89, 0x74, 0x24, 0x08, 0xe9, 0x00, 0x10, 0, 0]);
    assert_eq!(given(&away, 4), []);
    // mov [rsp+8], bpl; jmp: mov byte ptr [rsp+8], 9 before anything loads it.
    let mut overwritten = UPDATER[..UPDATER.len() - 2].to_vec();
    overwritten.extend([0x40, 0x88, 0x6c, 0x24, 0x08, 0xeb, 0x00, 0xc6, 0x44, 0x24, 0x08, 0x09]);
    assert_eq!(given(&overwritten, 4), []);
}

#[test]
fn schema_identifier_takes_an_index_stored_where_the_caller_gets_it_back() {
    // mov [rdi+1], bpl; ret: the result handed back in the caller's memory.
    let mut handed = UPDATER[..UPDATER.len() - 2].to_vec();
    handed.extend([0x40, 0x88, 0x6f, 0x01]);
    assert_eq!(given(&handed, 4), [(2, 2)]);
    // mov [rsp+8], bpl; ret: the function's own frame, gone once it returns.
    let mut local = UPDATER[..UPDATER.len() - 2].to_vec();
    local.extend([0x40, 0x88, 0x6c, 0x24, 0x08]);
    assert_eq!(given(&local, 4), []);
}

#[test]
fn schema_identifier_takes_a_stored_index_only_while_its_slot_holds_all_of_it() {
    let stored = |between: &[u8], join: &[u8]| {
        let mut code = UPDATER[..UPDATER.len() - 2].to_vec();
        code.extend([0x40, 0x88, 0x6c, 0x24, 0x08]); // mov [rsp+8], bpl
        code.extend(between);
        code.extend([0xeb, 0x00]); // jmp
        code.extend(join);
        given(&code, 4)
    };
    let load = [0x0f, 0xb6, 0x44, 0x24, 0x08]; // movzx eax, byte ptr [rsp+8]
    assert_eq!(stored(&[], &load), [(2, 2)]);
    // mov byte ptr [rsp+8], 0 or inc byte ptr [rsp+8] before the jump, or sub rsp, 16 before
    // the load.
    assert_eq!(stored(&[0xc6, 0x44, 0x24, 0x08, 0x00], &load), []);
    assert_eq!(stored(&[0xfe, 0x44, 0x24, 0x08], &load), []);
    assert_eq!(stored(&[], &[[0x48, 0x83, 0xec, 0x10].as_slice(), &load].concat()), []);
    // mov eax, 300; mov [rsp+8], eax; jmp, with 400 fields: a byte of it loaded, or a word.
    let wide = |load: &[u8]| {
        let mut code = UPDATER[..UPDATER.len() - 5].to_vec();
        code.extend([0xb8, 0x2c, 0x01, 0, 0, 0x89, 0x44, 0x24, 0x08, 0xeb, 0x00]);
        code.extend(load);
        code.extend([0xb8, 0x05, 0, 0, 0]); // mov eax, 5
        given(&code, 400)
    };
    assert_eq!(wide(&[0x0f, 0xb6, 0x4c, 0x24, 0x08]), []); // movzx ecx, byte ptr [rsp+8]
    assert_eq!(wide(&[0x0f, 0xb7, 0x4c, 0x24, 0x08]), [(2, 300)]); // movzx ecx, word ptr [rsp+8]
    // bt dword ptr [rsp+8], 0 sees one bit of what the slot holds.
    assert_eq!(wide(&[0x0f, 0xba, 0x64, 0x24, 0x08, 0x00]), []);
}

#[test]
fn schema_identifier_takes_a_stored_index_only_from_the_byte_it_is_in() {
    // mov ah, 2; mov [rsp+8], ax; jmp: movzx ecx, byte ptr [rsp+8] loads `al`; mov eax, 5.
    let mut code = UPDATER[..UPDATER.len() - 5].to_vec();
    code.extend([0xb4, 0x02, 0x66, 0x89, 0x44, 0x24, 0x08, 0xeb, 0x00]);
    code.extend([0x0f, 0xb6, 0x4c, 0x24, 0x08, 0xb8, 0x05, 0, 0, 0]);
    assert_eq!(given(&code, 4), []);
}
