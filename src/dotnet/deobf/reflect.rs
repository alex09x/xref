/*
 * XRef — reflection over the assembly's own metadata, modelled inside the IL evaluator
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! An obfuscator's virtual machine finds the method it runs, its parameters, and the fields and
//! types its bytecode names through `Module.ResolveMethod` and the rest of reflection. Here those
//! calls answer from the metadata xref has already read: a method is its token, a parameter its
//! method and position, and a type either a token or the C# name a signature gives it.

// Tokens arrive as `int` arguments: the casts read their bits.
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]

use super::eval::Machine;
use super::fold::Const;
use super::runtime::{Array, Elem, Value};
use crate::dotnet::tables::{FIELD, MEMBER_REF, METHOD_DEF, TYPE_DEF, TYPE_REF, TYPE_SPEC, row_of, table_of};

/// The C# names of the primitive value types.
const PRIMITIVES: [&str; 14] = [
    "bool", "char", "sbyte", "byte", "short", "ushort", "int", "uint", "long", "ulong", "float", "double", "nint",
    "nuint",
];

/// Enumerations of the base class library a runtime passes values of: xref does not read the
/// library's metadata, so they are named here.
const LIBRARY_ENUMS: [&str; 16] = [
    "System.Security.Cryptography.CipherMode",
    "System.Security.Cryptography.PaddingMode",
    "System.Security.Cryptography.CryptoStreamMode",
    "System.IO.FileMode",
    "System.IO.FileAccess",
    "System.IO.FileShare",
    "System.IO.SeekOrigin",
    "System.Reflection.BindingFlags",
    "System.Reflection.MethodAttributes",
    "System.Reflection.FieldAttributes",
    "System.Reflection.CallingConventions",
    "System.StringComparison",
    "System.TypeCode",
    "System.DateTimeKind",
    "System.Globalization.NumberStyles",
    "System.Text.NormalizationForm",
];

const fn truth(value: bool) -> Value {
    Value::Int(Const::I32(value as i32))
}

impl Machine<'_, '_> {
    /// The C# name of a type value.
    pub(super) fn type_text(&self, value: &Value) -> Option<String> {
        match value {
            Value::Type(token) => Some(self.analysis.assembly.type_name(*token)),
            Value::Named(name) => Some(name.clone()),
            _ => None,
        }
    }

    /// Whether the type named `name` is a value type: a primitive, or a type of this assembly
    /// that derives from `System.ValueType` or `System.Enum`.
    fn value_type(&self, name: &str) -> bool {
        if PRIMITIVES.contains(&name) || LIBRARY_ENUMS.contains(&name) {
            return true;
        }
        let assembly = self.analysis.assembly;
        assembly.types.iter().find(|ty| assembly.def_name(ty) == name).is_some_and(|ty| {
            ty.extends != 0 && matches!(assembly.type_name(ty.extends).as_str(), "System.ValueType" | "System.Enum")
        })
    }

    /// The assembly's own type named `name`.
    fn own_type(&self, name: &str) -> Option<&crate::dotnet::assembly::TypeDef> {
        let assembly = self.analysis.assembly;
        assembly.types.iter().find(|ty| assembly.def_name(ty) == name)
    }

    /// Whether the type named `name` derives from `System.Enum`.
    pub(super) fn enum_type(&self, name: &str) -> bool {
        if LIBRARY_ENUMS.contains(&name) {
            return true;
        }
        let assembly = self.analysis.assembly;
        self.own_type(name).is_some_and(|ty| ty.extends != 0 && assembly.type_name(ty.extends) == "System.Enum")
    }

    /// What `GetType()` returns for `value`.
    fn runtime_type(&self, value: &Value) -> Option<Value> {
        let named = |name: &str| Some(Value::Named(name.to_owned()));
        match value {
            Value::Object(object) => {
                let row = self.object_type(*object)?;
                Some(Value::Type((u32::try_from(TYPE_DEF).ok()? << 24) | row))
            }
            Value::Str(_) => named("string"),
            Value::Boxed(_, ty) => named(ty),
            Value::Int(super::fold::Const::I32(_)) => named("int"),
            Value::Int(super::fold::Const::I64(_)) => named("long"),
            Value::Float(_) => named("double"),
            Value::Array(index) => named(match self.arrays.get(*index)?.kind {
                Elem::I1 => "sbyte[]",
                Elem::U1 => "byte[]",
                Elem::I2 => "short[]",
                Elem::U2 => "ushort[]",
                Elem::I4 => "int[]",
                Elem::I8 => "long[]",
                Elem::Ref => "object[]",
            }),
            Value::Stream(_) => named("System.IO.MemoryStream"),
            Value::Crypto(index) => named(self.crypto_type(*index)?),
            Value::Assembly => named("System.Reflection.RuntimeAssembly"),
            Value::Module => named("System.Reflection.RuntimeModule"),
            Value::Reader(_) => named("System.IO.BinaryReader"),
            Value::List(_) => named("System.Collections.Generic.List<object>"),
            Value::Dictionary(_) => named("System.Collections.Generic.Dictionary<int, int>"),
            Value::Field(_) => named("System.Reflection.RtFieldInfo"),
            Value::Param(..) => named("System.Reflection.RuntimeParameterInfo"),
            Value::Handle(_) => named("System.RuntimeTypeHandle"),
            Value::Delegate(_, method) => self.declaring_type(*method),
            Value::Encoding(_) => named("System.Text.Encoding"),
            Value::Method(_) => named("System.Reflection.RuntimeMethodInfo"),
            Value::Type(_) | Value::Named(_) => named("System.RuntimeType"),
            _ => None,
        }
    }

    /// The `Type` a member is declared in.
    fn declaring_type(&self, token: u32) -> Option<Value> {
        let assembly = self.analysis.assembly;
        let owner = match table_of(token) {
            METHOD_DEF => assembly.method(token)?.owner,
            FIELD => assembly.fields.get(row_of(token).checked_sub(1)? as usize)?.owner,
            MEMBER_REF => {
                let own = self.own_member(token);
                if own != token {
                    return self.declaring_type(own);
                }
                let name = assembly.method_name(token);
                return Some(Value::Named(name.rsplit_once("::")?.0.to_owned()));
            }
            0x2b => return self.declaring_type(assembly.md.tables.coded(0x2b, row_of(token), 0)),
            _ => return None,
        };
        Some(Value::Type((u32::try_from(TYPE_DEF).ok()? << 24) | owner))
    }

    /// `Type.GetField(name, flags)` on one of the assembly's own types: the field the type
    /// declares, or one a base type declares that the type inherits, as a `FieldInfo`; null when
    /// none matches the flags. `None` for a library type, whose fields xref does not read.
    fn field_named(&self, ty: &Value, name: &str, flags: i64) -> Option<Value> {
        // `BindingFlags`: IgnoreCase 1, DeclaredOnly 2, Instance 4, Static 8, Public 16, NonPublic 32.
        let assembly = self.analysis.assembly;
        let text = self.type_text(ty)?;
        let mut row = assembly.types.iter().position(|def| assembly.def_name(def) == text)? as u32 + 1;
        for depth in 0..64 {
            let def = assembly.type_def(row)?;
            let found = def.fields.clone().find(|&field| {
                assembly.fields.get(field as usize - 1).is_some_and(|field| {
                    let is_static = field.flags & 0x10 != 0;
                    let public = field.flags & 0x7 == 6;
                    // Reflection asks for the name in the file, which a generated name may replace (#387).
                    let file_name = assembly.obfuscated_name(field.token).unwrap_or(&field.name);
                    let named = if flags & 1 != 0 { file_name.eq_ignore_ascii_case(name) } else { file_name == name };
                    let scope = if is_static { 8 } else { 4 };
                    let access = if public { 0x10 } else { 0x20 };
                    named
                        && flags & scope != 0
                        && flags & access != 0
                        // A base type's private and static fields are not the derived type's.
                        && (depth == 0 || (!is_static && field.flags & 0x7 != 1))
                })
            });
            if let Some(field) = found {
                return Some(Value::Field((u32::try_from(FIELD).ok()? << 24) | field));
            }
            if flags & 2 != 0 || table_of(def.extends) != TYPE_DEF {
                break;
            }
            row = row_of(def.extends);
        }
        Some(Value::Null)
    }

    /// An array of reference elements holding `items`.
    fn object_array(&mut self, items: Vec<Value>) -> Option<Value> {
        self.allocate(items.len())?;
        self.arrays.push(Array { kind: Elem::Ref, items });
        Some(Value::Array(self.arrays.len() - 1))
    }

    /// A reflection call; `None` for one it does not model.
    #[allow(clippy::too_many_lines)] // One arm per library member.
    pub(super) fn reflection_call(&mut self, name: &str, args: &[Value]) -> Option<Value> {
        let assembly = self.analysis.assembly;
        let (owner, member) = name.rsplit_once("::")?;
        let reflection = owner.starts_with("System.Reflection.") || owner == "System.Type";
        if !reflection && !matches!(owner, "System.Diagnostics.Debugger" | "System.Nullable" | "object") {
            return None;
        }
        Some(match (member, args) {
            ("GetTypeInfo", [ty @ (Value::Type(_) | Value::Named(_))]) => ty.clone(),
            ("get_Assembly", [Value::Type(_) | Value::Named(_)]) | ("GetName", [Value::Assembly]) => Value::Assembly,
            ("get_Module" | "get_ManifestModule", [Value::Type(_) | Value::Named(_) | Value::Assembly]) => {
                Value::Module
            }
            ("op_Equality" | "op_Inequality", [left, right]) => {
                let same = match (left, right) {
                    (Value::Null, Value::Null) => true,
                    (Value::Null, _) | (_, Value::Null) => false,
                    _ if owner == "System.Type" => self.type_text(left)? == self.type_text(right)?,
                    _ => left == right,
                };
                truth(same == (member == "op_Equality"))
            }
            // The run is the plain one: no debugger attached and none logging.
            ("get_IsAttached" | "IsLogging", []) => truth(false),
            ("ResolveMethod", [Value::Module, token, ..]) => {
                let token = token.int()?.wide() as u32;
                matches!(table_of(token), METHOD_DEF | MEMBER_REF | 0x2b).then_some(Value::Method(token))?
            }
            ("ResolveMember", [Value::Module, token, ..]) => {
                let token = token.int()?.wide() as u32;
                match table_of(token) {
                    METHOD_DEF | 0x2b => Value::Method(token),
                    FIELD => Value::Field(token),
                    TYPE_DEF | TYPE_REF | TYPE_SPEC => Value::Type(token),
                    MEMBER_REF
                        if assembly.md.heaps.blob(assembly.md.tables.get(MEMBER_REF, row_of(token), 2)).first()
                            == Some(&0x06) =>
                    {
                        Value::Field(token)
                    }
                    MEMBER_REF => Value::Method(token),
                    _ => return None,
                }
            }
            ("ResolveField", [Value::Module, token, ..]) => Value::Field(token.int()?.wide() as u32),
            ("ResolveType", [Value::Module, token, ..]) => {
                let token = token.int()?.wide() as u32;
                matches!(table_of(token), TYPE_DEF | TYPE_REF | TYPE_SPEC).then_some(Value::Type(token))?
            }
            ("ResolveString", [Value::Module, token]) => {
                Value::Str(assembly.md.heaps.user_string(row_of(token.int()?.wide() as u32))?)
            }
            ("GetParameters", [Value::Method(token)]) => {
                let count = assembly.method_sig(*token)?.params.len();
                self.object_array((0..count).map(|at| Value::Param(*token, at)).collect())?
            }
            ("get_ParameterType", [Value::Param(token, at)]) => {
                Value::Named(assembly.method_sig(*token)?.params.get(*at)?.clone())
            }
            ("get_Position", [Value::Param(_, at)]) => Value::Int(Const::I32(i32::try_from(*at).ok()?)),
            ("get_ReturnType", [Value::Method(token)]) => Value::Named(assembly.method_sig(*token)?.ret),
            ("get_IsStatic", [Value::Method(token)]) => truth(!assembly.method_sig(*token)?.has_this),
            // A library method's flags are in its own assembly: it is called the same either way.
            ("get_IsVirtual" | "get_IsAbstract", [Value::Method(token)]) => {
                let mask = if member == "get_IsVirtual" { 0x40 } else { 0x400 };
                truth(assembly.method(*token).is_some_and(|method| method.flags & mask != 0))
            }
            ("get_IsConstructor", [Value::Method(token)]) => {
                truth(assembly.method_name(*token).rsplit("::").next().is_some_and(|m| m == ".ctor" || m == ".cctor"))
            }
            ("get_IsGenericMethod" | "get_IsGenericMethodDefinition", [Value::Method(token)]) => {
                truth(assembly.method_sig(*token)?.generic_count > 0)
            }
            ("get_IsStatic", [Value::Field(token)]) => {
                let field = assembly.fields.get(row_of(*token).checked_sub(1)? as usize)?;
                truth(field.flags & 0x10 != 0)
            }
            ("get_FieldType", [Value::Field(token)]) => {
                Value::Named(assembly.field_type(assembly.fields.get(row_of(*token).checked_sub(1)? as usize)?))
            }
            ("get_DeclaringType", [Value::Method(token) | Value::Field(token)]) => self.declaring_type(*token)?,
            // `GetField(name)` looks for public fields, instance and static.
            ("GetField", [ty, Value::Str(name)]) => self.field_named(ty, name, 0x1c)?,
            ("GetField", [ty, Value::Str(name), flags]) => self.field_named(ty, name, flags.int()?.wide())?,
            ("Invoke", [Value::Method(method), target, args]) => {
                let method = *method;
                self.invoke_reflected(method, Some(target.clone()), &args.clone())?
            }
            ("Invoke", [Value::Method(method), args]) => {
                let method = *method;
                self.invoke_reflected(method, None, &args.clone())?
            }
            // A library method by name, as `typeof(Assembly).GetMethod("Load", ...)` finds it; its
            // models are by name, so the parameter types need not pick an overload.
            ("GetMethod", [ty, Value::Str(method), ..])
                if self.type_text(ty).is_some_and(|text| self.own_type(&text).is_none()) =>
            {
                Value::Library(format!("{}::{method}", self.type_text(ty)?))
            }
            ("Invoke", [Value::Library(method), target, args]) => {
                let mut call = match target {
                    Value::Null => Vec::new(),
                    target => vec![target.clone()],
                };
                match args {
                    Value::Array(index) => {
                        call.extend(self.arrays.get(*index)?.items.iter().cloned().map(Value::unboxed));
                    }
                    Value::Null => {}
                    _ => return None,
                }
                let method = method.clone();
                self.library(&method, &call)?
            }
            ("SetValue", [Value::Field(field), target, value]) => {
                let (field, target, value) = (*field, target.clone(), value.clone());
                self.set_field(field, &target, value)?;
                Value::Null
            }
            ("GetValue", [Value::Field(field), target]) => {
                let (field, target) = (*field, target.clone());
                self.get_field(field, &target)?
            }
            ("get_EntryPoint", [Value::Assembly]) => {
                let entry = assembly.cli.entry_point;
                if assembly.method(entry).is_some() { Value::Method(entry) } else { Value::Null }
            }
            ("get_Name", [Value::Assembly]) => Value::Str(assembly.name.clone()),
            ("get_Name", [Value::Method(token)]) => {
                Value::Str(assembly.method_name(*token).rsplit_once("::")?.1.to_owned())
            }
            ("get_IsByRef", [ty]) => truth(self.type_text(ty)?.starts_with("ref ")),
            ("GetElementType", [ty]) => {
                let text = self.type_text(ty)?;
                let element = text.strip_prefix("ref ").or_else(|| text.strip_suffix("[]"))?;
                Value::Named(element.to_owned())
            }
            ("get_IsArray", [ty]) => truth(self.type_text(ty)?.ends_with("[]")),
            ("get_IsValueType", [ty]) => truth(self.value_type(&self.type_text(ty)?)),
            ("get_IsPrimitive", [ty]) => truth(PRIMITIVES.contains(&self.type_text(ty)?.as_str())),
            ("get_IsEnum", [ty]) => truth(self.enum_type(&self.type_text(ty)?)),
            ("GetEnumUnderlyingType", [ty]) if self.enum_type(&self.type_text(ty)?) => Value::Named("int".to_owned()),
            ("get_IsPointer", [ty]) => truth(self.type_text(ty)?.ends_with('*')),
            ("get_IsGenericType", [ty]) => truth(self.type_text(ty)?.contains('<')),
            ("get_IsInterface", [ty]) => {
                let text = self.type_text(ty)?;
                truth(self.own_type(&text).is_some_and(|def| def.flags & 0x20 != 0))
            }
            ("get_IsClass", [ty]) => {
                let text = self.type_text(ty)?;
                let interface = self.own_type(&text).is_some_and(|def| def.flags & 0x20 != 0);
                truth(!interface && !self.value_type(&text))
            }
            ("GetTypeFromHandle", [Value::Handle(token)]) => Value::Type(*token),
            ("get_TypeHandle", [Value::Type(token)]) => Value::Handle(*token),
            ("GetType", [value]) => self.runtime_type(value)?,
            ("GetUnderlyingType", [ty]) => {
                let text = self.type_text(ty)?;
                let inner = text.strip_prefix("System.Nullable<").and_then(|inner| inner.strip_suffix('>'));
                inner.or_else(|| text.strip_suffix('?')).map_or(Value::Null, |inner| Value::Named(inner.to_owned()))
            }
            _ => return None,
        })
    }
}

/// The `TypeDef` row a `TypeSpec` blob instantiates (`GENERICINST CLASS|VALUETYPE TypeDef ...`).
fn generic_definition(blob: &[u8]) -> Option<u32> {
    let [0x15, 0x11 | 0x12, rest @ ..] = blob else { return None };
    // A compressed `TypeDefOrRef` coded index: tag in the low two bits.
    let (value, _) = match *rest.first()? {
        byte if byte & 0x80 == 0 => (u32::from(byte), 1),
        byte if byte & 0xc0 == 0x80 => ((u32::from(byte & 0x3f) << 8) | u32::from(*rest.get(1)?), 2),
        byte => (
            (u32::from(byte & 0x1f) << 24)
                | (u32::from(*rest.get(1)?) << 16)
                | (u32::from(*rest.get(2)?) << 8)
                | u32::from(*rest.get(3)?),
            4,
        ),
    };
    (value.trailing_zeros() >= 2).then_some(value >> 2)
}

impl Machine<'_, '_> {
    /// The `MethodDef` or `Field` token a `MemberRef` names when its parent is one of the
    /// assembly's own types, generic instances included; any other token as it is.
    pub(super) fn own_member(&self, token: u32) -> u32 {
        let assembly = self.analysis.assembly;
        if table_of(token) != MEMBER_REF {
            return token;
        }
        let t = &assembly.md.tables;
        let row = row_of(token);
        let parent = t.coded(MEMBER_REF, row, 0);
        let owner = match table_of(parent) {
            TYPE_DEF => row_of(parent),
            TYPE_SPEC => match generic_definition(assembly.md.heaps.blob(t.get(TYPE_SPEC, row_of(parent), 0))) {
                Some(owner) => owner,
                None => return token,
            },
            _ => return token,
        };
        let Some(ty) = assembly.type_def(owner) else { return token };
        let name = assembly.md.heaps.string(t.get(MEMBER_REF, row, 1));
        let blob = assembly.md.heaps.blob(t.get(MEMBER_REF, row, 2));
        // A field signature starts with 0x06; anything else is a method's.
        if blob.first() == Some(&0x06) {
            return ty
                .fields
                .clone()
                .find(|&field| {
                    assembly.fields.get(field as usize - 1).is_some_and(|def| {
                        // A generated name replaced the one the reference still spells (#387).
                        def.name == name || assembly.obfuscated_name(def.token) == Some(name)
                    })
                })
                .map_or(token, |field| (u32::try_from(FIELD).unwrap_or(4) << 24) | field);
        }
        let count = assembly.method_sig(token).map(|sig| sig.params.len());
        ty.methods
            .clone()
            .filter_map(|method| assembly.methods.get(method as usize - 1))
            .find(|def| {
                (def.name == name || assembly.obfuscated_name(def.token) == Some(name))
                    && assembly.method_sig(def.token).map(|sig| sig.params.len()) == count
            })
            .map_or(token, |def| def.token)
    }
}
