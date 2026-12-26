/*
 * XRef — `xref classes`: the Free Pascal classes of a binary (#276)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use std::io::Write;

use crate::commands::Res;
use crate::image::Image;

/// The virtual methods every class has from `TObject`, by slot.
pub const TOBJECT_SLOTS: [&str; 13] = [
    "Destroy",
    "NewInstance",
    "FreeInstance",
    "SafeCallException",
    "DefaultHandler",
    "AfterConstruction",
    "BeforeDestruction",
    "DefaultHandlerStr",
    "Dispatch",
    "DispatchStr",
    "Equals",
    "GetHashCode",
    "ToString",
];

/// What `classes` lists under each class.
#[derive(Clone, Copy, Default)]
pub struct Show {
    pub properties: bool,
    pub methods: bool,
    pub fields: bool,
}

/// The classes whose name contains `pattern`, or is `pattern` with `exact`, with their published
/// properties, virtual methods and fields when asked.
pub fn run(image: &Image, pattern: Option<&str>, exact: bool, show: Show, out: &mut dyn Write) -> Res {
    let wanted = |name: &str| pattern.is_none_or(|p| if exact { name == p } else { name.contains(p) });
    let Show { properties, methods, fields } = show;
    let Some(classes) = super::classes(image) else {
        writeln!(out, "no Free Pascal classes or records: no VMT whose class RTTI names it")?;
        return Ok(());
    };
    let mut shown = 0_usize;
    for class in classes.iter().filter(|class| wanted(&class.name)) {
        let parent = class.parent.and_then(|vmt| classes.at(vmt)).map_or("-", |parent| parent.name.as_str());
        let plural = |count: usize, one: &str, many: &str| format!("{count} {}", if count == 1 { one } else { many });
        // Only a class with a field table has fields to count.
        let field_count = if class.fields.is_empty() {
            String::new()
        } else {
            format!("  {}", plural(class.fields.len(), "field", "fields"))
        };
        writeln!(
            out,
            "{:#x}  {}  size {:#x}  parent {parent}  unit {}  {}{field_count}  {}",
            class.vmt,
            class.name,
            class.instance_size,
            class.unit.as_deref().unwrap_or("-"),
            plural(class.properties.len(), "property", "properties"),
            plural(class.methods.len(), "virtual method", "virtual methods"),
        )?;
        if fields {
            for field in &class.fields {
                writeln!(out, "  +{:#x}  {}{}", field.offset, field.name, field_type(image, classes, field))?;
            }
        }
        if properties {
            for property in &class.properties {
                let field =
                    |offset: Option<u64>| offset.map_or_else(|| "method".to_owned(), |at| format!("field {at:#x}"));
                writeln!(out, "  {}  read {}  write {}", property.name, field(property.read), field(property.write))?;
            }
        }
        if methods {
            let (start, standard_names) = super::slot_layout(image);
            for (slot, &target) in class.methods.iter().enumerate() {
                let standard = standard_names.get(slot).map_or_else(String::new, |name| format!("  ({name})"));
                writeln!(
                    out,
                    "  slot {slot} +{:#x}  {target:#x}{}{standard}",
                    start + slot as u64 * 8,
                    crate::names::suffix(image, target)
                )?;
            }
        }
        shown += 1;
    }
    let records = records(image, classes, &wanted, fields, out)?;
    write!(out, "{shown} {}", if shown == 1 { "class" } else { "classes" })?;
    if records > 0 {
        write!(out, ", {records} {}", if records == 1 { "record" } else { "records" })?;
    }
    writeln!(out)?;
    Ok(())
}

/// What a field holds, as `classes --fields` says: `  TMarket`, `  TPrice (record, 0x28 bytes, 5
/// named)`, or the name of its type.
fn field_type(image: &Image, classes: &super::Classes, field: &super::Field) -> String {
    if let Some(class) = field.class.and_then(|vmt| classes.at(vmt)) {
        return format!("  {}", class.name);
    }
    // A record the field holds: what `c` names inside it.
    if let Some(record) = field.type_info.and_then(|type_info| classes.record(type_info)) {
        return format!("  {} (record, {:#x} bytes, {} named)", record.name, record.size, record.fields.len());
    }
    let name = field.type_info.and_then(|type_info| super::rtti::type_name(image, type_info));
    name.map_or_else(String::new, |name| format!("  {name}"))
}

/// The record types whose name `wanted` takes, each with the global records of that type, and its
/// fields when asked (#450); how many.
fn records(
    image: &Image,
    classes: &super::Classes,
    wanted: &dyn Fn(&str) -> bool,
    fields: bool,
    out: &mut dyn Write,
) -> Result<usize, Box<dyn std::error::Error>> {
    let records: Vec<_> = classes.records().into_iter().filter(|(_, record)| wanted(&record.name)).collect();
    if records.is_empty() {
        return Ok(0);
    }
    let globals = classes.globals(image);
    for (type_info, record) in &records {
        let count = record.fields.len();
        write!(out, "{type_info:#x}  {}  record  size {:#x}  ", record.name, record.size)?;
        write!(out, "{count} {}", if count == 1 { "field" } else { "fields" })?;
        let places: Vec<String> =
            globals.iter().filter(|(_, of)| *of == type_info).map(|(at, _)| format!("{at:#x}")).collect();
        if !places.is_empty() {
            write!(out, "  global at {}", places.join(", "))?;
        }
        writeln!(out)?;
        if fields {
            for field in &record.fields {
                writeln!(out, "  +{:#x}  {}{}", field.offset, field.name, field_type(image, classes, field))?;
            }
        }
    }
    Ok(records.len())
}
