/*
 * XRef — tests of division and remainder by a constant (#282)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use super::Variables;

/// With variables that are as long as the operation.
fn simplify(text: &str) -> String {
    let plain = |name: &str, _, _| name.to_owned();
    super::simplify(text, &Variables { number: &plain, bits: &|_| 64, negative: &|_| false })
}

#[test]
fn a_dividend_of_half_a_variable_keeps_its_cast() {
    let text = "  u32 v_1 = ((arg_0 * 0x24924925) >> 32);\n  return ((((arg_0 - v_1) >> 1) + v_1) >> 2);\n";
    let number = |name: &str, signed: bool, bits: u8| format!("({}{bits}){name}", if signed { "i" } else { "u" });
    let variables = Variables { number: &number, bits: &|_| 64, negative: &|_| false };
    assert_eq!(super::simplify(text, &variables), "  return ((u32)arg_0 / 7);\n");
    let signed = "  i64 v_1 = (arg_0 * 0x66666667);\n  return ((v_1 >> 33) + ((u64)v_1 >> 63));\n";
    assert_eq!(super::simplify(signed, &variables), "  return ((i32)arg_0 / 5);\n");
    assert_eq!(simplify(text), "  return (arg_0 / 7);\n");
}

/// The pseudo-C gcc 11 -O2 code lifts to, by function of `tests/fixtures/magic_division.c`.
const LIFTED: [(&str, &str); 8] = [
    (
        "  i32 v_1 = (((arg_0 * 0xffffffff92492493) >> 32) + arg_0);\n  return ((v_1 >> 2) - (arg_0 >> 31));\n",
        "  return (arg_0 / 7);\n",
    ),
    (
        "  u32 v_1 = ((((arg_0 * 0x57619f1) >> 39) - (arg_0 >> 31)) * 0x1770);\n  return (arg_0 - v_1);\n",
        "  return (arg_0 % 6000);\n",
    ),
    (
        "  usize v_1 = (((arg_0 * 0x66666667) >> 33) - (arg_0 >> 31));\n  u32 v_2 = v_1 * 5;\n  return (arg_0 - v_2);\n",
        "  return (arg_0 % 5);\n",
    ),
    ("  usize v_1 = arg_0;\n  return (((v_1 * 0x51eb851f) >> 40) - (arg_0 >> 31));\n", "  return (arg_0 / 800);\n"),
    ("  return ((arg_0 * 0xcccccccd) >> 35);\n", "  return (arg_0 / 10);\n"),
    ("  u32 v_1 = (((arg_0 * 0x10624dd3) >> 38) * 1000);\n  return (arg_0 - v_1);\n", "  return (arg_0 % 1000);\n"),
    (
        "  i64 v_1 = (u64)(((i128)(i64)arg_0 * (i128)(i64)0x20c49ba5e353f7cf) >> 64);\n  return ((v_1 >> 7) - (arg_0 >> 63));\n",
        "  return (arg_0 / 1000);\n",
    ),
    (
        "  u64 v_1 = (u64)(((u128)(u64)arg_0 * (u128)(u64)0x8888888888888889) >> 64);\n  return (v_1 >> 5);\n",
        "  return (arg_0 / 60);\n",
    ),
];

#[test]
fn a_dividend_of_a_byte_has_a_shorter_magic_number() {
    let text = "  return ((v_1 * 0x33333334) >> 32);\n";
    let plain = |name: &str, _, _| name.to_owned();
    assert_eq!(
        super::simplify(text, &Variables { number: &plain, bits: &|_| 8, negative: &|_| false }),
        "  return (v_1 / 5);\n"
    );
    assert_eq!(simplify(text), text);
}

#[test]
fn a_shift_of_a_quotient_keeps_the_type_that_it_had() {
    let product = "(u64)(((i128)(i64)arg_0 * (i128)(i64)0x4924924924924925) >> 64)";
    let text = format!("  return ((((i64){product} >> 1) + ({product} >> 63)) >> 30);\n");
    assert_eq!(simplify(&text), "  return ((u64)(arg_0 / 7) >> 30);\n");
    // Without the sign fix it is no division of a number below 0.
    let text = "  return ((u64)(((i128)(i64)arg_0 * (i128)(i64)0x5555555555555556) >> 64) + 1);\n";
    assert_eq!(simplify(text), text);
}

#[test]
fn magic_multiplies_read_as_division_and_remainder() {
    for (lifted, expected) in LIFTED {
        assert_eq!(simplify(lifted), expected, "{lifted}");
    }
}

#[test]
fn free_pascal_shapes_with_a_shr_sign_fix_and_reused_temporaries() {
    // FPC adds the sign bit (`shr`), and reuses the fix's temporary in every branch.
    let lifted = "\
  if (a) {
    i32 v_34 = (u32)(((i64)(i32)0x57619f1 * (i64)(i32)v_33) >> 32);
    v_35 = (v_33 >> 31);
    v_36 = (((v_34 >> 7) + v_35) * 0x1770);
    v_37 = (v_33 - v_36);
    slot_f8 = v_37;
  } else {
    i32 v_42 = (u32)(((i64)(i32)0x57619f1 * (i64)(i32)v_41) >> 32);
    v_35 = (v_41 >> 31);
    v_36 = (((v_42 >> 7) + v_35) * 0x1770);
    v_37 = (v_41 - v_36);
    slot_f8 = v_37;
  }
";
    let expected = "\
  if (a) {
    v_37 = (v_33 % 6000);
    slot_f8 = v_37;
  } else {
    v_37 = (v_41 % 6000);
    slot_f8 = v_37;
  }
";
    assert_eq!(simplify(lifted), expected);
    // The product kept whole, its low half read elsewhere: that line stays.
    let product = "\
  i64 prod_de5af1 = (i64)(i32)0x66666667 * (i64)(i32)v_9;
  ptr_6 = (u32)prod_de5af1;
  i32 v_10 = (u32)(prod_de5af1 >> 32);
  v_3 = (v_9 >> 31);
  usize v_11 = ((v_10 >> 1) + v_3);
";
    let simplified = simplify(product);
    assert!(
        simplified.contains("usize v_11 = (v_9 / 5);") && simplified.contains("ptr_6 = (u32)prod_de5af1;"),
        "{simplified}"
    );
}

#[test]
fn what_is_not_a_division_stays() {
    for text in [
        // A shift of a product that is not a division of anything by a whole number.
        "  return ((arg_0 * 0x12345) >> 3);\n",
        // The sign of a product.
        "  return ((u64)(arg_0 * 0x66666667) >> 63);\n",
        // Two variables.
        "  return (((arg_0 * 0x66666667) >> 33) - (arg_1 >> 31));\n",
        // A call.
        "  return ((f(arg_0) * 0x66666667) >> 33);\n",
        // A remainder by another number than the quotient's divisor.
        "  return (arg_0 - ((arg_0 / 5) * 6));\n",
    ] {
        assert_eq!(simplify(text), text);
    }
    // A temporary another line still reads stays.
    let shared = "  usize v_1 = (((arg_0 * 0x66666667) >> 33) - (arg_0 >> 31));\n  x = v_1 + 1;\n  return (arg_0 - (v_1 * 5));\n";
    assert_eq!(simplify(shared), "  usize v_1 = (arg_0 / 5);\n  x = v_1 + 1;\n  return (arg_0 % 5);\n");
}
