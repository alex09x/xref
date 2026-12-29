/*
 * XRef — the assignment of a temporary that reaches a line of pseudo-C (#282)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A `mov` or `lea` between a comparison and its jump keeps the flags and can change what was
//! compared. The condition prints behind it, so the old value gets a name first (#479).

use iced_x86::{ConditionCode, Instruction};

use crate::c_step::FnCtx;
use crate::cfg::Block;
use crate::expr::{FlagOp, Flags, State, cond_expr};
use crate::idents::{has_ident, replace_ident};

/// What a statement changes.
#[derive(Debug, PartialEq, Eq)]
enum Changed<'s> {
    Variable(&'s str),
    /// The text of the place, empty when it is not known.
    Memory(&'s str),
}

fn changed(statement: &str, stores: bool) -> Option<Changed<'_>> {
    if statement.starts_with("/*") {
        return stores.then_some(Changed::Memory(""));
    }
    let (left, _) = statement.split_once(" = ")?;
    // `*(u8 *)((u8 *)&slot_90 + 4)`, a part of a number on the stack.
    if let Some((_, slot)) = left.split_once("&slot_").filter(|_| left.starts_with("*(")) {
        let end = slot.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(slot.len());
        let start = left.len() - slot.len() - "slot_".len();
        return Some(Changed::Variable(&left[start..start + "slot_".len() + end]));
    }
    if left.starts_with(['*', '(']) || left.contains(['[']) || left.contains("->") {
        return Some(Changed::Memory(left));
    }
    // What `old_403e1d` or `pre_403e1d` keeps for an earlier line is never changed.
    let kept = |name: &&str| name.starts_with("old_") || name.starts_with("pre_");
    left.rsplit([' ', '*']).next().filter(|name| !kept(name)).map(Changed::Variable)
}

/// The number at the end of `base + 8` or `base - 8`, or the whole of `0x201000`.
fn base_and_offset(address: &str) -> (&str, i64) {
    let number =
        |text: &str| text.strip_prefix("0x").map_or_else(|| text.parse().ok(), |hex| i64::from_str_radix(hex, 16).ok());
    if let Some(at) = number(address) {
        return ("", at);
    }
    for (sign, by) in [(" + ", 1), (" - ", -1)] {
        if let Some((base, last)) = address.rsplit_once(sign)
            && let Some(last) = number(last)
        {
            return (base, by * last);
        }
    }
    (address, 0)
}

/// `*(u32 *)(p + 8)` or `*(u32 *)0x201000` at the start of `text`: its size, address and length.
fn load(text: &str) -> Option<(i64, &str, usize)> {
    let (ty, rest) = text.strip_prefix("*(")?.split_once(" *)")?;
    let size = ty.trim_start_matches(|c: char| c.is_ascii_alphabetic()).parse::<i64>().ok()? / 8;
    let start = text.len() - rest.len();
    let mut depth = 0;
    let end = rest.char_indices().find(|&(_, c)| {
        depth += i32::from(c == '(') - i32::from(c == ')');
        depth < 0 || (depth == 0 && !(c.is_ascii_alphanumeric() || c == '_'))
    });
    let end = end.map_or(rest.len(), |(at, c)| if depth == 0 && c == ')' { at + 1 } else { at });
    let address = &rest[..end];
    Some((size, address.strip_prefix('(').and_then(|text| text.strip_suffix(')')).unwrap_or(address), start + end))
}

/// Whether a store to `place` can change what `text` reads from memory.
fn reads(text: &str, place: &str) -> bool {
    let stored = load(place).map(|(size, address, _)| (size, base_and_offset(address)));
    text.match_indices(['*', '[']).any(|(at, sign)| {
        if sign == "[" {
            return true;
        }
        // `a * b` and the `*` of a cast read nothing.
        let Some((size, address, _)) = load(&text[at..]) else { return false };
        let (base, from) = base_and_offset(address);
        !stored.is_some_and(|(width, (other, to))| base == other && (from + size <= to || to + width <= from))
    }) || text.contains("->")
}

fn texts(flags: &mut Flags) -> impl Iterator<Item = &mut String> {
    let pair = flags.ovf.iter_mut().flat_map(|(a, b)| [a, b]);
    [&mut flags.lhs, &mut flags.rhs].into_iter().chain(pair).chain(&mut flags.carry)
}

/// Whether the variable `name` holds a floating-point number: a comparison of two can read one through a
/// pointer as well.
fn is_number(name: &str) -> bool {
    ["fp_", "arg_f", "zmm"].iter().any(|start| name.starts_with(start))
}

/// The name for the old value of `text`, with the statement that keeps it.
fn kept(names: &mut Vec<(String, String)>, lines: &mut Vec<String>, ty: &str, text: &str, ip: u64) -> String {
    if let Some((_, name)) = names.iter().find(|(known, _)| known == text) {
        return name.clone();
    }
    let name = match names.len() {
        0 => format!("lhs_{ip:x}"),
        1 => format!("rhs_{ip:x}"),
        more => format!("lhs_{ip:x}_{more}"),
    };
    lines.push(format!("{ty} {name} = {text};"));
    names.push((text.to_owned(), name.clone()));
    name
}

/// Behind `ins`, which has left the flags alone and added the statements from `from` on.
pub fn keep(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, ins_idx: usize, from: usize, block: &mut Block) {
    let Some(flags) = state.flags.as_mut().filter(|_| from < block.stmts.len()) else { return };
    let stores = ins.op0_kind() == iced_x86::OpKind::Memory || ins.is_string_instruction();
    let changes: Vec<Changed<'_>> = block.stmts[from..].iter().filter_map(|line| changed(line, stores)).collect();
    let is_hit = |text: &str| {
        changes.iter().any(|change| match change {
            Changed::Variable(name) => has_ident(text, name),
            Changed::Memory(place) => reads(text, place),
        })
    };
    // Only what the conditions behind it read.
    let shown: Vec<String> = crate::inlined_calls::conditions(ctx.ssa, ins_idx)
        .into_iter()
        // `adc` and `sbb` read the carry flag.
        .map(|cc| if cc == ConditionCode::None { ConditionCode::b } else { cc })
        .map(|cc| cond_expr(cc, Some(flags)))
        .filter(|text| is_hit(text))
        .collect();
    if shown.is_empty() {
        return;
    }
    let (mut names, mut lines) = (Vec::new(), Vec::new());
    let ip = ins.ip();
    let float = flags.op == FlagOp::FloatCmp;
    for change in &changes {
        if let Changed::Variable(name) = change
            && shown.iter().any(|text| has_ident(text, name))
        {
            // An `i32` below 0 has other bits in a comparison of 32 bits than as a `u64`, and so it has beside one.
            let short = flags.bits == 32 && !ctx.types.is_wide(name, 32);
            let ty = match () {
                () if float && is_number(name) => "f64",
                () if short && ctx.types.is_negative(name) => "i32",
                () if short => "u32",
                () => "u64",
            };
            let new = kept(&mut names, &mut lines, ty, name, ip);
            for text in texts(flags) {
                *text = replace_ident(text, name, &new);
            }
        }
    }
    let conditions = flags.op == FlagOp::Known;
    let value = if float { "f64".to_owned() } else { format!("u{}", flags.bits) };
    let carry = flags.carry.clone();
    let is_memory_hit = |text: &str| {
        shown.iter().any(|line| line.contains(text))
            && changes.iter().any(|change| matches!(change, Changed::Memory(place) if reads(text, place)))
    };
    if conditions {
        // Each flag has its condition and the opposite one.
        let zero = (&mut flags.lhs, &mut flags.rhs);
        for (set, clear) in flags.ovf.iter_mut().map(|(set, clear)| (set, clear)).chain([zero]) {
            if is_memory_hit(set) {
                let name = kept(&mut names, &mut lines, "u8", set, ip);
                (*clear, *set) = (format!("!{name}"), name);
            } else if is_memory_hit(clear) {
                let name = kept(&mut names, &mut lines, "u8", clear, ip);
                (*set, *clear) = (format!("!{name}"), name);
            }
        }
    } else {
        for text in texts(flags) {
            if is_memory_hit(text) {
                let ty = if Some(&*text) == carry.as_ref() {
                    "u8"
                } else if float && text.contains("*(f32 *)") {
                    "f32"
                } else {
                    value.as_str()
                };
                *text = kept(&mut names, &mut lines, ty, text, ip);
            }
        }
    }
    drop(changes);
    block.stmts.splice(from..from, lines);
}

#[cfg(test)]
mod tests {
    use super::{Changed, changed, reads};

    #[test]
    fn a_store_changes_only_what_it_can_reach() {
        for (text, place, hit) in [
            ("*(u32 *)(arg_0)", "*(u32 *)(arg_0)", true),
            ("*(u32 *)(arg_0 + 4)", "*(u32 *)(arg_0)", false),
            ("*(u32 *)(arg_0 + 4)", "*(u64 *)(arg_0)", true),
            ("*(u8 *)(arg_0 - 1)", "*(u64 *)(arg_0)", false),
            ("*(u32 *)(arg_0)", "*(u32 *)(arg_1 + 8)", true),
            ("*(u64 *)0x2010", "*(u64 *)0x2018", false),
            ("(*(u64 *)(*(u64 *)(v_1) + 8) & 4)", "*(u64 *)(v_1)", true),
            ("((u8 *)v_1)[v_2]", "*(u64 *)(v_1)", true),
            ("(v_1 * 8)", "*(u64 *)(v_1)", false),
            ("v_1->next", "v_1->next", true),
            ("*(u64 *)0x2010", "", true),
        ] {
            assert_eq!(reads(text, place), hit, "{text} {place}");
        }
        assert_eq!(changed("const void *ptr_1 = v_2;", false), Some(Changed::Variable("ptr_1")));
        assert_eq!(changed("*(u8 *)(v_1) = 0;", true), Some(Changed::Memory("*(u8 *)(v_1)")));
        assert_eq!(changed("*(u8 *)((u8 *)&slot_90 + 4) = 1;", true), Some(Changed::Variable("slot_90")));
        assert_eq!(changed("/* rep movsb */", true), Some(Changed::Memory("")));
        assert_eq!(changed("/* pause */", false), None);
    }
}
