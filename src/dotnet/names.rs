/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The names of the types, methods and fields that tokens carry, and the signatures of the methods,
//! as C# reads them.

// Metadata rows and indexes are at most 24 bits and IL offsets 32: the casts below keep them.
#![allow(clippy::cast_possible_truncation)]

use super::assembly::{Assembly, FieldDef, MethodDef, TypeDef};
use super::signature::{MethodSig, Reader, Scope};
use super::tables::{
    FIELD, MEMBER_REF, METHOD_DEF, METHOD_SPEC, STAND_ALONE_SIG, TYPE_DEF, TYPE_REF, TYPE_SPEC, row_of, table_of,
};

impl Assembly {
    /// The name of the type a `TypeDef`, `TypeRef` or `TypeSpec` token names, as C# reads it.
    pub fn type_name(&self, token: u32) -> String {
        super::signature::nested(format!("type_{token:08x}"), || self.type_name_inner(token))
    }

    fn type_name_inner(&self, token: u32) -> String {
        let t = &self.md.tables;
        let h = &self.md.heaps;
        let row = row_of(token);
        match table_of(token) {
            TYPE_DEF => self.type_def(row).map_or_else(
                || format!("type_{token:08x}"),
                |ty| {
                    // The core library defines `System.Int32` and the rest itself.
                    match keyword(&ty.name) {
                        Some(keyword) if ty.namespace == "System" && ty.enclosing == 0 => keyword.to_owned(),
                        _ => self.def_name(ty),
                    }
                },
            ),
            TYPE_REF => {
                let (name, namespace) = (h.string(t.get(TYPE_REF, row, 1)), h.string(t.get(TYPE_REF, row, 2)));
                if namespace == "System"
                    && let Some(keyword) = keyword(name)
                {
                    return keyword.to_owned();
                }
                let scope = t.coded(TYPE_REF, row, 0);
                if table_of(scope) == TYPE_REF && row_of(scope) != row {
                    return format!("{}.{name}", self.type_name(scope));
                }
                if namespace.is_empty() { name.to_owned() } else { format!("{namespace}.{name}") }
            }
            TYPE_SPEC => {
                let blob = h.blob(t.get(TYPE_SPEC, row, 0));
                Reader::new(blob, |inner| self.type_name(inner))
                    .read_type()
                    .unwrap_or_else(|| format!("spec_{token:08x}"))
            }
            _ => format!("token_{token:08x}"),
        }
    }

    /// The scope that names generic parameters as the code of `method` does.
    pub fn scope(&self, method: &MethodDef) -> Scope {
        let ty = self.type_def(method.owner).map(|ty| ty.generic_params.as_slice()).unwrap_or_default();
        Scope::of(ty, &method.generic_params)
    }

    /// A defined type's full name: namespace, enclosing types, and its generic parameters.
    pub fn def_name(&self, ty: &TypeDef) -> String {
        super::signature::nested(ty.name.clone(), || self.def_name_inner(ty))
    }

    fn def_name_inner(&self, ty: &TypeDef) -> String {
        let base = ty.name.split('`').next().unwrap_or(&ty.name);
        // A nested type lists the parameters of the types around it first; its name counts its own.
        let own = ty.name.split_once('`').and_then(|(_, count)| count.parse().ok()).unwrap_or(0);
        let own = &ty.generic_params[ty.generic_params.len().saturating_sub(own)..];
        let name = if own.is_empty() { base.to_owned() } else { format!("{base}<{}>", own.join(", ")) };
        if ty.enclosing != 0
            && ty.enclosing != row_of(ty.token)
            && let Some(outer) = self.type_def(ty.enclosing)
        {
            return format!("{}.{name}", self.def_name(outer));
        }
        if ty.namespace.is_empty() { name } else { format!("{}.{name}", ty.namespace) }
    }

    /// `Type::Method` for a `MethodDef`, `MemberRef` or `MethodSpec` token.
    pub fn method_name(&self, token: u32) -> String {
        let t = &self.md.tables;
        let h = &self.md.heaps;
        let row = row_of(token);
        match table_of(token) {
            METHOD_DEF => self.method(token).map_or_else(
                || format!("method_{token:08x}"),
                |method| {
                    let owner = self.type_def(method.owner).map(|ty| self.def_name(ty)).unwrap_or_default();
                    format!("{owner}::{}", method.name)
                },
            ),
            MEMBER_REF => {
                let parent = t.coded(MEMBER_REF, row, 0);
                let owner = match table_of(parent) {
                    METHOD_DEF => return self.method_name(parent),
                    super::tables::MODULE_REF => {
                        h.string(t.get(super::tables::MODULE_REF, row_of(parent), 0)).to_owned()
                    }
                    _ => self.type_name(parent),
                };
                // The member of an own generic type has the name its definition has now (#464).
                let own = super::deobf::tokens::own_member(self, token);
                let name = self.method(own).map(|method| method.name.as_str());
                let name = name.or_else(|| self.field(own).map(|field| field.name.as_str()));
                format!("{owner}::{}", name.unwrap_or_else(|| h.string(t.get(MEMBER_REF, row, 1))))
            }
            METHOD_SPEC => {
                let method = t.coded(METHOD_SPEC, row, 0);
                let blob = h.blob(t.get(METHOD_SPEC, row, 1));
                let args = Reader::new(blob, |inner| self.type_name(inner)).instantiation().unwrap_or_default();
                format!("{}<{}>", self.method_name(method), args.join(", "))
            }
            _ => format!("token_{token:08x}"),
        }
    }

    /// The signature of the method a `MethodDef`, `MemberRef` or `MethodSpec` token names.
    pub fn method_sig(&self, token: u32) -> Option<MethodSig> {
        let t = &self.md.tables;
        let row = row_of(token);
        let (blob, method_params, owner) = match table_of(token) {
            METHOD_DEF => {
                let method = self.method(token)?;
                (method.signature, method.generic_params.clone(), self.type_def(method.owner))
            }
            MEMBER_REF => (t.get(MEMBER_REF, row, 2), Vec::new(), None),
            METHOD_SPEC => return self.method_sig(t.coded(METHOD_SPEC, row, 0)),
            _ => return None,
        };
        // A reference spells the parameters of the type it is a member of, not those of the code.
        let _own = Scope::of(&[], &[]);
        let mut reader = Reader::new(self.md.heaps.blob(blob), |inner| self.type_name(inner));
        reader.method_params = method_params;
        reader.type_params = owner.map(|ty| ty.generic_params.clone()).unwrap_or_default();
        reader.method()
    }

    /// The parameter types of the method a call token names, with the type arguments of a generic
    /// instance in place of its type's and method's generic parameters: `TKey` of
    /// `Dictionary<Command, int>::Add` is `Command`.
    pub fn instance_params(&self, token: u32) -> Option<Vec<String>> {
        self.instance_sig(token).map(|sig| sig.params)
    }

    /// What the method a call token names returns, with the type arguments put in as in
    /// [`Self::instance_params`].
    pub fn instance_return(&self, token: u32) -> Option<String> {
        self.instance_sig(token).map(|sig| sig.ret)
    }

    fn instance_sig(&self, token: u32) -> Option<MethodSig> {
        let t = &self.md.tables;
        let (method, method_args) = if table_of(token) == METHOD_SPEC {
            let row = row_of(token);
            let blob = self.md.heaps.blob(t.get(METHOD_SPEC, row, 1));
            (t.coded(METHOD_SPEC, row, 0), Reader::new(blob, |inner| self.type_name(inner)).instantiation()?)
        } else {
            (token, Vec::new())
        };
        let (blob, type_args) = match table_of(method) {
            METHOD_DEF => {
                let def = self.method(method)?;
                (def.signature, self.type_def(def.owner).map(|ty| ty.generic_params.clone()).unwrap_or_default())
            }
            MEMBER_REF => {
                let row = row_of(method);
                let parent = t.coded(MEMBER_REF, row, 0);
                let args = (table_of(parent) == super::tables::TYPE_SPEC)
                    .then(|| {
                        let blob = self.md.heaps.blob(t.get(super::tables::TYPE_SPEC, row_of(parent), 0));
                        Reader::new(blob, |inner| self.type_name(inner)).generic_args()
                    })
                    .flatten()
                    .unwrap_or_default();
                (t.get(MEMBER_REF, row, 2), args)
            }
            _ => return None,
        };
        let mut reader = Reader::new(self.md.heaps.blob(blob), |inner| self.type_name(inner));
        reader.type_params = type_args;
        reader.method_params = method_args;
        reader.method()
    }

    /// The field of a `Field` token.
    pub fn field(&self, token: u32) -> Option<&FieldDef> {
        (table_of(token) == FIELD).then(|| self.fields.get(row_of(token).checked_sub(1)? as usize)).flatten()
    }

    /// `Type::Field` for a Field or `MemberRef` token.
    pub fn field_name(&self, token: u32) -> String {
        match table_of(token) {
            FIELD => self.field(token).map_or_else(
                || format!("field_{token:08x}"),
                |field| {
                    let owner = self.type_def(field.owner).map(|ty| self.def_name(ty)).unwrap_or_default();
                    format!("{owner}::{}", field.name)
                },
            ),
            MEMBER_REF => self.method_name(token),
            _ => format!("token_{token:08x}"),
        }
    }

    /// A field's type.
    pub fn field_type(&self, field: &FieldDef) -> String {
        let mut reader = Reader::new(self.md.heaps.blob(field.signature), |inner| self.type_name(inner));
        reader.type_params = self.type_def(field.owner).map(|ty| ty.generic_params.clone()).unwrap_or_default();
        reader.field().unwrap_or_else(|| "?".to_owned())
    }

    /// The names of a method's parameters, by position (`Param` rows; sequence 0 is the return).
    pub fn param_names(&self, method: &MethodDef) -> Vec<String> {
        let t = &self.md.tables;
        let mut names = Vec::new();
        for row in method.params.clone() {
            let sequence = t.get(super::tables::PARAM, row, 1) as usize;
            if sequence == 0 {
                continue;
            }
            if names.len() < sequence {
                names.resize(sequence, String::new());
            }
            self.md.heaps.string(t.get(super::tables::PARAM, row, 2)).clone_into(&mut names[sequence - 1]);
        }
        names
    }

    /// The local types of a method.
    pub fn locals(&self, method: &MethodDef) -> Vec<String> {
        let Some((_, body)) = &method.body else { return Vec::new() };
        if table_of(body.locals) != STAND_ALONE_SIG {
            return Vec::new();
        }
        let blob = self.md.heaps.blob(self.md.tables.get(STAND_ALONE_SIG, row_of(body.locals), 0));
        let mut reader = Reader::new(blob, |inner| self.type_name(inner));
        reader.method_params.clone_from(&method.generic_params);
        reader.type_params = self.type_def(method.owner).map(|ty| ty.generic_params.clone()).unwrap_or_default();
        reader.locals().unwrap_or_default()
    }

    /// What a token names, as `asm` and `c` print it.
    pub fn token_text(&self, token: u32) -> String {
        match table_of(token) {
            TYPE_DEF | TYPE_REF | TYPE_SPEC => self.type_name(token),
            METHOD_DEF | METHOD_SPEC => self.method_name(token),
            FIELD => self.field_name(token),
            MEMBER_REF => {
                // A MemberRef names a field when its signature starts with 0x06.
                let blob = self.md.heaps.blob(self.md.tables.get(MEMBER_REF, row_of(token), 2));
                if blob.first() == Some(&0x06) { self.field_name(token) } else { self.method_name(token) }
            }
            0x70 => self.md.heaps.user_string(row_of(token)).map_or_else(String::new, |text| format!("{text:?}")),
            _ => format!("token_{token:08x}"),
        }
    }
}

/// The C# keyword of a `System` type.
pub fn keyword(name: &str) -> Option<&'static str> {
    Some(match name {
        "Void" => "void",
        "Boolean" => "bool",
        "Char" => "char",
        "SByte" => "sbyte",
        "Byte" => "byte",
        "Int16" => "short",
        "UInt16" => "ushort",
        "Int32" => "int",
        "UInt32" => "uint",
        "Int64" => "long",
        "UInt64" => "ulong",
        "Single" => "float",
        "Double" => "double",
        "String" => "string",
        "Object" => "object",
        "IntPtr" => "nint",
        "UIntPtr" => "nuint",
        "Decimal" => "decimal",
        _ => return None,
    })
}
