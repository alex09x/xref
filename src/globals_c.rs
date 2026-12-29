/*
 * XRef — global variables by name in pseudo-C and in `sym --data` (#409)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `*(u8 *)(0x4302e0)` reads as `Verbose` when a DWARF variable or a symtab section object lives
//! there; an access inside a larger variable reads as its member or as `Name + 0x8`.

use std::io::Write;

use crate::globals::{self, Global};
use crate::image::Image;

/// The pseudo-C `text` with every load and store at a known global's address named, those of the
/// `stated` ones first.
pub fn rewrite(image: &Image, text: &str, stated: &[Global]) -> String {
    if !text.contains("0x") || (stated.is_empty() && globals::globals(image).is_empty()) {
        return text.to_owned();
    }
    let holding =
        |addr| stated.iter().find(|global| global.contains(addr)).or_else(|| globals::containing(image, addr));
    let text = name_accesses(text, |addr| {
        let typed = |global: &Global| global.type_name.is_some() || !global.members.is_empty();
        holding(addr).map(|global| (global.describe(addr), global.width(addr), typed(global)))
    });
    // The address of a structure or of one of its members, passed on or kept.
    name_addresses(&text, |addr| {
        let global = holding(addr).filter(|global| !global.members.is_empty())?;
        let offset = addr - global.addr;
        if offset == 0 {
            return Some(global.name.clone());
        }
        let member = global.members.iter().find(|member| member.offset == offset)?;
        Some(format!("{}.{}", global.name, outermost(global, &member.name, offset)))
    })
}

/// The outermost structure starting where its member `name`, at `offset`, does: `Server` for
/// `Server.Host`, the first field of `Server`.
fn outermost<'n>(global: &Global, mut name: &'n str, offset: u64) -> &'n str {
    while let Some((parent, _)) = name.rsplit_once('.') {
        let inside = |member: &str| member.strip_prefix(parent).is_some_and(|rest| rest.starts_with('.'));
        if global.members.iter().any(|member| member.offset < offset && inside(&member.name)) {
            break;
        }
        name = parent;
    }
    name
}

/// Each `0xADDR` that stands alone as an argument or an assigned value and that `name` knows, as
/// `&NAME`.
fn name_addresses(text: &str, name: impl Fn(u64) -> Option<String>) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    let mut at = 0;
    while at < bytes.len() {
        match (bytes[at], bytes.get(at + 1)) {
            (b'"' | b'\'', _) => at = past_literal(bytes, at),
            (b'/', Some(b'*')) => at = text[at + 2..].find("*/").map_or(bytes.len(), |end| at + 2 + end + 2),
            (b'/', Some(b'/')) => at = text[at..].find('\n').map_or(bytes.len(), |end| at + end),
            (b'0', Some(b'x')) => {
                let digits = text[at + 2..].bytes().take_while(u8::is_ascii_hexdigit).count();
                let end = at + 2 + digits;
                // `f(0x..`, `, 0x..` and `= 0x..`, not a cast's `)(0x..` nor a sum.
                let before = match (at.checked_sub(1).map(|i| bytes[i]), at.checked_sub(2).map(|i| bytes[i])) {
                    (Some(b'('), Some(b)) => b.is_ascii_alphanumeric() || b == b'_',
                    (Some(b' '), Some(b)) => b == b',' || (b == b'=' && at >= 4 && bytes[at - 3] == b' '),
                    _ => false,
                };
                let named = (before && matches!(bytes.get(end), Some(b')' | b',' | b';')))
                    .then(|| u64::from_str_radix(&text[at + 2..end], 16).ok().and_then(&name))
                    .flatten();
                if let Some(named) = named {
                    out.push_str(&text[copied..at]);
                    out.push('&');
                    out.push_str(&named);
                    copied = end;
                }
                at = end;
            }
            _ => at += 1,
        }
    }
    out.push_str(&text[copied..]);
    out
}

/// Each `*(T *)(0xADDR)` or `*(T *)(0xADDR + N)` in code that `name` knows, as the name it gives
/// with that name's width in bytes; string and character literals and comments stay as they are. A variable whose
/// type nothing states has no sign: a load that has one keeps it, `(i32)total`.
fn name_accesses(text: &str, name: impl Fn(u64) -> Option<(String, Option<u64>, bool)>) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    let mut at = 0;
    while at < bytes.len() {
        match (bytes[at], bytes.get(at + 1)) {
            (b'"' | b'\'', _) => at = past_literal(bytes, at),
            (b'/', Some(b'*')) => at = text[at + 2..].find("*/").map_or(bytes.len(), |end| at + 2 + end + 2),
            (b'/', Some(b'/')) => at = text[at..].find('\n').map_or(bytes.len(), |end| at + end),
            (b'*', Some(b'(')) => {
                let Some(((end, ty, _), (named, width, typed))) =
                    access(&text[at..]).and_then(|found| Some((found, name(found.2)?)))
                else {
                    at += 2;
                    continue;
                };
                out.push_str(&text[copied..at]);
                // Inside a variable at no member's offset, or narrower or wider than what it names,
                // the access keeps its width.
                let other_width = matches!((width, type_width(ty)), (Some(named), Some(access)) if named != access);
                if named.contains(" + ") || other_width {
                    for part in ["*(", ty, " *)(&", &named, ")"] {
                        out.push_str(part);
                    }
                } else {
                    let behind = &text[at + end..];
                    let line = text[..at].rsplit('\n').next().unwrap_or_default().trim_start();
                    // `i32 v_1 = total;` has the sign from the variable.
                    let declared =
                        line.starts_with(&format!("{ty} ")) && line.ends_with(" = ") && behind.starts_with(';');
                    if !typed && !declared && ty.starts_with('i') && !behind.starts_with(" = ") {
                        out.extend(["(", ty, ")"]);
                    }
                    out.push_str(&named);
                }
                at += end;
                copied = at;
            }
            _ => at += 1,
        }
    }
    out.push_str(&text[copied..]);
    out
}

/// The index after the string or character literal opening at `start` (an escaped quote stays
/// inside it; a line end closes it).
const fn past_literal(bytes: &[u8], start: usize) -> usize {
    let quote = bytes[start];
    let mut at = start + 1;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 2,
            b'\n' => return at,
            byte if byte == quote => return at + 1,
            _ => at += 1,
        }
    }
    bytes.len()
}

/// Bytes a pseudo-C scalar type reads: `u8`, `i32`, `unk64`, `f64` by their bit count.
fn type_width(ty: &str) -> Option<u64> {
    let digits = ty.trim_start_matches(|c: char| c.is_ascii_alphabetic());
    let bits: u64 = digits.parse().ok()?;
    (bits.is_multiple_of(8) && (8..=128).contains(&bits)).then_some(bits / 8)
}

/// The length, type and address of the access `rest` starts with: `*(T *)(0xADDR)` or
/// `*(T *)(0xADDR + N)`.
fn access(rest: &str) -> Option<(usize, &str, u64)> {
    let inner = rest.strip_prefix("*(")?;
    let close = inner.find(" *)(")?;
    let ty = &inner[..close];
    if ty.is_empty() || ty.len() > 32 || !ty.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b' ') {
        return None;
    }
    let operand_at = 2 + close + 4;
    let operand = &rest[operand_at..];
    let end = operand.find(')')?;
    let (base, offset) = match operand[..end].split_once(" + ") {
        Some((base, offset)) => (base, number(offset)?),
        None => (&operand[..end], 0),
    };
    let base = u64::from_str_radix(base.strip_prefix("0x")?, 16).ok()?;
    Some((operand_at + end + 1, ty, base.checked_add(offset)?))
}

/// `0x1c48` or `16`.
fn number(text: &str) -> Option<u64> {
    text.strip_prefix("0x").map_or_else(|| text.parse().ok(), |hex| u64::from_str_radix(hex, 16).ok())
}

/// `sym --data`: the variables whose name contains `pattern`, or the one holding the address it gives.
pub fn sym(image: &Image, pattern: &str, out: &mut dyn Write) -> Result<(), Box<dyn std::error::Error>> {
    let address = pattern.strip_prefix("0x").and_then(|hex| u64::from_str_radix(hex, 16).ok());
    let matched: Vec<&Global> = address.map_or_else(
        || globals::globals(image).iter().filter(|global| global.name.contains(pattern)).collect(),
        |addr| globals::containing(image, addr).into_iter().collect(),
    );
    for global in &matched {
        write!(out, "{:#x}  {}", global.addr, global.name)?;
        if let Some(size) = global.size {
            write!(out, "  size {size}")?;
        }
        if let Some(ty) = &global.type_name {
            write!(out, "  {ty}")?;
        }
        if let Some(addr) = address.filter(|addr| *addr != global.addr) {
            write!(out, "  ({addr:#x} is {})", global.describe(addr))?;
        }
        writeln!(out)?;
    }
    writeln!(out, "{} variables", matched.len())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{name_accesses, name_addresses};

    #[test]
    fn an_address_passed_on_reads_as_the_member_it_is_of() {
        let named = name_addresses(
            "  load(0x4000, v_1, 0x4010);\n  v_2 = 0x4010;\n  v_3 = v_1 + 0x4010; /* f(0x4010) */\n  if (v_2 == 0x4010) x(\"(0x4010)\");",
            |addr| match addr {
                0x4000 => Some("TConfig_4000".to_owned()),
                0x4010 => Some("TConfig_4000.Server".to_owned()),
                _ => None,
            },
        );
        assert_eq!(
            named,
            "  load(&TConfig_4000, v_1, &TConfig_4000.Server);\n  v_2 = &TConfig_4000.Server;\n  v_3 = v_1 + 0x4010; /* f(0x4010) */\n  if (v_2 == 0x4010) x(\"(0x4010)\");"
        );
    }

    fn name(addr: u64) -> Option<(String, Option<u64>, bool)> {
        match addr {
            0x0043_02e0 => Some(("Verbose".to_owned(), Some(1), true)),
            0x0043_02c8 => Some(("Turnover + 0x8".to_owned(), None, true)),
            0x0043_02b0 => Some(("Items".to_owned(), Some(8), true)),
            0x0043_02f0 => Some(("total".to_owned(), Some(4), false)),
            _ => None,
        }
    }

    #[test]
    fn loads_and_stores_at_a_global_read_as_its_name() {
        let text = "if (*(u8 *)(0x4302e0) != 0) { *(u64 *)(0x4302c0 + 8) = *(u32 *)(0x500000); }";
        assert_eq!(name_accesses(text, name), "if (Verbose != 0) { *(u64 *)(&Turnover + 0x8) = *(u32 *)(0x500000); }");
    }

    /// A byte of an 8-byte variable is not the variable: the access keeps its width.
    #[test]
    fn an_access_of_another_width_keeps_its_cast() {
        assert_eq!(name_accesses("v_1 = *(u8 *)(0x4302b0);", name), "v_1 = *(u8 *)(&Items);");
        assert_eq!(name_accesses("v_1 = *(u64 *)(0x4302b0);", name), "v_1 = Items;");
    }

    /// `movsxd rax, [total]`, where the symbol table gives no type.
    #[test]
    fn a_load_with_a_sign_keeps_it() {
        let text = "  i64 v_1 = ((i64)*(i32 *)(0x4302f0) * 7);\n  i32 v_2 = *(i32 *)(0x4302f0);\n  *(i32 *)(0x4302f0) = 5;\n  v_3 = *(u32 *)(0x4302f0) + *(i8 *)(0x4302e0);";
        let named = "  i64 v_1 = ((i64)(i32)total * 7);\n  i32 v_2 = total;\n  total = 5;\n  v_3 = total + Verbose;";
        assert_eq!(name_accesses(text, name), named);
    }

    /// Text inside string literals and comments is not code.
    #[test]
    fn literals_and_comments_are_left_alone() {
        let text = "puts(\"*(u8 *)(0x4302e0)\"); /* *(u8 *)(0x4302e0) */ // *(u8 *)(0x4302e0)\nx = *(u8 *)(0x4302e0);";
        let named = name_accesses(text, name);
        assert_eq!(named.matches("*(u8 *)(0x4302e0)").count(), 3, "{named}");
        assert!(named.ends_with("x = Verbose;"), "{named}");
    }
}
