/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Function listings: the ordered calls of a function and its annotated disassembly.

use std::collections::{BTreeSet, HashMap};
use std::io::Write;
use std::ops::Range;

use iced_x86::{FlowControl, Instruction};

use crate::commands::{Res, function};
use crate::image::{Image, Slot};
use crate::pascal::receiver::Receiver;
use crate::scan::{branch_target, decode, format, memory_address};

/// A code address with the function or PLT import stub it starts or lies in.
pub fn describe_code(image: &Image, target: u64) -> String {
    match image.function_at(target) {
        Some(f) if f.start == target => format!("{target:#x}{}", crate::names::suffix(image, target)),
        Some(f) => {
            format!("{target:#x} (in {:#x}{}+{:#x})", f.start, crate::names::suffix(image, f.start), target - f.start)
        }
        None => crate::runtime::plt_import(image, target).map_or_else(
            || format!("{target:#x} (no function)"),
            |imp| format!("{target:#x} ({})", crate::names::shown(imp)),
        ),
    }
}

/// Where a call or jump goes: a direct target, an imported symbol or pointer slot, or a register.
pub fn describe_branch(image: &Image, instruction: &Instruction) -> String {
    describe_branch_with(image, instruction, Receiver::Passed)
}

/// Which calls of the function `f` through a table pass the object that has it, in a program with classes.
fn receivers(image: &Image, f: &Range<u64>, code: &[u8]) -> HashMap<u64, Receiver> {
    if crate::pascal::classes(image).is_none() {
        return HashMap::new();
    }
    let (mut insns, mut targets) = (Vec::new(), BTreeSet::new());
    decode(code, f.start, |instruction| {
        targets.extend(branch_target(instruction).filter(|_| instruction.flow_control() != FlowControl::Call));
        insns.push(*instruction);
    });
    targets.extend(crate::tables::tables(image, f).iter().flat_map(|table| table.arms.iter().copied()));
    crate::pascal::receiver::receivers(insns.iter(), &targets)
}

/// [`describe_branch`] of a call that passes the object of its table or not.
fn describe_branch_with(image: &Image, instruction: &Instruction, receiver: Receiver) -> String {
    if let Some(target) = branch_target(instruction) {
        return describe_code(image, target);
    }
    if let Some(place) = memory_address(instruction) {
        return match image.slot(place) {
            Some(Slot::Import(name)) => format!("{} via {place:#x}", crate::names::shown(name)),
            Some(Slot::Pointer(target)) => format!("{} via {place:#x}", describe_code(image, target)),
            None => format!("[{place:#x}]"),
        };
    }
    // `call [reg+off]` in a Free Pascal binary: a virtual method slot of some class's VMT.
    if instruction.op0_kind() == iced_x86::OpKind::Memory
        && instruction.memory_base() != iced_x86::Register::None
        && instruction.memory_index() == iced_x86::Register::None
        && let Some(classes) = crate::pascal::classes(image)
        && let Some(note) = crate::pascal::receiver_note(image, classes, instruction.memory_displacement64(), receiver)
    {
        return format!("indirect: {} -> {}", format(instruction), note.text);
    }
    format!("indirect: {}", format(instruction))
}

/// A call, or a jump leaving `function` (a tail call).
pub fn is_call(instruction: &Instruction, function: &Range<u64>) -> bool {
    match instruction.flow_control() {
        FlowControl::Call | FlowControl::IndirectCall => true,
        FlowControl::UnconditionalBranch => branch_target(instruction).is_some_and(|t| !function.contains(&t)),
        FlowControl::IndirectBranch => memory_address(instruction).is_some(),
        _ => false,
    }
}

/// A conditional jump leaving `function`: a tail call that runs when the condition holds (#472).
pub fn is_conditional_tail_call(instruction: &Instruction, function: &Range<u64>) -> bool {
    instruction.flow_control() == FlowControl::ConditionalBranch
        && branch_target(instruction).is_some_and(|target| !function.contains(&target))
}

/// Whether `instruction` can go to another function: a call, or a tail call with or without a
/// condition. Code behind a conditional one runs on with every register as it was.
pub fn goes_out(instruction: &Instruction, function: &Range<u64>) -> bool {
    is_call(instruction, function) || is_conditional_tail_call(instruction, function)
}

pub fn calls(image: &Image, addr: u64, out: &mut dyn Write) -> Res {
    if image.metadata.arm64 {
        return crate::arm64::listing::calls(image, addr, out);
    }
    let f = function(image, addr)?;
    let code = image.code(&f).ok_or("function outside the image")?;
    let dispatches = crate::vtables::dispatches(image, f.start);
    let receivers = receivers(image, &f, code);
    let mut lines = Vec::new();
    decode(code, f.start, |instruction| {
        // An indirect call or tail jump through constant records, with its possible targets.
        let dispatch = dispatches.iter().find(|d| d.ip == instruction.ip());
        if goes_out(instruction, &f) || dispatch.is_some() {
            let kind = if instruction.flow_control() == FlowControl::Call
                || instruction.flow_control() == FlowControl::IndirectCall
            {
                "call"
            } else {
                "jump"
            };
            let targets = dispatch.map_or_else(String::new, |d| format!(" -> {}", crate::vtables::describe(d)));
            lines.push(format!(
                "{:#x}  {kind} {}{targets}",
                instruction.ip(),
                described(&receivers, image, instruction)
            ));
        }
    });
    heading(image, &f, out)?;
    for line in &lines {
        writeln!(out, "{line}")?;
    }
    writeln!(out, "{} calls", lines.len())?;
    Ok(())
}

fn described(receivers: &HashMap<u64, Receiver>, image: &Image, instruction: &Instruction) -> String {
    let receiver = receivers.get(&instruction.ip()).copied().unwrap_or(Receiver::Passed);
    describe_branch_with(image, instruction, receiver)
}

fn annotation(
    image: &Image,
    instruction: &Instruction,
    function: &Range<u64>,
    receivers: &HashMap<u64, Receiver>,
) -> Option<String> {
    if goes_out(instruction, function) {
        return Some(described(receivers, image, instruction));
    }
    let noted = memory_address(instruction).and_then(|place| match image.slot(place) {
        Some(Slot::Import(name)) => Some(name.to_owned()),
        Some(Slot::Pointer(target)) => Some(
            image.preview(target).map_or_else(|| format!("-> {target:#x}"), |text| format!("-> {target:#x} {text:?}")),
        ),
        None => image.preview(place).map(|text| format!("{text:?}")),
    });
    // A 32-bit image names data by an immediate address too: `push 0x404000`.
    noted.or_else(|| {
        crate::scan::immediates(instruction)
            .filter(|_| instruction.code_size() == iced_x86::CodeSize::Code32)
            .find_map(|value| image.preview(value & 0xffff_ffff))
            .map(|text| format!("{text:?}"))
    })
}

pub fn asm(image: &Image, addr: u64, from: Option<u64>, to: Option<u64>, out: &mut dyn Write) -> Res {
    if image.metadata.arm64 {
        return crate::arm64::listing::asm(image, addr, from, to, out);
    }
    let f = function(image, addr)?;
    let code = image.code(&f).ok_or("function outside the image")?;
    let shown = from.unwrap_or(f.start)..to.unwrap_or(f.end);
    let receivers = receivers(image, &f, code);
    let mut lines = Vec::new();
    decode(code, f.start, |instruction| {
        if shown.contains(&instruction.ip()) {
            let text = format(instruction);
            let ip = instruction.ip();
            lines.push(
                annotation(image, instruction, &f, &receivers)
                    .map_or_else(|| format!("{ip:#x}  {text}"), |note| format!("{ip:#x}  {text:<48} ; {note}")),
            );
        }
    });
    heading(image, &f, out)?;
    for line in &lines {
        writeln!(out, "{line}")?;
    }
    Ok(())
}

/// The first line of a function listing: its range and name.
pub fn heading(image: &Image, function: &Range<u64>, out: &mut dyn Write) -> std::io::Result<()> {
    writeln!(out, "function {:#x}..{:#x}{}", function.start, function.end, crate::names::suffix(image, function.start))
}

#[cfg(test)]
mod tests {
    use super::{asm, calls, describe_code, is_call};
    use crate::image::{Image, Segment};
    use crate::scan::decode;

    fn instructions(bytes: &[u8], ip: u64) -> Vec<iced_x86::Instruction> {
        let mut all = Vec::new();
        decode(bytes, ip, |instruction| all.push(*instruction));
        all
    }

    #[test]
    fn calls_include_tail_jumps_but_not_local_jumps() {
        // call +0; jmp +0 (to the next instruction, inside); jmp rel32 far away; jmp rax.
        let code = [0xe8, 0, 0, 0, 0, 0xeb, 0x00, 0xe9, 0x00, 0x10, 0, 0, 0xff, 0xe0];
        let function = 0x1000..0x1000 + code.len() as u64;
        let flags: Vec<bool> = instructions(&code, 0x1000).iter().map(|i| is_call(i, &function)).collect();
        assert_eq!(flags, [true, false, true, false]);
    }

    #[test]
    fn listings_annotate_imports_pointers_and_tail_jumps() {
        let mut data = vec![0u8; 0x300];
        data[0x100..0x108].copy_from_slice(b"text msg");
        // jmp [rip + 0x100] (import); call [rip + 0x110] (ptr); call [rip + 0x120] (raw);
        // lea rax, [rip + 0x100] (import); lea rax, [rip + 0x110] (ptr->text); lea rax, [rip + 0x118] (ptr->code);
        let code: &[u8] = &[
            0xff, 0x25, 0xfa, 0x00, 0x00, 0x00, // 0x1000: jmp [0x1100] (import)
            0xff, 0x15, 0x04, 0x01, 0x00, 0x00, // 0x1006: call [0x1110] (ptr)
            0xff, 0x15, 0x0e, 0x01, 0x00, 0x00, // 0x100c: call [0x1120] (none)
            0x48, 0x8d, 0x05, 0xe7, 0x00, 0x00, 0x00, // 0x1012: lea rax, [0x1100] (import)
            0x48, 0x8d, 0x05, 0xf0, 0x00, 0x00, 0x00, // 0x1019: lea rax, [0x1110] (ptr->text)
            0x48, 0x8d, 0x05, 0xf1, 0x00, 0x00, 0x00, // 0x1020: lea rax, [0x1118] (ptr->raw)
        ];
        data[..code.len()].copy_from_slice(code);
        let end = 0x1000 + code.len() as u64;
        let image = Image {
            data,
            segments: vec![Segment { va: 0x1000, offset: 0, size: 0x300 }],
            functions: std::iter::once(0x1000..end).collect(),
            pointers: vec![(0x1110, 0x1100), (0x1118, 0x1200)],
            imports: vec![(0x1100, "puts".to_owned())],
            symbols: Vec::new(),
            metadata: crate::image_format::Metadata::default(),
        };
        assert_eq!(describe_code(&image, 0x1002), "0x1002 (in 0x1000+0x2)");
        assert_eq!(describe_code(&image, 0x9000), "0x9000 (no function)");
        let mut out = Vec::new();
        assert!(calls(&image, 0x1000, &mut out).is_ok());
        assert!(asm(&image, 0x1000, None, None, &mut out).is_ok());
        let text = String::from_utf8_lossy(&out);
        assert!(text.contains("jump puts via 0x1100") && text.contains("-> 0x1200"), "{text}");
    }
}
