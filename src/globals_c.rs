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

/// The pseudo-C `text` with every load and store at a known global's address named.
pub fn rewrite(image: &Image, text: &str) -> String {
    if !text.contains("*)(0x") || globals::globals(image).is_empty() {
        return text.to_owned();
    }
    name_accesses(text, |addr| globals::containing(image, addr).map(|global| global.describe(addr)))
}

/// Each `*(T *)(0xADDR)` or `*(T *)(0xADDR + N)` that `name` knows, as the name it gives.
fn name_accesses(text: &str, name: impl Fn(u64) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    let mut from = 0;
    while let Some(found) = text[from..].find("*(") {
        let start = from + found;
        from = start + 2;
        let Some((end, ty, addr)) = access(&text[start..]) else { continue };
        let Some(named) = name(addr) else { continue };
        out.push_str(&text[copied..start]);
        // Inside a variable at no member's offset, the access keeps its width.
        if named.contains(" + ") {
            for part in ["*(", ty, " *)(&", &named, ")"] {
                out.push_str(part);
            }
        } else {
            out.push_str(&named);
        }
        copied = start + end;
        from = copied;
    }
    out.push_str(&text[copied..]);
    out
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
    use super::name_accesses;

    #[test]
    fn loads_and_stores_at_a_global_read_as_its_name() {
        let name = |addr: u64| match addr {
            0x0043_02e0 => Some("Verbose".to_owned()),
            0x0043_02c8 => Some("Turnover + 0x8".to_owned()),
            _ => None,
        };
        let text = "if (*(u8 *)(0x4302e0) != 0) { *(u64 *)(0x4302c0 + 8) = *(u32 *)(0x500000); }";
        assert_eq!(name_accesses(text, name), "if (Verbose != 0) { *(u64 *)(&Turnover + 0x8) = *(u32 *)(0x500000); }");
    }
}
