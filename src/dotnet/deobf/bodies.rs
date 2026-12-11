/*
 * XRef — method bodies a module initializer writes into the loaded image, restored statically (#413)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A protector that keeps method bodies encrypted decrypts them in the module initializer (the
//! static constructor of `<Module>`) and writes each over its stub in the loaded image: it takes
//! the image base from `Marshal.GetHINSTANCE(typeof(X).Module)`, makes the page writable with a
//! `VirtualProtect` P/Invoke and writes through `Marshal.Copy`, `Marshal.WriteByte` and the like,
//! or through pointer stores. The evaluator runs the initializer, never the CLR, over `Memory`: the
//! sections of the file at their RVAs, behind the base the PE header gives. `VirtualProtect`
//! succeeds. The bytes it wrote go back to the file offsets of their RVAs (`restore`). Addresses
//! outside the image reach the unmanaged memory of `native`; a JIT hook's table the initializer
//! left in a static field gives the bodies it swaps in (`hooked`).

// Addresses, bytes and widths are kept in their IL widths: the casts keep them.
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap)]

use super::Analysis;
use super::eval::Machine;
use super::fold::Const;
use super::runtime::Value;
use crate::dotnet::assembly::Assembly;

/// The loaded image the initializer writes into.
pub struct Memory {
    base: u64,
    bytes: Vec<u8>,
    written: Vec<bool>,
    /// Memory outside the image: allocations and fake native pointers.
    pub(super) unmanaged: super::native::Unmanaged,
}

/// The largest image modelled.
const IMAGE: u32 = 256 << 20;
/// The most instructions the module initializer's run may take when it restores bodies.
const BODY_STEPS: u64 = 6_000_000_000;
/// The elements it may allocate beyond the run-time budget: a body table of megabytes and copies.
const BODY_ALLOCATION: usize = 512 << 20;

impl Memory {
    /// The sections of `data` at their RVAs, with the headers before them.
    fn new(assembly: &Assembly, data: &[u8]) -> Option<Self> {
        let sections = &assembly.layout.sections;
        let size = sections.iter().map(|s| s.rva.saturating_add(s.virtual_size.max(s.raw_size))).max()?;
        if size > IMAGE {
            return None;
        }
        let mut bytes = vec![0; size as usize];
        let headers = sections.iter().map(|s| s.offset as usize).min()?.min(data.len()).min(bytes.len());
        bytes[..headers].copy_from_slice(&data[..headers]);
        for section in sections {
            let raw = section.raw_size.min(if section.virtual_size == 0 { u32::MAX } else { section.virtual_size });
            let from = section.offset as usize;
            let raw = (raw as usize).min(data.len().saturating_sub(from));
            let to = section.rva as usize;
            bytes.get_mut(to..to + raw)?.copy_from_slice(data.get(from..from + raw)?);
        }
        let written = vec![false; bytes.len()];
        Some(Self { base: assembly.layout.base, bytes, written, unmanaged: super::native::Unmanaged::default() })
    }

    /// The RVA of `count` bytes at the address `address`, when the image holds them.
    fn rva(&self, address: &Value, count: usize) -> Option<usize> {
        let at = usize::try_from(address.int()?.wide().cast_unsigned().checked_sub(self.base)?).ok()?;
        (at.checked_add(count)? <= self.bytes.len()).then_some(at)
    }

    pub(super) fn write(&mut self, address: &Value, bytes: &[u8]) -> Option<()> {
        let Some(at) = self.rva(address, bytes.len()) else {
            return self.unmanaged.write(address.int()?.wide().cast_unsigned(), bytes);
        };
        self.bytes[at..at + bytes.len()].copy_from_slice(bytes);
        self.written[at..at + bytes.len()].fill(true);
        Some(())
    }

    pub(super) fn read(&self, address: &Value, count: usize) -> Option<Vec<u8>> {
        let Some(at) = self.rva(address, count) else {
            return self.unmanaged.read(address.int()?.wide().cast_unsigned(), count);
        };
        Some(self.bytes[at..at + count].to_vec())
    }
}

/// What running the module initializer wrote.
pub struct Restored {
    /// `Type::Method` of the initializer.
    pub initializer: String,
    /// Whether it returned; one that stops part-way keeps what it wrote.
    pub finished: bool,
    /// The file with the bytes written into the image at their file offsets, when any were.
    pub data: Option<Vec<u8>>,
    /// Where a run that did not return stopped.
    pub stopped: String,
    /// The JIT hook's table: the address of each stub's IL code and the real code there.
    pub hooked: Vec<(u64, Vec<u8>)>,
}

/// Run the module initializer of the assembly over its image; `None` when it has none.
pub fn restore(analysis: &Analysis) -> Option<Restored> {
    let assembly = analysis.assembly;
    let module = assembly.types.iter().position(|ty| ty.name == "<Module>")?;
    let cctor = assembly.type_def(module as u32 + 1)?.methods.clone().find_map(|row| {
        let method = assembly.methods.get(row.checked_sub(1)? as usize)?;
        (method.name == ".cctor" && method.body.is_some()).then_some(method.token)
    })?;
    // The keys and flags module initializers leave in objects (`Holder.Instance.Field`), which the
    // flattened initializer reads too.
    analysis.runtime();
    let mut machine = Machine::runtime(analysis);
    machine.memory = Some(Box::new(Memory::new(assembly, &analysis.image.data)?));
    // The initializer registers resolvers and asks the host what a resolver run asks (#412).
    machine.resolving = Some(super::resolve::Capture::default());
    // A protector's runtime decrypts its whole body table in IL: billions of steps, once.
    machine.budget = BODY_STEPS;
    machine.extra_allocation = BODY_ALLOCATION;
    // The hook set-up reflects into the runtime's internals: what it asks may stay unanswered.
    machine.lenient = true;
    machine.ran.insert(cctor & 0x00ff_ffff);
    machine.initialized.insert(module as u32 + 1);
    let finished = machine.invoke(cctor, Vec::new()).is_some();
    let mut stopped = machine.stopped_at();
    if !machine.skipped.is_empty() {
        stopped = format!("{stopped} (after passing over {})", machine.skipped.join(", "));
    }
    let hooked = machine.hook_table();
    let memory = machine.memory.take()?;
    let mut data = analysis.image.data.clone();
    let mut any = false;
    for (rva, _) in memory.written.iter().enumerate().filter(|(_, written)| **written) {
        if let Some(at) = u32::try_from(rva).ok().and_then(|rva| assembly.layout.offset(rva))
            && let Some(byte) = data.get_mut(at)
        {
            *byte = memory.bytes[rva];
            any = true;
        }
    }
    Some(Restored { initializer: assembly.method_name(cctor), finished, data: any.then_some(data), stopped, hooked })
}

pub(super) const POINTERS: [&str; 6] = ["System.IntPtr", "System.UIntPtr", "nint", "nuint", "IntPtr", "UIntPtr"];
pub(super) const MARSHAL: &str = "System.Runtime.InteropServices.Marshal";

const fn long(value: i64) -> Value {
    Value::Int(Const::I64(value))
}

/// The width and signedness of the integer `Marshal.ReadX`, `WriteX`, `ldind.X` or `stind.X` moves.
fn width(kind: &str) -> Option<(usize, bool)> {
    Some(match kind {
        "i1" => (1, true),
        "Byte" | "u1" => (1, false),
        "Int16" | "i2" => (2, true),
        "u2" => (2, false),
        "Int32" | "i4" => (4, true),
        "u4" => (4, false),
        "Int64" | "IntPtr" | "i8" | "i" => (8, true),
        _ => return None,
    })
}

impl Machine<'_, '_> {
    /// A call on the image or a pointer to it; `None` for one this does not model.
    pub(super) fn image_call(&mut self, name: &str, args: &[Value]) -> Option<Value> {
        self.memory.as_ref()?;
        let (owner, member) = name.rsplit_once("::")?;
        if let Some(result) = self.native_call(owner, member, args) {
            return Some(result);
        }
        if member == "VirtualProtect" {
            // Kernel32's page protection: always granted.
            return Some(Value::Int(Const::I32(1)));
        }
        if POINTERS.contains(&owner) {
            // An instance method of `IntPtr` is called on its address (`ldflda`, `ldsflda`): the
            // value there.
            let args = args
                .iter()
                .map(|arg| match arg {
                    Value::FieldAddr(..) | Value::StaticAddr(_) | Value::ElemAddr(..) => self.deref(arg),
                    other => Some(other.clone()),
                })
                .collect::<Option<Vec<Value>>>()?;
            let args = args.as_slice();
            let number = |value: &Value| value.int().map(Const::wide);
            return Some(match (member, args) {
                ("Add" | "op_Addition", [left, right]) => long(number(left)?.wrapping_add(number(right)?)),
                ("Subtract" | "op_Subtraction", [left, right]) => long(number(left)?.wrapping_sub(number(right)?)),
                ("ToInt32", [value]) => Value::Int(Const::I32(number(value)? as i32)),
                ("ToInt64" | "ToUInt64" | "ToPointer" | "op_Explicit" | "op_Implicit" | ".ctor", [value]) => {
                    long(number(value)?)
                }
                _ => return None,
            });
        }
        if owner != MARSHAL {
            return None;
        }
        let base = self.memory.as_ref()?.base;
        let offset =
            |address: &Value, offset: &Value| Some(long(address.int()?.wide().wrapping_add(offset.int()?.wide())));
        Some(match (member, args) {
            ("GetHINSTANCE", [_]) => long(base as i64),
            ("Copy", [array @ Value::Array(_), start, address, count]) => {
                let bytes = self.bytes_of(array, Some((start.index()?, count.index()?)))?;
                self.memory.as_mut()?.write(address, &bytes)?;
                Value::Null
            }
            ("Copy", [address, Value::Array(array), start, count]) => {
                let (start, count) = (start.index()?, count.index()?);
                let bytes = self.memory.as_ref()?.read(address, count)?;
                let items = &mut self.arrays.get_mut(*array)?.items;
                for (at, byte) in bytes.into_iter().enumerate() {
                    *items.get_mut(start + at)? = Value::Int(Const::I32(i32::from(byte)));
                }
                Value::Null
            }
            _ => {
                let (kind, write) = match (member.strip_prefix("Write"), member.strip_prefix("Read")) {
                    (Some(kind), _) => (kind, true),
                    (_, Some(kind)) => (kind, false),
                    _ => return None,
                };
                let (size, signed) = width(kind)?;
                match (write, args) {
                    (true, [address, value]) => self.poke(address, size, value)?,
                    (true, [address, at, value]) => self.poke(&offset(address, at)?, size, value)?,
                    (false, [address]) => self.peek(address, size, signed)?,
                    (false, [address, at]) => self.peek(&offset(address, at)?, size, signed)?,
                    _ => return None,
                }
            }
        })
    }

    /// A library call the evaluator does not model, in a module initializer's run that writes
    /// method bodies: one that returns nothing leaves a flattened dispatcher nothing to read, so
    /// the run goes on past it and keeps its name. A call of the assembly's own methods (a
    /// P/Invoke among them), one returning a value, a constructor, a call that may write memory
    /// (`Marshal`, `Buffer`, `Unsafe`) and a run out of steps stop it.
    pub(super) fn pass_over(&mut self, opcode: &str, token: u32, ret: &str) -> Option<Value> {
        let token = self.own_member(self.generic_target(token));
        if self.memory.is_none()
            || self.steps > self.budget
            || opcode == "newobj"
            || ret != "void"
            || self.analysis.assembly.method(token).is_some()
        {
            return None;
        }
        let callee = self.name(token);
        let writes = ["System.Runtime.InteropServices.", "System.Buffer::", "System.Runtime.CompilerServices.Unsafe::"];
        if writes.iter().any(|prefix| callee.starts_with(prefix)) || callee.ends_with("::.ctor") {
            return None;
        }
        if self.skipped.len() < 16 && !self.skipped.iter().any(|known| **known == *callee) {
            self.skipped.push(callee.to_string());
        }
        Some(Value::Null)
    }

    /// `ldind.X` or `stind.X` through an address into the image, on the top of `stack`.
    pub(super) fn pointer_op(&mut self, name: &str, stack: &mut Vec<Value>) -> Option<()> {
        let (size, signed) = width(name.split_once('.')?.1)?;
        if name.starts_with("st") {
            let value = stack.pop()?;
            let address = stack.pop()?;
            self.poke(&address, size, &value)?;
        } else {
            let address = stack.pop()?;
            stack.push(self.peek(&address, size, signed)?);
        }
        Some(())
    }

    /// Whether the instruction `name` loads or stores through an integer address.
    pub(super) fn through_pointer(&self, name: &str, stack: &[Value]) -> bool {
        let depth = if name.starts_with("st") { 2 } else { 1 };
        self.memory.is_some()
            && (name.starts_with("stind.") || name.starts_with("ldind."))
            && matches!(stack.len().checked_sub(depth).and_then(|at| stack.get(at)), Some(Value::Int(_)))
    }

    fn poke(&mut self, address: &Value, size: usize, value: &Value) -> Option<Value> {
        let bytes = value.int()?.wide().to_le_bytes();
        self.memory.as_mut()?.write(address, &bytes[..size])?;
        Some(Value::Null)
    }

    fn peek(&self, address: &Value, size: usize, signed: bool) -> Option<Value> {
        let bytes = self.memory.as_ref()?.read(address, size)?;
        let mut wide = [0_u8; 8];
        wide[..size].copy_from_slice(&bytes);
        let raw = i64::from_le_bytes(wide);
        let shift = 64 - 8 * size as u32;
        let value = if signed && shift > 0 { (raw << shift) >> shift } else { raw };
        Some(if size == 8 { long(value) } else { Value::Int(Const::I32(value as i32)) })
    }
}
