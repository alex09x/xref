/*
 * XRef — AArch64: instruction text, with PC-relative operands as absolute addresses
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The text comes from yaxpeax-arm, which prints a PC-relative operand as `$+0x40`; it is
//! replaced by the address it names, and the address an `add`, load or store completes from an
//! `adrp` page follows in parentheses. A word that is no instruction prints as `.word`.

use yaxpeax_arch::{Decoder, U8Reader};
use yaxpeax_arm::armv8::a64::InstDecoder;

use super::decode::Kind;
use super::flow::Fact;

/// The address a PC-relative operand names, for the instructions that have one.
const fn pc_relative(kind: Kind) -> Option<u64> {
    match kind {
        Kind::Call(target)
        | Kind::Jump(target)
        | Kind::CondJump(target)
        | Kind::Adr { target, .. }
        | Kind::Literal { target, .. }
        | Kind::Adrp { page: target, .. } => Some(target),
        _ => None,
    }
}

/// `text` with its `$+0x…` or `$-0x…` operand replaced by `address`.
fn absolute(text: &str, address: u64) -> String {
    let Some(at) = text.find('$') else {
        return text.to_owned();
    };
    let end = text[at..].find([',', ']', ' ']).map_or(text.len(), |length| at + length);
    format!("{}{address:#x}{}", &text[..at], &text[end..])
}

/// The text of one instruction.
pub fn format(fact: &Fact) -> String {
    let bytes = fact.word.to_le_bytes();
    let mut reader = U8Reader::new(&bytes);
    let Ok(instruction) = InstDecoder::default().decode(&mut reader) else {
        return format!(".word {:#010x}", fact.word);
    };
    let text = instruction.to_string();
    match (pc_relative(fact.kind), fact.memory) {
        (Some(address), _) => absolute(&text, address),
        (None, Some(memory)) => format!("{text} ({memory:#x})"),
        (None, None) => text,
    }
}

#[cfg(test)]
mod tests {
    use super::format;
    use crate::arm64::flow::facts;

    fn texts(words: &[u32], start: u64) -> Vec<String> {
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        facts(&bytes, start).iter().map(format).collect()
    }

    #[test]
    fn pc_relative_operands_print_as_addresses() {
        // bl +0x10; adrp x0, 0x3000; add x0, x0, #0x123; cbz x1, +0x8; udf.
        let shown = texts(&[0x9400_0004, 0xb000_0000, 0x9104_8c00, 0xb400_0041, 0x0000_0000], 0x2000);
        assert_eq!(shown[0], "bl 0x2010");
        assert_eq!(shown[1], "adrp x0, 0x3000");
        assert!(shown[2].starts_with("add x0, x0, #0x123") && shown[2].ends_with(" (0x3123)"), "{}", shown[2]);
        assert_eq!(shown[3], "cbz x1, 0x2014");
        assert!(!shown[4].contains('$'), "{}", shown[4]);
    }
}
