/*
 * XRef — import thunks of a PE32 i386 image: `jmp dword ptr [IAT slot]` (#374)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Starting with v0.13.1 a `jmp dword ptr [slot]` through an import slot of a PE32 image ends a
//! function, as `ret` does. A function that starts with one is an import thunk: the code after it
//! starts another function. Inside other code the instruction after such a jump, or after a `ret`,
//! starts a function when int3 or nop padding follows and no earlier branch of the function
//! reaches past it: a method reached only through a vtable has no call that names its start.
//! A thunk is named `thunk_<import>`.

use std::ops::Range;

use iced_x86::{FlowControl, Instruction, Mnemonic, OpKind, Register};

use crate::image::{Image, Slot};

/// The import `instruction` jumps to through its IAT slot: `jmp dword ptr [slot]`.
pub fn import_jump<'a>(image: &'a Image, instruction: &Instruction) -> Option<&'a str> {
    if instruction.flow_control() != FlowControl::IndirectBranch || instruction.op0_kind() != OpKind::Memory {
        return None;
    }
    import_at(image, crate::scan::memory_address(instruction)?)
}

fn import_at(image: &Image, place: u64) -> Option<&str> {
    match image.slot(place) {
        Some(Slot::Import(name)) => Some(name),
        _ => None,
    }
}

/// The import of a function that starts with `jmp dword ptr [ebx+0xc]`: the stubs of an ELF file find the global offset
/// table in `ebx`.
fn import_from_table<'a>(image: &'a Image, instruction: &Instruction) -> Option<&'a str> {
    let jumps = instruction.flow_control() == FlowControl::IndirectBranch && instruction.op0_kind() == OpKind::Memory;
    let from_table = instruction.memory_base() == Register::EBX && instruction.memory_index() == Register::None;
    let base = image.metadata.got.as_ref().filter(|_| jumps && from_table)?.base?;
    import_at(image, (base + u64::from(instruction.memory_displacement32())) & 0xffff_ffff)
}

/// The import the 32-bit code at `start` is a thunk of: its first instruction jumps through an IAT slot.
pub fn thunk_import(image: &Image, start: u64) -> Option<&str> {
    if !image.metadata.i386 {
        return None;
    }
    let bytes = image.read(start, 10).or_else(|| image.read(start, 6))?;
    let mut decoder = iced_x86::Decoder::with_ip(32, bytes, start, iced_x86::DecoderOptions::NONE);
    let first = decoder.decode();
    let jump = if first.mnemonic() == Mnemonic::Endbr32 { decoder.decode() } else { first };
    import_jump(image, &jump).or_else(|| import_from_table(image, &jump))
}

/// Whether `instruction` is alignment padding: `int3` or a `nop` of any length.
fn is_padding(instruction: &Instruction) -> bool {
    matches!(instruction.mnemonic(), Mnemonic::Int3 | Mnemonic::Nop)
}

/// Whether the 4 bytes at `at` hold an address inside `function`: a jump table the compiler put
/// after the function's code, not the start of another function.
fn jump_table(image: &Image, function: &Range<u64>, at: u64) -> bool {
    image
        .read(at, 4)
        .and_then(|bytes| bytes.try_into().ok())
        .is_some_and(|bytes: [u8; 4]| function.contains(&u64::from(u32::from_le_bytes(bytes))))
}

/// The starts of functions inside `function` that follow a jump through an import slot (right
/// after it when `function` is a thunk) or a `ret`, after the padding that follows them.
pub fn starts_after(image: &Image, function: &Range<u64>) -> Vec<u64> {
    let Some(bytes) = image.code(function) else { return Vec::new() };
    let mut starts = Vec::new();
    // The end of a thunk, jump or return whose padding is being skipped, and whether it is a thunk.
    let mut pending: Option<(u64, bool)> = None;
    // The furthest address a branch read so far reaches.
    let mut reach = function.start;
    crate::scan::decode_bits(32, bytes, function.start, |instruction| {
        if let Some((end, thunk)) = pending {
            // A short jump forward right after the end skips the padding: it is never run.
            let over_padding = instruction.flow_control() == FlowControl::UnconditionalBranch
                && crate::scan::branch_target(instruction)
                    .is_some_and(|target| target > instruction.ip() && target <= instruction.next_ip() + 16);
            if is_padding(instruction) || over_padding {
                return;
            }
            pending = None;
            let padded = instruction.ip() > end;
            if thunk || (padded && reach < end && !jump_table(image, function, instruction.ip())) {
                starts.push(instruction.ip());
            }
            return;
        }
        if let Some(target) = crate::scan::branch_target(instruction)
            && function.contains(&target)
        {
            reach = reach.max(target);
        }
        if import_jump(image, instruction).is_some() {
            pending = Some((instruction.next_ip(), instruction.ip() == function.start));
        } else if instruction.flow_control() == FlowControl::Return {
            // A function reached only through a pointer (a virtual method) follows the padding
            // after the one before it: no call names its start.
            pending = Some((instruction.next_ip(), false));
        }
    });
    starts
}

/// Names every function of `functions` that is an import thunk `thunk_<import>`, in `image.symbols`.
pub fn name_thunks(image: &mut Image, functions: &[Range<u64>]) {
    let named: Vec<(u64, String)> = functions
        .iter()
        .filter(|function| crate::names::at(image, function.start).is_none())
        .filter_map(|function| Some((function.start, format!("thunk_{}", thunk_import(image, function.start)?))))
        .collect();
    if named.is_empty() {
        return;
    }
    image.symbols.extend(named);
    image.symbols.sort_unstable();
}

#[cfg(test)]
mod tests {
    use super::starts_after;
    use crate::image::{Image, Segment};

    /// Code at 0x1000 with an import slot at 0x2000.
    fn image(code: &[u8]) -> Image {
        let mut data = code.to_vec();
        data.resize(0x1004, 0);
        Image {
            data,
            segments: vec![Segment { va: 0x1000, offset: 0, size: 0x1004 }],
            functions: Vec::new(),
            pointers: Vec::new(),
            imports: vec![(0x2000, "Imported".to_owned())],
            symbols: Vec::new(),
            metadata: crate::image_format::Metadata { i386: true, ..Default::default() },
        }
    }

    const JMP_SLOT: [u8; 6] = [0xff, 0x25, 0x00, 0x20, 0x00, 0x00];

    #[test]
    fn a_thunk_ends_where_its_jump_does_and_padding_ends_a_tail_jump() {
        // A thunk followed straight by `push ebp; ret 8`.
        let mut code = JMP_SLOT.to_vec();
        code.extend([0x55, 0xc2, 0x08, 0x00]);
        assert_eq!(starts_after(&image(&code), &(0x1000..0x100a)), [0x1006]);
        // `xor eax, eax; jmp [slot]; int3; int3; push ebp; ret`: a tail jump, then padding.
        let mut code = vec![0x31, 0xc0];
        code.extend(JMP_SLOT);
        code.extend([0xcc, 0xcc, 0x55, 0xc3]);
        assert_eq!(starts_after(&image(&code), &(0x1000..0x100c)), [0x100a]);
        // Without padding the code after a tail jump stays in its function.
        let mut code = vec![0x31, 0xc0];
        code.extend(JMP_SLOT);
        code.extend([0x55, 0xc3]);
        assert_eq!(starts_after(&image(&code), &(0x1000..0x100a)), Vec::<u64>::new());
        // `jz` past the jump and its padding: the code after it is the same function's.
        let mut code = vec![0x74, 0x08];
        code.extend(JMP_SLOT);
        code.extend([0x90, 0x90, 0x55, 0xc3]);
        assert_eq!(starts_after(&image(&code), &(0x1000..0x100c)), Vec::<u64>::new());
    }

    #[test]
    fn padding_after_a_return_starts_a_function_unless_a_table_or_a_branch_follows() {
        // `push ebp; ret 4; int3; int3; push ebx; ret`: a method only a vtable reaches.
        let code = [0x55, 0xc2, 0x04, 0x00, 0xcc, 0xcc, 0x53, 0xc3];
        assert_eq!(starts_after(&image(&code), &(0x1000..0x1008)), [0x1006]);
        // A dead `jmp short` over the padding counts as padding.
        let code = [0x55, 0xc2, 0x04, 0x00, 0xeb, 0x02, 0xcc, 0xcc, 0x53, 0xc3];
        assert_eq!(starts_after(&image(&code), &(0x1000..0x100a)), [0x1008]);
        // Without padding, or with a branch past the return, it stays one function.
        assert_eq!(starts_after(&image(&[0x55, 0xc3, 0x53, 0xc3]), &(0x1000..0x1004)), Vec::<u64>::new());
        let code = [0x74, 0x04, 0xc3, 0xcc, 0xcc, 0xcc, 0x53, 0xc3];
        assert_eq!(starts_after(&image(&code), &(0x1000..0x1008)), Vec::<u64>::new());
        // A jump table after the padding holds addresses inside the function.
        let code = [0x55, 0xc3, 0xcc, 0xcc, 0x00, 0x10, 0x00, 0x00];
        assert_eq!(starts_after(&image(&code), &(0x1000..0x1008)), Vec::<u64>::new());
    }
}
