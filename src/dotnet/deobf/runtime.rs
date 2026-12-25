/*
 * XRef — the values, arrays and library calls the IL evaluator models (#371)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A decryptor needs few library calls: `string.Concat`, `new string(char[])`, the string's
//! length and characters, `Encoding.UTF8`, `Unicode` and `ASCII` with `GetString`, and
//! `RuntimeHelpers.InitializeArray`, which fills an array from the bytes of a field's RVA. Each is
//! computed here from xref's own values; any other call stops the evaluation.

// Array elements are kept in their IL widths: the casts truncate on purpose.
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]

use super::eval::Machine;
use super::fold::Const;
use crate::dotnet::tables::{FIELD, row_of, table_of};

/// A value the evaluator holds.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Value {
    Int(Const),
    Null,
    Str(String),
    /// An array, by its index in the machine's heap.
    Array(usize),
    /// `Encoding.UTF8` (8), `Encoding.Unicode` (16) or `Encoding.ASCII` (7).
    Encoding(u8),
    /// A field handle from `ldtoken`.
    Handle(u32),
    /// An object the evaluator does not model, made by a static constructor.
    Opaque,
    /// An object of one of the assembly's own types, by its index in the machine's objects.
    Object(usize),
    /// A stream over bytes, by its index in the machine's streams.
    Stream(usize),
    /// A `BinaryReader` over the stream with that index.
    Reader(usize),
    /// A `Dictionary<int, int>`, by its index in the machine's dictionaries.
    Dictionary(usize),
    /// A `System.Type` of a type token.
    Type(u32),
    /// The running assembly, as `typeof(X).Assembly` returns it.
    Assembly,
    /// An assembly a `ResourceResolve` handler loaded, by its index in the machine's containers.
    Loaded(usize),
    /// The running module, as `typeof(X).Module` returns it.
    Module,
    /// The address of a local (`ldloca`), which an `out` argument writes.
    Local(usize),
    /// A floating-point value (`conv.r8`, `conv.r.un`), by its bits.
    Float(u64),
    /// A method by its token: a delegate to it, or a `MethodBase` reflection returns.
    Method(u32),
    /// A `List<T>`, by its index in the machine's lists.
    List(usize),
    /// A `System.Type` known by its C# name, as a signature gives it (`int`, `ref string`).
    Named(String),
    /// A `FieldInfo` of a field token.
    Field(u32),
    /// A `ParameterInfo`: the method's token and the parameter's position.
    Param(u32, usize),
    /// A delegate bound to a target object (null for a static method) and a method.
    Delegate(Box<Self>, u32),
    /// The address of an instance field (`ldflda`): the object and the field token.
    FieldAddr(usize, u32),
    /// The address of a static field (`ldsflda`).
    StaticAddr(u32),
    /// The address of an array element (`ldelema`).
    ElemAddr(usize, usize),
    /// A cryptography object, by its index in the machine's `crypto`.
    Crypto(usize),
    /// An enumerator over a list or an array, by its index in the machine's enumerators.
    Enumerator(usize),
    /// A boxed number with the C# name of the type `box` gave it, which `GetType` returns.
    Boxed(Box<Self>, String),
    /// `AppDomain.CurrentDomain`.
    Domain,
    /// A `Hashtable`, by its index in the machine's hashtables.
    Hashtable(usize),
    /// A `System.Version`, as its text.
    Version(String),
    /// An `OSPlatform`, by its upper-case name.
    Platform(String),
    /// A delegate over a native function pointer (#413).
    Native(super::native::Native),
    /// A library method reflection found by name (`GetMethod`), as `Type::Method` (#412).
    Library(String),
}

impl Value {
    pub fn int(&self) -> Option<Const> {
        match self {
            Self::Int(value) => Some(*value),
            Self::Boxed(inner, _) => inner.int(),
            _ => None,
        }
    }

    /// The value a box holds; any other value as it is.
    pub fn unboxed(self) -> Self {
        match self {
            Self::Boxed(inner, _) => *inner,
            other => other,
        }
    }

    /// The value as an index or a count.
    pub fn index(&self) -> Option<usize> {
        usize::try_from(self.int()?.wide()).ok()
    }
}

/// The kind of an array's elements, which sets the width each store keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Elem {
    I1,
    U1,
    I2,
    U2,
    I4,
    I8,
    Ref,
}

impl Elem {
    /// The element kind of an array of the C# type `ty`.
    pub fn of(ty: &str) -> Self {
        match ty {
            "byte" | "bool" => Self::U1,
            "sbyte" => Self::I1,
            "short" => Self::I2,
            "ushort" | "char" => Self::U2,
            "int" | "uint" => Self::I4,
            "long" | "ulong" => Self::I8,
            _ => Self::Ref,
        }
    }

    const fn size(self) -> usize {
        match self {
            Self::I1 | Self::U1 => 1,
            Self::I2 | Self::U2 => 2,
            Self::I4 => 4,
            Self::I8 | Self::Ref => 8,
        }
    }

    /// A new element's value.
    pub const fn zero(self) -> Value {
        match self {
            Self::I8 => Value::Int(Const::I64(0)),
            Self::Ref => Value::Null,
            _ => Value::Int(Const::I32(0)),
        }
    }

    /// `value` as an element of this kind keeps it; `None` for a value of the wrong kind.
    pub fn store(self, value: Value) -> Option<Value> {
        if matches!(self, Self::Ref) { Some(value) } else { value.int().map(|value| Value::Int(self.keep(value))) }
    }

    /// The integer `value` in the width of this kind.
    #[inline]
    pub const fn keep(self, value: Const) -> Const {
        let wide = value.wide();
        match self {
            Self::Ref => value,
            Self::I1 => Const::I32(wide as i8 as i32),
            Self::U1 => Const::I32(wide as u8 as i32),
            Self::I2 => Const::I32(wide as i16 as i32),
            Self::U2 => Const::I32(wide as u16 as i32),
            Self::I4 => Const::I32(wide as i32),
            Self::I8 => Const::I64(wide),
        }
    }

    /// Whether an element is one byte.
    pub const fn is_byte(self) -> bool {
        matches!(self, Self::I1 | Self::U1)
    }
}

/// An array on the machine's heap.
pub struct Array {
    pub kind: Elem,
    pub items: Vec<Value>,
}

impl Machine<'_, '_> {
    /// The elements of the array `value` as UTF-16 units or bytes.
    fn units(&self, value: &Value) -> Option<Vec<u16>> {
        let Value::Array(index) = value else { return None };
        self.arrays.get(*index)?.items.iter().map(|item| Some(item.int()?.wide() as u16)).collect()
    }

    /// A library call `name` (`Type::Method`) with `args` (the receiver first), null for a void
    /// one; `None` for a call it does not model.
    pub(super) fn library(&mut self, name: &str, args: &[Value]) -> Option<Value> {
        let name: std::borrow::Cow<str> = name
            .strip_prefix("System.String::")
            .map_or_else(|| name.into(), |member| format!("string::{member}").into());
        let text = |value: &Value| match value {
            Value::Str(text) => Some(text.clone()),
            Value::Null => Some(String::new()),
            _ => None,
        };
        let result = match (&*name, args) {
            ("string::Concat", [Value::Array(_)]) => {
                let Value::Array(index) = &args[0] else { return None };
                let items = self.arrays.get(*index)?.items.clone();
                items.iter().map(text).collect::<Option<String>>().map(Value::Str)?
            }
            ("string::Concat", _) => args.iter().map(text).collect::<Option<String>>().map(Value::Str)?,
            ("string::.ctor", [chars @ Value::Array(_)]) => self.string(&self.units(chars)?)?,
            ("string::.ctor", [chars @ Value::Array(_), start, count]) => {
                let units = self.units(chars)?;
                let (start, count) = (start.index()?, count.index()?);
                self.string(units.get(start..start.checked_add(count)?)?)?
            }
            ("string::.ctor", [Value::Int(unit), count]) => self.string(&vec![unit.wide() as u16; count.index()?])?,
            ("string::get_Length", [Value::Str(text)]) => {
                Value::Int(Const::I32(i32::try_from(text.encode_utf16().count()).ok()?))
            }
            ("string::get_Chars", [Value::Str(text), index]) => {
                Value::Int(Const::I32(i32::from(text.encode_utf16().nth(index.index()?)?)))
            }
            ("char::ToString" | "System.Convert::ToString", [Value::Int(unit)]) => {
                self.string(&[unit.wide() as u16])?
            }
            ("System.Convert::ToChar", [Value::Int(unit)]) => Value::Int(Const::I32(i32::from(unit.wide() as u16))),
            ("System.Text.Encoding::get_UTF8", []) => Value::Encoding(8),
            ("System.Text.Encoding::get_Unicode", []) => Value::Encoding(16),
            ("System.Text.Encoding::get_ASCII", []) => Value::Encoding(7),
            ("System.Text.Encoding::GetString", [Value::Encoding(kind), bytes]) => {
                self.decode(*kind, &self.units(bytes)?)?
            }
            ("System.Text.Encoding::GetString", [Value::Encoding(kind), bytes, start, count]) => {
                let bytes = self.units(bytes)?;
                let (start, count) = (start.index()?, count.index()?);
                self.decode(*kind, bytes.get(start..start.checked_add(count)?)?)?
            }
            ("System.Runtime.CompilerServices.RuntimeHelpers::InitializeArray", [Value::Array(index), handle]) => {
                self.initialize(*index, handle)?;
                Value::Null
            }
            _ => return self.object_call(&name, args),
        };
        Some(result)
    }

    /// A string of UTF-16 units, counted against the allocation budget.
    fn string(&mut self, units: &[u16]) -> Option<Value> {
        self.allocate(units.len())?;
        Some(Value::Str(String::from_utf16_lossy(units)))
    }

    /// The text `bytes` hold in an encoding.
    fn decode(&mut self, kind: u8, bytes: &[u16]) -> Option<Value> {
        let bytes: Vec<u8> = bytes.iter().map(|&b| b as u8).collect();
        self.allocate(bytes.len())?;
        Some(Value::Str(match kind {
            8 => String::from_utf8_lossy(&bytes).into_owned(),
            16 => {
                let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
                String::from_utf16_lossy(&units)
            }
            _ => bytes.iter().map(|&b| if b < 0x80 { char::from(b) } else { '?' }).collect(),
        }))
    }

    /// `RuntimeHelpers.InitializeArray`: the array's elements from the bytes at the field's RVA.
    fn initialize(&mut self, index: usize, handle: &Value) -> Option<()> {
        let Value::Handle(field) = handle else { return None };
        if table_of(*field) != FIELD {
            return None;
        }
        let assembly = self.analysis.assembly;
        let t = &assembly.md.tables;
        let rva = (1..=t.rows[FIELD_RVA]).find(|&row| t.get(FIELD_RVA, row, 1) == row_of(*field))?;
        let rva = t.get(FIELD_RVA, rva, 0);
        let array = self.arrays.get_mut(index)?;
        let size = array.kind.size();
        let length = u32::try_from(array.items.len().checked_mul(size)?).ok()?;
        let bytes = assembly.layout.bytes(&self.analysis.image.data, (rva, length))?;
        for (item, chunk) in array.items.iter_mut().zip(bytes.chunks_exact(size)) {
            let mut wide = [0_u8; 8];
            wide[..size].copy_from_slice(chunk);
            let raw = i64::from_le_bytes(wide);
            *item = array.kind.store(Value::Int(Const::I64(raw)))?;
        }
        Some(())
    }
}

/// The `FieldRVA` table: an RVA and a field row.
const FIELD_RVA: usize = 0x1d;
