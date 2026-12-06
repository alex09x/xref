/*
 * XRef — Message templates of `errors`: rustc byte templates and plain strings as `{}` text
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The text of a rustc `fmt::Arguments` byte template (the grammar described in
//! [`crate::fmt_template`]) with `{}` in place of every placeholder, and plain strings escaped
//! the same way so both read as format strings.

use std::ops::Range;

use iced_x86::Instruction;

use crate::image::Image;

/// Parts read before a template is given up.
const MAX_PARTS: usize = 512;

/// Literal braces written as a format string writes them.
pub fn escape(text: &str) -> String {
    text.replace('{', "{{").replace('}', "}}")
}

/// The template starting at `start` as text with `{}` for each placeholder, and the placeholder
/// count. `None` unless it parses completely up to its terminating 0, has a placeholder (rustc
/// makes a plain `&str` of a format string without arguments), has text next to it and every
/// piece is printable. A template of placeholders alone is a few bytes that any data may hold:
/// the address of a constant an arm passes as an argument reads as one.
pub fn render(image: &Image, start: u64) -> Option<(String, usize)> {
    let mut at = start;
    let mut text = String::new();
    let mut placeholders = 0usize;
    for _ in 0..MAX_PARTS {
        let n = image.read(at, 1)?[0];
        at = at.checked_add(1)?;
        let (piece_start, len) = match n {
            0 => return (placeholders > 0 && text.len() > 2 * placeholders).then_some((text, placeholders)),
            1..=0x7f => (at, usize::from(n)),
            0x80 => {
                let raw = image.read(at, 2)?;
                (at.checked_add(2)?, usize::from(u16::from_le_bytes([raw[0], raw[1]])))
            }
            0xc0..=0xff => {
                if (n & 0x10 != 0 && n & 0x02 == 0) || (n & 0x20 != 0 && n & 0x04 == 0) {
                    return None;
                }
                placeholders += 1;
                text.push_str("{}");
                let skip = u64::from(n & 1) * 4
                    + u64::from(n >> 1 & 1) * 2
                    + u64::from(n >> 2 & 1) * 2
                    + u64::from(n >> 3 & 1) * 2;
                at = at.checked_add(skip)?;
                continue;
            }
            _ => return None,
        };
        let piece = std::str::from_utf8(image.read(piece_start, len)?).ok()?;
        if piece.chars().any(|c| c.is_control() && c != '\n' && c != '\t') {
            return None;
        }
        text.push_str(&escape(piece));
        at = piece_start.checked_add(u64::try_from(len).ok()?)?;
    }
    None
}

/// The message an arm (the instructions `block` of `listing`) writes: the first byte template it
/// loads anywhere in the block, else its first `(ptr, len)` literal. Templates are looked for only
/// outside code, where data lives.
///
/// A message without arguments is `f.write_str("...")`, and with `Formatter::write_str` inlined
/// the arm ends in a jump through the writer's vtable (`lea rsi, [text]; mov edx, N; jmp rax`):
/// that jump takes the literal as a call does. A load passed with a length is that literal and
/// never a template: read as one, its first character would be a piece length and the text
/// would run on into the strings after it.
pub fn of_arm(image: &Image, listing: &[Instruction], block: Range<usize>) -> Option<(String, usize)> {
    let loads = || listing.get(block.clone()).into_iter().flatten().filter(|i| i.is_ip_rel_memory_operand());
    let arm = listing.get(block.start).map_or(0, Instruction::ip);
    let plain = |i: &Instruction| crate::literal_len::literal_at_tail(image, listing, i.ip(), arm);
    let paired = |i: &&Instruction| crate::literal_len::len_at_tail(listing, i.ip(), arm).is_some();
    loads()
        .filter(|i| !paired(i))
        .map(Instruction::ip_rel_memory_address)
        .filter(|&target| image.function_at(target).is_none())
        .find_map(|target| render(image, target))
        .or_else(|| loads().find_map(|i| plain(i).map(|text| (escape(&text), 0))))
}

#[cfg(test)]
mod tests {
    use iced_x86::{Decoder, DecoderOptions, Instruction};

    use super::{escape, of_arm, render};
    use crate::image::{Image, Segment};

    fn image(bytes: &[u8]) -> Image {
        Image {
            data: bytes.to_vec(),
            segments: vec![Segment { va: 0x1000, offset: 0, size: bytes.len() }],
            ..Image::default()
        }
    }

    #[test]
    fn errors_table_template_puts_braces_where_arguments_go() {
        // "expected {} bytes, got {}" as rustc 1.9x encodes it.
        let t = image(b"\x09expected \xc0\x0c bytes, got \xc0\x00");
        assert_eq!(render(&t, 0x1000), Some(("expected {} bytes, got {}".to_owned(), 2)));
        // A leading placeholder, flags + width + precision fields, and a long piece.
        let mut b = vec![0xc7, 1, 2, 3, 4, 5, 0, 2, 0, 0x80, 3, 0];
        b.extend_from_slice(b"x}y\0");
        assert_eq!(render(&image(&b), 0x1000), Some(("{}x}}y".to_owned(), 1)));
    }

    #[test]
    fn errors_table_template_reads_a_message_written_by_a_tail_jump() {
        // lea rsi,[rip+7]; mov edx,5; jmp rax; "hello": `f.write_str("hello")` with the call inlined.
        let mut bytes = vec![0x48, 0x8d, 0x35, 7, 0, 0, 0, 0xba, 5, 0, 0, 0, 0xff, 0xe0];
        bytes.extend_from_slice(b"hello, and what follows it");
        let image = image(&bytes);
        let listing: Vec<Instruction> =
            Decoder::with_ip(64, &bytes[..14], 0x1000, DecoderOptions::NONE).into_iter().collect();
        assert_eq!(of_arm(&image, &listing, 0..listing.len()), Some(("hello".to_owned(), 0)));
        // A message ending in a newline is still a message; a NUL in it is not text.
        let mut bytes = vec![0x48, 0x8d, 0x35, 7, 0, 0, 0, 0xba, 5, 0, 0, 0, 0xff, 0xe0];
        bytes.extend_from_slice(b"bad\t\n\0tail");
        let image = self::image(&bytes);
        assert_eq!(of_arm(&image, &listing, 0..listing.len()), Some(("bad\t\n".to_owned(), 0)));
        let mut six = listing;
        six[1] = Decoder::with_ip(64, &[0xba, 6, 0, 0, 0], 0x1007, DecoderOptions::NONE).decode();
        assert_eq!(of_arm(&image, &six, 0..six.len()), None);
    }

    #[test]
    fn errors_table_template_keeps_a_message_with_its_length_whatever_its_first_byte() {
        // lea rsi,[rip+7]; mov edx,5; jmp rax; "#aaaa": read as a byte template, '#' (35) is a
        // piece length, and the 35 bytes after it end at a placeholder and a 0.
        let mut bytes = vec![0x48, 0x8d, 0x35, 7, 0, 0, 0, 0xba, 5, 0, 0, 0, 0xff, 0xe0, b'#'];
        bytes.extend_from_slice(&[b'a'; 35]);
        bytes.extend_from_slice(&[0xc0, 0]);
        let image = image(&bytes);
        assert!(render(&image, 0x100e).is_some(), "the text parses as a template");
        let listing: Vec<Instruction> =
            Decoder::with_ip(64, &bytes[..14], 0x1000, DecoderOptions::NONE).into_iter().collect();
        assert_eq!(of_arm(&image, &listing, 0..listing.len()), Some(("#aaaa".to_owned(), 0)));
    }

    #[test]
    fn errors_table_template_rejects_plain_runs_and_control_bytes() {
        assert_eq!(render(&image(b"\x05alpha\x04beta\0"), 0x1000), None, "no placeholder");
        assert_eq!(render(&image(b"\x02a\x01\xc0\0"), 0x1000), None, "control byte in a piece");
        assert_eq!(render(&image(b"\x05hello\xc0"), 0x1000), None, "no terminating 0");
        // `u32::MAX` followed by zeros parses as one placeholder with every option: no text, no template.
        assert_eq!(render(&image(&[0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0]), 0x1000), None);
        assert_eq!(render(&image(b"\xc0\0"), 0x1000), None, "a placeholder alone");
        assert_eq!(escape("{a}"), "{{a}}");
    }
}
