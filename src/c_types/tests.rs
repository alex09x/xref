/*
 * XRef — tests of the casts that a listing needs
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use super::{Declared, Types, cast, compared, fit, is_sum, stored};

fn types() -> Types {
    let types = [("c", "u8"), ("n", "i32"), ("u", "u32"), ("w", "i64"), ("z", "usize"), ("p", "const u8 *")];
    types.into_iter().map(|(name, ty)| (name.to_owned(), Declared { ty, bits: 64 })).collect()
}

#[test]
fn a_comparison_without_a_sign_needs_a_cast_where_c_has_an_int() {
    let types = types();
    for (left, right) in [
        ("(c - 48)", "9"),
        ("(*(i8 *)(p + 1) - 48)", "9"),
        ("(((u8 *)p)[z] + c - 1)", "9"),
        ("((c - 48) * 10)", "9"),
        ("n", "9"),
        ("(i8)u", "0x7"),
        ("w", "u"),
        ("-c", "9"),
        ("(n >> 2)", "9"),
        ("(c << 24)", "9"),
        ("(n * n)", "9"),
        ("(n < 0 ? n : 1)", "9"),
    ] {
        assert_eq!(types.signed(left, right, 32), (true, false), "{left} {right}");
    }
    for (left, right) in [
        ("c", "9"),
        ("(c + 1)", "9"),
        ("(c << 2)", "9"),
        ("(c * 10)", "9"),
        ("(c * c)", "9"),
        ("(u - 48)", "9"),
        ("(*(u32 *)(p) - 48)", "9"),
        ("(c - z)", "9"),
        ("(n & 15)", "9"),
        ("n", "0xfffffff5"),
        ("n", "u"),
        ("f(c - 1)", "9"),
        ("(p - 1)", "9"),
        ("(c == 45)", "9"),
        ("(n < 0 ? c : 1)", "9"),
        ("(3 + 4)", "9"),
    ] {
        assert_eq!(types.signed(left, right, 32), (false, false), "{left} {right}");
    }
    assert_eq!(types.signed("3", "n", 32), (false, true));
    assert_eq!(types.signed("n", "4000000000", 32), (true, false));
    assert_eq!(types.signed("(n - 1)", "-3", 32), (true, false));
    assert_eq!(types.signed("(c - 1)", "-3", 8), (true, true));
}

#[test]
fn a_comparison_with_a_sign_needs_a_cast_where_c_has_none() {
    let types = types();
    assert_eq!(types.unsigned("*(u32 *)(p + 8)", "5"), (true, false));
    assert_eq!(types.unsigned("n", "u"), (false, true));
    assert_eq!(types.unsigned("(u - n)", "0"), (true, false));
    for (left, right) in [("n", "5"), ("c", "5"), ("w", "u"), ("f(u)", "5")] {
        assert_eq!(types.unsigned(left, right), (false, false), "{left} {right}");
    }
}

#[test]
fn a_part_of_a_variable_needs_a_cast_when_the_rest_can_be_set() {
    let declared =
        [("x", "u64", 64), ("low", "u64", 32), ("byte", "unk64", 8), ("u", "u32", 64), ("p", "const u8 *", 64)];
    let types: Types = declared.into_iter().map(|(name, ty, bits)| (name.to_owned(), Declared { ty, bits })).collect();
    for (text, bits) in [
        ("x", 32),
        ("x", 8),
        ("low", 16),
        ("u", 8),
        ("(x - 48)", 32),
        ("*(u32 *)(p)", 8),
        ("(x & u)", 16),
        ("~x", 32),
        ("~low", 32),
        ("(low + 1)", 32),
        ("(low << 1)", 32),
        ("(u + 0x100000000)", 32),
        ("(u + 1)", 8),
        ("(x & 255 | x)", 32),
        ("(x & -3)", 32),
        ("((i32)u & x)", 32),
    ] {
        assert!(types.is_wide(text, bits), "{text} {bits}");
    }
    for (text, bits) in [
        ("low", 32),
        ("byte", 8),
        ("u", 32),
        ("(low >> 3)", 32),
        ("(low | byte)", 32),
        ("(u + 1)", 32),
        ("(x & 255 | u)", 32),
        ("*(u8 *)(p)", 8),
        ("(x & 15)", 8),
        ("(x == 1)", 8),
        ("f(x)", 32),
        ("5", 8),
        ("x", 64),
    ] {
        assert!(!types.is_wide(text, bits), "{text} {bits}");
    }
    assert_eq!(types.as_number("x", false, 32), "(u32)x");
    assert_eq!(types.as_number("low", false, 32), "low");
    assert_eq!(types.as_number("low", true, 32), "(i32)low");
    assert_eq!(types.as_number("*(u8 *)(p)", true, 8), "(i8)*(u8 *)(p)");
    assert_eq!(types.as_number("*(i8 *)(p)", true, 8), "*(i8 *)(p)");
}

#[test]
fn a_shift_keeps_the_sign_of_the_instruction() {
    let types = types();
    assert_eq!(types.as_number("n", false, 32), "(u32)n");
    assert_eq!(types.as_number("(u - 1)", true, 32), "(i32)(u - 1)");
    assert_eq!(types.as_number("n", true, 32), "n");
    assert!(types.is_wide("(c << 10)", 16) && !types.is_wide("(u << 1)", 32) && types.is_wide("(z << 1)", 32));
    assert_eq!(types.moved_down("u", false, 64, "35"), "(u64)u");
    assert_eq!(types.moved_down("u", false, 64, "(n & 63)"), "(u64)u");
    assert_eq!(types.moved_down("n", true, 64, "40"), "(i64)n");
    assert_eq!(
        (types.moved_down("u", false, 64, "7"), types.moved_down("z", false, 64, "35")),
        ("u".into(), "z".into())
    );
    assert_eq!(types.as_number("(c + 1)", false, 32), "(c + 1)");
    assert_eq!(types.as_number("f(n)", false, 32), "f(n)");
}

#[test]
fn an_operand_of_a_comparison_keeps_the_brackets_it_needs() {
    assert_eq!(compared("(a - 48)"), "a - 48");
    for text in ["(a & 0xff)", "(a < 1 ? 2 : 3)", "(a == 1)", "a", "f(a, b)"] {
        assert_eq!(compared(text), text);
    }
}

#[test]
fn a_cast_keeps_the_width_and_a_store_does_not_need_it() {
    assert!(is_sum("(~v_1)") && is_sum("(a << 2)") && !is_sum("-1") && !is_sum("(a & 7)") && !is_sum("\"a - b\""));
    assert_eq!(fit("(v_1 + 224)", 8), "(u8)(v_1 + 224)");
    assert_eq!(fit("(~v_1)", 8), "(u8)(~v_1)");
    assert_eq!(cast("*(u32 *)(p + 8)", "i", 32), "(i32)*(u32 *)(p + 8)");
    assert_eq!(cast("((u8 *)p)[v_1 + 1]", "i", 8), "(i8)((u8 *)p)[v_1 + 1]");
    assert_eq!(stored("(u8)(v_1 + 224)", 8), "(v_1 + 224)");
    assert_eq!(stored("(u8)(v_1 + 224) >> 1", 8), "(u8)(v_1 + 224) >> 1");
    assert_eq!(stored("(u8)v_1", 8), "v_1");
    assert_eq!(cast("(u32)v_1", "i", 32), "(i32)v_1");
}
