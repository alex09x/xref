/*
 * XRef — base class library helpers an obfuscator's runtime calls, modelled inside the IL
 * evaluator
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The arithmetic, byte and array helpers a decryptor or a virtual machine calls: `Math`,
//! `BitConverter`, `Array.Copy`, `Buffer.BlockCopy`, `Encoding.GetBytes`, string comparison and
//! `Activator.CreateInstance`, computed over the evaluator's values.

// Byte reads keep their IL widths: the casts keep them.
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap)]

use super::eval::Machine;
use super::fold::Const;
use super::runtime::Value;

const fn int(value: i32) -> Value {
    Value::Int(Const::I32(value))
}

impl Machine<'_, '_> {
    /// A base class library call; `None` for one it does not model.
    pub(super) fn bcl_call(&mut self, name: &str, args: &[Value]) -> Option<Value> {
        let (owner, member) = name.rsplit_once("::")?;
        match owner {
            "System.Math" => math(member, args),
            // An enum value is its underlying integer.
            "System.Enum" => match (member, args) {
                ("ToObject", [ty, value @ Value::Int(_)]) if self.enum_type(&self.type_text(ty)?) => {
                    Some(value.clone())
                }
                ("GetUnderlyingType", [ty]) if self.enum_type(&self.type_text(ty)?) => {
                    // Library enums are `int`; one of the assembly's is its `value__` field's type.
                    let name = self.type_text(ty)?;
                    let assembly = self.analysis.assembly;
                    let underlying = assembly
                        .types
                        .iter()
                        .find(|candidate| assembly.def_name(candidate) == name)
                        .and_then(|def| {
                            def.fields.clone().find_map(|field| {
                                let field = assembly.fields.get(field as usize - 1)?;
                                (field.name == "value__").then(|| assembly.field_type(field))
                            })
                        })
                        .unwrap_or_else(|| "int".to_owned());
                    Some(Value::Named(underlying))
                }
                _ => None,
            },
            "System.BitConverter" => self.bit_converter(member, args),
            "System.Array" | "System.Buffer" => self.array_call(member, args),
            "System.Text.Encoding" => self.encode(member, args),
            "string" => self.string_call(member, args),
            "System.Activator" => match (member, args) {
                ("CreateInstance", [ty @ Value::Named(_)]) => {
                    // A primitive's default, or a zeroed struct of the assembly.
                    let name = self.type_text(ty)?;
                    match name.as_str() {
                        "long" | "ulong" => Some(Value::Int(Const::I64(0))),
                        "double" | "float" => Some(Value::Float(0)),
                        "int" | "uint" | "short" | "ushort" | "byte" | "sbyte" | "bool" | "char" => Some(int(0)),
                        _ => {
                            let row = self.struct_named(&name)?;
                            self.new_struct(row)
                        }
                    }
                }
                ("CreateInstance", [Value::Type(token)]) => {
                    let row = self.analysis.assembly.type_def(token & 0x00ff_ffff).map(|ty| ty.methods.clone())?;
                    // The parameterless constructor of one of the assembly's own types.
                    let constructor = row.into_iter().find_map(|method| {
                        let def = self.analysis.assembly.methods.get(method as usize - 1)?;
                        (def.name == ".ctor" && self.analysis.assembly.method_sig(def.token)?.params.is_empty())
                            .then_some(def.token)
                    })?;
                    self.invoke_reflected(constructor, None, &Value::Null)
                }
                _ => None,
            },
            _ => None,
        }
    }

    fn bit_converter(&mut self, member: &str, args: &[Value]) -> Option<Value> {
        let read = |machine: &Self, array: &Value, start: &Value, width: usize| -> Option<i64> {
            let bytes = machine.bytes_of(array, Some((start.index()?, width)))?;
            let mut wide = [0_u8; 8];
            wide[..width].copy_from_slice(&bytes);
            Some(i64::from_le_bytes(wide))
        };
        Some(match (member, args) {
            ("ToInt32", [array, start]) => int(read(self, array, start, 4)? as i32),
            ("ToUInt32", [array, start]) => int(read(self, array, start, 4)? as u32 as i32),
            ("ToInt16", [array, start]) => int(i32::from(read(self, array, start, 2)? as i16)),
            ("ToUInt16", [array, start]) => int(i32::from(read(self, array, start, 2)? as u16)),
            ("ToInt64" | "ToUInt64", [array, start]) => Value::Int(Const::I64(read(self, array, start, 8)?)),
            ("GetBytes", [Value::Int(Const::I32(value))]) => self.byte_array(&value.to_le_bytes())?,
            ("GetBytes", [Value::Int(Const::I64(value))]) => self.byte_array(&value.to_le_bytes())?,
            _ => return None,
        })
    }

    /// `Array.Copy`, `Array.Clear`, `Array.Reverse` and `Buffer.BlockCopy` over arrays of the
    /// same kind (byte arrays for `BlockCopy`).
    fn array_call(&mut self, member: &str, args: &[Value]) -> Option<Value> {
        match (member, args) {
            ("Copy" | "BlockCopy", [Value::Array(from), start, Value::Array(to), at, count]) => {
                let (start, at, count) = (start.index()?, at.index()?, count.index()?);
                let items = self.arrays.get(*from)?.items.get(start..start.checked_add(count)?)?.to_vec();
                let target = self.arrays.get_mut(*to)?;
                let kind = target.kind;
                for (offset, item) in items.into_iter().enumerate() {
                    *target.items.get_mut(at + offset)? = kind.store(item)?;
                }
                Some(Value::Null)
            }
            ("Copy", [from @ Value::Array(_), to @ Value::Array(_), count]) => {
                let zero = int(0);
                self.array_call("Copy", &[from.clone(), zero.clone(), to.clone(), zero, count.clone()])
            }
            ("Clear", [Value::Array(array), start, count]) => {
                let (start, count) = (start.index()?, count.index()?);
                let target = self.arrays.get_mut(*array)?;
                let zero = target.kind.zero();
                for item in target.items.get_mut(start..start.checked_add(count)?)? {
                    *item = zero.clone();
                }
                Some(Value::Null)
            }
            ("CreateInstance", [ty @ (Value::Type(_) | Value::Named(_)), count]) => {
                let kind = super::runtime::Elem::of(&self.type_text(ty)?);
                let count = count.index()?;
                self.allocate(count)?;
                self.arrays.push(super::runtime::Array { kind, items: vec![kind.zero(); count] });
                Some(Value::Array(self.arrays.len() - 1))
            }
            ("SetValue", [Value::Array(array), value, index]) => {
                let target = self.arrays.get_mut(*array)?;
                let value = target.kind.store(value.clone())?;
                *target.items.get_mut(index.index()?)? = value;
                Some(Value::Null)
            }
            ("GetValue", [Value::Array(array), index]) => self.arrays.get(*array)?.items.get(index.index()?).cloned(),
            ("get_Length" | "GetLength", [Value::Array(array), ..]) => {
                Some(int(i32::try_from(self.arrays.get(*array)?.items.len()).ok()?))
            }
            ("Reverse", [Value::Array(array)]) => {
                self.arrays.get_mut(*array)?.items.reverse();
                Some(Value::Null)
            }
            _ => None,
        }
    }

    fn encode(&mut self, member: &str, args: &[Value]) -> Option<Value> {
        let ("GetBytes", [Value::Encoding(kind), Value::Str(text)]) = (member, args) else { return None };
        let bytes: Vec<u8> = match kind {
            8 => text.as_bytes().to_vec(),
            16 => text.encode_utf16().flat_map(u16::to_le_bytes).collect(),
            _ => text.chars().map(|c| if c.is_ascii() { c as u8 } else { b'?' }).collect(),
        };
        self.byte_array(&bytes)
    }

    fn string_call(&mut self, member: &str, args: &[Value]) -> Option<Value> {
        let text = |value: &Value| match value {
            Value::Str(text) => Some(Some(text.clone())),
            Value::Null => Some(None),
            _ => None,
        };
        Some(match (member, args) {
            ("op_Equality" | "Equals", [left, right]) => int(i32::from(text(left)? == text(right)?)),
            ("op_Inequality", [left, right]) => int(i32::from(text(left)? != text(right)?)),
            ("IsNullOrEmpty", [value]) => int(i32::from(text(value)?.is_none_or(|t| t.is_empty()))),
            ("Substring", [Value::Str(text), start, rest @ ..]) => {
                let units: Vec<u16> = text.encode_utf16().collect();
                let start = start.index()?;
                let end = match rest {
                    [count] => start.checked_add(count.index()?)?,
                    _ => units.len(),
                };
                self.allocate(end.saturating_sub(start))?;
                Value::Str(String::from_utf16_lossy(units.get(start..end)?))
            }
            ("Intern" | "IsInterned" | "ToString", [value @ Value::Str(_)]) => value.clone(),
            // What a resolver does with an assembly name before it looks it up (#412).
            ("Trim", [Value::Str(text)]) => Value::Str(text.trim().to_owned()),
            ("ToUpper" | "ToUpperInvariant", [Value::Str(text), ..]) => Value::Str(text.to_uppercase()),
            ("ToLower" | "ToLowerInvariant", [Value::Str(text), ..]) => Value::Str(text.to_lowercase()),
            ("get_Length", [Value::Str(text)]) => int(i32::try_from(text.encode_utf16().count()).ok()?),
            ("get_Chars", [Value::Str(text), index]) => {
                int(i32::from(*text.encode_utf16().collect::<Vec<u16>>().get(index.index()?)?))
            }
            ("StartsWith", [Value::Str(text), Value::Str(prefix), ..]) => {
                int(i32::from(text.starts_with(prefix.as_str())))
            }
            ("EndsWith", [Value::Str(text), Value::Str(suffix), ..]) => int(i32::from(text.ends_with(suffix.as_str()))),
            ("Contains", [Value::Str(text), Value::Str(part)]) => int(i32::from(text.contains(part.as_str()))),
            ("IndexOf", [Value::Str(text), Value::Str(part), ..]) => int(utf16_index(text, part)),
            ("IndexOf" | "Contains", [Value::Str(text), Value::Int(unit), ..]) => {
                let at = text.encode_utf16().position(|known| i64::from(known) == unit.wide());
                let at = at.map_or(Some(-1), |at| i32::try_from(at).ok())?;
                if member == "Contains" { int(i32::from(at >= 0)) } else { int(at) }
            }
            ("Replace", [Value::Str(text), Value::Str(from), Value::Str(to)]) if !from.is_empty() => {
                let replaced = text.replace(from.as_str(), to);
                self.allocate(replaced.len())?;
                Value::Str(replaced)
            }
            ("Concat", parts) if !parts.is_empty() && parts.len() <= 4 => {
                let mut joined = String::new();
                for part in parts {
                    joined.push_str(&text(part)?.unwrap_or_default());
                }
                self.allocate(joined.len())?;
                Value::Str(joined)
            }
            _ => return None,
        })
    }
}

/// Where `part` starts in `text`, in UTF-16 units as .NET counts them; -1 when it does not occur.
fn utf16_index(text: &str, part: &str) -> i32 {
    text.find(part).and_then(|at| i32::try_from(text[..at].encode_utf16().count()).ok()).unwrap_or(-1)
}

/// `Math.Min`, `Math.Max` and `Math.Abs` over integers of one width.
fn math(member: &str, args: &[Value]) -> Option<Value> {
    let pair = |left: &Value, right: &Value| -> Option<(Const, Const)> {
        let (left, right) = (left.int()?, right.int()?);
        (matches!(left, Const::I32(_)) == matches!(right, Const::I32(_))).then_some((left, right))
    };
    Some(Value::Int(match (member, args) {
        ("Min", [left, right]) => {
            let (left, right) = pair(left, right)?;
            if left.wide() <= right.wide() { left } else { right }
        }
        ("Max", [left, right]) => {
            let (left, right) = pair(left, right)?;
            if left.wide() >= right.wide() { left } else { right }
        }
        ("Abs", [Value::Int(Const::I32(value))]) => Const::I32(value.checked_abs()?),
        ("Abs", [Value::Int(Const::I64(value))]) => Const::I64(value.checked_abs()?),
        _ => return None,
    }))
}
