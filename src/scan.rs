/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Instruction facts (RIP-relative references, branch targets, immediates, stores and compares)
//! of every function, decoded in parallel.

use std::ops::Range;
use std::sync::atomic::{AtomicU32, Ordering};

use iced_x86::{
    Decoder, DecoderOptions, FlowControl, Formatter, Instruction, IntelFormatter, Mnemonic, OpKind, Register,
};
use rayon::prelude::*;

use crate::data_access::{Access, reference};
use crate::image::Image;

pub struct Hit {
    pub ip: u64,
    pub function: Range<u64>,
    /// The data address the instruction names.
    pub memory: Option<u64>,
    /// What it does with that address, when that is known.
    pub access: Option<Access>,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StackFieldMatch {
    pub offset: u64,
    pub frame_offset: i64,
}

pub struct DispHit {
    pub hit: Hit,
    pub offset: u64,
    pub base: Register,
    pub stack: bool,
    pub anchors: Vec<StackFieldMatch>,
}

/// What to look for in one instruction.
pub enum Query {
    /// RIP-relative memory operand at one of these sorted addresses.
    Ref(Vec<u64>),
    /// An immediate operand with this value; `store` / `cmp` narrow it to `mov [mem], imm` / `cmp`.
    Imm { value: u64, store: bool, cmp: bool },
    /// A call or jump to this address.
    Branch(u64),
    /// A non-RIP memory operand with this displacement (a struct field offset); `write` / `lea`
    /// narrow it to memory stores or address-of `lea` uses.
    Disp { value: u64, write: bool, lea: bool },
}

/// The bitness of the image's code: 64, or 32 on a 32-bit x86 image (#349).
static BITNESS: AtomicU32 = AtomicU32::new(64);

/// Sets the bitness every decoder of the process uses, from the loaded image.
pub fn set_bitness(bitness: u32) {
    BITNESS.store(bitness, Ordering::Relaxed);
}

/// The bitness every decoder of the process uses: 64 unless a 32-bit x86 image was loaded.
pub fn bitness() -> u32 {
    BITNESS.load(Ordering::Relaxed)
}

/// A decoder of `bytes` located at `ip`, in the process bitness.
pub fn decoder(bytes: &[u8], ip: u64) -> Decoder<'_> {
    Decoder::with_ip(bitness(), bytes, ip, DecoderOptions::NONE)
}

/// Decode `bytes` located at `ip`, visiting every instruction.
pub fn decode(bytes: &[u8], ip: u64, visit: impl FnMut(&Instruction)) {
    decode_bits(bitness(), bytes, ip, visit);
}

/// [`decode`] in the given bitness: an image being loaded is read before the process bitness is set.
pub fn decode_bits(bitness: u32, bytes: &[u8], ip: u64, mut visit: impl FnMut(&Instruction)) {
    let mut decoder = Decoder::with_ip(bitness, bytes, ip, DecoderOptions::NONE);
    let mut instruction = Instruction::default();
    while decoder.can_decode() {
        decoder.decode_out(&mut instruction);
        visit(&instruction);
    }
}

pub fn format(instruction: &Instruction) -> String {
    let mut formatter = IntelFormatter::new();
    let options = formatter.options_mut();
    options.set_hex_prefix("0x");
    options.set_hex_suffix("");
    options.set_uppercase_hex(false);
    options.set_space_after_operand_separator(true);
    options.set_branch_leading_zeros(false);
    let mut text = String::new();
    formatter.format(instruction, &mut text);
    text
}

pub fn immediates(instruction: &Instruction) -> impl Iterator<Item = u64> + '_ {
    (0..instruction.op_count())
        .filter(move |&index| {
            matches!(
                instruction.op_kind(index),
                OpKind::Immediate8
                    | OpKind::Immediate16
                    | OpKind::Immediate32
                    | OpKind::Immediate64
                    | OpKind::Immediate8to16
                    | OpKind::Immediate8to32
                    | OpKind::Immediate8to64
                    | OpKind::Immediate32to64
            )
        })
        .map(move |index| instruction.immediate(index))
}

/// The direct target of a call or jump.
pub fn branch_target(instruction: &Instruction) -> Option<u64> {
    matches!(
        instruction.flow_control(),
        FlowControl::Call | FlowControl::UnconditionalBranch | FlowControl::ConditionalBranch
    )
    .then(|| instruction.op0_kind())
    .filter(|kind| matches!(kind, OpKind::NearBranch16 | OpKind::NearBranch32 | OpKind::NearBranch64))
    .map(|_| instruction.near_branch_target())
}

/// The address that a `lea` puts in a register: by its distance from the code, or in 32-bit code that asked for its
/// own address (`i386::pic`).
pub fn lea_address(ins: &Instruction) -> Option<u64> {
    if ins.mnemonic() != Mnemonic::Lea {
        return None;
    }
    let short = ins.code_size() == iced_x86::CodeSize::Code32;
    if short { memory_address(ins) } else { ins.is_ip_rel_memory_operand().then(|| ins.ip_rel_memory_address()) }
}

/// The place in `function` to which `ins` goes, where another block starts. `call next; next: pop eax` only asks for
/// the address and runs on.
pub fn target_within(ins: &Instruction, function: &std::ops::Range<u64>) -> Option<u64> {
    let runs_on = |target: u64| ins.flow_control() == FlowControl::Call && target == ins.next_ip();
    branch_target(ins).filter(|target| function.contains(target) && !runs_on(*target))
}

/// Whether `ins` changes nothing though it names a register: compilers fill the space in front of a loop in 32-bit
/// code with `lea esi, [esi]`.
pub fn is_filler(ins: &Instruction) -> bool {
    let register = ins.op0_register();
    let whole = register.is_gpr64() || register.is_gpr32() && ins.code_size() == iced_x86::CodeSize::Code32;
    whole
        && match ins.mnemonic() {
            Mnemonic::Lea => {
                ins.memory_base() == register
                    && ins.memory_index() == Register::None
                    && ins.memory_displacement64() == 0
            }
            Mnemonic::Mov => ins.op1_register() == register,
            _ => false,
        }
}

/// The data address an instruction names: its RIP-relative memory operand, or an absolute one
/// (`[0x404000]`, `movabs al, [0x404000]`: no base or index register, no segment override).
pub fn memory_address(instruction: &Instruction) -> Option<u64> {
    if instruction.is_ip_rel_memory_operand() {
        return Some(instruction.ip_rel_memory_address());
    }
    ((0..instruction.op_count()).any(|index| instruction.op_kind(index) == OpKind::Memory)
        && instruction.memory_base() == Register::None
        && instruction.memory_index() == Register::None
        && !matches!(instruction.segment_prefix(), Register::FS | Register::GS))
    .then(|| match instruction.code_size() {
        iced_x86::CodeSize::Code32 => u64::from(instruction.memory_displacement32()),
        _ => instruction.memory_displacement64(),
    })
}

/// The address an instruction names that is one of the sorted `targets`: its memory operand, or on
/// 32-bit code an immediate (`push 0x404000`, `mov dword ptr [esp], 0x404000`).
pub fn named_address(instruction: &Instruction, targets: &[u64]) -> Option<u64> {
    if let Some(address) = memory_address(instruction)
        && targets.binary_search(&address).is_ok()
    {
        return Some(address);
    }
    if instruction.code_size() != iced_x86::CodeSize::Code32 || branch_target(instruction).is_some() {
        return None;
    }
    immediates(instruction).map(|value| value & 0xffff_ffff).find(|value| targets.binary_search(value).is_ok())
}

pub fn matches(query: &Query, instruction: &Instruction) -> bool {
    match query {
        Query::Ref(targets) => named_address(instruction, targets).is_some(),
        Query::Imm { value, store, cmp } => {
            (!store || (instruction.mnemonic() == Mnemonic::Mov && instruction.op0_kind() == OpKind::Memory))
                && (!cmp || instruction.mnemonic() == Mnemonic::Cmp)
                && immediates(instruction).any(|immediate| immediate == *value)
        }
        Query::Branch(target) => branch_target(instruction) == Some(*target),
        Query::Disp { value, write, lea } => {
            let memory = (0..instruction.op_count()).find(|index| instruction.op_kind(*index) == OpKind::Memory);
            let is_lea = instruction.mnemonic() == Mnemonic::Lea;
            let base = instruction.memory_base().full_register();
            memory.is_some_and(|index| {
                !instruction.is_ip_rel_memory_operand()
                    // Without a base only a global named by its address, not `[rdi*8+0x10]`.
                    && (base != Register::None || crate::data_access::names_global(instruction))
                    && base != Register::RSP
                    && instruction.memory_displacement64() == *value
                    && match (*write, *lea) {
                        (false, false) => true,
                        (true, false) => crate::disp::is_mem_write(instruction, index),
                        (false, true) => is_lea,
                        (true, true) => crate::disp::is_mem_write(instruction, index) || is_lea,
                    }
            })
        }
    }
}

/// Every instruction of `functions` matching `query`, by address.
pub fn search_in(image: &Image, functions: &[Range<u64>], query: &Query) -> Vec<Hit> {
    if image.metadata.arm64 {
        return crate::arm64::listing::search_in(image, functions, query);
    }
    let mut hits: Vec<Hit> = functions
        .par_iter()
        .flat_map_iter(|function| {
            let mut found = Vec::new();
            if let Some(bytes) = image.code(function) {
                decode(bytes, function.start, |instruction| {
                    let (memory, access) = match query {
                        Query::Ref(targets) => match reference(image, instruction, targets) {
                            Some((address, access)) => (Some(address), Some(access)),
                            None => return,
                        },
                        _ if matches(query, instruction) => (memory_address(instruction), None),
                        _ => return,
                    };
                    found.push(Hit {
                        ip: instruction.ip(),
                        function: function.clone(),
                        memory,
                        access,
                        text: format(instruction),
                    });
                });
            }
            found
        })
        .collect();
    hits.sort_by_key(|hit| hit.ip);
    hits.dedup_by_key(|hit| hit.ip);
    hits
}

/// Every instruction of every function matching `query`, by address.
pub fn search(image: &Image, query: &Query) -> Vec<Hit> {
    search_in(image, &image.functions, query)
}

/// Struct field accesses matching any of `offsets`, optionally filtered by `write`/`lea` and array `stride`.
#[must_use]
pub fn search_disp(
    image: &Image,
    functions: &[Range<u64>],
    offsets: &[u64],
    write: bool,
    lea: bool,
    stride: Option<u64>,
) -> Vec<DispHit> {
    crate::disp::search(image, functions, offsets, crate::disp::DispOptions { write, lea, stride, stack: false })
}

#[cfg(test)]
mod tests {
    use super::{Query, decode, is_filler, matches, search_disp};
    use crate::image::{Image, Segment};

    fn first(bytes: &[u8], ip: u64) -> iced_x86::Instruction {
        let mut found = None;
        decode(bytes, ip, |instruction| {
            found.get_or_insert(*instruction);
        });
        found.unwrap_or_default()
    }

    #[test]
    fn a_register_that_gets_itself_is_filler() {
        // lea rsi, [rsi]; lea rsi, [rsi+0]; mov rdi, rdi
        for bytes in [&[0x48, 0x8d, 0x36][..], &[0x48, 0x8d, 0xb6, 0, 0, 0, 0], &[0x48, 0x89, 0xff]] {
            assert!(is_filler(&first(bytes, 0x1000)), "{bytes:x?}");
        }
        // lea rsi, [rsi+8]; lea rsi, [rdi]; mov edi, edi, which clears the upper half
        for bytes in [&[0x48, 0x8d, 0x76, 0x08][..], &[0x48, 0x8d, 0x37], &[0x89, 0xff]] {
            assert!(!is_filler(&first(bytes, 0x1000)), "{bytes:x?}");
        }
        let short = |bytes| iced_x86::Decoder::with_ip(32, bytes, 0x1000, iced_x86::DecoderOptions::NONE).decode();
        assert!(is_filler(&short(&[0x8d, 0x36])) && is_filler(&short(&[0x89, 0xff])));
    }

    #[test]
    fn rip_references_stores_compares_and_calls_are_recognized() {
        // lea rsi,[rip+0x10] at 0x1000 refers to 0x1017.
        let lea = first(&[0x48, 0x8d, 0x35, 0x10, 0, 0, 0], 0x1000);
        assert!(matches(&Query::Ref(vec![0x17, 0x1017]), &lea));
        assert!(!matches(&Query::Ref(vec![0x1016]), &lea));
        // mov word ptr [rbx],0x194: storing enum variant 404.
        let store = first(&[0x66, 0xc7, 0x03, 0x94, 0x01], 0x2000);
        assert!(matches(&Query::Imm { value: 0x194, store: true, cmp: false }, &store));
        assert!(!matches(&Query::Imm { value: 0x194, store: false, cmp: true }, &store));
        // cmp qword ptr [rbx],9: a length limit.
        let compare = first(&[0x48, 0x83, 0x3b, 0x09], 0x3000);
        assert!(matches(&Query::Imm { value: 9, store: false, cmp: true }, &compare));
        // call rel32 0 at 0x4000 targets 0x4005.
        let call = first(&[0xe8, 0, 0, 0, 0], 0x4000);
        assert!(matches(&Query::Branch(0x4005), &call));
    }

    #[test]
    fn a_32_bit_instruction_names_data_by_absolute_memory_and_immediates() {
        // mov dword ptr [0x402350], 0x4000f4 in 32-bit code (#349).
        let mut found = None;
        let bytes = [0xc7, 0x05, 0x50, 0x23, 0x40, 0x00, 0xf4, 0x00, 0x40, 0x00];
        super::decode_bits(32, &bytes, 0x40_12b6, |instruction| {
            found.get_or_insert(*instruction);
        });
        let store = found.unwrap_or_default();
        assert_eq!(super::memory_address(&store), Some(0x40_2350));
        assert_eq!(super::named_address(&store, &[0x40_00f4]), Some(0x40_00f4));
        assert!(matches(&Query::Ref(vec![0x40_2350]), &store));
        // The same bytes in 64-bit code address memory relative to rip.
        let store = first(&bytes, 0x40_12b6);
        assert_eq!(super::memory_address(&store), Some(0x40_12b6 + 10 + 0x40_2350));
        assert_eq!(super::named_address(&store, &[0x40_00f4]), None);
    }

    #[test]
    fn struct_field_accesses_match_loads_stores_leas_callees_and_strides() {
        let any = Query::Disp { value: 0x408, write: false, lea: false };
        let write = Query::Disp { value: 0x408, write: true, lea: false };
        let lea_q = Query::Disp { value: 0x408, write: false, lea: true };
        let mut_q = Query::Disp { value: 0x408, write: true, lea: true };
        let load = first(&[0x48, 0x8b, 0x83, 0x08, 0x04, 0, 0], 0x1000);
        assert!(matches(&any, &load) && !matches(&write, &load) && !matches(&lea_q, &load));
        let store = first(&[0x48, 0x89, 0x83, 0x08, 0x04, 0, 0], 0x1000);
        assert!(matches(&any, &store) && matches(&write, &store) && matches(&mut_q, &store));
        let stack = first(&[0x48, 0x8b, 0x84, 0x24, 0x08, 0x04, 0, 0], 0x1000);
        assert!(!matches(&any, &stack));
        let address = first(&[0x48, 0x8d, 0x83, 0x08, 0x04, 0, 0], 0x1000);
        assert!(
            matches(&any, &address)
                && !matches(&write, &address)
                && matches(&lea_q, &address)
                && matches(&mut_q, &address)
        );
        let other = first(&[0x48, 0x8b, 0x83, 0x10, 0x04, 0, 0], 0x1000);
        assert!(!matches(&any, &other));

        // 0x1000..0x1044: stride 0x510, stride 0x10, and lea [rbx+0x408] -> spill -> mov rdi -> push -> call 0x1100
        let mut data = vec![0u8; 0x200];
        let code: &[u8] = &[
            0x48, 0x69, 0xc7, 0x10, 0x05, 0x00, 0x00, 0x48, 0x01, 0xc1, 0x48, 0x89, 0xca, 0x48, 0x8d, 0xb2, 0x10, 0x05,
            0x00, 0x00, 0x4c, 0x8b, 0x86, 0x08, 0x04, 0x00, 0x00, 0x48, 0x89, 0xde, 0x4c, 0x8b, 0x8b, 0x08, 0x04, 0x00,
            0x00, 0x49, 0xc1, 0xe2, 0x04, 0x4d, 0x8b, 0x9a, 0x08, 0x04, 0x00, 0x00, 0x48, 0x8d, 0x83, 0x08, 0x04, 0x00,
            0x00, // lea rax, [rbx+0x408]
            0x48, 0x89, 0x44, 0x24, 0x08, // mov [rsp+8], rax
            0x48, 0x8b, 0x7c, 0x24, 0x08, // mov rdi, [rsp+8]
            0x31, 0xc0, // xor eax, eax (clears rax holder)
            0x57, // push rdi
            0xe8, 0xb7, 0x00, 0x00, 0x00, // call 0x1100
            0xc3,
        ];
        data[..code.len()].copy_from_slice(code);
        data[0x100] = 0xc3;
        let f = 0x1000..0x1000 + code.len() as u64;
        let image = Image {
            data,
            segments: vec![Segment { va: 0x1000, offset: 0, size: 0x200 }],
            functions: vec![f.clone(), 0x1100..0x1101],
            pointers: Vec::new(),
            imports: Vec::new(),
            symbols: Vec::new(),
            metadata: crate::image_format::Metadata::default(),
        };
        assert_eq!(
            search_disp(&image, std::slice::from_ref(&f), &[0x408], false, false, Some(0x510))[0].hit.ip,
            0x1014
        );
        assert_eq!(search_disp(&image, std::slice::from_ref(&f), &[0x408], false, false, Some(0x10))[0].hit.ip, 0x1029);
        let lea_hits = search_disp(&image, &[f], &[0x408], false, true, None);
        assert_eq!(lea_hits.len(), 1);
        assert!(lea_hits[0].hit.text.contains("; -> 0x1100"), "{}", lea_hits[0].hit.text);
    }
}
