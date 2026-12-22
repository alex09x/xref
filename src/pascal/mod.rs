/*
 * XRef — Free Pascal classes: VMTs, class names and published-property RTTI (#276)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Free Pascal keeps one VMT per class in data: the instance size, its negation, a reference to
//! the parent's VMT, a pointer to the class name (a short string), ..., the class RTTI at
//! `+0x38`, and the virtual methods from `+0x60`. The RTTI (`tkClass`) lists the published
//! properties; a property read or written through a field gives that field's offset a name.

mod access;
pub mod c_names;
pub mod cli;
pub mod delphi;
pub mod delphi_rtl;
mod delphi_vmt;
mod dwarf_types;
mod flow;
pub mod names;
pub mod pe_resources;
pub mod resources;
mod results;
mod rtti;
pub mod stated;
pub mod strings;
pub mod symtab;
mod typed;

use std::collections::{BTreeMap, HashMap};

use crate::image::Image;
use crate::image_format::Pascal;

/// `vmtParent`, `vmtClassName`, `vmtTypeInfo` and `vmtMethodStart` on a 64-bit target.
const PARENT: u64 = 0x10;
const CLASS_NAME: u64 = 0x18;
const METHOD_TABLE: u64 = 0x28;
const FIELD_TABLE: u64 = 0x30;
const TYPE_INFO: u64 = 0x38;
const METHOD_START: u64 = 0x60;
/// `tkClass` in `TTypeKind`.
const TK_CLASS: u8 = 15;
/// The largest instance size a VMT is believed to declare.
const MAX_INSTANCE: u64 = 1 << 24;
/// The most virtual method slots read from one VMT.
const MAX_SLOTS: u64 = 4096;

/// A published property: its name, the fields its reader and writer use when they are fields, and
/// its type's RTTI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Property {
    pub name: String,
    pub read: Option<u64>,
    pub write: Option<u64>,
    pub type_info: Option<u64>,
}

/// A field the RTTI names: a published field (FPC 3.2), or any field of a class compiled with
/// extended RTTI (FPC 3.3). `class` is the VMT of its type when that is a class.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub name: String,
    pub offset: u64,
    pub type_info: Option<u64>,
    pub class: Option<u64>,
}

/// What names a field offset of a class: a field or a property, and what its value is: an object
/// of a class, a record held in place, or the address of a record (a typed pointer), each record by
/// the address of its RTTI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Member<'a> {
    pub name: &'a str,
    pub class: Option<u64>,
    pub record: Option<u64>,
    pub points_to: Option<u64>,
    /// The class of the objects a dynamic array it holds points to, by VMT (from DWARF).
    pub elements: Option<u64>,
}

/// One class: where its VMT is and what its RTTI says.
#[derive(Clone, Debug)]
pub struct Class {
    pub vmt: u64,
    pub name: String,
    pub instance_size: u64,
    /// The parent's VMT.
    pub parent: Option<u64>,
    pub unit: Option<String>,
    /// The class's own RTTI.
    pub type_info: u64,
    pub properties: Vec<Property>,
    /// The fields its field table names (`vmtFieldTable`).
    pub fields: Vec<Field>,
    /// The virtual methods, slot 0 at `vmtMethodStart`.
    pub methods: Vec<u64>,
    /// The published methods its method table (`vmtMethodTable`) names, with their code.
    pub published: Vec<(String, u64)>,
}

/// The classes of a Free Pascal binary, by VMT and by name.
#[derive(Default)]
pub struct Classes {
    all: BTreeMap<u64, Class>,
    by_name: HashMap<String, u64>,
    /// The VMT of the class whose RTTI is at an address.
    by_type: HashMap<u64, u64>,
    /// The record types of fields, by their RTTI.
    records: HashMap<u64, rtti::Record>,
    /// The record a typed pointer type (`^TOrder`) points to, both by their RTTI.
    pointers: HashMap<u64, u64>,
    /// The fields the DWARF of a class names, with the VMT of the elements of a dynamic array of
    /// objects, by the class's VMT.
    dwarf_fields: HashMap<u64, Vec<(Field, Option<u64>)>>,
    /// The class each function with code returns an object of, by VMT, by the function's start.
    results: HashMap<u64, u64>,
    /// The offsets each class has a field at, by VMT, once asked (`stated`).
    starts: std::sync::OnceLock<Vec<(u64, std::collections::BTreeSet<u64>)>>,
}

impl Classes {
    /// Every VMT in the data of `image` whose RTTI is a `tkClass` of the same name.
    pub fn scan(image: &Image) -> Self {
        let mut by_vmt = BTreeMap::new();
        for segment in image.metadata.load_segments.iter().filter(|segment| !segment.executable) {
            let start = segment.va.next_multiple_of(8);
            let end = segment.va.saturating_add(segment.file_size).saturating_sub(METHOD_START);
            let mut va = start;
            while va < end {
                if let Some(class) = vmt_at(image, va) {
                    by_vmt.insert(va, class);
                }
                va += 8;
            }
        }
        // `vParentRef` points at the variable holding the parent's VMT (FPC 3.0: at the VMT).
        let parents: Vec<(u64, u64)> = by_vmt
            .iter()
            .filter_map(|(&vmt, _)| {
                let reference = image.read_u64(vmt + PARENT).filter(|&r| r != 0)?;
                let parent = if by_vmt.contains_key(&reference) { reference } else { image.read_u64(reference)? };
                by_vmt.contains_key(&parent).then_some((vmt, parent))
            })
            .collect();
        for (vmt, parent) in parents {
            if let Some(class) = by_vmt.get_mut(&vmt) {
                class.parent = Some(parent);
            }
        }
        let code = &image.metadata.code_ranges;
        // A field or property whose type is a class: its RTTI is that class's.
        let class_of: HashMap<u64, u64> = by_vmt.values().map(|class| (class.type_info, class.vmt)).collect();
        for class in by_vmt.values_mut() {
            class.methods = (0..MAX_SLOTS)
                .map_while(|slot| {
                    let target = image.read_u64(class.vmt + METHOD_START + slot * 8)?;
                    code.iter().any(|range| range.contains(&target)).then_some(target)
                })
                .collect();
            for field in &mut class.fields {
                field.class = field.class.or_else(|| class_of.get(&field.type_info?).copied());
            }
            class.published = image
                .read_u64(class.vmt + METHOD_TABLE)
                .filter(|&table| table != 0)
                .map(|table| rtti::method_table(image, table, code))
                .unwrap_or_default();
        }
        let (records, pointers) = records(image, &by_vmt, &class_of);
        let by_name = by_vmt.iter().map(|(&vmt, class)| (class.name.clone(), vmt)).collect();
        let mut classes = Self { all: by_vmt, by_name, by_type: class_of, records, pointers, ..Self::default() };
        classes.add_dwarf(&dwarf_types::read(image));
        classes
    }

    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    /// Classes another runtime describes (Unity IL2CPP), keyed by their `vmt`.
    pub fn from_classes(classes: Vec<Class>) -> Self {
        let all: BTreeMap<u64, Class> = classes.into_iter().map(|class| (class.vmt, class)).collect();
        let by_name = all.iter().map(|(&vmt, class)| (class.name.clone(), vmt)).collect();
        Self { all, by_name, ..Self::default() }
    }

    pub fn iter(&self) -> impl Iterator<Item = &Class> {
        self.all.values()
    }

    pub fn at(&self, vmt: u64) -> Option<&Class> {
        self.all.get(&vmt)
    }

    pub fn named(&self, name: &str) -> Option<&Class> {
        self.all.get(self.by_name.get(name)?)
    }

    /// The class and its ancestors, the class first.
    pub fn lineage(&self, vmt: u64) -> impl Iterator<Item = &Class> {
        let mut next = self.at(vmt);
        let mut seen = 0;
        std::iter::from_fn(move || {
            let class = next.filter(|_| seen < 256)?;
            seen += 1;
            next = class.parent.and_then(|parent| self.at(parent));
            Some(class)
        })
    }

    /// What names each field offset of a class and its ancestors: the field the RTTI names, else
    /// a published property that reads or writes it. The class's own names win over an ancestor's.
    pub fn fields(&self, vmt: u64) -> BTreeMap<u64, Member<'_>> {
        let mut fields = BTreeMap::new();
        for class in self.lineage(vmt) {
            for field in &class.fields {
                let record = field.type_info.filter(|type_info| self.records.contains_key(type_info));
                let points_to = field.type_info.and_then(|type_info| self.pointee(type_info));
                fields.entry(field.offset).or_insert(Member {
                    name: field.name.as_str(),
                    class: field.class,
                    record,
                    points_to,
                    elements: None,
                });
            }
            for property in &class.properties {
                let class = property.type_info.and_then(|type_info| self.by_type_info(type_info));
                for offset in [property.read, property.write].into_iter().flatten() {
                    fields.entry(offset).or_insert(Member {
                        name: property.name.as_str(),
                        class,
                        record: None,
                        points_to: None,
                        elements: None,
                    });
                }
            }
        }
        // The DWARF names what the RTTI does not (`FList`, a public `Price`), and its element types.
        for class in self.lineage(vmt) {
            for (field, elements) in self.dwarf_fields.get(&class.vmt).into_iter().flatten() {
                let member = fields.entry(field.offset).or_insert(Member {
                    name: field.name.as_str(),
                    class: field.class,
                    record: None,
                    points_to: None,
                    elements: None,
                });
                member.elements = member.elements.or(*elements);
            }
        }
        fields
    }

    /// The record type whose RTTI is at `type_info`.
    pub fn record(&self, type_info: u64) -> Option<&rtti::Record> {
        self.records.get(&type_info)
    }

    /// The record a typed pointer type whose RTTI is at `type_info` points to.
    pub fn pointee(&self, type_info: u64) -> Option<u64> {
        self.pointers.get(&type_info).copied()
    }

    /// The class whose RTTI is at `type_info`.
    fn by_type_info(&self, type_info: u64) -> Option<u64> {
        self.by_type.get(&type_info).copied()
    }
}

/// The most record types read from one binary.
const MAX_RECORDS: usize = 1 << 16;

/// The record types the fields of `classes` hold or point to, and those their fields hold or point
/// to in turn, by RTTI, with the typed pointers; each field of one that is a class says so.
fn records(
    image: &Image,
    classes: &BTreeMap<u64, Class>,
    class_of: &HashMap<u64, u64>,
) -> (HashMap<u64, rtti::Record>, HashMap<u64, u64>) {
    let mut records = HashMap::new();
    let mut pointers = HashMap::new();
    let mut pending: Vec<u64> =
        classes.values().flat_map(|class| &class.fields).filter_map(|field| field.type_info).collect();
    let mut seen = std::collections::HashSet::new();
    while let Some(type_info) = pending.pop() {
        if records.len() >= MAX_RECORDS || !seen.insert(type_info) || class_of.contains_key(&type_info) {
            continue;
        }
        if let Some(target) = rtti::pointer_target(image, type_info) {
            pointers.insert(type_info, target);
            pending.push(target);
            continue;
        }
        let Some(mut record) = rtti::record(image, type_info) else { continue };
        for field in &mut record.fields {
            field.class = field.type_info.and_then(|type_info| class_of.get(&type_info).copied());
            pending.extend(field.type_info);
        }
        records.insert(type_info, record);
    }
    // A pointer is kept only when what it points to reads as a record.
    pointers.retain(|_, target| records.contains_key(target));
    (records, pointers)
}

/// The classes of `image`, scanned once; none unless it was built by Free Pascal or Delphi.
pub fn classes(image: &Image) -> Option<&Classes> {
    // A Unity IL2CPP game's types, from its metadata (#350).
    if let Some(il2cpp) = crate::il2cpp::il2cpp(image) {
        let classes = il2cpp.classes();
        return (!classes.is_empty()).then_some(classes);
    }
    if image.metadata.pascal == Pascal::None || image.metadata.arm64 {
        return None;
    }
    let classes = image.metadata.pascal_classes.get_or_init(|| {
        if image.metadata.pascal == Pascal::Delphi { delphi::scan(image) } else { Classes::scan(image) }
    });
    (!classes.is_empty()).then_some(classes)
}

/// What a Pascal address is: the class whose VMT it is, or `TypeInfo(Name)` for a type's RTTI
/// of a kind code passes to the runtime (#342).
pub fn address_note(image: &Image, va: u64) -> Option<String> {
    if image.metadata.pascal == Pascal::None || image.metadata.arm64 {
        return None;
    }
    if let Some(class) = classes(image).and_then(|classes| classes.at(va)) {
        return Some(class.name.clone());
    }
    // Delphi keeps RTTI in `.text`: a function's first bytes are no type's.
    if image.function_at(va).is_some_and(|function| function.start == va) {
        return None;
    }
    rtti::type_info_name(image, va).map(|name| format!("TypeInfo({name})"))
}

/// The class whose VMT is at `va`, when everything a VMT holds agrees.
fn vmt_at(image: &Image, va: u64) -> Option<Class> {
    let size = image.read_u64(va)?;
    if size == 0 || size > MAX_INSTANCE || image.read_u64(va + 8)? != size.wrapping_neg() {
        return None;
    }
    let name = rtti::short_string(image, image.read_u64(va + CLASS_NAME)?)?;
    let type_info = image.read_u64(va + TYPE_INFO)?;
    if image.read(type_info, 1)?.first() != Some(&TK_CLASS) || rtti::short_string(image, type_info + 1)? != name {
        return None;
    }
    let (unit, properties) = rtti::class_data(image, va, type_info, &name).unwrap_or_default();
    let fields = image
        .read_u64(va + FIELD_TABLE)
        .filter(|&table| table != 0)
        .map(|table| rtti::field_table(image, table, size))
        .unwrap_or_default();
    Some(Class {
        vmt: va,
        name,
        instance_size: size,
        parent: None,
        unit,
        type_info,
        properties,
        fields,
        methods: Vec::new(),
        published: Vec::new(),
    })
}

/// The VMT offset of virtual slot 0 (`+0x60` in Free Pascal, `+0` in Delphi), and the names of
/// the slots every class has from `TObject` (Delphi keeps those at negative offsets).
pub fn slot_layout(image: &Image) -> (u64, &'static [&'static str]) {
    if image.metadata.pascal == Pascal::Delphi { (0, &[]) } else { (METHOD_START, &cli::TOBJECT_SLOTS) }
}

/// The most methods a virtual slot note names; the rest are counted.
const SHOWN_TARGETS: usize = 4;

/// What a call through the VMT at `offset` reaches: `virtual slot 13 (+0xc8): TShape.Area,
/// TCircle.Area`, the methods of every class with that slot (the object's class is not known).
pub fn slot_note(image: &Image, classes: &Classes, offset: u64) -> Option<String> {
    let (start, standard_names) = slot_layout(image);
    let slot = offset.checked_sub(start).filter(|at| at % 8 == 0)? / 8;
    let mut targets: Vec<u64> =
        classes.iter().filter_map(|class| class.methods.get(usize::try_from(slot).ok()?).copied()).collect();
    targets.sort_unstable();
    targets.dedup();
    if targets.is_empty() {
        return None;
    }
    let standard = standard_names.get(usize::try_from(slot).ok()?).map_or_else(String::new, |name| format!(", {name}"));
    let mut shown: Vec<String> = targets
        .iter()
        .take(SHOWN_TARGETS)
        .map(|&target| crate::names::at(image, target).map_or_else(|| format!("{target:#x}"), crate::names::shown))
        .collect();
    if targets.len() > SHOWN_TARGETS {
        shown.push(format!("{} more", targets.len() - SHOWN_TARGETS));
    }
    Some(format!("virtual slot {slot} (+{offset:#x}{standard}): {}", shown.join(", ")))
}

/// The class a method belongs to, from its qualified name (`TShape.Area`). A routine nested in a
/// method (`TShape.Area.Inner`) is not one: its first argument is the frame of the method.
pub fn method_class<'a>(classes: &'a Classes, name: &str) -> Option<&'a Class> {
    // `Namespace.Type::Method` (IL2CPP) or `TClass.Method` (Pascal).
    let (class, _) = name.rsplit_once("::").or_else(|| name.rsplit_once('.'))?;
    classes.named(class)
}

#[cfg(test)]
mod tests;
