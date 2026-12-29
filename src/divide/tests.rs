/*
 * XRef — tests of division and remainder by a constant (#282)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use super::Variables;

/// Variables of `bits` bits, which `number` makes a number.
fn variables<'a>(number: &'a dyn Fn(&str, bool, u8) -> String, bits: &'a dyn Fn(&str) -> u32) -> Variables<'a> {
    Variables { number, bits, negative: &|_| false, cast: &|_, _, _| None }
}

/// With variables of 32 bits.
fn simplify(text: &str) -> String {
    super::simplify(text, &variables(&|name, _, _| name.to_owned(), &|_| 32))
}

#[test]
fn a_dividend_of_half_a_variable_keeps_its_cast() {
    let text =
        "  u32 v_1 = (((u64)(u32)arg_0 * 0x24924925) >> 32);\n  return (((((u32)arg_0 - v_1) >> 1) + v_1) >> 2);\n";
    let number = |name: &str, signed: bool, bits: u8| format!("({}{bits}){name}", if signed { "i" } else { "u" });
    let variables = variables(&number, &|_| 64);
    assert_eq!(super::simplify(text, &variables), "  return ((u32)arg_0 / 7);\n");
    let signed = "  i64 v_1 = (arg_0 * 0x66666667);\n  return ((v_1 >> 33) + ((u64)v_1 >> 63));\n";
    assert_eq!(super::simplify(signed, &variables), "  return ((i32)arg_0 / 5);\n");
    // All of a longer variable is no dividend of 32 bits.
    let whole = "  u32 v_1 = ((arg_0 * 0x24924925) >> 32);\n  return ((((arg_0 - v_1) >> 1) + v_1) >> 2);\n";
    assert_eq!(super::simplify(whole, &variables), whole);
    assert_eq!(simplify(whole), "  return (arg_0 / 7);\n");
}

#[test]
fn a_remainder_that_is_cut_to_a_byte_keeps_its_cast() {
    let text = "  u32 v_1 = (((u64)(u32)arg_0 * 0x10624dd3) >> 38) * 1000;\n  return (u8)((u32)arg_0 - v_1);\n";
    assert_eq!(simplify(text), "  return (u8)(arg_0 % 1000);\n");
    assert_eq!(simplify(&text.replace("(u8)", "(u16)(i8)")), "  return (u16)(i8)(arg_0 % 1000);\n");
}

#[test]
fn a_cast_stands_inside_of_the_brackets_of_a_call() {
    let text = "  v_1 = sign((((u64)(u32)arg_0 * 0x24924925) >> 32));\n  v_2 = sign(((arg_0 * 0xcccccccd) >> 35));\n";
    let number = |name: &str, _, _| name.to_owned();
    let mut variables = variables(&number, &|_| 32);
    variables.cast = &|_, _, _| Some(32);
    let found = super::simplify(text, &variables);
    assert!(found.contains("v_2 = sign((u32)(arg_0 / 10));"), "{found}");
}

#[test]
fn a_sum_that_wraps_is_a_dividend_itself() {
    let of =
        |dividend: &str| format!("  return (((u128)(u64)({dividend} >> 3) * (u128)(u64)0x20c49ba5e353f7cf) >> 68);\n");
    let plain = |name: &str, _, _| name.to_owned();
    // A `u64` of 2^63 is 0 when it is added to itself, and a longer sum of a `u32` keeps all of it.
    let sum = of("(slot_8 + slot_8)");
    assert_eq!(super::simplify(&sum, &variables(&plain, &|_| 64)), sum);
    assert_eq!(super::simplify(&sum, &variables(&plain, &|_| 32)), "  return (slot_8 / 500);\n");
    assert_eq!(super::simplify(&of("slot_8"), &variables(&plain, &|_| 64)), "  return (slot_8 / 1000);\n");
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
    assert_eq!(super::simplify(text, &variables(&plain, &|_| 8)), "  return (v_1 / 5);\n");
    assert_eq!(simplify(text), text);
}

#[test]
fn a_shift_of_a_quotient_keeps_the_type_that_it_had() {
    let product = "(u64)(((i128)(i64)arg_0 * (i128)(i64)0x4924924924924925) >> 64)";
    let text = format!("  return ((((i64){product} >> 1) + ({product} >> 63)) >> 30);\n");
    let whole = variables(&|name, _, _| name.to_owned(), &|_| 64);
    assert_eq!(super::simplify(&text, &whole), "  return ((u64)(arg_0 / 7) >> 30);\n");
    // Without the sign fix it is no division of a number below 0.
    let text = "  return ((u64)(((i128)(i64)arg_0 * (i128)(i64)0x5555555555555556) >> 64) + 1);\n";
    assert_eq!(super::simplify(text, &whole), text);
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

#[test]
fn a_part_of_a_longer_value_is_no_dividend() {
    let number = |name: &str, signed: bool, bits: u8| format!("({}{bits}){name}", if signed { "i" } else { "u" });
    for text in [
        // `(x >> 22) / 3` rounds down below 0.
        "  return (((i128)((i64)arg_0 >> 22) * (i128)(i64)0x5555555555555556) >> 64) + ((u64)((i128)((i64)arg_0 >> 22) * (i128)(i64)0x5555555555555556) >> 127));\n",
        // Half of a quotient, and half of a shifted value.
        "  return (((u64)(u32)((i64)arg_0 / 5) * 0xaaaaaaab) >> 33);\n",
        "  return ((((i64)(i32)(arg_0 >> 8) * 0x66666667) >> 34) + ((u64)((i64)(i32)(arg_0 >> 8) * 0x66666667) >> 63));\n",
    ] {
        assert_eq!(super::simplify(text, &variables(&number, &|_| 64)), text);
    }
}

#[test]
fn a_declaration_goes_with_the_last_reader_of_its_variable() {
    let read = "  u64 v_2;\n  v_2 = ((arg_0 * 0x10624dd3) >> 38);\n  x = (arg_0 - (v_2 * 1000));\n  return v_2;\n";
    assert_eq!(simplify(read), "  u64 v_2;\n  v_2 = (arg_0 / 1000);\n  x = (arg_0 % 1000);\n  return v_2;\n");
    let text = "  u64 v_2;\n  v_2 = ((arg_0 * 0x10624dd3) >> 38);\n  return (arg_0 - (v_2 * 1000));\n";
    assert_eq!(simplify(text), "  return (arg_0 % 1000);\n");
}

#[test]
fn a_signed_variable_that_is_read_without_its_sign_is_a_dividend() {
    let number = |name: &str, signed: bool, bits: u8| format!("({}{bits}){name}", if signed { "i" } else { "u" });
    let variables = Variables { negative: &|_| true, ..variables(&number, &|_| 64) };
    let text =
        "  u64 v_1 = (u64)(((u128)(u64)v_3 * (u128)(u64)0xcccccccccccccccd) >> 64);\n  usize v_5 = (v_1 >> 3);\n";
    assert_eq!(super::simplify(text, &variables), "  usize v_5 = ((u64)v_3 / 10);\n");
}

#[test]
fn a_copy_without_the_sign_is_the_dividend() {
    let variables = Variables {
        negative: &|name| name == "w",
        ..variables(&|name, _, _| name.to_owned(), &|name| if name == "w" { 63 } else { 64 })
    };
    let text = "  v = w;\n  x = (v - ((v / 7) * 7)) + (0x1234567 >> 3);\n";
    assert_eq!(super::simplify(text, &variables), text.replace("(v - ((v / 7) * 7))", "(v % 7)"));
}

/// A loop that is unrolled four times counts the rest with `& 3`.
#[test]
fn the_low_bits_of_a_quotient_come_from_the_low_half_of_the_product() {
    let variables = variables(&|name, _, _| name.to_owned(), &|_| 64);
    let half = "  u32 v_1 = (u64)(((u128)(u64)w * (u128)(u64)0xaaaaaaaaaaaaaaab) >> 64);\n";
    let text = format!("{half}  x = (((v_1 >> 5) + 1) & 3);\n");
    assert_eq!(super::simplify(&text, &variables), "  x = (((w / 48) + 1) & 3);\n");
    for rest in ["  x = ((v_1 >> 5) + 1);\n", "  x = (((v_1 >> 5) + 1) & 0xffffffff);\n", "  x = ((v_1 >> 5) & y);\n"] {
        let text = format!("{half}{rest}");
        assert_eq!(super::simplify(&text, &variables), text);
    }
}

/// Free Pascal adds the sign bit of the dividend (#560).
#[test]
fn a_sum_without_brackets_is_a_quotient_as_a_whole() {
    let number = |name: &str, signed: bool, bits: u8| format!("({}{bits}){name}", if signed { "i" } else { "u" });
    let ms = "  i64 v_1 = (u64)(((i128)(i64)0x346dc5d63886594b * (i128)(i64)arg_0) >> 64);\n  return (v_1 >> 11) + (arg_0 >> 63);\n";
    assert_eq!(super::simplify(ms, &variables(&number, &|_| 64)), "  return ((i64)arg_0 / 10000);\n");
    let word = "  u16 v_1 = arg_0;\n  i64 prod = (i64)(i32)0x66666667 * (i64)(i32)v_1;\n  u32 v_4 = ((u32)((u64)prod >> 33) + (v_1 >> 31));\n  x = (v_1 - (v_4 * 5)) == 3;\n";
    let found = super::simplify(word, &variables(&|name, _, _| name.to_owned(), &|_| 16));
    assert!(found.contains("  x = (arg_0 % 5) == 3;\n"), "{found}");
}

/// #615: `x /= 5; return x % 1000;` through copies of `x`. The one that is not followed has another value by then.
#[test]
fn a_dividend_behind_many_copies_has_the_value_from_there() {
    let text = "\
  slot_c = f();
  slot_c = (slot_c / 5);
  v_1 = slot_c;
  v_2 = v_1;
  v_3 = v_2;
  v_4 = (u32)(((u64)(u32)v_3 * (u64)(u32)0x10624dd3) >> 32);
  v_5 = ((v_4 >> 6) * 1000);
  return (v_3 - v_5);
";
    let text = simplify(text);
    assert!(text.contains(" / 1000)") || text.contains(" % 1000)"), "{text}");
    assert!(!text.contains("5000"), "{text}");
}

/// #618: `u8 x = a >> 7; return x / 100;` keeps 8 bits in between.
#[test]
fn a_dividend_in_a_byte_is_not_what_the_byte_was_cut_from() {
    let text = "  slot_9 = (arg_0 >> 7);\n  return ((slot_9 * 0x28f5c29) >> 32);\n";
    let bits = |name: &str| if name == "slot_9" { 8 } else { 32 };
    let plain = |name: &str, _, _| name.to_owned();
    let simplified = super::simplify(text, &variables(&plain, &bits));
    assert_eq!(simplified, "  slot_9 = (arg_0 >> 7);\n  return (slot_9 / 100);\n");
}
