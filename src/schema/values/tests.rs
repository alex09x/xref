/*
 * XRef — tests of finding the code that reads a field and the check for a null
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use super::null::null_checks;
use super::regions::{Reads, Region};
use crate::schema::code::Body;

const RET: u8 = 0xc3;
const NONE: [usize; 0] = [];

/// `call` to a place outside the body.
const CALL: [u8; 5] = [0xe8, 0x00, 0x10, 0x00, 0x00];

fn checks(code: &[u8]) -> Vec<usize> {
    let body = Body::from_code(code, 0x1000);
    null_checks(&body, &Region::whole(&body)).iter().map(|null| null.at).collect()
}

/// Two fields read by key. Each arm refuses a second copy of its key and reads the value; the
/// read of the next key is in no arm.
#[test]
fn schema_a_field_is_read_between_its_duplicate_check_and_the_next_key() {
    let mut code = Vec::new();
    code.extend(CALL); // 0: next key
    code.extend([0x3c, 0x01]); // 1: cmp al, 1
    code.extend([0x74, 0x0c]); // 2: je 7
    code.extend([0x80, 0xfb, 0x00]); // 3: cmp bl, 0
    code.extend([0x75, 0x13]); // 4: jne 11, the first field was read before
    code.extend(CALL); // 5: read the first field
    code.extend([0xeb, 0xeb]); // 6: jmp 0
    code.extend([0x80, 0xf9, 0x00]); // 7: cmp cl, 0
    code.extend([0x75, 0x0f]); // 8: jne 13, the second one was
    code.extend(CALL); // 9: read the second field
    code.extend([0xeb, 0xdf]); // 10: jmp 0
    code.extend([0x48, 0x8d, 0x05, 0x00, 0x10, 0x00, 0x00]); // 11: lea rax, [first name]
    code.push(RET); // 12
    code.extend([0x48, 0x8d, 0x05, 0x00, 0x20, 0x00, 0x00]); // 13: lea rax, [second name]
    code.push(RET); // 14
    let body = Body::from_code(&code, 0x1000);
    let shown: Vec<String> = body.listing.iter().map(ToString::to_string).collect();
    let reads = Reads::new(&body);
    let onward = |lea: usize| -> Vec<usize> {
        let found = reads.by_key(&[vec![lea], vec![24 - lea]]);
        assert_eq!(found[0].len(), 1, "{shown:#?}");
        (0..body.listing.len()).filter(|at| found[0][0].onward[*at]).collect()
    };
    assert_eq!(onward(11), [5, 6], "{shown:#?}");
    assert_eq!(onward(13), [9, 10], "{shown:#?}");
}

#[test]
fn schema_a_null_is_a_test_for_the_marker_of_nil() {
    // cmp al, 0xc0; je out; call; out: ret
    assert_eq!(checks(&[&[0x3c, 0xc0, 0x74, 0x05][..], &CALL, &[RET]].concat()), [0]);
    // cmp al, 0xc0; jb out: a range of markers ends there.
    assert_eq!(checks(&[&[0x3c, 0xc0, 0x72, 0x05][..], &CALL, &[RET]].concat()), NONE);
    // cmp eax, 0x1c0; je out: another number.
    assert_eq!(checks(&[&[0x3d, 0xc0, 0x01, 0x00, 0x00, 0x74, 0x05][..], &CALL, &[RET]].concat()), NONE);
}

#[test]
fn schema_a_null_in_serdes_buffer_is_told_by_three_tags() {
    let tags = |last: u8| {
        let mut code = vec![0x83, 0xf8, 0x10, 0x74, 0x0f]; // cmp eax, 0x10; je out
        code.extend([0x83, 0xf8, 0x11, 0x74, 0x0a]); // cmp eax, 0x11; je out
        code.extend([0x83, 0xf8, last, 0x74, 0x05]); // cmp eax, last; je out
        code.extend(CALL);
        code.push(RET);
        code
    };
    assert_eq!(checks(&tags(0x12)), [0]);
    assert_eq!(checks(&tags(0x13)), NONE);
}

#[test]
fn schema_a_null_in_json_is_spelled_out() {
    let word = |last: u8| {
        let mut code = vec![0x3c, 0x6e, 0x75, 0x0d]; // cmp al, 'n'; jne value
        for letter in [0x75, 0x6c, last] {
            code.extend([0x3c, letter, 0x75, 0x00]); // cmp al, letter; jne next
        }
        code.push(RET);
        code.extend(CALL);
        code.push(RET);
        code
    };
    assert_eq!(checks(&word(0x6c)), [0]);
    assert_eq!(checks(&word(0x6d)), NONE);
}
