/*
 * XRef — how much of an argument a function reads
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A function that compares `edi` and calls another one with `rdi` as it is hands on 64 bits when the callee
//! reads them. Its parameter is no `u32` then.

use std::collections::HashMap;

use iced_x86::{FlowControl, InstructionInfoFactory, OpAccess, Register};

use crate::image::Image;
use crate::scan::{branch_target, decode};

/// How many callees deep an argument that a function only hands on is followed.
const DEPTH: usize = 3;

/// How many bytes of `register` the function at `start` reads before it has another value in it, in the order
/// of the addresses; 0 when that is not known.
pub fn read(image: &Image, start: u64, register: Register) -> u8 {
    let asked = (start, register);
    let known = image.metadata.passed_bytes.lock().ok().and_then(|known| known.get(&asked).copied());
    known.unwrap_or_else(|| {
        let bytes = Passed::default().at(image, start, register, 0);
        if let Ok(mut known) = image.metadata.passed_bytes.lock() {
            known.insert(asked, bytes);
        }
        bytes
    })
}

/// The functions on the way, each with how many bytes it reads of a register.
#[derive(Default)]
struct Passed(HashMap<(u64, Register), u8>);

impl Passed {
    fn at(&mut self, image: &Image, start: u64, register: Register, depth: usize) -> u8 {
        if let Some(&known) = self.0.get(&(start, register)) {
            return known;
        }
        let Some(code) = image.function_at(start).filter(|code| code.start == start && depth < DEPTH) else { return 0 };
        self.0.insert((start, register), 0);
        let mut factory = InstructionInfoFactory::new();
        let (mut bytes, mut over, mut calls) = (0, false, Vec::new());
        decode(image.code(&code).unwrap_or_default(), code.start, |ins| {
            if over {
                return;
            }
            let leaves = branch_target(ins).filter(|target| !code.contains(target));
            if matches!(ins.flow_control(), FlowControl::Call | FlowControl::IndirectCall) || leaves.is_some() {
                calls.extend(leaves);
                over = !matches!(ins.flow_control(), FlowControl::ConditionalBranch);
                return;
            }
            let zeroed = crate::sig::zero_idiom_reg(ins) == Some(register);
            // `push rdi` keeps the value for a caller of nobody.
            let kept = ins.mnemonic() == iced_x86::Mnemonic::Push;
            for used in factory.info(ins).used_registers() {
                if used.register().full_register() != register || kept {
                    continue;
                }
                let size = u8::try_from(used.register().size().min(8)).unwrap_or(8);
                let reads = !matches!(used.access(), OpAccess::Write | OpAccess::CondWrite | OpAccess::NoMemAccess);
                if reads && !zeroed {
                    bytes = bytes.max(size);
                }
                over |= used.access() == OpAccess::Write && size >= 4 || zeroed;
            }
        });
        for target in calls {
            bytes = bytes.max(self.at(image, target, register, depth + 1));
        }
        self.0.insert((start, register), bytes);
        bytes
    }
}

#[cfg(test)]
mod tests {
    use iced_x86::Register;

    use super::read;
    use crate::image::{Image, Segment};

    #[test]
    fn an_argument_is_read_as_far_as_its_first_readers_take_it() {
        // f: test edi, edi; jne +2; xor esi, esi; jmp g
        // g: mov rax, rdi; mov eax, esi; mov rsi, rdi; add rax, rsi; ret
        let code = [
            &[0x85, 0xff, 0x75, 0x02, 0x31, 0xf6, 0xe9, 0, 0, 0, 0][..],
            &[0x48, 0x89, 0xf8, 0x89, 0xf0, 0x48, 0x89, 0xfe, 0x48, 0x01, 0xf0, 0xc3],
        ]
        .concat();
        let image = Image {
            data: code.clone(),
            segments: vec![Segment { va: 0x1000, offset: 0, size: code.len() }],
            functions: vec![0x1000..0x100b, 0x100b..0x1000 + code.len() as u64],
            pointers: Vec::new(),
            imports: Vec::new(),
            symbols: Vec::new(),
            metadata: crate::image_format::Metadata::default(),
        };
        let read = |start, register| read(&image, start, register);
        assert_eq!((read(0x100b, Register::RDI), read(0x100b, Register::RSI)), (8, 4));
        assert_eq!((read(0x1000, Register::RDI), read(0x1000, Register::RSI)), (8, 0));
        assert_eq!((read(0x100b, Register::RDX), read(0x2000, Register::RDI)), (0, 0));
    }
}
