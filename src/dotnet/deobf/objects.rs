/*
 * XRef — the library objects a run-time initializer uses, modelled inside the IL evaluator (#371)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! An initializer that builds a delegate map reads a manifest resource of its own assembly
//! through `typeof(X).Assembly.GetManifestResourceStream(name)` and a `BinaryReader`, decrypts the
//! bytes, reads them again through a `MemoryStream` and fills a `Dictionary<int, int>`. Those
//! library types are computed here over xref's own values: streams over byte arrays, readers over
//! streams, dictionaries of integers, and opaque handles for types, the assembly and the module.
//! `Monitor.Enter` and `Exit` do nothing, as one evaluation runs on one thread.

// Stream positions and lengths are kept in their IL widths: the casts keep them.
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap)]

use super::eval::Machine;
use super::fold::Const;
use super::runtime::{Array, Elem, Value};
use crate::dotnet::assembly::Assembly;
use crate::dotnet::tables::MANIFEST_RESOURCE;
use crate::image::Image;

/// A stream over bytes and its position.
pub struct Stream {
    pub bytes: Vec<u8>,
    pub position: usize,
}

/// The bytes of the manifest resource `name` held in the file.
pub fn manifest_resource(image: &Image, assembly: &Assembly, name: &str) -> Option<Vec<u8>> {
    resource_in(&image.data, assembly, name)
}

/// The names of the manifest resources held in the assembly's own file, in table order: what
/// `Assembly.GetManifestResourceNames` lists.
pub fn manifest_names(assembly: &Assembly) -> Vec<String> {
    let t = &assembly.md.tables;
    // A resource of another file or assembly has a non-zero implementation.
    (1..=t.rows[MANIFEST_RESOURCE])
        .filter(|&row| t.get(MANIFEST_RESOURCE, row, 3) == 0)
        .map(|row| assembly.md.heaps.string(t.get(MANIFEST_RESOURCE, row, 2)).to_owned())
        .collect()
}

/// The bytes of the manifest resource `name` of `assembly`, read from its file's bytes `data`.
pub fn resource_in(data: &[u8], assembly: &Assembly, name: &str) -> Option<Vec<u8>> {
    let t = &assembly.md.tables;
    let (base, _) = assembly.cli.resources;
    if base == 0 {
        return None;
    }
    let row = (1..=t.rows[MANIFEST_RESOURCE]).find(|&row| {
        assembly.md.heaps.string(t.get(MANIFEST_RESOURCE, row, 2)) == name && t.get(MANIFEST_RESOURCE, row, 3) == 0
    })?;
    let rva = base.checked_add(t.get(MANIFEST_RESOURCE, row, 0))?;
    let size = u32::from_le_bytes(assembly.layout.bytes(data, (rva, 4))?.try_into().ok()?);
    assembly.layout.bytes(data, (rva.checked_add(4)?, size)).map(<[u8]>::to_vec)
}

/// The method part of `Owner::Method` when the owner is one of `owners`.
fn member<'n>(name: &'n str, owners: &[&str]) -> Option<&'n str> {
    let (owner, method) = name.rsplit_once("::")?;
    owners.contains(&owner).then_some(method)
}

const STREAMS: [&str; 4] =
    ["System.IO.Stream", "System.IO.MemoryStream", "System.IO.UnmanagedMemoryStream", "System.IO.FileStream"];
const DICTIONARY: &str = "System.Collections.Generic.Dictionary<int, int>";

impl Machine<'_, '_> {
    /// A call on the library objects above; `None` for one it does not model.
    pub(super) fn object_call(&mut self, name: &str, args: &[Value]) -> Option<Value> {
        // A run-time pass (a module initializer, a protector's runtime) asks the host what a
        // resolver run asks: the platform, the assembly's name, its modules.
        if (self.resolving.is_some() || self.free)
            && let Some(outcome) = self.resolve_call(name, args)
        {
            return match outcome {
                super::resolve::Handled::Value(value) => Some(value),
                super::resolve::Handled::Loaded => None,
            };
        }
        if let Some(result) = self.image_call(name, args) {
            return Some(result);
        }
        if let Some(result) = self.crypto_call(name, args) {
            return Some(result);
        }
        if let Some(method) = member(name, &STREAMS) {
            return self.stream_call(method, args);
        }
        if let Some(method) = member(name, &["System.IO.BinaryReader"]) {
            return self.reader_call(method, args);
        }
        if let Some(method) = member(name, &[DICTIONARY]) {
            return self.dictionary_call(method, args);
        }
        if let Some(result) = self.clr_call(name, args) {
            return Some(result);
        }
        Some(match (name, args) {
            // `System.Object` reads as `object`; its constructor does nothing.
            ("object::.ctor", []) => Value::Opaque,
            ("object::.ctor", [_])
            | ("System.Threading.Monitor::Enter" | "System.Threading.Monitor::Exit", [_] | [_, _]) => Value::Null,
            ("System.Type::GetTypeFromHandle", [Value::Handle(token)]) => Value::Type(*token),
            ("System.Type::get_Assembly" | "System.Reflection.MemberInfo::get_Assembly", [Value::Type(_)]) => {
                Value::Assembly
            }
            ("System.Type::get_Module" | "System.Reflection.MemberInfo::get_Module", [Value::Type(_)]) => Value::Module,
            ("System.Reflection.Assembly::GetManifestResourceStream", [Value::Assembly, Value::Str(resource)]) => {
                let bytes = manifest_resource(self.analysis.image, self.analysis.assembly, resource)?;
                self.stream(bytes)?
            }
            _ => return super::host::framework_call(name, args),
        })
    }

    /// A new stream over `bytes`, counted against the allocation budget.
    fn stream(&mut self, bytes: Vec<u8>) -> Option<Value> {
        self.allocate(bytes.len())?;
        self.streams.push(Stream { bytes, position: 0 });
        Some(Value::Stream(self.streams.len() - 1))
    }

    fn stream_call(&mut self, method: &str, args: &[Value]) -> Option<Value> {
        if let (".ctor", [] | [Value::Int(_)]) = (method, args) {
            // An empty stream, or one with a capacity.
            return self.stream(Vec::new());
        }
        if let (".ctor", [Value::Array(index)]) = (method, args) {
            let array = self.arrays.get(*index)?;
            if array.kind != Elem::U1 {
                return None;
            }
            let bytes: Vec<u8> =
                array.items.iter().map(|item| Some(item.int()?.wide() as u8)).collect::<Option<_>>()?;
            return self.stream(bytes);
        }
        let [Value::Stream(index), rest @ ..] = args else { return None };
        let stream = self.streams.get_mut(*index)?;
        Some(match (method, rest) {
            ("get_Length", []) => Value::Int(Const::I64(stream.bytes.len() as i64)),
            ("get_Position", []) => Value::Int(Const::I64(stream.position as i64)),
            ("set_Position" | "Seek", [position, ..]) => {
                stream.position = position.index()?;
                Value::Null
            }
            ("Close" | "Dispose" | "Flush", []) => Value::Null,
            ("Write", [bytes, start, count]) => {
                let bytes = self.bytes_of(bytes, Some((start.index()?, count.index()?)))?;
                let stream = self.streams.get_mut(*index)?;
                let end = stream.position + bytes.len();
                if stream.bytes.len() < end {
                    stream.bytes.resize(end, 0);
                }
                stream.bytes[stream.position..end].copy_from_slice(&bytes);
                stream.position = end;
                Value::Null
            }
            ("WriteByte", [byte]) => {
                let byte = byte.int()?.wide() as u8;
                let stream = self.streams.get_mut(*index)?;
                if stream.position < stream.bytes.len() {
                    stream.bytes[stream.position] = byte;
                } else {
                    stream.bytes.push(byte);
                }
                stream.position += 1;
                Value::Null
            }
            ("Read", [Value::Array(array), start, count]) => {
                let (start, count) = (start.index()?, count.index()?);
                let stream = self.streams.get(*index)?;
                let count = count.min(stream.bytes.len().saturating_sub(stream.position));
                let bytes = self.take(*index, count)?;
                let items = &mut self.arrays.get_mut(*array)?.items;
                for (at, byte) in bytes.iter().enumerate() {
                    *items.get_mut(start + at)? = Value::Int(Const::I32(i32::from(*byte)));
                }
                Value::Int(Const::I32(i32::try_from(count).ok()?))
            }
            ("ToArray" | "GetBuffer", []) => {
                let bytes = stream.bytes.clone();
                return self.byte_array(&bytes);
            }
            ("ReadByte", []) => {
                let byte = stream.bytes.get(stream.position).map_or(-1, |&b| i32::from(b));
                stream.position += 1;
                Value::Int(Const::I32(byte))
            }
            _ => return None,
        })
    }

    /// Take `count` bytes from the stream `index`; `None` past its end.
    fn take(&mut self, index: usize, count: usize) -> Option<Vec<u8>> {
        let stream = self.streams.get_mut(index)?;
        let end = stream.position.checked_add(count)?;
        let bytes = stream.bytes.get(stream.position..end)?.to_vec();
        stream.position = end;
        Some(bytes)
    }

    fn reader_call(&mut self, method: &str, args: &[Value]) -> Option<Value> {
        let little = |bytes: Vec<u8>| {
            let mut wide = [0_u8; 8];
            wide[..bytes.len()].copy_from_slice(&bytes);
            i64::from_le_bytes(wide)
        };
        Some(match (method, args) {
            (".ctor", [Value::Stream(index)] | [Value::Stream(index), _]) => Value::Reader(*index),
            ("get_BaseStream", [Value::Reader(index)]) => Value::Stream(*index),
            ("Close" | "Dispose", [Value::Reader(_)]) => Value::Null,
            ("Read", [Value::Reader(index), buffer @ Value::Array(_), start, count]) => {
                let args = [Value::Stream(*index), buffer.clone(), start.clone(), count.clone()];
                return self.stream_call("Read", &args);
            }
            ("ReadByte", [Value::Reader(index)]) => Value::Int(Const::I32(i32::from(*self.take(*index, 1)?.first()?))),
            ("ReadInt16", [Value::Reader(index)]) => {
                Value::Int(Const::I32(i32::from(little(self.take(*index, 2)?) as i16)))
            }
            ("ReadUInt16", [Value::Reader(index)]) => {
                Value::Int(Const::I32(i32::from(little(self.take(*index, 2)?) as u16)))
            }
            ("ReadInt32" | "ReadUInt32", [Value::Reader(index)]) => {
                Value::Int(Const::I32(little(self.take(*index, 4)?) as i32))
            }
            ("ReadInt64" | "ReadUInt64", [Value::Reader(index)]) => {
                Value::Int(Const::I64(little(self.take(*index, 8)?)))
            }
            ("ReadBytes", [Value::Reader(index), count]) => {
                let stream = self.streams.get(*index)?;
                // Like the CLR, a read past the end returns the bytes that are left.
                let count = count.index()?.min(stream.bytes.len().saturating_sub(stream.position));
                let bytes = self.take(*index, count)?;
                self.allocate(bytes.len())?;
                let items = bytes.iter().map(|&b| Value::Int(Const::I32(i32::from(b)))).collect();
                self.arrays.push(Array { kind: Elem::U1, items });
                Value::Array(self.arrays.len() - 1)
            }
            _ => return None,
        })
    }

    fn dictionary_call(&mut self, method: &str, args: &[Value]) -> Option<Value> {
        if method == ".ctor" && matches!(args, [] | [Value::Int(_)]) {
            self.dictionaries.push(Vec::new());
            return Some(Value::Dictionary(self.dictionaries.len() - 1));
        }
        let [Value::Dictionary(index), rest @ ..] = args else { return None };
        let key = |value: &Value| match value.int()? {
            Const::I32(key) => Some(key),
            Const::I64(_) => None,
        };
        if method == "Add" || method == "set_Item" {
            let [k, v] = rest else { return None };
            let (k, v) = (key(k)?, key(v)?);
            self.allocate(2)?;
            let entries = self.dictionaries.get_mut(*index)?;
            match entries.iter_mut().find(|(known, _)| *known == k) {
                // `Add` of a key already there throws.
                Some(_) if method == "Add" => return None,
                Some(entry) => entry.1 = v,
                None => entries.push((k, v)),
            }
            return Some(Value::Null);
        }
        let entries = self.dictionaries.get(*index)?;
        let find = |k: &Value| key(k).and_then(|k| entries.iter().find(|(known, _)| *known == k).map(|e| e.1));
        Some(match (method, rest) {
            ("get_Count", []) => Value::Int(Const::I32(i32::try_from(entries.len()).ok()?)),
            ("get_Item", [k]) => Value::Int(Const::I32(find(k)?)),
            ("ContainsKey", [k]) => Value::Int(Const::I32(i32::from(find(k).is_some()))),
            _ => return None,
        })
    }

    /// `Dictionary<int, int>.TryGetValue(key, out value)`: whether the key is there, and the
    /// value the `out` local receives.
    pub(super) fn try_get_value(&self, args: &[Value]) -> Option<(Value, usize, Value)> {
        let [Value::Dictionary(index), Value::Int(Const::I32(key)), Value::Local(local)] = args else { return None };
        let found = self.dictionaries.get(*index)?.iter().find(|(known, _)| known == key).map(|entry| entry.1);
        Some((Value::Int(Const::I32(i32::from(found.is_some()))), *local, Value::Int(Const::I32(found.unwrap_or(0)))))
    }
}
