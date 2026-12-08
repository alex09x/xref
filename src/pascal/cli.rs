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

/// The classes whose name contains `pattern`, with their published properties and virtual
/// methods when asked.
pub fn run(image: &Image, pattern: Option<&str>, properties: bool, methods: bool, out: &mut dyn Write) -> Res {
    let Some(classes) = super::classes(image) else {
        writeln!(out, "no Free Pascal classes: no VMT whose class RTTI names it")?;
        return Ok(());
    };
    let mut shown = 0_usize;
    for class in classes.iter().filter(|class| pattern.is_none_or(|p| class.name.contains(p))) {
        let parent = class.parent.and_then(|vmt| classes.at(vmt)).map_or("-", |parent| parent.name.as_str());
        let plural = |count: usize, one: &str, many: &str| format!("{count} {}", if count == 1 { one } else { many });
        writeln!(
            out,
            "{:#x}  {}  size {:#x}  parent {parent}  unit {}  {}  {}",
            class.vmt,
            class.name,
            class.instance_size,
            class.unit.as_deref().unwrap_or("-"),
            plural(class.properties.len(), "property", "properties"),
            plural(class.methods.len(), "virtual method", "virtual methods"),
        )?;
        if properties {
            for property in &class.properties {
                let field =
                    |offset: Option<u64>| offset.map_or_else(|| "method".to_owned(), |at| format!("field {at:#x}"));
                writeln!(out, "  {}  read {}  write {}", property.name, field(property.read), field(property.write))?;
            }
        }
        if methods {
            for (slot, &target) in class.methods.iter().enumerate() {
                let standard = TOBJECT_SLOTS.get(slot).map_or_else(String::new, |name| format!("  ({name})"));
                writeln!(
                    out,
                    "  slot {slot} +{:#x}  {target:#x}{}{standard}",
                    super::METHOD_START + slot as u64 * 8,
                    crate::names::suffix(image, target)
                )?;
            }
        }
        shown += 1;
    }
    writeln!(out, "{shown} {}", if shown == 1 { "class" } else { "classes" })?;
    Ok(())
}
