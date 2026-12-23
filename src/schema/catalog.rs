/*
 * XRef — serde type shapes: every type of a binary, and which types each one goes on to read
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

use rayon::prelude::*;

use super::code::calls;
use super::enums::Enums;
use super::expect::normalized;
use super::fields;
use super::index::{Index, Titled};
use super::model::{Kind, Type};
use crate::image::Image;

pub(super) mod expects;
mod owners;
mod payloads;
mod written;

/// Functions without a visitor that a call may pass through on the way to one.
const HELPERS: usize = 2;
/// Functions looked at while following the calls of one type.
const CALL_BUDGET: usize = 4096;

pub struct Catalog<'a> {
    image: &'a Image,
    /// Every type, ordered by name.
    pub types: Vec<Type>,
    /// Starts of the functions that read each type of `types`.
    functions: Vec<Vec<u64>>,
    /// Indices into `types` of the types a function reads, by the function's start.
    readers: HashMap<u64, Vec<usize>>,
}

/// Why a root matched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Root {
    pub at: usize,
    pub why: String,
}

/// Whether every function of `inner` is one of `outer` (both sorted).
fn within(inner: &[u64], outer: &[u64]) -> bool {
    inner.iter().all(|start| outer.binary_search(start).is_ok())
}

/// Indices of the types each function reads, by the function's start.
fn readers(functions: &[Vec<u64>]) -> HashMap<u64, Vec<usize>> {
    let mut readers: HashMap<u64, Vec<usize>> = HashMap::new();
    for (at, starts) in functions.iter().enumerate() {
        for start in starts {
            readers.entry(*start).or_default().push(at);
        }
    }
    readers
}

impl<'a> Catalog<'a> {
    pub fn new(image: &'a Image) -> Self {
        let index = Index::new(image);
        let mut enums = Enums::new(&index);
        let expected = index.types();
        let mut built: Vec<(Type, Vec<u64>)> = expected
            .par_iter()
            .map(|expecting| {
                let functions = index.shapes_of(expecting).iter().map(|shape| shape.function.start).collect();
                (fields::build(&index, expecting), functions)
            })
            .collect();
        // Structs and struct variants the binary reads by key only, one per name.
        let mut keyed: BTreeMap<(Kind, &str), Titled> = BTreeMap::new();
        for titled in index.keyed_only().filter(|titled| matches!(titled.kind, Kind::Struct | Kind::StructVariant)) {
            let merged = keyed.entry((titled.kind, titled.name.as_str())).or_insert_with(|| titled.clone());
            for reader in &titled.readers {
                if !merged.readers.contains(reader) {
                    merged.readers.push(reader.clone());
                }
            }
        }
        let keyed: Vec<&Titled> = keyed.values().collect();
        built.par_extend(keyed.par_iter().filter_map(|titled| {
            let functions = titled.readers.iter().map(|reader| reader.start).collect();
            Some((fields::build_keyed(&index, titled)?, functions))
        }));
        // A visitor inlined next to an enum's loads its struct's `FIELDS` array where a list of
        // variant names is looked for: an array a struct owns is no enum's.
        let field_lists: BTreeSet<u64> = built
            .iter()
            .flat_map(|(found, _)| &found.evidence)
            .filter(|evidence| evidence.what == "FIELDS array")
            .map(|evidence| evidence.address)
            .collect();
        enums.arrays.retain(|array| !field_lists.contains(&array.place));
        built.extend(enums.all().into_iter().map(|found| {
            let functions = enums.functions(&found);
            (found, functions)
        }));
        built.sort_by(|(a, _), (b, _)| {
            a.name.cmp(&b.name).then(a.kind.cmp(&b.kind)).then(a.fields.len().cmp(&b.fields.len()))
        });
        let (mut types, mut functions): (Vec<Type>, Vec<Vec<u64>>) = built.into_iter().unzip();
        for starts in &mut functions {
            starts.sort_unstable();
            starts.dedup();
        }
        super::values::fill(&index, &mut types, &functions, &enums.arrays);
        let readers = readers(&functions);
        let mut catalog = Self { image, types, functions, readers };
        catalog.link_variants();
        catalog.write_variants(&index);
        catalog
    }

    /// Indices of the types read by the functions at `targets` or, through at most `HELPERS`
    /// functions that read none, by the functions those call. At most `budget` functions are
    /// looked at, `seen` included.
    fn reached(&self, targets: Vec<u64>, seen: &mut HashSet<u64>, budget: usize) -> BTreeSet<usize> {
        let mut found = BTreeSet::new();
        // Nearest first: a function is looked at once, at the least depth it is called from.
        let mut pending: VecDeque<(u64, usize)> = VecDeque::new();
        let mut visit = |target: u64, depth: usize, pending: &mut VecDeque<(u64, usize)>| {
            if seen.len() < budget && seen.insert(target) {
                pending.push_back((target, depth));
            }
        };
        for target in targets {
            visit(target, 0, &mut pending);
        }
        while let Some((start, depth)) = pending.pop_front() {
            let Some(read) = self.readers.get(&start) else {
                if depth < HELPERS {
                    for target in calls(self.image, start) {
                        visit(target, depth + 1, &mut pending);
                    }
                }
                continue;
            };
            // Of the types read there, the ones not inlined into another of them.
            let inlined = |inner: usize| {
                read.iter().any(|outer| {
                    let (outer, inner) = (&self.functions[*outer], &self.functions[inner]);
                    outer.len() < inner.len() && within(outer, inner)
                })
            };
            found.extend(read.iter().copied().filter(|other| !inlined(*other)));
        }
        found
    }

    /// Indices of the types the type at `at` goes on to read: its own variants and what they
    /// carry, the types read in the same function, and the types read by the functions it calls.
    pub fn children(&self, at: usize) -> Vec<usize> {
        let own = &self.functions[at];
        let carried = self.types[at].variants.iter().flat_map(|variant| &variant.reads);
        let mut found: BTreeSet<usize> =
            self.types[at].reaches.iter().chain(carried).flat_map(|name| self.named(name)).collect();
        // A type read by every function that reads this one is inlined into it.
        for start in own {
            let together = self.readers.get(start).into_iter().flatten();
            found.extend(together.filter(|other| within(own, &self.functions[**other])));
        }
        let mut seen: HashSet<u64> = own.iter().copied().collect();
        let targets: Vec<u64> = own.iter().flat_map(|start| calls(self.image, *start)).collect();
        found.extend(self.reached(targets, &mut seen, CALL_BUDGET));
        // A variant is shown under its enum: never next to it, above it or beside another variant.
        let own_enum = |of: usize| {
            let (owner, _) = self.types[of].name.split_once("::")?;
            self.named(owner).into_iter().find(|owner| self.types[*owner].kind == Kind::Enum)
        };
        let parent = own_enum(at);
        let mut shown: BTreeSet<usize> = BTreeSet::new();
        for child in found {
            match own_enum(child) {
                Some(owner) if owner == at => shown.insert(child),
                Some(owner) => shown.insert(owner),
                None => shown.insert(child),
            };
        }
        shown.remove(&at);
        if let Some(parent) = parent {
            shown.remove(&parent);
        }
        shown.into_iter().collect()
    }

    /// Indices of the types whose name is exactly `name`.
    pub fn named(&self, name: &str) -> Vec<usize> {
        let from = self.types.partition_point(|found| found.name.as_str() < name);
        (from..self.types.len()).take_while(|at| self.types[*at].name == name).collect()
    }

    /// The types `query` names: an address of their evidence or code, a Rust name, the wire name
    /// of a variant or of a field.
    pub fn roots(&self, query: &str) -> Vec<Root> {
        fn add(roots: &mut Vec<Root>, at: usize, why: String) {
            if !roots.iter().any(|root| root.at == at) {
                roots.push(Root { at, why });
            }
        }
        let mut roots: Vec<Root> = Vec::new();
        if let Some(address) = crate::cli::hex_address(query) {
            let function = self.image.function_at(address).map(|function| function.start);
            for (at, found) in self.types.iter().enumerate() {
                let cited = found.evidence.iter().any(|evidence| evidence.address == address);
                if cited || function.is_some_and(|start| self.functions[at].contains(&start)) {
                    add(&mut roots, at, format!("read at {address:#x}"));
                }
            }
            return roots;
        }
        let wanted = normalized(query);
        let variant_of = |found: &Type| found.name.split_once("::").map(|(_, ident)| ident.to_owned());
        for exact in [true, false] {
            let same = |name: &str| if exact { name == query } else { normalized(name) == wanted };
            for (at, found) in self.types.iter().enumerate() {
                if same(&found.name) || variant_of(found).is_some_and(|ident| same(&ident)) {
                    add(&mut roots, at, format!("{} {}", found.kind.label(), found.name));
                }
            }
            for (at, found) in self.types.iter().enumerate() {
                for variant in found.variants.iter().filter(|variant| variant.name.as_deref().is_some_and(same)) {
                    let payload = variant.ident.as_ref().map(|ident| format!("{}::{ident}", found.name));
                    let carried: Vec<usize> =
                        payload.iter().chain(&variant.reads).flat_map(|name| self.named(name)).collect();
                    let why = format!("variant {query:?} of enum {}", found.name);
                    if carried.is_empty() {
                        add(&mut roots, at, why.clone());
                    }
                    for child in carried {
                        add(&mut roots, child, why.clone());
                    }
                }
            }
            if !roots.is_empty() {
                return roots;
            }
            for (at, found) in self.types.iter().enumerate() {
                let field = found.fields.iter().filter_map(|field| field.name.as_deref());
                if field.chain(found.unplaced.iter().map(|unplaced| unplaced.name.as_str())).any(same) {
                    add(&mut roots, at, format!("field {query:?} of {} {}", found.kind.label(), found.name));
                }
            }
            if !roots.is_empty() {
                return roots;
            }
        }
        roots
    }

    /// Names close to `query`, for a root that matched nothing.
    pub fn suggestions(&self, query: &str) -> Vec<String> {
        let wanted = normalized(query);
        let mut close: BTreeSet<String> = BTreeSet::new();
        for found in &self.types {
            let wire = found.variants.iter().filter_map(|variant| variant.name.as_deref());
            let keys = found.fields.iter().filter_map(|field| field.name.as_deref());
            for name in wire.chain(keys).chain([found.name.as_str()]) {
                if !wanted.is_empty() && normalized(name).contains(&wanted) {
                    close.insert(name.to_owned());
                }
            }
        }
        close.into_iter().take(12).collect()
    }
}
