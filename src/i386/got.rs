/*
 * XRef — the global offset table of a 32-bit ELF file
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Position-independent i386 code counts its addresses from the global offset table. The program headers say
//! where it is, also in a file without sections.

use std::ops::Range;

/// What the program headers of an i386 ELF file say about its tables of addresses.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Got {
    /// `_GLOBAL_OFFSET_TABLE_`, which the stubs of imports find in `ebx`.
    pub base: Option<u64>,
    /// The table and the data that the loader makes read-only: an address in them is the same in every run.
    pub constant: Vec<Range<u64>>,
    /// Whether the loader fills in addresses.
    pub dynamic: bool,
}

const PT_DYNAMIC: u32 = 2;
const PT_GNU_RELRO: u32 = 0x6474_e552;
const DT_PLTGOT: u32 = 3;

impl Got {
    /// The table of `file`, a 32-bit ELF file with the bytes `data`.
    pub fn of(file: &object::File<'_>, data: &[u8], metadata: &crate::image_format::Metadata) -> Option<Self> {
        use object::{Object, ObjectSection};
        let section =
            || file.section_by_name(".got").map(|section| section.address()..section.address() + section.size());
        let elf = metadata.i386 && metadata.kind == crate::image_format::Kind::Elf;
        elf.then(|| Self::read(data, section()))
    }

    /// Reads the ELF32 file `data`; `section` is its `.got`, when it has sections.
    pub fn read(data: &[u8], section: Option<Range<u64>>) -> Self {
        let word = |at: usize| Some(u32::from_le_bytes(data.get(at..at.checked_add(4)?)?.try_into().ok()?));
        let half = |at: usize| Some(u16::from_le_bytes(data.get(at..at.checked_add(2)?)?.try_into().ok()?));
        let place = |at: usize| word(at).and_then(|word| usize::try_from(word).ok());
        let mut found = Self { constant: section.into_iter().collect(), ..Self::default() };
        let (Some(table), Some(size), Some(count)) = (place(28), half(42), half(44)) else { return found };
        for index in 0..usize::from(count) {
            let header = table.saturating_add(index * usize::from(size));
            let Some(kind) = word(header) else { return found };
            let (Some(offset), Some(address)) = (place(header + 4), word(header + 8)) else { return found };
            let (Some(in_file), Some(in_memory)) = (place(header + 16), word(header + 20)) else { return found };
            match kind {
                PT_DYNAMIC => {
                    found.dynamic = true;
                    let entries = (0..in_file / 8).map(|entry| offset.saturating_add(entry * 8));
                    let mut entries = entries.map_while(|at| Some((word(at)?, word(at.checked_add(4)?)?)));
                    found.base = entries.find(|&(tag, _)| tag == DT_PLTGOT).map(|(_, value)| u64::from(value));
                }
                PT_GNU_RELRO => found.constant.push(u64::from(address)..u64::from(address) + u64::from(in_memory)),
                _ => {}
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::Got;

    #[test]
    fn a_file_that_is_cut_off_has_no_table() {
        assert_eq!(Got::read(&[], None), Got::default());
        assert_eq!(Got::read(&[0x7f; 60], None), Got::default());
    }

    #[test]
    fn the_program_headers_name_the_table() {
        let mut data = vec![0_u8; 52 + 64 + 16];
        let mut put = |at: usize, value: u32| data[at..at + 4].copy_from_slice(&value.to_le_bytes());
        put(28, 52);
        put(42, 32 | 2 << 16);
        // PT_DYNAMIC with DT_PLTGOT, and PT_GNU_RELRO.
        for (at, value) in [(52, 2), (56, 116), (60, 0x3000), (68, 16), (72, 16), (116, 3), (120, 0x3344)] {
            put(at, value);
        }
        for (at, value) in [(84, 0x6474_e552), (92, 0x3000), (104, 0x100)] {
            put(at, value);
        }
        let found = Got::read(&data, None);
        assert_eq!((found.base, found.dynamic), (Some(0x3344), true));
        assert_eq!(found.constant.first(), Some(&(0x3000..0x3100)));
    }
}
