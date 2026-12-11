/*
 * XRef — the library calls an AssemblyResolve handler makes, modelled inside the IL evaluator (#412)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A handler that loads an assembly from a resource names it from the requested name
//! (`ResolveEventArgs.Name`, `AssemblyName.Name`, `string.Split`), hashes it and turns the hash into
//! text (`Convert.ToBase64String`), opens the resource, wraps it in decrypting and inflating streams
//! and passes the bytes to `Assembly.Load`. The streams are read eagerly: a `CryptoStream` that
//! reads, a `DeflateStream` or `GZipStream` that decompresses and `Stream.CopyTo` take every byte
//! left in the stream under them, which may be a `Stream` subclass of the assembly whose `Read` the
//! evaluator runs. The bytes reaching `Assembly.Load` (or a temporary file) end the run.

// Byte values and counts are kept in their IL widths: the casts keep them.
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]

use super::cipher;
use super::crypto::Crypto;
use super::eval::Machine;
use super::fold::Const;
use super::objects::{Stream, manifest_resource};
use super::runtime::{Array, Elem, Value};

/// What one run of the handler reached.
#[derive(Default)]
pub struct Capture {
    /// The bytes passed to `Assembly.Load` or written to a file.
    pub loaded: Option<Vec<u8>>,
    /// The resource the handler opened, and whether the assembly holds it.
    pub resource: Option<(String, bool)>,
    /// The stream each `FileStream` the handler opened writes, by its path.
    pub files: std::collections::HashMap<String, usize>,
    /// The `ResourceResolve` handler that was asked for a resource and did not serve it.
    pub unserved: Option<String>,
}

/// A call the handler makes that this models.
pub enum Handled {
    /// The value it returns.
    Value(Value),
    /// The bytes reached `Assembly.Load`: the run ends.
    Loaded,
}

/// The bytes a `Stream.Read` of a stream subclass asks for at once.
const CHUNK: i32 = 4096;

const fn int(value: i32) -> Value {
    Value::Int(Const::I32(value))
}

impl Machine<'_, '_> {
    /// A call the handler makes: its value, or `Handled::Loaded` where the run ends; `None` for
    /// one this does not model.
    pub(super) fn resolve_call(&mut self, name: &str, args: &[Value]) -> Option<Handled> {
        if let Some(value) = self.container_call(name, args) {
            return Some(Handled::Value(value));
        }
        let result = match (name, args) {
            ("System.Reflection.Assembly::Load", [bytes @ Value::Array(_), ..])
            | ("System.IO.File::WriteAllBytes", [_, bytes @ Value::Array(_)]) => {
                let bytes = self.bytes_of(bytes, None);
                if let Some(capture) = self.resolving.as_mut() {
                    capture.loaded = bytes;
                }
                return Some(Handled::Loaded);
            }
            ("System.Reflection.Assembly::GetManifestResourceStream", [Value::Assembly, Value::Str(resource)]) => {
                // A miss raises `ResourceResolve`, whose handler runs first: what it opens is
                // recorded before this resource is.
                let bytes = manifest_resource(self.analysis.image, self.analysis.assembly, resource)
                    .or_else(|| self.serve(resource));
                if let Some(capture) = self.resolving.as_mut() {
                    capture.resource = Some((resource.clone(), bytes.is_some()));
                }
                match bytes {
                    Some(bytes) => self.stream_over(bytes)?,
                    None => Value::Null,
                }
            }
            (
                "System.ResolveEventArgs::get_Name"
                | "System.Reflection.AssemblyName::get_FullName"
                | "System.Reflection.AssemblyName::.ctor",
                [name @ Value::Str(_)],
            ) => name.clone(),
            ("System.Reflection.AssemblyName::get_Name", [Value::Str(full)]) => {
                Value::Str(full.split(',').next().unwrap_or_default().trim().to_owned())
            }
            ("System.ResolveEventArgs::get_RequestingAssembly", [_]) => Value::Null,
            ("System.Environment::get_Is64BitProcess" | "System.Environment::get_Is64BitOperatingSystem", []) => int(1),
            ("System.IntPtr::get_Size", []) => int(8),
            ("string::Split", [Value::Str(text), separators, ..]) => self.split(text, separators)?,
            ("System.Convert::ToBase64String", [bytes @ Value::Array(_)]) => {
                let text = base64(&self.bytes_of(bytes, None)?);
                self.allocate(text.len())?;
                Value::Str(text)
            }
            ("System.Security.Cryptography.CryptoStream::.ctor", [inner, Value::Crypto(transform), mode, ..])
                if mode.int()?.wide() == 0 =>
            {
                let Crypto::Cipher { key, iv, mode, padding } = self.crypto.get(*transform)?.clone() else {
                    return None;
                };
                let data = self.drain(inner)?;
                self.stream_over(cipher::decrypt(&key, &iv, mode, padding, &data)?)?
            }
            (
                "System.IO.Compression.DeflateStream::.ctor" | "System.IO.Compression.GZipStream::.ctor",
                [inner, mode, ..],
            ) if mode.int().is_some_and(|mode| mode.wide() == 0) => {
                let data = self.drain(inner)?;
                let data = if name.contains("GZip") { gzip_body(&data)? } else { &data[..] };
                let plain =
                    miniz_oxide::inflate::decompress_to_vec_with_limit(data, super::eval::INITIALIZER_ALLOCATION)
                        .ok()?;
                self.stream_over(plain)?
            }
            ("System.IO.Stream::CopyTo", [from, Value::Stream(to), ..]) => {
                let bytes = self.drain(from)?;
                let stream = self.streams.get_mut(*to)?;
                let end = stream.position + bytes.len();
                if stream.bytes.len() < end {
                    stream.bytes.resize(end, 0);
                }
                stream.bytes[stream.position..end].copy_from_slice(&bytes);
                stream.position = end;
                Value::Null
            }
            _ => return self.host_call(name, args),
        };
        Some(Handled::Value(result))
    }

    /// A new stream over `bytes`, counted against the allocation budget.
    pub(super) fn stream_over(&mut self, bytes: Vec<u8>) -> Option<Value> {
        self.allocate(bytes.len())?;
        self.streams.push(Stream { bytes, position: 0 });
        Some(Value::Stream(self.streams.len() - 1))
    }

    /// Every byte left in the stream `source`: a stream over bytes, or an object of the assembly
    /// whose `Read(byte[], int, int)` runs until it returns 0.
    pub(super) fn drain(&mut self, source: &Value) -> Option<Vec<u8>> {
        match source {
            Value::Stream(index) => {
                let stream = self.streams.get_mut(*index)?;
                let rest = stream.bytes.get(stream.position..)?.to_vec();
                stream.position = stream.bytes.len();
                Some(rest)
            }
            Value::Object(object) => {
                let read = self.read_method(self.object_type(*object)?)?;
                let buffer = self.byte_array(&[0; CHUNK as usize])?;
                let mut out = Vec::new();
                loop {
                    let args = vec![source.clone(), buffer.clone(), int(0), int(CHUNK)];
                    let count = self.invoke(read, args)?.index()?;
                    if count == 0 {
                        return Some(out);
                    }
                    self.allocate(count)?;
                    out.extend(self.bytes_of(&buffer, Some((0, count.min(CHUNK as usize))))?);
                }
            }
            _ => None,
        }
    }

    /// The `Read(byte[], int, int)` with a body of the `TypeDef` row `row` or its nearest base.
    fn read_method(&self, mut row: u32) -> Option<u32> {
        let assembly = self.analysis.assembly;
        for _ in 0..64 {
            let def = assembly.type_def(row)?;
            let found = def.methods.clone().find_map(|method| {
                let method = assembly.methods.get(method.checked_sub(1)? as usize)?;
                let sig = assembly.method_sig(method.token)?;
                (method.name == "Read" && method.body.is_some() && sig.has_this && sig.params.len() == 3)
                    .then_some(method.token)
            });
            if found.is_some() {
                return found;
            }
            if crate::dotnet::tables::table_of(def.extends) != crate::dotnet::tables::TYPE_DEF {
                return None;
            }
            row = crate::dotnet::tables::row_of(def.extends);
        }
        None
    }

    /// `string.Split` on the characters of `separators` (one, or an array of them).
    fn split(&mut self, text: &str, separators: &Value) -> Option<Value> {
        let units: Vec<u16> = match separators {
            Value::Int(unit) => vec![unit.wide() as u16],
            Value::Array(index) => self
                .arrays
                .get(*index)?
                .items
                .iter()
                .map(|item| Some(item.int()?.wide() as u16))
                .collect::<Option<_>>()?,
            _ => return None,
        };
        let parts: Vec<Value> = text
            .split(|c: char| u16::try_from(u32::from(c)).is_ok_and(|unit| units.contains(&unit)))
            .map(|part| Value::Str(part.to_owned()))
            .collect();
        self.allocate(text.len() + parts.len())?;
        self.arrays.push(Array { kind: Elem::Ref, items: parts });
        Some(Value::Array(self.arrays.len() - 1))
    }
}

/// `bytes` in standard Base64 with padding, as `Convert.ToBase64String` writes it.
pub fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let word = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for at in 0..4 {
            if at <= chunk.len() {
                text.push(char::from(ALPHABET[(word >> (18 - 6 * at)) as usize & 63]));
            } else {
                text.push('=');
            }
        }
    }
    text
}

/// The deflate data of a gzip member: past its header and its optional fields.
fn gzip_body(data: &[u8]) -> Option<&[u8]> {
    let (&[0x1f, 0x8b, 8, flags], _) = data.split_first_chunk::<4>()? else { return None };
    let mut at = 10;
    if flags & 4 != 0 {
        let extra = usize::from(u16::from_le_bytes([*data.get(at)?, *data.get(at + 1)?]));
        at += 2 + extra;
    }
    for bit in [8, 16] {
        if flags & bit != 0 {
            at += data.get(at..)?.iter().position(|&b| b == 0)? + 1;
        }
    }
    if flags & 2 != 0 {
        at += 2;
    }
    data.get(at..)
}

#[cfg(test)]
mod tests {
    use super::{base64, gzip_body};

    #[test]
    fn base64_pads_as_convert_does() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(&[0xfb, 0xff]), "+/8=");
    }

    #[test]
    fn a_gzip_header_with_a_name_is_skipped() {
        let mut data = vec![0x1f, 0x8b, 8, 8, 0, 0, 0, 0, 0, 3];
        data.extend_from_slice(b"a.dll\0");
        data.extend_from_slice(&[1, 2, 3]);
        assert_eq!(gzip_body(&data), Some(&[1_u8, 2, 3][..]));
    }
}
