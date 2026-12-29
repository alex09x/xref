/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Condition-code and signed arithmetic overflow lifting (`add_overflow`, `sub_overflow`,
//! `mul_overflow`) from x86-64 flag-producing instructions.

use iced_x86::{ConditionCode, Mnemonic};

pub use crate::brackets::trim_parens;
use crate::carry_cond::{arith_cond_expr, carry_cond_expr, i_term};
use crate::simplify::simplify_cmp_eq_one;

const CC_OPS: &[(ConditionCode, &str, bool)] = &[
    (ConditionCode::e, "==", false),
    (ConditionCode::ne, "!=", false),
    (ConditionCode::b, "<", false),
    (ConditionCode::ae, ">=", false),
    (ConditionCode::be, "<=", false),
    (ConditionCode::a, ">", false),
    (ConditionCode::l, "<", true),
    (ConditionCode::ge, ">=", true),
    (ConditionCode::le, "<=", true),
    (ConditionCode::g, ">", true),
    (ConditionCode::s, "<", true),
    (ConditionCode::ns, ">=", true),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FlagOp {
    #[default]
    Other,
    Add(u8),
    Sub(u8),
    Mul,
    UMul,
    Neg,
    FloatCmp,
    /// `test ah, mask` of the x87 status word behind a comparison of two numbers.
    Status(u8),
    /// The flags that the block at this address finds, which its predecessors do not agree on (`crate::joined_flags`).
    Joined(u64),
    /// Only the parity flag is known, and clear.
    Ordered,
    Adc(u8),
    Sbb(u8),
    /// Only the carry and the zero flag are known: `ovf` and `lhs`, `rhs` hold the conditions that
    /// say they are set and clear, and are empty for a flag that is not known.
    Known,
}

impl FlagOp {
    pub const fn from_bin_width(mnemonic: Mnemonic, bits: u8) -> Self {
        match mnemonic {
            Mnemonic::Add => Self::Add(bits),
            Mnemonic::Sub => Self::Sub(bits),
            Mnemonic::Imul => Self::Mul,
            _ => Self::Other,
        }
    }

    pub const fn bits(self, fallback: u8) -> u8 {
        match self {
            Self::Add(b) | Self::Sub(b) | Self::Adc(b) | Self::Sbb(b) => b,
            _ => fallback,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Flags {
    pub lhs: String,
    pub rhs: String,
    pub op: FlagOp,
    pub bits: u8,
    pub ovf: Option<(String, String)>,
    pub carry: Option<String>,
    /// Which of the two operands C would compare with a sign (`crate::c_types`).
    pub signed: (bool, bool),
    /// An unsigned order needs the first operand cut to `bits`: C extends its sign.
    pub cuts: bool,
}

impl Flags {
    /// The carry and the zero flag, each as the condition for set and for clear.
    pub fn known(carry: Option<(String, String)>, zero: Option<(String, String)>) -> Self {
        let (lhs, rhs) = zero.unwrap_or_default();
        Self { lhs, rhs, op: FlagOp::Known, bits: 64, ovf: carry, carry: None, signed: (false, false), cuts: false }
    }

    /// The texts that a condition can take.
    pub fn texts(&mut self) -> impl Iterator<Item = &mut String> {
        let overflow = self.ovf.as_mut().map(|(one, other)| [one, other]);
        [&mut self.lhs, &mut self.rhs].into_iter().chain(overflow.into_iter().flatten()).chain(self.carry.as_mut())
    }

    fn known_condition(&self, cc: ConditionCode) -> Option<String> {
        let carry = self.ovf.as_ref();
        if matches!(cc, ConditionCode::a | ConditionCode::be) && !self.lhs.is_empty() {
            let (set, clear) = carry?;
            let above = cc == ConditionCode::a;
            return Some(if above { format!("({clear} && {})", self.rhs) } else { format!("({set} || {})", self.lhs) });
        }
        let text = match cc {
            ConditionCode::b => &carry?.0,
            ConditionCode::ae => &carry?.1,
            ConditionCode::e => &self.lhs,
            ConditionCode::ne => &self.rhs,
            _ => return None,
        };
        (!text.is_empty()).then(|| text.clone())
    }

    pub fn cmp_width(lhs: String, rhs: String, bits: u8) -> Self {
        Self {
            ovf: Some((lhs.clone(), rhs.clone())),
            lhs,
            rhs,
            op: FlagOp::Sub(bits),
            bits,
            carry: None,
            signed: (false, false),
            cuts: false,
        }
    }

    #[cfg(test)]
    pub fn cmp(lhs: String, rhs: String) -> Self {
        Self::cmp_width(lhs, rhs, 64)
    }

    pub fn from_cmp_width(mnemonic: Mnemonic, lhs: String, rhs: String, bits: u8) -> Self {
        if mnemonic == Mnemonic::Cmp { Self::cmp_width(lhs, rhs, bits) } else { Self::other(lhs, rhs) }
    }

    pub const fn other(lhs: String, rhs: String) -> Self {
        Self { lhs, rhs, op: FlagOp::Other, bits: 64, ovf: None, carry: None, signed: (false, false), cuts: false }
    }

    pub const fn float_cmp(lhs: String, rhs: String) -> Self {
        Self { lhs, rhs, op: FlagOp::FloatCmp, bits: 64, ovf: None, carry: None, signed: (false, false), cuts: false }
    }

    pub fn test_width(tested: String, bits: u8) -> Self {
        Self {
            lhs: tested,
            rhs: "0".to_owned(),
            op: FlagOp::Other,
            bits,
            ovf: None,
            carry: None,
            signed: (false, false),
            cuts: false,
        }
    }

    pub fn test(tested: String) -> Self {
        Self::test_width(tested, 64)
    }

    pub fn arith_width(op: FlagOp, bits: u8, flag_lhs: String, a: String, b: String) -> Self {
        let ovf = (!matches!(op, FlagOp::Other)).then_some((a, b));
        Self {
            lhs: flag_lhs,
            rhs: "0".to_owned(),
            op,
            bits: op.bits(bits),
            ovf,
            carry: None,
            signed: (false, false),
            cuts: false,
        }
    }

    pub fn arith(op: FlagOp, flag_lhs: String, a: String, b: String) -> Self {
        Self::arith_width(op, 64, flag_lhs, a, b)
    }

    pub const fn carry_op(op: FlagOp, flag_lhs: String, a: String, b: String, cf_in: String) -> Self {
        Self {
            lhs: flag_lhs,
            rhs: String::new(),
            op,
            bits: op.bits(64),
            ovf: Some((a, b)),
            carry: Some(cf_in),
            signed: (false, false),
            cuts: false,
        }
    }

    pub fn inc_dec_width(mnemonic: Mnemonic, bits: u8, expr: String, raw_val: String, prev_cf: String) -> Self {
        let op = if mnemonic == Mnemonic::Inc { FlagOp::Add(bits) } else { FlagOp::Sub(bits) };
        Self {
            lhs: expr,
            rhs: "0".to_owned(),
            op,
            bits,
            ovf: Some((raw_val, "1".to_owned())),
            carry: Some(prev_cf),
            signed: (false, false),
            cuts: false,
        }
    }

    pub fn unary_width(mnemonic: Mnemonic, bits: u8, expr: String, raw_val: String) -> Self {
        let (op, ovf) = match mnemonic {
            Mnemonic::Inc => (FlagOp::Add(bits), Some((raw_val, "1".to_owned()))),
            Mnemonic::Dec => (FlagOp::Sub(bits), Some((raw_val, "1".to_owned()))),
            Mnemonic::Neg => (FlagOp::Neg, Some((raw_val, String::new()))),
            _ => (FlagOp::Other, None),
        };
        Self { lhs: expr, rhs: "0".to_owned(), op, bits, ovf, carry: None, signed: (false, false), cuts: false }
    }
}

pub fn wrap_term(s: &str) -> String {
    // `(u8)(a + b)` holds together as it is.
    let cast = [8, 16].into_iter().any(|bits| crate::c_types::stored(s, bits) != s);
    if s.contains(' ') && trim_parens(s) == s && !cast && !(s.starts_with("((") && s.ends_with(']')) {
        format!("({s})")
    } else {
        s.to_owned()
    }
}

pub fn signed_arg(expr: &str) -> String {
    let one = crate::brackets::is_one(expr);
    match expr {
        _ if expr.parse::<i64>().is_ok() || one && expr.starts_with("(i64)") => expr.to_owned(),
        _ if one => format!("(i64){expr}"),
        _ => format!("(i64){}", wrap_term(expr)),
    }
}

fn overflow_expr(negated: bool, flags: &Flags) -> String {
    let bang = if negated { "!" } else { "" };
    if let Some((a, b)) = &flags.ovf {
        match flags.op {
            FlagOp::Add(bits) => return format!("{bang}add_overflow({}, {})", i_term(a, bits), i_term(b, bits)),
            FlagOp::Sub(bits) => return format!("{bang}sub_overflow({}, {})", i_term(a, bits), i_term(b, bits)),
            FlagOp::Mul => return format!("{bang}mul_overflow({}, {})", i_term(a, flags.bits), i_term(b, flags.bits)),
            FlagOp::UMul => return format!("{bang}umul_overflow({a}, {b})"),
            // Only the lowest number has no opposite.
            FlagOp::Neg => {
                let lowest = match flags.bits {
                    8 => "-128",
                    16 => "-32768",
                    32 => "0x80000000",
                    _ => "0x8000000000000000",
                };
                let is = if negated { "!=" } else { "==" };
                return format!("{} {is} {lowest}", i_term(a, flags.bits));
            }
            FlagOp::Other
            | FlagOp::Adc(_)
            | FlagOp::Sbb(_)
            | FlagOp::FloatCmp
            | FlagOp::Status(_)
            | FlagOp::Ordered
            | FlagOp::Joined(_)
            | FlagOp::Known => {}
        }
    }
    if flags.rhs == "0" {
        format!("{bang}overflow({})", flags.lhs)
    } else {
        format!("{bang}overflow({}, {})", flags.lhs, flags.rhs)
    }
}

pub fn cond_expr(cc: ConditionCode, flags: Option<&Flags>) -> String {
    let Some(f) = flags else {
        return format!("cc_{cc:?}").to_ascii_lowercase();
    };
    if f.op == FlagOp::FloatCmp {
        return crate::float_alu::condition(cc, f);
    }
    if let FlagOp::Joined(start) = f.op {
        return crate::joined_flags::condition(cc, start).unwrap_or_else(|| cond_expr(cc, None));
    }
    if f.op == FlagOp::Ordered {
        return match cc {
            ConditionCode::p => "0".to_owned(),
            ConditionCode::np => "1".to_owned(),
            _ => cond_expr(cc, None),
        };
    }
    if let FlagOp::Status(mask) = f.op {
        return crate::fpu::status::condition(cc, mask, f).unwrap_or_else(|| cond_expr(cc, None));
    }
    if f.op == FlagOp::Known {
        return f.known_condition(cc).unwrap_or_else(|| cond_expr(cc, None));
    }
    if let FlagOp::Adc(bits) | FlagOp::Sbb(bits) = f.op
        && let Some(s) = carry_cond_expr(cc, f, matches!(f.op, FlagOp::Adc(_)), bits)
    {
        return s;
    }
    if let Some(cf) = f.carry.as_deref() {
        match cc {
            ConditionCode::b => return cf.to_owned(),
            ConditionCode::ae => return format!("!({})", wrap_term(cf)),
            ConditionCode::be => return format!("({} || {} == 0)", wrap_term(cf), wrap_term(&f.lhs)),
            ConditionCode::a => return format!("(!{} && {} != 0)", wrap_term(cf), wrap_term(&f.lhs)),
            _ => {}
        }
    }
    if let FlagOp::Add(bits) | FlagOp::Sub(bits) = f.op
        && let Some(s) = arith_cond_expr(cc, f, matches!(f.op, FlagOp::Add(_)), bits)
    {
        return s;
    }
    if f.rhs == "1"
        && matches!(cc, ConditionCode::e | ConditionCode::ne)
        && let Some(gt) = simplify_cmp_eq_one(&f.lhs)
    {
        return if cc == ConditionCode::e { gt } else { format!("!({gt})") };
    }
    match cc {
        ConditionCode::o => return overflow_expr(false, f),
        ConditionCode::no => return overflow_expr(true, f),
        ConditionCode::b if matches!(f.op, FlagOp::Mul | FlagOp::UMul) => return overflow_expr(false, f),
        ConditionCode::ae if matches!(f.op, FlagOp::Mul | FlagOp::UMul) => return overflow_expr(true, f),
        ConditionCode::b if f.op == FlagOp::Neg => {
            if let Some((a, _)) = &f.ovf {
                return format!("{} != 0", wrap_term(a));
            }
        }
        ConditionCode::ae if f.op == FlagOp::Neg => {
            if let Some((a, _)) = &f.ovf {
                return format!("{} == 0", wrap_term(a));
            }
        }
        ConditionCode::p => {
            return if f.rhs == "0" { format!("isnan({})", f.lhs) } else { format!("isnan({}, {})", f.lhs, f.rhs) };
        }
        ConditionCode::np => {
            return if f.rhs == "0" { format!("!isnan({})", f.lhs) } else { format!("!isnan({}, {})", f.lhs, f.rhs) };
        }
        _ => {}
    }
    let op_entry = CC_OPS.iter().find(|(c, _, _)| *c == cc);
    let (_, op, signed) = op_entry.unwrap_or(&(ConditionCode::ne, "!=", false));
    if *signed {
        format!("{} {op} {}", i_term(&f.lhs, f.bits), i_term(&f.rhs, f.bits))
    } else {
        let ordered = !matches!(*op, "==" | "!=");
        let term = |text: &str, signed: bool| {
            let signed = signed || ordered && f.cuts && (text == f.lhs || text.starts_with('-'));
            let casts = (ordered || f.bits < 32) && signed || f.bits < 32 && crate::c_types::is_sum(text);
            // The operand is a comparison itself.
            let grouped =
                || if crate::opposite::comparison(text).is_some() { format!("({text})") } else { text.to_owned() };
            if casts { crate::c_types::fit(text, f.bits) } else { grouped() }
        };
        format!("{} {op} {}", term(&f.lhs, f.signed.0), term(&f.rhs, f.signed.1))
    }
}

pub fn neg_cond_expr(cc: ConditionCode, flags: Option<&Flags>) -> String {
    let inv = match cc {
        ConditionCode::o => ConditionCode::no,
        ConditionCode::no => ConditionCode::o,
        ConditionCode::p => ConditionCode::np,
        ConditionCode::np => ConditionCode::p,
        _ => CC_OPS.iter().position(|(c, _, _)| *c == cc).map_or(cc, |i| CC_OPS[i ^ 1].0),
    };
    cond_expr(inv, flags)
}

pub fn has_call(stmt: &str) -> bool {
    let trimmed = stmt.trim_start();
    if trimmed.starts_with("/*") {
        return false;
    }
    let bytes = trimmed.as_bytes();
    let (mut in_str, mut esc, mut i) = (false, false, 0);
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
        } else if b == b'"' {
            in_str = true;
        } else if i + 1 < bytes.len() && (b.is_ascii_alphanumeric() || b == b'_') && bytes[i + 1] == b'(' {
            return true;
        }
        i += 1;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::{FlagOp, Flags, cond_expr, neg_cond_expr};
    use iced_x86::{ConditionCode, Mnemonic};

    #[test]
    fn disambiguates_signed_overflow_and_conditions() {
        let cmp_zero = Flags::cmp("0".to_owned(), "*(u64 *)(r13 + 0xa18)".to_owned());
        assert_eq!(neg_cond_expr(ConditionCode::o, Some(&cmp_zero)), "!sub_overflow(0, (i64)*(u64 *)(r13 + 0xa18))");
        assert_eq!(cond_expr(ConditionCode::o, Some(&cmp_zero)), "sub_overflow(0, (i64)*(u64 *)(r13 + 0xa18))");

        let add_f = Flags::arith(
            FlagOp::from_bin_width(Mnemonic::Add, 64),
            "rax".to_owned(),
            "rax".to_owned(),
            "rbx".to_owned(),
        );
        assert_eq!(cond_expr(ConditionCode::o, Some(&add_f)), "add_overflow((i64)rax, (i64)rbx)");

        let mul_f = Flags::arith(
            FlagOp::from_bin_width(Mnemonic::Imul, 64),
            "rdx".to_owned(),
            "rdi".to_owned(),
            "5".to_owned(),
        );
        assert_eq!(cond_expr(ConditionCode::o, Some(&mul_f)), "mul_overflow((i64)rdi, 5)");

        let neg_f = Flags::unary_width(Mnemonic::Neg, 64, "(-x)".to_owned(), "x".to_owned());
        assert_eq!(cond_expr(ConditionCode::o, Some(&neg_f)), "(i64)x == 0x8000000000000000");

        let inc_f = Flags::unary_width(Mnemonic::Inc, 64, "(x + 1)".to_owned(), "x".to_owned());
        assert_eq!(cond_expr(ConditionCode::o, Some(&inc_f)), "add_overflow((i64)x, 1)");

        let dec_f = Flags::unary_width(Mnemonic::Dec, 64, "(x - 1)".to_owned(), "x".to_owned());
        assert_eq!(cond_expr(ConditionCode::o, Some(&dec_f)), "sub_overflow((i64)x, 1)");

        let other = Flags::other("xmm0".to_owned(), "xmm1".to_owned());
        assert_eq!(neg_cond_expr(ConditionCode::o, Some(&other)), "!overflow(xmm0, xmm1)");
        assert_eq!(cond_expr(ConditionCode::np, Some(&other)), "!isnan(xmm0, xmm1)");
    }
}
