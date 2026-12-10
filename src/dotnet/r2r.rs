/*
 * XRef — ReadyToRun: the native code of a .NET assembly and the methods it was compiled from (#343)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A `ReadyToRun` image carries native code beside the IL. The CLI header's managed native header
//! points at the `RTR` header: a version and a list of sections. `RuntimeFunctions` lists the
//! native functions (begin, end and unwind data on x86-64; begin and unwind data on arm64), and
//! `MethodDefEntryPoints` is a native-format array indexed by `MethodDef` row whose entries give the
//! index of each method's first runtime function. The machine field of such an image is the
//! architecture's combined by XOR with a value for the target OS.

use super::layout::Layout;

/// `READYTORUN_SIGNATURE`: "RTR".
const SIGNATURE: u32 = 0x0052_5452;
const RUNTIME_FUNCTIONS: u32 = 102;
const METHOD_DEF_ENTRY_POINTS: u32 = 103;
const INSTANCE_METHOD_ENTRY_POINTS: u32 = 109;
/// The values the machine field is combined by XOR with for each OS: none (Windows), Apple, Linux, FreeBSD
/// and NetBSD.
const OS_KEYS: [u16; 5] = [0, 0x4644, 0x7b79, 0xadc4, 0x1993];

/// The architecture of a `ReadyToRun` image's native code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Machine {
    X64,
    Arm64,
    Other(u16),
}

impl Machine {
    pub const fn name(self) -> &'static str {
        match self {
            Self::X64 => "x86-64",
            Self::Arm64 => "arm64",
            Self::Other(_) => "another architecture",
        }
    }
}

/// The native code of a `ReadyToRun` image.
#[derive(Debug)]
pub struct ReadyToRun {
    pub version: (u16, u16),
    pub machine: Machine,
    /// `(begin, end)` RVAs of every runtime function; the end of an arm64 function is where the
    /// next one begins.
    pub functions: Vec<(u32, u32)>,
    /// `(MethodDef row, index in functions)` of every method compiled to native code.
    pub entry_points: Vec<(u32, usize)>,
    /// The instantiations of generic methods compiled to native code.
    pub instances: Vec<Instance>,
}

/// One instantiation of a generic method (or a method of a generic type) and its code.
#[derive(Debug)]
pub struct Instance {
    /// Its `ReadyToRun` method signature: flags, owner type, token, type arguments.
    pub sig: Vec<u8>,
    /// The index of its first runtime function.
    pub function: usize,
}

/// The machine a (possibly OS-keyed) machine field names.
pub fn machine(field: u16) -> Machine {
    for key in OS_KEYS {
        match field ^ key {
            0x8664 => return Machine::X64,
            0xaa64 => return Machine::Arm64,
            _ => {}
        }
    }
    Machine::Other(field)
}

/// Whether an image's machine field names Windows: not keyed with another OS.
pub fn for_windows(layout: &Layout) -> bool {
    matches!(layout.machine, 0x8664 | 0xaa64 | 0x014c) || machine(layout.machine) == Machine::Other(layout.machine)
}

/// The `ReadyToRun` data of an image whose managed native header is at `(rva, size)`.
pub fn parse(layout: &Layout, data: &[u8], (rva, size): (u32, u32), methods: u32) -> Option<ReadyToRun> {
    let header = layout.bytes(data, (rva, size.max(16)))?;
    let word = |at: usize| Some(u32::from_le_bytes(header.get(at..at + 4)?.try_into().ok()?));
    if word(0)? != SIGNATURE {
        return None;
    }
    let version = (
        u16::from_le_bytes(header.get(4..6)?.try_into().ok()?),
        u16::from_le_bytes(header.get(6..8)?.try_into().ok()?),
    );
    let count = word(12)? as usize;
    let all = layout.bytes(data, (rva, 16 + u32::try_from(count.checked_mul(12)?).ok()?))?;
    let section = |wanted: u32| {
        (0..count).find_map(|index| {
            let at = 16 + index * 12;
            let field =
                |offset: usize| u32::from_le_bytes(all[at + offset..at + offset + 4].try_into().unwrap_or_default());
            (field(0) == wanted).then(|| (field(4), field(8)))
        })
    };
    let machine = machine(layout.machine);
    let functions = section(RUNTIME_FUNCTIONS)
        .and_then(|range| layout.bytes(data, range))
        .map(|table| runtime_functions(table, machine))
        .unwrap_or_default();
    let reader = Reader { layout, data };
    let entry_points = section(METHOD_DEF_ENTRY_POINTS)
        .map(|(array, _)| (1..=methods).filter_map(|row| Some((row, reader.entry_point(array, row - 1)?))).collect())
        .unwrap_or_default();
    let instances = section(INSTANCE_METHOD_ENTRY_POINTS)
        .map(|(table, _)| super::r2r_instances::read(&reader, table))
        .unwrap_or_default();
    Some(ReadyToRun { version, machine, functions, entry_points, instances })
}

/// The runtime functions of a table: 12-byte entries on x86-64, 8-byte ones on arm64.
fn runtime_functions(table: &[u8], machine: Machine) -> Vec<(u32, u32)> {
    let word = |chunk: &[u8], at: usize| u32::from_le_bytes(chunk[at..at + 4].try_into().unwrap_or_default());
    if machine == Machine::X64 {
        return table.as_chunks::<12>().0.iter().map(|entry| (word(entry, 0), word(entry, 4))).collect();
    }
    let begins: Vec<u32> = table.as_chunks::<8>().0.iter().map(|entry| word(entry, 0)).collect();
    begins
        .iter()
        .enumerate()
        .map(|(index, &begin)| {
            (begin, begins.get(index + 1).copied().filter(|&next| next > begin).unwrap_or(begin + 4))
        })
        .collect()
}

/// Reads the native format (`CoreCLR`'s `NativeReader`) at RVAs of the image.
pub struct Reader<'a> {
    layout: &'a Layout,
    data: &'a [u8],
}

impl Reader<'_> {
    pub fn byte(&self, rva: u32) -> Option<u32> {
        Some(u32::from(*self.data.get(self.layout.offset(rva)?)?))
    }

    /// The image's bytes from `rva` to the end of its file.
    pub fn rest(&self, rva: u32) -> Option<&[u8]> {
        self.data.get(self.layout.offset(rva)?..)
    }

    /// A native-format signed number at `rva`: its value and the RVA after it.
    pub fn signed(&self, rva: u32) -> Option<(i32, u32)> {
        let (raw, after) = self.unsigned(rva)?;
        let bits = match after - rva {
            1 => 7,
            2 => 14,
            3 => 21,
            4 => 28,
            _ => return Some((raw.cast_signed(), after)),
        };
        // Sign-extend the value's top bit.
        let shift = 32 - bits;
        Some((((raw << shift).cast_signed()) >> shift, after))
    }

    /// A native-format unsigned number at `rva`: its value and the RVA after it.
    pub fn unsigned(&self, rva: u32) -> Option<(u32, u32)> {
        let first = self.byte(rva)?;
        let next = |index: u32| self.byte(rva + index);
        Some(if first & 1 == 0 {
            (first >> 1, rva + 1)
        } else if first & 2 == 0 {
            ((first >> 2) | (next(1)? << 6), rva + 2)
        } else if first & 4 == 0 {
            ((first >> 3) | (next(1)? << 5) | (next(2)? << 13), rva + 3)
        } else if first & 8 == 0 {
            ((first >> 4) | (next(1)? << 4) | (next(2)? << 12) | (next(3)? << 20), rva + 4)
        } else if first & 16 == 0 {
            (next(1)? | (next(2)? << 8) | (next(3)? << 16) | (next(4)? << 24), rva + 5)
        } else {
            return None;
        })
    }

    /// Element `index` of the native array at `array`: the RVA of its data.
    fn array_at(&self, array: u32, index: u32) -> Option<u32> {
        const BLOCK: u32 = 16;
        let (header, base) = self.unsigned(array)?;
        if index >= header >> 2 {
            return None;
        }
        let width = 1_u32 << (header & 3);
        let slot = base + width * (index / BLOCK);
        let mut offset = match width {
            1 => self.byte(slot)?,
            2 => self.byte(slot)? | (self.byte(slot + 1)? << 8),
            _ => (0..4).try_fold(0, |value, i| Some(value | (self.byte(slot + i)? << (8 * i))))?,
        } + base;
        let mut bit = BLOCK >> 1;
        while bit > 0 {
            let (value, after) = self.unsigned(offset)?;
            if index & bit != 0 {
                if value & 2 != 0 {
                    offset += value >> 2;
                    bit >>= 1;
                    continue;
                }
            } else if value & 1 != 0 {
                offset = after;
                bit >>= 1;
                continue;
            }
            // A leaf for one index of the block.
            if value.trailing_zeros() >= 2 && value >> 2 == index & (BLOCK - 1) {
                return Some(after);
            }
            return None;
        }
        Some(offset)
    }

    /// The runtime function index of `MethodDef` `index` (row - 1).
    fn entry_point(&self, array: u32, index: u32) -> Option<usize> {
        let at = self.array_at(array, index)?;
        let (id, _) = self.unsigned(at)?;
        let function = if id & 1 != 0 { id >> 2 } else { id >> 1 };
        Some(function as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::super::layout::{Layout, Section};
    use super::{Machine, Reader, machine, runtime_functions};

    #[test]
    fn os_keyed_machines() {
        assert_eq!(machine(0x8664), Machine::X64);
        assert_eq!(machine(0x8664 ^ 0x7b79), Machine::X64);
        assert_eq!(machine(0xaa64 ^ 0x4644), Machine::Arm64);
        assert_eq!(machine(0x014c), Machine::Other(0x014c));
    }

    /// The native format: numbers of one to five bytes, and a one-element native array whose
    /// entry names runtime function 5.
    #[test]
    fn native_numbers_and_arrays() {
        // Array header (1 element, 1-byte block offsets), block offset 1, a leaf for index 0, then
        // the entry: id 10 (function 5, no fixups). From byte 4: 300 in two bytes, -3 in one.
        let data = [8, 1, 0, 20, 0xb1, 0x04, 0xfa];
        let layout =
            Layout { sections: vec![Section { rva: 0, virtual_size: 7, offset: 0, raw_size: 7 }], ..Layout::default() };
        let reader = Reader { layout: &layout, data: &data };
        assert_eq!(reader.entry_point(0, 0), Some(5));
        assert_eq!(reader.entry_point(0, 1), None, "past the array");
        assert_eq!(reader.unsigned(4), Some((300, 6)));
        assert_eq!(reader.signed(6), Some((-3, 7)));
    }

    #[test]
    fn x64_functions_carry_their_ends_and_arm64_ones_end_at_the_next() {
        let x64 = [0x10, 0, 0, 0, 0x20, 0, 0, 0, 0x99, 0, 0, 0];
        assert_eq!(runtime_functions(&x64, Machine::X64), [(0x10, 0x20)]);
        let arm64 = [0x10, 0, 0, 0, 0x99, 0, 0, 0, 0x30, 0, 0, 0, 0x99, 0, 0, 0];
        assert_eq!(runtime_functions(&arm64, Machine::Arm64), [(0x10, 0x30), (0x30, 0x34)]);
    }
}
