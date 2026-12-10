/*
 * XRef — enum members by value: the assembly's own enum types and common library enums (#400)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! IL has no enum constants: `ConsoleColor.Green` is `ldc.i4.s 10`. An enum type the assembly
//! defines keeps its members as literal static fields whose values are rows of the `Constant`
//! table; an enum of another assembly is not described here, so common enums of the base class
//! library are listed below with their documented values.

use std::collections::HashMap;

use super::assembly::Assembly;
use super::tables::{FIELD, table_of};

/// The `Constant` table.
const CONSTANT: usize = 0x0b;

/// Members by value, in declaration order.
pub type Members = Vec<(i64, String)>;

/// Common enums of the base class library, by full name, with their members' values.
const LIBRARY: &[(&str, &[(i64, &str)])] = &[
    (
        "System.ConsoleColor",
        &[
            (0, "Black"),
            (1, "DarkBlue"),
            (2, "DarkGreen"),
            (3, "DarkCyan"),
            (4, "DarkRed"),
            (5, "DarkMagenta"),
            (6, "DarkYellow"),
            (7, "Gray"),
            (8, "DarkGray"),
            (9, "Blue"),
            (10, "Green"),
            (11, "Cyan"),
            (12, "Red"),
            (13, "Magenta"),
            (14, "Yellow"),
            (15, "White"),
        ],
    ),
    (
        "System.StringComparison",
        &[
            (0, "CurrentCulture"),
            (1, "CurrentCultureIgnoreCase"),
            (2, "InvariantCulture"),
            (3, "InvariantCultureIgnoreCase"),
            (4, "Ordinal"),
            (5, "OrdinalIgnoreCase"),
        ],
    ),
    ("System.StringSplitOptions", &[(0, "None"), (1, "RemoveEmptyEntries"), (2, "TrimEntries")]),
    (
        "System.DayOfWeek",
        &[
            (0, "Sunday"),
            (1, "Monday"),
            (2, "Tuesday"),
            (3, "Wednesday"),
            (4, "Thursday"),
            (5, "Friday"),
            (6, "Saturday"),
        ],
    ),
    ("System.DateTimeKind", &[(0, "Unspecified"), (1, "Utc"), (2, "Local")]),
    (
        "System.MidpointRounding",
        &[(0, "ToEven"), (1, "AwayFromZero"), (2, "ToZero"), (3, "ToNegativeInfinity"), (4, "ToPositiveInfinity")],
    ),
    ("System.UriKind", &[(0, "RelativeOrAbsolute"), (1, "Absolute"), (2, "Relative")]),
    (
        "System.IO.FileMode",
        &[(1, "CreateNew"), (2, "Create"), (3, "Open"), (4, "OpenOrCreate"), (5, "Truncate"), (6, "Append")],
    ),
    ("System.IO.FileAccess", &[(1, "Read"), (2, "Write"), (3, "ReadWrite")]),
    (
        "System.IO.FileShare",
        &[(0, "None"), (1, "Read"), (2, "Write"), (3, "ReadWrite"), (4, "Delete"), (16, "Inheritable")],
    ),
    ("System.IO.SeekOrigin", &[(0, "Begin"), (1, "Current"), (2, "End")]),
    ("System.Diagnostics.ProcessWindowStyle", &[(0, "Normal"), (1, "Hidden"), (2, "Minimized"), (3, "Maximized")]),
    ("System.Net.WebSockets.WebSocketMessageType", &[(0, "Text"), (1, "Binary"), (2, "Close")]),
    (
        "System.Threading.Tasks.TaskStatus",
        &[
            (0, "Created"),
            (1, "WaitingForActivation"),
            (2, "WaitingToRun"),
            (3, "Running"),
            (4, "WaitingForChildrenToComplete"),
            (5, "RanToCompletion"),
            (6, "Canceled"),
            (7, "Faulted"),
        ],
    ),
];

/// The value of a `Constant` row's blob, read as its element type says.
fn value(kind: u32, blob: &[u8]) -> Option<i64> {
    let bytes = |count: usize| -> Option<[u8; 8]> {
        let mut out = [0_u8; 8];
        out[..count].copy_from_slice(blob.get(..count)?);
        Some(out)
    };
    Some(match kind {
        // bool, i1, u1
        0x02 | 0x05 => i64::from(*blob.first()?),
        0x04 => i64::from(i8::from_le_bytes([*blob.first()?])),
        // char, i2, u2
        0x03 | 0x07 => i64::from(u16::from_le_bytes(blob.get(..2)?.try_into().ok()?)),
        0x06 => i64::from(i16::from_le_bytes(blob.get(..2)?.try_into().ok()?)),
        0x08 => i64::from(i32::from_le_bytes(blob.get(..4)?.try_into().ok()?)),
        0x09 => i64::from(u32::from_le_bytes(blob.get(..4)?.try_into().ok()?)),
        0x0a | 0x0b => i64::from_le_bytes(bytes(8)?),
        _ => return None,
    })
}

/// Every enum type the assembly defines, by full name, with its members by value.
pub fn own(assembly: &Assembly) -> HashMap<String, Members> {
    let t = &assembly.md.tables;
    // The constant of each field, read once.
    let mut constants: HashMap<u32, (u32, u32)> = HashMap::new();
    for row in 1..=t.rows[CONSTANT] {
        let parent = t.coded(CONSTANT, row, 1);
        if table_of(parent) == FIELD {
            constants.insert(parent, (t.get(CONSTANT, row, 0) & 0xff, t.get(CONSTANT, row, 2)));
        }
    }
    let mut enums = HashMap::new();
    for ty in &assembly.types {
        if ty.extends == 0 || assembly.type_name(ty.extends) != "System.Enum" {
            continue;
        }
        let members: Members = ty
            .fields
            .clone()
            .filter_map(|row| assembly.fields.get(row as usize - 1))
            // Literal fields; the instance field `value__` holds the value.
            .filter(|field| field.flags & 0x40 != 0)
            .filter_map(|field| {
                let &(kind, blob) = constants.get(&field.token)?;
                Some((value(kind, assembly.md.heaps.blob(blob))?, field.name.clone()))
            })
            .collect();
        enums.insert(assembly.type_name(ty.token), members);
    }
    enums
}

/// The members of a library enum by its full name.
pub fn library(name: &str) -> Option<Members> {
    let (_, members) = LIBRARY.iter().find(|(full, _)| *full == name)?;
    Some(members.iter().map(|(value, member)| (*value, (*member).to_owned())).collect())
}

/// `number` as a member of the enum `short` (its name without namespace): the member with that
/// value, the members whose bits make it up when every member is one bit, or a cast.
pub fn member_text(short: &str, members: &Members, number: i64) -> String {
    if let Some((_, name)) = members.iter().find(|(value, _)| *value == number) {
        return format!("{short}.{name}");
    }
    let flags = members.iter().all(|(value, _)| *value == 0 || (*value > 0 && value.count_ones() == 1));
    if flags && number > 0 {
        let parts: Vec<&(i64, String)> =
            members.iter().filter(|(value, _)| *value != 0 && number & value == *value).collect();
        if parts.iter().fold(0, |bits, (value, _)| bits | value) == number {
            return parts.iter().map(|(_, name)| format!("{short}.{name}")).collect::<Vec<_>>().join(" | ");
        }
    }
    if number == 0 { "0".to_owned() } else { format!("({short}){number}") }
}
