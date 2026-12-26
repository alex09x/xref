/*
 * XRef — global records of a Pascal program, found by what initializes and finalizes them (#450)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A program often keeps its configuration in one global record, and code reads a field of it at an
//! absolute address. The type of a global is not in the RTTI, but a record with strings or arrays
//! in it needs the runtime's help: the unit's initialization and finalization pass the record's
//! address and its RTTI to `fpc_initialize` and `fpc_finalize`. Any call that passes a writable
//! address first and the RTTI of a record next to it says that a record of this type is there.

use std::collections::BTreeMap;

use iced_x86::{FlowControl, Instruction, InstructionInfoFactory, Mnemonic, OpAccess, OpKind, Register};
use rayon::prelude::*;

use super::{Classes, rtti};
use crate::globals::{Global, Member};
use crate::image::Image;

/// Records nested deeper than this are not named inside.
const MAX_NESTING: usize = 4;
/// The most fields named in one global record.
const MAX_FIELDS: usize = 1 << 16;

/// The registers a call passes its first three arguments in.
fn arguments(image: &Image) -> [Register; 3] {
    if image.metadata.kind == crate::image_format::Kind::Pe {
        [Register::RCX, Register::RDX, Register::R8]
    } else {
        [Register::RDI, Register::RSI, Register::RDX]
    }
}

/// The constant address `instruction` puts in a register.
fn constant(instruction: &Instruction) -> Option<(Register, u64)> {
    if instruction.op0_kind() != OpKind::Register {
        return None;
    }
    let register = instruction.op0_register().full_register();
    let value = match instruction.mnemonic() {
        Mnemonic::Mov
            if matches!(
                instruction.op1_kind(),
                OpKind::Immediate32 | OpKind::Immediate64 | OpKind::Immediate32to64
            ) =>
        {
            instruction.immediate(1)
        }
        Mnemonic::Lea => crate::scan::memory_address(instruction)?,
        _ => return None,
    };
    Some((register, value))
}

/// The global records of `image` by address, each with the RTTI of its type.
pub fn find(image: &Image, classes: &Classes) -> BTreeMap<u64, u64> {
    // Code passes the short RTTI with the managed fields only, or the whole one.
    let by_init: BTreeMap<u64, u64> = (classes.records.iter())
        .filter(|(_, record)| !record.fields.is_empty())
        .flat_map(|(&type_info, record)| [(record.init, type_info), (type_info, type_info)])
        .collect();
    if by_init.is_empty() || image.metadata.arm64 || image.metadata.i386 {
        return BTreeMap::new();
    }
    let writable = |at: u64| {
        (image.metadata.load_segments.iter())
            .any(|segment| segment.writable && at >= segment.va && at - segment.va < segment.mem_size)
    };
    let [first, second, third] = arguments(image);
    let found: Vec<(u64, u64)> = image
        .functions
        .par_iter()
        .flat_map_iter(|function| {
            let mut found = Vec::new();
            let mut factory = InstructionInfoFactory::new();
            let mut held: Vec<(Register, u64)> = Vec::new();
            crate::scan::decode(image.code(function).unwrap_or_default(), function.start, |instruction| {
                if instruction.flow_control() == FlowControl::Call {
                    let value = |register| held.iter().find(|(held, _)| *held == register).map(|(_, value)| *value);
                    let record = [second, third].into_iter().find_map(|register| by_init.get(&value(register)?));
                    if let (Some(&record), Some(at)) = (record, value(first).filter(|&at| writable(at))) {
                        found.push((at, record));
                    }
                }
                if instruction.flow_control() != FlowControl::Next {
                    held.clear();
                    return;
                }
                if !held.is_empty() {
                    // Every register it writes, `rdx` of a `mul` too.
                    let written = factory.info(instruction).used_registers();
                    held.retain(|(held, _)| {
                        let stores = |used: &iced_x86::UsedRegister| {
                            !matches!(used.access(), OpAccess::Read | OpAccess::CondRead | OpAccess::NoMemAccess)
                        };
                        !written.iter().any(|used| used.register().full_register() == *held && stores(used))
                    });
                }
                held.extend(constant(instruction));
            });
            found
        })
        .collect();
    let mut globals: BTreeMap<u64, u64> = BTreeMap::new();
    let size = |record: u64| classes.record(record).map_or(0, |record| record.size);
    for (at, record) in found {
        // A record that starts with another one is the larger of the two.
        let known = globals.entry(at).or_insert(record);
        if size(record) > size(*known) {
            *known = record;
        }
    }
    globals
}

/// The fields of the record at `type_info` with those of the records it holds in place, by offset;
/// `left` is how many more may be named.
fn members(image: &Image, classes: &Classes, type_info: u64, depth: usize, left: &mut usize) -> Vec<Member> {
    let mut members = Vec::new();
    for field in classes.record(type_info).into_iter().flat_map(|record| &record.fields) {
        let inner = field.type_info.filter(|&inner| classes.record(inner).is_some_and(|r| !r.fields.is_empty()));
        if *left == 0 {
            break;
        }
        if let Some(inner) = inner.filter(|_| depth < MAX_NESTING) {
            for member in self::members(image, classes, inner, depth + 1, left) {
                let name = format!("{}.{}", field.name, member.name);
                members.push(Member { offset: field.offset + member.offset, name, size: member.size });
            }
        } else {
            let size = field.type_info.and_then(|type_info| rtti::width(image, type_info));
            members.push(Member { offset: field.offset, name: field.name.clone(), size });
            *left -= 1;
        }
    }
    members.sort_by_key(|member| member.offset);
    members
}

/// The global at `addr` as a record of the type at `type_info`, called `name` when it has a name.
fn global(image: &Image, classes: &Classes, addr: u64, type_info: u64, name: Option<String>) -> Option<Global> {
    let record = classes.record(type_info)?;
    Some(Global {
        addr,
        name: name.unwrap_or_else(|| format!("{}_{addr:x}", record.name)),
        size: Some(record.size),
        type_name: Some(record.name.clone()),
        members: members(image, classes, type_info, 0, &mut { MAX_FIELDS }),
    })
}

/// Adds the global records to the variables `known` by address: a variable whose name is known
/// gets its fields, another is called after its type and address (`TConfig_202530`).
pub fn add(image: &Image, known: &mut BTreeMap<u64, Global>) {
    let Some(classes) = super::classes(image) else { return };
    for (&addr, &type_info) in classes.globals(image) {
        let name = match known.get(&addr) {
            Some(variable) if !variable.members.is_empty() => continue,
            Some(variable) => Some(variable.name.clone()),
            None => None,
        };
        known.extend(global(image, classes, addr, type_info, name).map(|global| (addr, global)));
    }
}

/// The globals whose record type the reader states with `--type 0xADDR=TConfig`.
pub fn stated(image: &Image, stated: &[(String, String)]) -> Vec<Global> {
    let Some(classes) = super::classes(image) else { return Vec::new() };
    let named = |addr| crate::globals::containing(image, addr).filter(|global| global.addr == addr);
    (stated.iter())
        .filter_map(|(place, record)| {
            let addr = crate::cli::hex_address(place)?;
            let (type_info, _) = classes.record_named(record)?;
            global(image, classes, addr, type_info, named(addr).map(|global| global.name.clone()))
        })
        .collect()
}
