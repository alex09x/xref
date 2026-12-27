/*
 * XRef — AArch64: `card` and `slice` from the lifted blocks and call arguments (#347)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A card reads the function the lifter decoded: its parameters (`x0` to `x7` read before
//! written), whether `x0` is handed back, the stores through a parameter register (followed
//! through `mov`), each direct call with the arguments the lifter gave it, the calls through a
//! register, and each return with the constant it returns. A slice is the statement slice the
//! x86-64 command takes, over the pseudo-C the arm64 lifter writes.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::ops::Range;

use yaxpeax_arm::armv8::a64::{Opcode, Operand};

use super::access::{self, Regs};
use super::{Function, Returned, Signatures, decode_function, lift_function};
use crate::card::model::{
    CalleeCall, CardInputs, ExitInfo, FieldStore, FunctionCard, FunctionSpan, IndirectCall, PanicCall,
};
use crate::cfg::Term;
use crate::commands::Res;
use crate::image::Image;

/// The function at `range`, decoded with its callees' parameter counts.
fn decoded(image: &Image, range: &Range<u64>) -> Option<Function> {
    let signatures = Signatures::default();
    decode_function(image, range.clone(), &|target| signatures.of(image, target))
}

/// The pseudo-C `xref c` prints for the function holding `va`.
fn pseudo_c(image: &Image, va: u64) -> Result<String, Box<dyn std::error::Error>> {
    let mut out = Vec::new();
    super::c(image, va, &mut out)?;
    Ok(String::from_utf8(out)?)
}

/// `xref slice FN --to TARGET` on arm64 code: the statements of the lifted function reaching the
/// lines that name `target` (a callee, a string, a field offset or any text of a statement).
pub fn slice(image: &Image, spec: &str, target: &str, out: &mut dyn Write) -> Res {
    let function = crate::graph::resolve(image, spec)?;
    let text = pseudo_c(image, function.start)?;
    let low = target.trim().to_ascii_lowercase();
    let mut hints = vec![low.clone()];
    // A field offset: `+0x10` is `+ 16` in the lifted text.
    let number = low.trim_start_matches('+').trim();
    let parsed = number.strip_prefix("0x").map_or_else(|| number.parse().ok(), |hex| u64::from_str_radix(hex, 16).ok());
    if let Some(offset) = parsed {
        hints.extend([format!("+ {offset})"), format!("+ {offset:#x})")]);
        if let Some(hex) = low.strip_prefix("0x") {
            hints.push(format!("_{hex}"));
        }
    }
    crate::slice::slice_rendered_c(&function, target, &hints, &text, out)
}

/// The name of a call target: the import its stub reaches, else its symbol, else its address.
fn callee_name(image: &Image, target: u64) -> String {
    crate::arm64::listing::stub_import(image, target)
        .or_else(|| crate::names::at(image, target))
        .map_or_else(|| format!("{target:#x}"), str::to_owned)
}

/// The bytes a store of `opcode` writes from `operand`.
fn store_width(opcode: Opcode, operand: &Operand) -> usize {
    usize::try_from(super::insn::width(super::insn::memory_type(opcode, operand))).unwrap_or(8)
}

/// The stores through a parameter register, by parameter and offset, with their widths.
fn stores(function: &Function, parameters: Regs) -> BTreeMap<String, Vec<FieldStore>> {
    // What each register holds: a parameter plus an offset.
    let mut held: [Option<(u16, i64)>; 32] = [None; 32];
    // `x8` too: the stores that fill a returned object.
    for n in 0..=8_u16 {
        if parameters & access::gpr(n) != 0 {
            held[usize::from(n)] = Some((n, 0));
        }
    }
    let mut found: BTreeMap<String, BTreeMap<i64, BTreeSet<usize>>> = BTreeMap::new();
    for line in &function.lines {
        let Some(instruction) = &line.instruction else { continue };
        let ops = &instruction.operands;
        if access::is_store(instruction.opcode) {
            let pair = instruction.opcode == Opcode::STP || instruction.opcode == Opcode::STNP;
            let address = ops.iter().find_map(|operand| match *operand {
                Operand::RegPreIndex(base, offset, _) => Some((base, i64::from(offset), true)),
                Operand::RegPostIndex(base, _) => Some((base, 0, true)),
                _ => None,
            });
            if let Some((base, offset, _)) = address
                && let Some((parameter, start)) = held.get(usize::from(base)).copied().flatten()
            {
                let width = store_width(instruction.opcode, &ops[0]);
                let owner = if parameter == 8 { "sret".to_owned() } else { format!("arg{parameter}") };
                let fields = found.entry(owner).or_default();
                fields.entry(start + offset).or_default().insert(width);
                if pair {
                    let width = i64::try_from(width).unwrap_or(8);
                    fields.entry(start + offset + width).or_default().insert(usize::try_from(width).unwrap_or(8));
                }
            }
        }
        // A copy keeps what the source held; any other write forgets it.
        let copied = match (instruction.opcode, ops[0], ops[1], ops[2]) {
            (Opcode::ORR, Operand::Register(_, rd), Operand::Register(_, 31), Operand::Register(_, rn)) => {
                Some((rd, held.get(usize::from(rn)).copied().flatten()))
            }
            (Opcode::ADD, Operand::RegisterOrSP(_, rd), Operand::RegisterOrSP(_, rn), Operand::Immediate(value)) => {
                let moved = held.get(usize::from(rn)).copied().flatten();
                Some((rd, moved.map(|(parameter, at)| (parameter, at + i64::from(value)))))
            }
            _ => None,
        };
        for n in 0..31_u16 {
            if line.writes & access::gpr(n) != 0 {
                held[usize::from(n)] = None;
            }
        }
        if let Some((rd, value)) = copied
            && rd < 31
        {
            held[usize::from(rd)] = value;
        }
    }
    found
        .into_iter()
        .map(|(base, fields)| {
            let fields = fields
                .into_iter()
                .map(|(offset, widths)| FieldStore { offset, widths: widths.into_iter().collect() })
                .collect();
            (base, fields)
        })
        .collect()
}

/// A returned constant: `return 3;`, `return -1;` or `return 0x10;`.
fn constant(statement: &str) -> Option<i64> {
    let value = statement.trim().strip_prefix("return ")?.trim_end_matches(';').trim();
    let (negative, digits) = value.strip_prefix('-').map_or((false, value), |rest| (true, rest));
    let magnitude = match digits.strip_prefix("0x") {
        Some(hex) => i64::from_str_radix(hex, 16).ok()?,
        None => digits.parse::<i64>().ok()?,
    };
    Some(if negative { -magnitude } else { magnitude })
}

/// The card of the arm64 function at `range`.
pub fn card(image: &Image, range: &Range<u64>) -> FunctionCard {
    let name = image.symbols.iter().find(|(address, _)| *address == range.start).map(|(_, name)| name.clone());
    let mut card = FunctionCard {
        function: FunctionSpan { start: range.start, end: range.end, name },
        inputs: CardInputs::default(),
        return_registers: Vec::new(),
        stores: BTreeMap::new(),
        callees: Vec::new(),
        indirect_calls: Vec::new(),
        panic_callees: Vec::new(),
        exits: Vec::new(),
    };
    let Some(function) = decoded(image, range) else { return card };
    let lifted = lift_function(image, &function);
    // The parameters `c` lists: `x0`.. then `d0`.. (SIMD registers are 32 and up).
    card.inputs.registers = (super::render::parameters(&function, lifted.parameters).into_iter())
        .map(|register| if register < 32 { format!("x{register}") } else { format!("d{}", register - 32) })
        .collect();
    let returned: Vec<String> = match lifted.returned {
        Returned::Nothing => Vec::new(),
        Returned::Integer => vec!["x0".to_owned()],
        Returned::Float(_) => vec!["d0".to_owned()],
    };
    card.return_registers.clone_from(&returned);
    card.stores = stores(&function, lifted.parameters);
    for (ip, target, args) in lifted.calls {
        let name = callee_name(image, target);
        // A call nothing follows in the function, or followed by `brk`, does not return.
        let next = function.lines.iter().find(|line| line.pc == ip + 4);
        let stops = next.is_none_or(|line| line.word & 0xffe0_001f == 0xd420_0000);
        if crate::card::calls::is_panic_symbol(&name) || stops {
            card.panic_callees.push(PanicCall { ip, target, name: name.clone() });
        }
        card.callees.push(CalleeCall { ip, target, name, args });
    }
    if let Some(bytes) = image.code(range) {
        for fact in crate::arm64::flow::facts(bytes, range.start) {
            if matches!(fact.kind, crate::arm64::decode::Kind::IndirectCall(_)) {
                let target = crate::arm64::listing::describe_branch(image, &fact);
                card.indirect_calls.push(IndirectCall { ip: fact.ip, target });
            }
        }
    }
    for (block, lines) in lifted.blocks.iter().zip(&function.blocks) {
        let (Term::Return(statement), Some(last)) = (&block.term, lines.end.checked_sub(1)) else { continue };
        let Some(line) = function.lines.get(last) else { continue };
        let constant_code = constant(statement);
        card.exits.push(ExitInfo {
            ip: line.pc,
            return_registers: returned.clone(),
            constant_code,
            is_error: constant_code.is_some_and(i64::is_negative),
        });
    }
    card
}

#[cfg(test)]
mod tests {
    use super::constant;

    #[test]
    fn a_returned_constant_reads_in_decimal_and_hex() {
        assert_eq!(constant("return 3;"), Some(3));
        assert_eq!(constant("return -1;"), Some(-1));
        assert_eq!(constant("return 0x10;"), Some(16));
        assert_eq!(constant("return arg_0;"), None);
    }
}
