/*
 * XRef — the cryptography and file reads an obfuscator's runtime makes, modelled inside the IL
 * evaluator
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A commercial obfuscator's runtime checks the assembly before it decrypts anything: it opens
//! its own file through `Assembly.Location`, hashes the PE sections with SHA-1 and verifies an
//! RSA signature over them, whose public key it first decrypts with AES. The evaluator answers
//! those calls over the image xref read: the file is the image, AES and SHA-1 compute, and the
//! signature check passes, as it does for the unmodified file xref was given.

// Byte values are kept in their IL width: the casts keep them.
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]

use super::cipher;
use super::eval::Machine;
use super::fold::Const;
use super::runtime::{Array, Elem, Value};

/// The path `Assembly.Location` returns: the file the evaluator reads is the image itself.
pub const LOCATION: &str = "xref:image";

/// A cryptography object of the library.
#[derive(Clone, Debug)]
pub enum Crypto {
    Rsa,
    /// SHA-1, or MD5 when `md5` is set.
    Hash {
        data: Vec<u8>,
        digest: Option<Vec<u8>>,
        md5: bool,
    },
    /// A `SymmetricAlgorithm`, or a decrypting transform made from one.
    Cipher {
        key: Vec<u8>,
        iv: Vec<u8>,
        mode: i64,
        padding: i64,
    },
    /// A `CryptoStream` over the stream `inner`, writing (decrypting into it) or reading.
    Stream {
        inner: usize,
        transform: usize,
        write: bool,
        pending: Vec<u8>,
        done: bool,
    },
}

/// The member part of `Owner::Member` when the owner is under `System.Security.Cryptography`.
fn crypto_member(name: &str) -> Option<(&str, &str)> {
    let (owner, member) = name.rsplit_once("::")?;
    owner.strip_prefix("System.Security.Cryptography.").map(|owner| (owner, member))
}

impl Machine<'_, '_> {
    /// The library type name of the cryptography object `index`, as `GetType()` gives it.
    pub(super) fn crypto_type(&self, index: usize) -> Option<&'static str> {
        Some(match self.crypto.get(index)? {
            Crypto::Rsa => "System.Security.Cryptography.RSACryptoServiceProvider",
            Crypto::Hash { md5: true, .. } => "System.Security.Cryptography.MD5CryptoServiceProvider",
            Crypto::Hash { .. } => "System.Security.Cryptography.SHA1CryptoServiceProvider",
            Crypto::Cipher { .. } => "System.Security.Cryptography.AesCryptoServiceProvider",
            Crypto::Stream { .. } => "System.Security.Cryptography.CryptoStream",
        })
    }

    fn crypto_value(&mut self, object: Crypto) -> Value {
        self.crypto.push(object);
        Value::Crypto(self.crypto.len() - 1)
    }

    /// The bytes of the byte array `value` (`count` from `start`, or all of it).
    pub(super) fn bytes_of(&self, value: &Value, range: Option<(usize, usize)>) -> Option<Vec<u8>> {
        let Value::Array(index) = value else { return None };
        let items = &self.arrays.get(*index)?.items;
        let items = match range {
            Some((start, count)) => items.get(start..start.checked_add(count)?)?,
            None => items,
        };
        items.iter().map(|item| Some(item.int()?.wide() as u8)).collect()
    }

    /// A new byte array holding `bytes`.
    pub(super) fn byte_array(&mut self, bytes: &[u8]) -> Option<Value> {
        self.allocate(bytes.len())?;
        let items = bytes.iter().map(|&b| Value::Int(Const::I32(i32::from(b)))).collect();
        self.arrays.push(Array { kind: Elem::U1, items });
        Some(Value::Array(self.arrays.len() - 1))
    }

    /// A call on the cryptography and file types; `None` for one it does not model.
    #[allow(clippy::too_many_lines)] // One arm per library member.
    pub(super) fn crypto_call(&mut self, name: &str, args: &[Value]) -> Option<Value> {
        match (name, args) {
            ("System.Reflection.Assembly::get_Location", [Value::Assembly]) => {
                return Some(Value::Str(LOCATION.to_owned()));
            }
            ("System.IO.File::Exists", [Value::Str(path)]) => {
                return Some(Value::Int(Const::I32(i32::from(path == LOCATION))));
            }
            ("System.IO.FileStream::.ctor", [Value::Str(path), ..]) if path == LOCATION => {
                let bytes = self.analysis.image.data.clone();
                return self.new_stream(bytes);
            }
            ("System.IO.File::ReadAllBytes", [Value::Str(path)]) if path == LOCATION => {
                let bytes = self.analysis.image.data.clone();
                return self.byte_array(&bytes);
            }
            _ => {}
        }
        // A cryptography type's member, or a `Stream` member called on a `CryptoStream`.
        let (owner, member) = match crypto_member(name) {
            Some(found) => found,
            None if matches!(args.first(), Some(Value::Crypto(_))) => ("", name.rsplit_once("::")?.1),
            None => return None,
        };
        let index = |value: &Value| if let Value::Crypto(index) = value { Some(*index) } else { None };
        Some(match (member, args) {
            ("set_UseMachineKeyStore", [_])
            | ("FromXmlString" | "ImportParameters" | "set_PersistKeyInCsp", [Value::Crypto(_), _])
            | ("Clear" | "Initialize", [Value::Crypto(_)]) => Value::Null,
            (".ctor", []) if owner.starts_with("RSA") => self.crypto_value(Crypto::Rsa),
            // The file is the one xref read, unmodified: its signature holds.
            ("VerifyHash" | "VerifyData", [Value::Crypto(_), ..]) => Value::Int(Const::I32(1)),
            ("MapNameToOID", [Value::Str(name)]) => Value::Str(
                match name.as_str() {
                    "SHA1" => "1.3.14.3.2.26",
                    "SHA256" => "2.16.840.1.101.3.4.2.1",
                    "MD5" => "1.2.840.113549.2.5",
                    _ => return None,
                }
                .to_owned(),
            ),
            // FIPS mode does not forbid MD5; a resolver hashes names with it.
            (".ctor" | "Create", []) if owner.starts_with("MD5") => {
                self.crypto_value(Crypto::Hash { data: Vec::new(), digest: None, md5: true })
            }
            ("get_AllowOnlyFipsAlgorithms", []) => Value::Int(Const::I32(0)),
            ("Create" | ".ctor", []) if owner.starts_with("SHA1") => {
                self.crypto_value(Crypto::Hash { data: Vec::new(), digest: None, md5: false })
            }
            ("Create", []) if matches!(owner, "Aes" | "Rijndael") => self.new_cipher(),
            (".ctor", []) if matches!(owner, "AesCryptoServiceProvider" | "AesManaged" | "RijndaelManaged") => {
                self.new_cipher()
            }
            ("TransformBlock", [hash, input, start, count, output, out_start]) => {
                let bytes = self.bytes_of(input, Some((start.index()?, count.index()?)))?;
                let Crypto::Hash { data, .. } = self.crypto.get_mut(index(hash)?)? else { return None };
                data.extend_from_slice(&bytes);
                if let Value::Array(out) = output {
                    let out_start = out_start.index()?;
                    let items = &mut self.arrays.get_mut(*out)?.items;
                    for (at, &byte) in bytes.iter().enumerate() {
                        *items.get_mut(out_start + at)? = Value::Int(Const::I32(i32::from(byte)));
                    }
                }
                count.clone()
            }
            ("TransformFinalBlock", [object, input, start, count]) => {
                let bytes = self.bytes_of(input, Some((start.index()?, count.index()?)))?;
                match self.crypto.get_mut(index(object)?)? {
                    Crypto::Hash { data, digest, md5 } => {
                        data.extend_from_slice(&bytes);
                        *digest = Some(if *md5 { cipher::md5(data).to_vec() } else { cipher::sha1(data).to_vec() });
                        self.byte_array(&bytes)?
                    }
                    Crypto::Cipher { key, iv, mode, padding } => {
                        let plain = cipher::decrypt(key, iv, *mode, *padding, &bytes)?;
                        self.byte_array(&plain)?
                    }
                    _ => return None,
                }
            }
            ("get_Hash", [hash]) => {
                let Crypto::Hash { digest: Some(digest), .. } = self.crypto.get(index(hash)?)? else { return None };
                let digest = digest.clone();
                self.byte_array(&digest)?
            }
            ("ComputeHash", [Value::Crypto(hash), input, rest @ ..]) => {
                let range = match rest {
                    [start, count] => Some((start.index()?, count.index()?)),
                    _ => None,
                };
                let bytes = self.bytes_of(input, range)?;
                match self.crypto.get(*hash)? {
                    Crypto::Hash { md5: true, .. } => self.byte_array(&cipher::md5(&bytes))?,
                    _ => self.byte_array(&cipher::sha1(&bytes))?,
                }
            }
            (setter @ ("set_Key" | "set_IV"), [object, bytes]) => {
                let bytes = self.bytes_of(bytes, None)?;
                let Crypto::Cipher { key, iv, .. } = self.crypto.get_mut(index(object)?)? else { return None };
                *if setter == "set_Key" { key } else { iv } = bytes;
                Value::Null
            }
            (setter @ ("set_Mode" | "set_Padding"), [object, value]) => {
                let value = value.int()?.wide();
                let Crypto::Cipher { mode, padding, .. } = self.crypto.get_mut(index(object)?)? else { return None };
                *if setter == "set_Mode" { mode } else { padding } = value;
                Value::Null
            }
            ("set_KeySize" | "set_BlockSize", [Value::Crypto(_), size]) => {
                // Rijndael with a block other than 128 bits is not AES.
                if member == "set_BlockSize" && size.int()?.wide() != 128 {
                    return None;
                }
                Value::Null
            }
            ("CreateDecryptor", [object, rest @ ..]) => {
                let Crypto::Cipher { key, iv, mode, padding } = self.crypto.get(index(object)?)?.clone() else {
                    return None;
                };
                let (key, iv) = match rest {
                    [key, iv] => (self.bytes_of(key, None)?, self.bytes_of(iv, None)?),
                    _ => (key, iv),
                };
                self.crypto_value(Crypto::Cipher { key, iv, mode, padding })
            }
            (".ctor", [Value::Stream(inner), Value::Crypto(transform), mode, ..]) if owner == "CryptoStream" => {
                let write = mode.int()?.wide() == 1;
                self.crypto_value(Crypto::Stream {
                    inner: *inner,
                    transform: *transform,
                    write,
                    pending: Vec::new(),
                    done: false,
                })
            }
            ("Write", [stream, input, start, count]) => {
                let bytes = self.bytes_of(input, Some((start.index()?, count.index()?)))?;
                let Crypto::Stream { pending, write: true, .. } = self.crypto.get_mut(index(stream)?)? else {
                    return None;
                };
                pending.extend_from_slice(&bytes);
                Value::Null
            }
            ("FlushFinalBlock" | "Close" | "Dispose", [stream]) => {
                self.finish_crypto_stream(index(stream)?)?;
                Value::Null
            }
            _ => return None,
        })
    }

    fn new_cipher(&mut self) -> Value {
        self.crypto_value(Crypto::Cipher { key: Vec::new(), iv: Vec::new(), mode: cipher::CBC, padding: cipher::PKCS7 })
    }

    fn new_stream(&mut self, bytes: Vec<u8>) -> Option<Value> {
        // The image's bytes are read already: only the stream itself counts.
        self.allocate(1)?;
        self.streams.push(super::objects::Stream { bytes, position: 0 });
        Some(Value::Stream(self.streams.len() - 1))
    }

    /// Decrypt what a writing `CryptoStream` holds into its stream, once.
    fn finish_crypto_stream(&mut self, index: usize) -> Option<()> {
        let Crypto::Stream { inner, transform, write, pending, done } = self.crypto.get(index)?.clone() else {
            return Some(());
        };
        if !write || done {
            return Some(());
        }
        let Crypto::Cipher { key, iv, mode, padding } = self.crypto.get(transform)?.clone() else { return None };
        let plain = cipher::decrypt(&key, &iv, mode, padding, &pending)?;
        let stream = self.streams.get_mut(inner)?;
        let end = stream.position + plain.len();
        if stream.bytes.len() < end {
            stream.bytes.resize(end, 0);
        }
        stream.bytes[stream.position..end].copy_from_slice(&plain);
        stream.position = end;
        if let Some(Crypto::Stream { done, .. }) = self.crypto.get_mut(index) {
            *done = true;
        }
        Some(())
    }
}
