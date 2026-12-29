/*
 * XRef — tests of the x87 stack in pseudo-C
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use std::collections::HashMap;

use iced_x86::Instruction;

use super::{Stack, declarations, flush, stack};
use crate::expr::State;
use crate::image::{Image, Segment};

/// An image with one function per part of `code`, each at the next multiple of 0x40, and their instructions.
fn image(code: &[&[u8]]) -> Image {
    let mut data = vec![0; code.len() * 0x40];
    let mut functions = Vec::new();
    for (index, bytes) in code.iter().enumerate() {
        data[index * 0x40..index * 0x40 + bytes.len()].copy_from_slice(bytes);
        let start = 0x1000 + index as u64 * 0x40;
        functions.push(start..start + bytes.len() as u64);
    }
    Image {
        segments: vec![Segment { va: 0x1000, offset: 0, size: data.len() }],
        data,
        functions,
        pointers: Vec::new(),
        imports: Vec::new(),
        symbols: Vec::new(),
        metadata: crate::image_format::Metadata::default(),
    }
}

fn stack_of(image: &Image, index: usize) -> Option<Stack> {
    let function = image.functions[index].clone();
    let mut insns: Vec<Instruction> = Vec::new();
    crate::scan::decode(image.code(&function)?, function.start, |ins| insns.push(*ins));
    stack(image, &function, &insns, &[])
}

#[test]
fn a_call_returns_the_number_that_the_code_takes() {
    let image = image(&[
        // fld1; ret
        &[0xd9, 0xe8, 0xc3],
        // call 0x1000; fstp qword ptr [rdi]; ret
        &[0xe8, 0xbb, 0xff, 0xff, 0xff, 0xdd, 0x1f, 0xc3],
        // jmp 0x1000
        &[0xe9, 0x7b, 0xff, 0xff, 0xff],
        // mov eax, 1; ret
        &[0xb8, 1, 0, 0, 0, 0xc3],
        // fld1; fstp st(0); jmp 0x10c0
        &[0xd9, 0xe8, 0xdd, 0xd8, 0xeb, 0xba],
    ]);
    let known = |index| stack_of(&image, index).map(|stack| (stack.returns, stack.has_result(0x1040)));
    assert_eq!(known(0), Some((true, false)));
    assert_eq!(known(1), Some((false, true)));
    // What the function at the other end of a jump returns, this one does.
    assert_eq!(known(2), Some((true, false)));
    assert_eq!(known(3), None);
    assert_eq!(known(4), Some((false, false)));
}

#[test]
fn a_function_can_find_its_argument_on_the_stack() {
    // fistp qword ptr [rsp-8]; ret, and fld1; call 0x1000; ret
    let image = image(&[&[0xdf, 0x7c, 0x24, 0xf8, 0xc3], &[0xd9, 0xe8, 0xe8, 0xb9, 0xff, 0xff, 0xff, 0xc3]]);
    assert_eq!(stack_of(&image, 0).map(|stack| (stack.parameters, stack.returns)), Some((1, false)));
    let caller = stack_of(&image, 1).unwrap_or_default();
    let mut state = State { x87: vec!["1.0".to_owned()], ..State::default() };
    assert_eq!(caller.arguments(0x1042, &mut state), ["1.0"]);
    assert!(state.x87.is_empty() && !caller.returns);
}

#[test]
fn depths_that_do_not_fit_name_nothing() {
    // test edi, edi; je +2; fld1; ret: one way out has a value, the other one has none.
    let image = image(&[&[0x85, 0xff, 0x74, 0x02, 0xd9, 0xe8, 0xc3]]);
    let found = stack_of(&image, 0).unwrap_or_default();
    assert!(!found.known && !found.returns);
    let mut state = State { x87: vec!["1.0".to_owned()], ..State::default() };
    let mut lines = Vec::new();
    flush(&found, &mut state, 0x1004, &mut lines);
    assert_eq!(lines, ["/* st(0) = 1.0 at the end of this block */"]);
}

#[test]
fn two_values_change_places_at_the_end_of_a_block() {
    let known = Stack { known: true, live: HashMap::from([(0x1000, 0b11)]), ..Stack::default() };
    let swapped = || vec!["x87_1".to_owned(), "x87_0".to_owned()];
    let mut state = State { x87: swapped(), ..State::default() };
    let mut lines = Vec::new();
    flush(&known, &mut state, 0x1000, &mut lines);
    assert_eq!(lines, ["f80 fp_1000_0 = x87_0;", "x87_0 = x87_1;", "x87_1 = fp_1000_0;"]);
    assert_eq!(declarations(&lines, 0), ["  f80 x87_0;", "  f80 x87_1;"]);
    // Nothing reads the upper one again.
    let known = Stack { live: HashMap::from([(0x1000, 0b01)]), ..known };
    let mut state = State { x87: swapped(), ..State::default() };
    lines.clear();
    flush(&known, &mut state, 0x1000, &mut lines);
    assert_eq!(lines, ["x87_0 = x87_1;"]);
}
