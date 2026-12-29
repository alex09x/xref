/*
 * XRef — 80-bit constants in pseudo-C
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! An 80-bit constant of the x87 unit has 64 bits of precision, a double 53. One that a double holds prints as
//! a double; another one gets the `L` of C and as many digits as it takes to read the same bits back (#577).

use std::cmp::Ordering;

/// The parts of an 80-bit value: its sign, its exponent with the bias, and the 64 bits of its mantissa.
#[derive(Clone, Copy)]
struct Parts {
    negative: bool,
    exponent: i32,
    mantissa: u64,
}

impl Parts {
    fn of(bytes: &[u8; 10]) -> Self {
        let [m0, m1, m2, m3, m4, m5, m6, m7, low, high] = *bytes;
        let top = u16::from_le_bytes([low, high]);
        let mantissa = u64::from_le_bytes([m0, m1, m2, m3, m4, m5, m6, m7]);
        Self { negative: top & 0x8000 != 0, exponent: i32::from(top & 0x7fff), mantissa }
    }

    /// The power of two that the mantissa is multiplied with: the lowest exponent stands for the next one.
    fn power(self) -> i32 {
        self.exponent.max(1) - 16383 - 63
    }

    /// The value as a double, when a double holds it.
    fn double(self) -> Option<f64> {
        if self.mantissa == 0 {
            return Some(0.0);
        }
        let bits = 64 - self.mantissa.leading_zeros() - self.mantissa.trailing_zeros();
        let top = self.power() + 63 - i32::try_from(self.mantissa.leading_zeros()).ok()?;
        if bits > 53 || !(-1022..=1023).contains(&top) {
            return None;
        }
        #[allow(clippy::cast_precision_loss)]
        let mantissa = (self.mantissa >> self.mantissa.trailing_zeros()) as f64;
        // Two steps: the power alone can be out of the range of a double.
        let power = self.power() + i32::try_from(self.mantissa.trailing_zeros()).ok()?;
        Some(mantissa * 2_f64.powi(power / 2) * 2_f64.powi(power - power / 2))
    }
}

/// The 80-bit value in `bytes` as a constant in C.
pub fn text(bytes: &[u8; 10]) -> String {
    let parts = Parts::of(bytes);
    let sign = if parts.negative { "-" } else { "" };
    if parts.exponent == 0x7fff {
        return if parts.mantissa << 1 == 0 { format!("{sign}INFINITY") } else { "NAN".to_owned() };
    }
    let digits = || format!("{sign}{}L", shortest(parts.mantissa, parts.power()));
    parts.double().map_or_else(digits, |value| format!("{sign}{value:?}"))
}

/// A whole number of any size, the low digits first.
#[derive(Clone, Default)]
struct Big(Vec<u32>);

impl Big {
    fn of(value: u64) -> Self {
        let mut big = Self(vec![(value & 0xffff_ffff) as u32, (value >> 32) as u32]);
        big.trim();
        big
    }

    fn trim(&mut self) {
        while self.0.last() == Some(&0) {
            self.0.pop();
        }
    }

    fn times(&mut self, factor: u32) {
        let mut carry = 0;
        for digit in &mut self.0 {
            let product = u64::from(*digit) * u64::from(factor) + carry;
            *digit = (product & 0xffff_ffff) as u32;
            carry = product >> 32;
        }
        if carry > 0 {
            self.0.push((carry & 0xffff_ffff) as u32);
        }
    }

    fn shifted(mut self, by: u32) -> Self {
        self.times(1 << (by % 32));
        if !self.0.is_empty() {
            self.0.splice(0..0, std::iter::repeat_n(0, (by / 32) as usize));
        }
        self
    }

    fn plus(&self, other: &Self) -> Self {
        let (mut sum, mut carry) = (Vec::with_capacity(self.0.len().max(other.0.len()) + 1), 0);
        for at in 0..self.0.len().max(other.0.len()) {
            let digit = |big: &Self| u64::from(big.0.get(at).copied().unwrap_or(0));
            let digits = digit(self) + digit(other) + carry;
            sum.push((digits & 0xffff_ffff) as u32);
            carry = digits >> 32;
        }
        sum.push((carry & 0xffff_ffff) as u32);
        let mut sum = Self(sum);
        sum.trim();
        sum
    }

    /// Takes `other`, which is not larger, away.
    fn take(&mut self, other: &Self) {
        let mut borrow = false;
        for (at, digit) in self.0.iter_mut().enumerate() {
            let (less, first) = digit.overflowing_sub(other.0.get(at).copied().unwrap_or(0));
            let (less, second) = less.overflowing_sub(u32::from(borrow));
            *digit = less;
            borrow = first || second;
        }
        self.trim();
    }

    fn compare(&self, other: &Self) -> Ordering {
        self.0.len().cmp(&other.0.len()).then_with(|| self.0.iter().rev().cmp(other.0.iter().rev()))
    }
}

/// The shortest decimal number that is nearer to `mantissa * 2^power` than to any other 80-bit value (the way of
/// Steele and White).
fn shortest(mantissa: u64, power: i32) -> String {
    // The value is `rest / scale`, and half of the distance to the next one `half / scale`.
    let up = power.max(0).unsigned_abs();
    let down = power.min(0).unsigned_abs();
    let mut rest = Big::of(mantissa).shifted(up + 1);
    let mut scale = Big::of(1).shifted(down + 1);
    let mut half = Big::of(1).shifted(up);
    // A power of two has its lower neighbour at half the distance; the smaller one is right for both sides.
    if mantissa == 1 << 63 {
        rest.times(2);
        scale.times(2);
    }
    let even = mantissa & 1 == 0;
    let mut exponent = 0;
    // One digit in front of the point.
    while rest.plus(&half).compare(&scale) != Ordering::Less {
        scale.times(10);
        exponent += 1;
    }
    loop {
        let (mut first, mut near) = (rest.clone(), half.clone());
        first.times(10);
        near.times(10);
        if first.plus(&near).compare(&scale) != Ordering::Less {
            break;
        }
        (rest, half) = (first, near);
        exponent -= 1;
    }
    exponent -= 1;
    let mut digits = String::new();
    loop {
        rest.times(10);
        half.times(10);
        let mut digit = 0_u8;
        while rest.compare(&scale) != Ordering::Less {
            rest.take(&scale);
            digit += 1;
        }
        let low = match rest.compare(&half) {
            Ordering::Less => true,
            Ordering::Equal => even,
            Ordering::Greater => false,
        };
        let high = match rest.plus(&half).compare(&scale) {
            Ordering::Greater => true,
            Ordering::Equal => even,
            Ordering::Less => false,
        };
        if low || high {
            let up = high && (!low || rest.plus(&rest).compare(&scale) != Ordering::Less);
            digits.push(char::from(b'0' + digit + u8::from(up)));
            return placed(&digits, exponent);
        }
        digits.push(char::from(b'0' + digit));
    }
}

/// `digits` with the point behind the first one, times ten to `exponent`: `0.1`, `123.4`, `1.5e30`.
fn placed(digits: &str, exponent: i32) -> String {
    let length = i32::try_from(digits.len()).unwrap_or(i32::MAX);
    let zeros = |count: i32| "0".repeat(usize::try_from(count).unwrap_or(0));
    match exponent {
        0..=20 if exponent + 1 >= length => format!("{digits}{}.0", zeros(exponent + 1 - length)),
        0..=20 => {
            let (whole, part) = digits.split_at(usize::try_from(exponent).unwrap_or(0) + 1);
            format!("{whole}.{part}")
        }
        -5..=-1 => format!("0.{}{digits}", zeros(-exponent - 1)),
        _ if length == 1 => format!("{digits}e{exponent}"),
        _ => format!("{}.{}e{exponent}", &digits[..1], &digits[1..]),
    }
}

#[cfg(test)]
mod tests {
    use super::text;

    /// The bytes of `mantissa * 2^(exponent - 63)`.
    fn bytes(negative: bool, exponent: i32, mantissa: u64) -> [u8; 10] {
        let mut bytes = [0; 10];
        bytes[..8].copy_from_slice(&mantissa.to_le_bytes());
        let top = u16::try_from(exponent + 16383).unwrap_or(0) | u16::from(negative) << 15;
        bytes[8..].copy_from_slice(&top.to_le_bytes());
        bytes
    }

    #[test]
    fn what_a_double_holds_prints_as_one() {
        assert_eq!(text(&bytes(false, 0, 1 << 63)), "1.0");
        assert_eq!(text(&bytes(true, 1, 0xa000_0000_0000_0000)), "-2.5");
        assert_eq!(text(&bytes(false, -16383, 0)), "0.0");
        assert_eq!(text(&bytes(false, -4, 0xcccc_cccc_cccc_d000)), "0.1");
        assert_eq!(text(&bytes(false, 16384, 1 << 63)), "INFINITY");
        assert_eq!(text(&bytes(true, 16384, 1 << 63)), "-INFINITY");
        assert_eq!(text(&bytes(false, 16384, 3 << 62)), "NAN");
    }

    #[test]
    fn more_digits_than_a_double_has() {
        // pi, 1/10 and 1/3 as `long double` constants.
        assert_eq!(text(&bytes(false, 1, 0xc90f_daa2_2168_c235)), "3.1415926535897932385L");
        assert_eq!(text(&bytes(false, -4, 0xcccc_cccc_cccc_cccd)), "0.1L");
        assert_eq!(text(&bytes(false, -10, 0x8312_6e97_8d4f_df3b)), "0.001L");
        assert_eq!(text(&bytes(true, -2, 0xaaaa_aaaa_aaaa_aaab)), "-0.33333333333333333334L");
        assert_eq!(text(&bytes(false, 63, 0xffff_ffff_ffff_ffff)), "18446744073709551615.0L");
    }

    #[test]
    fn the_ends_of_the_range() {
        // LDBL_MAX, LDBL_MIN and the smallest value above zero.
        assert_eq!(text(&bytes(false, 16383, u64::MAX)), "1.189731495357231765e4932L");
        assert_eq!(text(&bytes(false, -16382, 1 << 63)), "3.3621031431120935063e-4932L");
        assert_eq!(text(&bytes(false, -16383, 1)), "4e-4951L");
    }
}
