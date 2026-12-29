/*
 * XRef — the numbers that a call takes from the stack
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Two pushes pass one `double` in 32-bit code, and a constant is on the stack as the integers that have its bits. The
//! type of the parameter says what the values there are together.

use std::collections::{BTreeMap, HashMap};

use super::part_of;
use crate::fpu::F80;
use crate::sig::xmm::{F32, F64};

/// `text`, which the code has put on the stack with a general register or as a constant, as bits.
fn bits(text: &str) -> Option<u64> {
    let bits = u8::try_from(crate::abi::ptr() * 8).unwrap_or(64);
    crate::carry_cond::parse_const_u64(text, bits)
}

/// Whether `text` names an integer: a number in floating point has other names.
fn is_integer(text: &str, numbers: &HashMap<String, &str>) -> bool {
    let text = text.strip_prefix("(u32)").unwrap_or(text);
    // `(v_1 ^ 0x80000000)` is the number in `v_1` with the other sign.
    let inner = crate::brackets::bare(text);
    let mut operators = crate::brackets::operators(inner);
    if let (Some((at, operator)), None) = (operators.next(), operators.next()) {
        let sides = [&inner[..at], &inner[at + operator.len() + 2..]];
        return match operator {
            "^" | "&" | "|" | "<<" | ">>" | "%" => true,
            "+" | "-" | "*" | "/" => sides.iter().all(|side| is_integer(side, numbers)),
            _ => false,
        };
    }
    let variable =
        text.starts_with("slot_") || text.starts_with("old_") || text.starts_with("arg_") && !text.starts_with("arg_f");
    variable && !numbers.contains_key(text)
        || bits(text).is_some()
        || text.starts_with("v_")
        || text.starts_with("*(u32 *)")
        || text.starts_with("*(u64 *)")
}

/// An address as the pointer in it and the distance from there.
fn distance(address: &str) -> (&str, u64) {
    let parts =
        address.rsplit_once(" + ").and_then(|(base, at)| Some((base, crate::carry_cond::parse_const_u64(at, 64)?)));
    parts.unwrap_or((address, 0))
}

/// The number of the type `ty` that the values in `places` of the stack make, when the code has moved its bits.
pub fn joined(ty: &str, places: &[String], numbers: &HashMap<String, &str>) -> Option<String> {
    // `(v_1 < 31 ? *(u32 *)(0x5d3234) : 0x41200000)` is a choice of two numbers.
    if let ([text], F32 | F64) = (places, ty)
        && let Some((asked, one, other)) = crate::brackets::choice(crate::brackets::trim_parens(text))
        && let [Some(one), Some(other)] = [one, other].map(|arm| joined(ty, &[arm.to_owned()], numbers))
    {
        return Some(format!("({asked} ? {one} : {other})"));
    }
    if places.is_empty() || !places.iter().all(|text| is_integer(text, numbers)) {
        return None;
    }
    // The parts of one number.
    let unit = if crate::abi::ptr() == 4 { "u32" } else { "u64" };
    if places.len() > 1
        && let Some(name) = places[0].strip_prefix(&format!("*({unit} *)&"))
        && places
            .iter()
            .zip((0..).step_by(usize::try_from(crate::abi::ptr()).unwrap_or(8)))
            .all(|(text, inside)| *text == part_of(name, inside, unit))
    {
        // Another call can take a longer number from the same place.
        let own = numbers.get(name) == Some(&ty) || !matches!(ty, F32 | F64 | F80);
        return Some(if own { name.to_owned() } else { part_of(name, 0, ty) });
    }
    // The parts of one number behind a pointer.
    let load = format!("*({unit} *)");
    let loads = places.iter().map(|text| Some(distance(crate::brackets::trim_parens(text.strip_prefix(&load)?))));
    let addresses: Option<Vec<(&str, u64)>> = loads.collect();
    if let Some(&[(base, first), ref rest @ ..]) = addresses.as_deref()
        && !rest.is_empty()
        && rest.iter().zip(1..).all(|(&(other, at), part)| other == base && at == first + part * crate::abi::ptr_u64())
    {
        return places[0].strip_prefix(&load).map(|address| format!("*({ty} *){address}"));
    }
    let known: Option<Vec<u64>> = places.iter().map(|text| bits(text)).collect();
    match (ty, known.as_deref(), places) {
        (F32, Some(&[bits]), _) => {
            // `push -0x40800000` of 64-bit code has the sign of the constant above it.
            Some(crate::float_alu::float_literal(u32::try_from(bits & 0xffff_ffff).ok()?))
        }
        (F32, None, [text]) => {
            let text = text.strip_prefix("(u32)").unwrap_or(text);
            let load = text.strip_prefix("*(u32 *)");
            let bits = || format!("f32_from_bits({})", crate::brackets::trim_parens(text));
            Some(load.map_or_else(bits, |address| format!("*(f32 *){address}")))
        }
        // One place of 64-bit code has all of it.
        (F64, Some(&[bits]), _) => Some(crate::float_alu::double_literal(bits)),
        (F64, None, [text]) => {
            let load = text.strip_prefix("*(u64 *)");
            let bits = || format!("f64_from_bits({})", crate::brackets::trim_parens(text));
            Some(load.map_or_else(bits, |address| format!("*(f64 *){address}")))
        }
        (F64, Some(&[low, high]), _) => Some(crate::float_alu::double_literal(high << 32 | low)),
        (F64, None, [low, high]) => {
            let [low, high] = [low, high].map(|text| crate::simplify::grouped(text));
            Some(format!("f64_from_bits((u64){high} << 32 | (u32){low})"))
        }
        (F80, Some(parts), _) => {
            let part = usize::try_from(crate::abi::ptr()).unwrap_or(8);
            let mut bytes: Vec<u8> = parts.iter().flat_map(|bits| bits.to_le_bytes().into_iter().take(part)).collect();
            bytes.truncate(10);
            let bytes: [u8; 10] = bytes.try_into().ok()?;
            Some(crate::fpu::literal::text(&bytes))
        }
        // The mantissa, and the exponent with the sign.
        (F80, None, [mantissa, high]) => Some(format!("f80_from_bits({mantissa}, {high})")),
        (F80, None, [low, middle, high]) => {
            let [low, middle] = [low, middle].map(|text| crate::simplify::grouped(text));
            Some(format!("f80_from_bits((u64){middle} << 32 | (u32){low}, {high})"))
        }
        _ => None,
    }
}

/// The arguments in the `places` of the stack for a callee that takes them with `types`, none for one that is not
/// known. A number that has more than one place has its value in the first and nothing in the others.
pub fn arguments(
    places: &[String],
    types: Option<&BTreeMap<usize, &'static str>>,
    numbers: &HashMap<String, &str>,
) -> Vec<String> {
    let (mut args, mut at) = (Vec::new(), 0);
    while at < places.len() {
        let ty = types.and_then(|types| types.get(&at).copied()).unwrap_or("");
        let count = crate::stack_args::places(ty);
        if let Some(number) = places.get(at..at + count).and_then(|places| joined(ty, places, numbers)) {
            args.push(number);
            at += count;
            continue;
        }
        if !places[at].is_empty() {
            // The parameter of a known callee has the type itself.
            let cast = ["(f64)", "(f32)"].iter().find_map(|cast| places[at].strip_prefix(cast));
            args.push(cast.filter(|_| ty.starts_with('f')).unwrap_or(&places[at]).to_owned());
        }
        at += 1;
    }
    args
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, HashMap};

    use super::arguments;
    use crate::stack_numbers::part_of;

    #[test]
    fn two_pushes_pass_one_number() {
        let types = BTreeMap::from([(0, "f80"), (2, "f80")]);
        let pushed = [part_of("arg_6", 0, "u64"), part_of("arg_6", 8, "u64"), "fp_1".to_owned(), String::new()];
        let numbers = HashMap::from([("arg_6".to_owned(), "f80")]);
        assert_eq!(arguments(&pushed, Some(&types), &numbers), ["arg_6", "fp_1"]);
        // A slot that is declared as something else gives the bytes.
        assert_eq!(arguments(&pushed, Some(&types), &HashMap::new()), ["*(f80 *)&arg_6", "fp_1"]);
        // 2.5 as its 64 bits of mantissa and the word above them.
        let constant = ["0xa000000000000000".to_owned(), "0x4000".to_owned()];
        assert_eq!(arguments(&constant, Some(&types), &HashMap::new()), ["2.5"]);
        assert_eq!(arguments(&constant, None, &HashMap::new()).len(), 2);
    }

    #[test]
    fn a_number_with_the_other_sign_is_still_its_bits() {
        let types = BTreeMap::from([(0, "f32"), (1, "f32"), (2, "f32")]);
        let pushed = ["(v_1 ^ 0x80000000)", "(v_1 + 0x80000000)", "(fp_1 + 2.0)"].map(str::to_owned);
        let expected = ["f32_from_bits(v_1 ^ 0x80000000)", "f32_from_bits(v_1 + 0x80000000)", "(fp_1 + 2.0)"];
        assert_eq!(arguments(&pushed, Some(&types), &HashMap::new()), expected);
    }
}
