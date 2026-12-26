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
use super::signature::Reader;
use super::tables::{
    ASSEMBLY, ASSEMBLY_REF, FIELD, GENERIC_PARAM, METHOD_DEF, NESTED_CLASS, TYPE_DEF, row_of, table_of,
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

    /// The method whose body holds `va`, the first of those that share the body.
    pub fn method_at(&self, va: u64) -> Option<&MethodDef> {
        self.methods_at(va).first().copied()
    }

    /// The methods whose body holds `va`: a compiler may store one copy of the same code for several
    /// (#465).
    pub fn methods_at(&self, va: u64) -> Vec<&MethodDef> {
        let end = self.bodies.partition_point(|(range, _)| range.start <= va);
        let start = self.bodies[..end].last().map_or(0, |(range, _)| range.start);
        let first = self.bodies.partition_point(|(range, _)| range.start < start);
        self.bodies[first..end]
            .iter()
            .filter(|(range, _)| range.contains(&va))
            .map(|(_, row)| &self.methods[*row as usize - 1])
            .collect()
    }

    /// The methods with a body that `value` names: those at an address, or the one of a `MethodDef`
    /// token, which tells methods that share a body apart.
    pub fn methods_named(&self, value: u64) -> Vec<&MethodDef> {
        let found = self.methods_at(value);
        if !found.is_empty() {
            return found;
        }
        let method = u32::try_from(value).ok().and_then(|token| self.method(token));
        method.filter(|method| method.body.is_some()).into_iter().collect()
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
}
