/*
 * XRef — a .NET assembly: its types, methods, fields and method bodies (#343)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The metadata tables read into types (`TypeDef` rows with their fields, methods, nesting and
//! generic parameters), methods (`MethodDef` rows with their bodies) and fields, plus the names of
//! every token code can carry: types, methods and fields of this assembly and of the ones it
//! references.

// Metadata rows and indexes are at most 24 bits and IL offsets 32: the casts below keep them.
#![allow(clippy::cast_possible_truncation)]

use std::collections::HashMap;
use std::ops::Range;

use super::il::{Body, body};
use super::layout::{CliHeader, Layout};
use super::metadata::Metadata;
use super::signature::{MethodSig, Reader};
use super::tables::{
    ASSEMBLY, ASSEMBLY_REF, FIELD, GENERIC_PARAM, MEMBER_REF, METHOD_DEF, METHOD_SPEC, NESTED_CLASS, STAND_ALONE_SIG,
    TYPE_DEF, TYPE_REF, TYPE_SPEC, row_of, table_of,
};

/// A type this assembly defines.
#[derive(Clone, Debug, Default)]
pub struct TypeDef {
    pub token: u32,
    pub flags: u32,
    pub namespace: String,
    pub name: String,
    /// The base type's token, 0 for none.
    pub extends: u32,
    pub fields: Range<u32>,
    pub methods: Range<u32>,
    /// The enclosing type's row, 0 for a top-level type.
    pub enclosing: u32,
    pub generic_params: Vec<String>,
}

/// A method this assembly defines.
#[derive(Clone, Debug, Default)]
pub struct MethodDef {
    pub token: u32,
    pub flags: u16,
    pub impl_flags: u16,
    pub name: String,
    pub signature: u32,
    /// The declaring type's row.
    pub owner: u32,
    pub params: Range<u32>,
    pub generic_params: Vec<String>,
    /// Its IL body, with the address of its header.
    pub body: Option<(u64, Body)>,
}

/// A field this assembly defines.
#[derive(Clone, Debug, Default)]
pub struct FieldDef {
    pub token: u32,
    pub flags: u16,
    pub name: String,
    pub signature: u32,
    pub owner: u32,
}

/// A .NET assembly read from its metadata.
#[derive(Default)]
pub struct Assembly {
    pub layout: Layout,
    pub cli: CliHeader,
    pub md: Metadata,
    pub name: String,
    pub version: [u16; 4],
    pub types: Vec<TypeDef>,
    pub methods: Vec<MethodDef>,
    pub fields: Vec<FieldDef>,
    /// `(body range, method row)` of every method with an IL body, sorted by address.
    pub bodies: Vec<(Range<u64>, u32)>,
    /// The portable PDB next to the assembly, when one was found.
    pub pdb: Option<super::pdb::Pdb>,
    /// The native code of a `ReadyToRun` image.
    pub r2r: Option<super::r2r::ReadyToRun>,
    /// The obfuscated name each member with a generated name had, by token (#387).
    pub renamed: HashMap<u32, String>,
    /// The path the assembly was read from, when it was read from a file (#412).
    pub location: Option<std::path::PathBuf>,
    /// The SHA-256 of the file, when the image's bytes are no longer the file's: its method bodies
    /// were restored (#413, #439).
    pub digest: Option<crate::recovered_cache::FileDigest>,
    /// The stub bodies of methods restored at run time, and what restoring them reached (#413).
    pub body_stubs: Option<Box<super::stubs::BodyStubs>>,
}

impl Assembly {
    /// The assembly in `data`, if it is one.
    pub fn parse(data: &[u8]) -> Option<Self> {
        let layout = Layout::parse(data)?;
        let cli = layout.cli_header(data)?;
        let md = Metadata::parse(layout.bytes(data, cli.metadata)?)?;
        let mut assembly = Self { layout, cli, md, ..Self::default() };
        assembly.read_tables(data);
        if assembly.cli.managed_native.0 != 0 {
            let methods = assembly.md.tables.rows[METHOD_DEF];
            assembly.r2r = super::r2r::parse(&assembly.layout, data, assembly.cli.managed_native, methods);
        }
        Some(assembly)
    }

    fn read_tables(&mut self, data: &[u8]) {
        let t = &self.md.tables;
        let h = &self.md.heaps;
        if t.rows[ASSEMBLY] > 0 {
            self.name = h.string(t.get(ASSEMBLY, 1, 7)).to_owned();
            self.version = [1, 2, 3, 4].map(|column| t.get(ASSEMBLY, 1, column) as u16);
        }
        let mut generics: HashMap<u32, Vec<(u32, String)>> = HashMap::new();
        for row in 1..=t.rows[GENERIC_PARAM] {
            let owner = t.coded(GENERIC_PARAM, row, 2);
            let name = h.string(t.get(GENERIC_PARAM, row, 3)).to_owned();
            generics.entry(owner).or_default().push((t.get(GENERIC_PARAM, row, 0), name));
        }
        let mut generic = |token: u32| {
            let mut params = generics.remove(&token).unwrap_or_default();
            params.sort();
            params.into_iter().map(|(_, name)| name).collect::<Vec<_>>()
        };
        let enclosing: HashMap<u32, u32> =
            (1..=t.rows[NESTED_CLASS]).map(|row| (t.get(NESTED_CLASS, row, 0), t.get(NESTED_CLASS, row, 1))).collect();
        self.types = (1..=t.rows[TYPE_DEF])
            .map(|row| TypeDef {
                token: (TYPE_DEF as u32) << 24 | row,
                flags: t.get(TYPE_DEF, row, 0),
                name: h.string(t.get(TYPE_DEF, row, 1)).to_owned(),
                namespace: h.string(t.get(TYPE_DEF, row, 2)).to_owned(),
                // An interface or `<Module>` extends nothing: a coded row of 0.
                extends: Some(t.coded(TYPE_DEF, row, 3)).filter(|&token| row_of(token) != 0).unwrap_or(0),
                fields: t.list(TYPE_DEF, row, 4, FIELD),
                methods: t.list(TYPE_DEF, row, 5, METHOD_DEF),
                enclosing: enclosing.get(&row).copied().unwrap_or(0),
                generic_params: generic((TYPE_DEF as u32) << 24 | row),
            })
            .collect();
        let mut owner_of_method = vec![0_u32; t.rows[METHOD_DEF] as usize + 1];
        let mut owner_of_field = vec![0_u32; t.rows[FIELD] as usize + 1];
        for (index, ty) in self.types.iter().enumerate() {
            for row in ty.methods.clone() {
                owner_of_method[row as usize] = index as u32 + 1;
            }
            for row in ty.fields.clone() {
                owner_of_field[row as usize] = index as u32 + 1;
            }
        }
        self.fields = (1..=t.rows[FIELD])
            .map(|row| FieldDef {
                token: (FIELD as u32) << 24 | row,
                flags: t.get(FIELD, row, 0) as u16,
                name: h.string(t.get(FIELD, row, 1)).to_owned(),
                signature: t.get(FIELD, row, 2),
                owner: owner_of_field[row as usize],
            })
            .collect();
        self.methods = (1..=t.rows[METHOD_DEF])
            .map(|row| {
                let rva = t.get(METHOD_DEF, row, 0);
                let body = (rva != 0)
                    .then(|| self.layout.offset(rva))
                    .flatten()
                    .and_then(|at| body(data, at))
                    .map(|body| (self.layout.base + u64::from(rva), body));
                MethodDef {
                    token: (METHOD_DEF as u32) << 24 | row,
                    impl_flags: t.get(METHOD_DEF, row, 1) as u16,
                    flags: t.get(METHOD_DEF, row, 2) as u16,
                    name: h.string(t.get(METHOD_DEF, row, 3)).to_owned(),
                    signature: t.get(METHOD_DEF, row, 4),
                    owner: owner_of_method[row as usize],
                    params: t.list(METHOD_DEF, row, 5, super::tables::PARAM),
                    generic_params: generic((METHOD_DEF as u32) << 24 | row),
                    body,
                }
            })
            .collect();
        self.bodies = self
            .methods
            .iter()
            .enumerate()
            .filter_map(|(index, method)| {
                let (va, body) = method.body.as_ref()?;
                let end = va + (body.header_size + body.code.len()) as u64;
                Some((*va..end, index as u32 + 1))
            })
            .collect();
        self.bodies.sort_by_key(|(range, _)| range.start);
    }

    /// Give the members of `names` (method and field tokens) their generated names, keeping the
    /// obfuscated ones in `renamed`.
    pub fn apply_generated(&mut self, names: HashMap<u32, String>) {
        for (token, name) in names {
            let slot = match table_of(token) {
                METHOD_DEF => self.methods.get_mut(row_of(token).wrapping_sub(1) as usize).map(|m| &mut m.name),
                FIELD => self.fields.get_mut(row_of(token).wrapping_sub(1) as usize).map(|f| &mut f.name),
                _ => None,
            };
            if let Some(slot) = slot {
                let old = std::mem::replace(slot, name);
                self.renamed.insert(token, old);
            }
        }
    }

    /// Give the members `apply_generated` renamed their own names back: a portable PDB made for
    /// the assembly says they are the real ones.
    pub fn restore_names(&mut self) {
        for (token, old) in std::mem::take(&mut self.renamed) {
            let slot = match table_of(token) {
                METHOD_DEF => self.methods.get_mut(row_of(token).wrapping_sub(1) as usize).map(|m| &mut m.name),
                FIELD => self.fields.get_mut(row_of(token).wrapping_sub(1) as usize).map(|f| &mut f.name),
                _ => None,
            };
            if let Some(slot) = slot {
                *slot = old;
            }
        }
    }

    /// The name an obfuscator gave a member that now has a generated one.
    pub fn obfuscated_name(&self, token: u32) -> Option<&str> {
        self.renamed.get(&token).map(String::as_str)
    }

    /// The address of the native code `ReadyToRun` compiled `MethodDef` row `row` to.
    pub fn native_va(&self, row: u32) -> Option<u64> {
        let r2r = self.r2r.as_ref()?;
        let &(_, index) = r2r.entry_points.iter().find(|(method, _)| *method == row)?;
        r2r.functions.get(index).map(|(begin, _)| self.layout.base + u64::from(*begin))
    }

    /// The name of a generic instantiation `ReadyToRun` compiled: `Type::Method<args>`.
    pub fn instance_name(&self, instance: &super::r2r::Instance) -> String {
        let mut sig = Reader::new(&instance.sig, |inner| self.type_name(inner));
        let Some(method) = super::r2r_instances::method_sig(&mut sig) else { return "instance".to_owned() };
        let full = if method.token == 0 { "method".to_owned() } else { self.method_name(method.token) };
        let (owner, name) = full.rsplit_once("::").unwrap_or(("", &full));
        let owner = method.owner.as_deref().unwrap_or(owner);
        let args = if method.args.is_empty() { String::new() } else { format!("<{}>", method.args.join(", ")) };
        format!("{owner}::{name}{args}")
    }

    /// `(address, name)` of every function `ReadyToRun` compiled, by the method it came from.
    pub fn native_names(&self) -> Vec<(u64, String)> {
        let Some(r2r) = &self.r2r else { return Vec::new() };
        let at = |index: usize| r2r.functions.get(index).map(|(begin, _)| self.layout.base + u64::from(*begin));
        let mut names: Vec<(u64, String)> = r2r
            .entry_points
            .iter()
            .filter_map(|&(row, index)| Some((at(index)?, self.method_name(self.methods.get(row as usize - 1)?.token))))
            .collect();
        names.extend(
            r2r.instances.iter().filter_map(|instance| Some((at(instance.function)?, self.instance_name(instance)))),
        );
        names.sort();
        names.dedup_by_key(|(va, _)| *va);
        names
    }

    /// The name of the `ReadyToRun` code holding `va`: the method of the runtime function holding
    /// it, or of the nearest one before it that starts a method (a funclet's).
    pub fn native_name_at(&self, va: u64) -> Option<String> {
        let r2r = self.r2r.as_ref()?;
        let rva = u32::try_from(va.checked_sub(self.layout.base)?).ok()?;
        let function = r2r.functions.iter().position(|&(begin, end)| (begin..end).contains(&rva))?;
        let start = self.layout.base + u64::from(r2r.functions.iter().take(function + 1).rev().map(|f| f.0).next()?);
        let names = self.native_names();
        names.iter().rfind(|(at, _)| *at <= start).map(|(_, name)| name.clone())
    }

    /// The method whose body holds `va`.
    pub fn method_at(&self, va: u64) -> Option<&MethodDef> {
        let index = self.bodies.partition_point(|(range, _)| range.start <= va).checked_sub(1)?;
        let (range, row) = &self.bodies[index];
        range.contains(&va).then(|| &self.methods[*row as usize - 1])
    }

    /// The method of a `MethodDef` token.
    pub fn method(&self, token: u32) -> Option<&MethodDef> {
        (table_of(token) == METHOD_DEF).then(|| self.methods.get(row_of(token).checked_sub(1)? as usize)).flatten()
    }

    /// The type of a `TypeDef` row.
    pub fn type_def(&self, row: u32) -> Option<&TypeDef> {
        self.types.get(row.checked_sub(1)? as usize)
    }

    /// The names of the assemblies this one references, with their versions.
    pub fn references(&self) -> Vec<String> {
        let t = &self.md.tables;
        (1..=t.rows[ASSEMBLY_REF])
            .map(|row| {
                let version = [0, 1, 2, 3].map(|column| t.get(ASSEMBLY_REF, row, column).to_string()).join(".");
                format!("{} {version}", self.md.heaps.string(t.get(ASSEMBLY_REF, row, 6)))
            })
            .collect()
    }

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

    /// A defined type's full name: namespace, enclosing types, and its generic parameters.
    pub fn def_name(&self, ty: &TypeDef) -> String {
        super::signature::nested(ty.name.clone(), || self.def_name_inner(ty))
    }

    fn def_name_inner(&self, ty: &TypeDef) -> String {
        let base = ty.name.split('`').next().unwrap_or(&ty.name);
        let name = if ty.generic_params.is_empty() || !ty.name.contains('`') {
            base.to_owned()
        } else {
            format!("{base}<{}>", ty.generic_params.join(", "))
        };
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
                format!("{owner}::{}", h.string(t.get(MEMBER_REF, row, 1)))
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
        let mut reader = Reader::new(self.md.heaps.blob(blob), |inner| self.type_name(inner));
        reader.method_params = method_params;
        reader.type_params = owner.map(|ty| ty.generic_params.clone()).unwrap_or_default();
        reader.method()
    }

    /// The parameter types of the method a call token names, with the type arguments of a generic
    /// instance in place of its type's and method's generic parameters: `TKey` of
    /// `Dictionary<Command, int>::Add` is `Command`.
    pub fn instance_params(&self, token: u32) -> Option<Vec<String>> {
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
        reader.method().map(|sig| sig.params)
    }

    /// `Type::Field` for a Field or `MemberRef` token.
    pub fn field_name(&self, token: u32) -> String {
        match table_of(token) {
            FIELD => self.fields.get(row_of(token).wrapping_sub(1) as usize).map_or_else(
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
