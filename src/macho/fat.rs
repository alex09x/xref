/*
 * XRef — universal (fat) Mach-O: the slice list and the slice that is read
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
//! A universal binary holds several thin Mach-O slices behind a big-endian header. The chosen
//! slice is copied out and read as a thin file, so every file offset a command prints is the
//! offset in that slice, as `lipo -thin` would give it.

use std::{error::Error, io::Write, sync::OnceLock};

const FAT_MAGIC: u32 = 0xcafe_babe;
const FAT_MAGIC_64: u32 = 0xcafe_babf;
const CPU_TYPE_X86_64: u32 = 0x0100_0007;
const CPU_TYPE_ARM64: u32 = 0x0100_000c;
const CPU_SUBTYPE_ARM64E: u32 = 2;
/// More slices than this is not a universal binary (a Java class file shares `0xcafebabe`).
const MAX_SLICES: u32 = 64;

/// The `--arch` the command line gave, set once before an image is read.
static ARCH: OnceLock<Option<String>> = OnceLock::new();

pub fn set_arch(arch: Option<String>) {
    let _ = ARCH.set(arch);
}

fn wanted() -> Option<&'static str> {
    ARCH.get().and_then(Option::as_deref)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slice {
    pub cputype: u32,
    pub cpusubtype: u32,
    pub offset: u64,
    pub size: u64,
    pub align: u32,
}

impl Slice {
    /// The architecture as `lipo` names it.
    pub fn name(&self) -> String {
        match (self.cputype, self.cpusubtype & 0x00ff_ffff) {
            (CPU_TYPE_X86_64, 8) => "x86_64h".to_owned(),
            (CPU_TYPE_X86_64, _) => "x86_64".to_owned(),
            (CPU_TYPE_ARM64, CPU_SUBTYPE_ARM64E) => "arm64e".to_owned(),
            (CPU_TYPE_ARM64, _) => "arm64".to_owned(),
            (7, _) => "i386".to_owned(),
            (12, _) => "arm".to_owned(),
            (18, _) => "ppc".to_owned(),
            (0x0100_0012, _) => "ppc64".to_owned(),
            (0x0200_000c, _) => "arm64_32".to_owned(),
            (cputype, subtype) => format!("cputype {cputype:#x} subtype {subtype:#x}"),
        }
    }

    /// xref reads x86-64 and arm64 (arm64e as arm64) slices.
    pub const fn supported(&self) -> bool {
        matches!(self.cputype, CPU_TYPE_X86_64 | CPU_TYPE_ARM64)
    }
}

/// The slices of a universal binary and the one that was read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Universal {
    pub slices: Vec<Slice>,
    pub selected: usize,
}

fn be32(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(data.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

fn be64(data: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(data.get(at..at.checked_add(8)?)?.try_into().ok()?))
}

/// The slices, when `data` starts with a fat header; `None` for any other input.
pub fn slices(data: &[u8]) -> Option<Result<Vec<Slice>, String>> {
    let magic = be32(data, 0)?;
    let wide = match magic {
        FAT_MAGIC => false,
        FAT_MAGIC_64 => true,
        _ => return None,
    };
    let count = be32(data, 4)?;
    if count == 0 || count > MAX_SLICES {
        return None;
    }
    let entry = if wide { 32 } else { 20 };
    let mut out = Vec::new();
    for index in 0..count as usize {
        let at = 8 + index * entry;
        let read = || -> Option<Slice> {
            let (cputype, cpusubtype) = (be32(data, at)?, be32(data, at + 4)?);
            let (offset, size, align) = if wide {
                (be64(data, at + 8)?, be64(data, at + 16)?, be32(data, at + 24)?)
            } else {
                (u64::from(be32(data, at + 8)?), u64::from(be32(data, at + 12)?), be32(data, at + 16)?)
            };
            Some(Slice { cputype, cpusubtype, offset, size, align })
        };
        let Some(slice) = read() else {
            return Some(Err(format!("universal Mach-O header is truncated at slice {index}")));
        };
        if slice.offset.checked_add(slice.size).is_none_or(|end| end > data.len() as u64) {
            return Some(Err(format!("universal Mach-O slice {} lies outside the file", slice.name())));
        }
        out.push(slice);
    }
    Some(Ok(out))
}

fn listed(slices: &[Slice]) -> String {
    slices.iter().map(Slice::name).collect::<Vec<_>>().join(", ")
}

/// The index of the slice to read: the one `--arch` names, else the host's, else the only
/// supported one.
fn choose(slices: &[Slice], arch: Option<&str>) -> Result<usize, String> {
    let find = |name: &str| slices.iter().position(|s| s.supported() && s.name() == name);
    let Some(arch) = arch else {
        let host = if cfg!(target_arch = "aarch64") { "arm64" } else { "x86_64" };
        if let Some(index) = find(host).or_else(|| (host == "arm64").then(|| find("arm64e")).flatten()) {
            return Ok(index);
        }
        let supported: Vec<usize> = (0..slices.len()).filter(|&i| slices[i].supported()).collect();
        return match supported[..] {
            [index] => Ok(index),
            [] => Err(format!("universal Mach-O has no x86_64 or arm64 slice (slices: {})", listed(slices))),
            _ => Err(format!("universal Mach-O has slices {}: choose one with --arch", listed(slices))),
        };
    };
    if !matches!(arch, "x86_64" | "x86_64h" | "arm64" | "arm64e") {
        return Err(format!(
            "--arch {arch} is not supported: xref reads x86_64, arm64 and arm64e (slices here: {})",
            listed(slices)
        ));
    }
    let found = match arch {
        "x86_64" => find("x86_64").or_else(|| find("x86_64h")),
        "arm64" => find("arm64").or_else(|| find("arm64e")),
        name => find(name),
    };
    found.ok_or_else(|| format!("--arch {arch}: universal Mach-O has no such slice (slices: {})", listed(slices)))
}

/// The bytes to read: the chosen slice of a universal binary, or `data` itself.
pub fn thin(data: Vec<u8>) -> Result<(Vec<u8>, Option<Universal>), Box<dyn Error>> {
    let Some(slices) = slices(&data) else {
        return Ok((data, None));
    };
    let slices = slices?;
    let selected = choose(&slices, wanted())?;
    let slice = &slices[selected];
    let (start, end) = (usize::try_from(slice.offset)?, usize::try_from(slice.offset + slice.size)?);
    let bytes = data[start..end].to_vec();
    Ok((bytes, Some(Universal { slices, selected })))
}

/// For a thin input, `--arch` must name its own architecture.
pub fn check_thin(arm64: bool) -> Result<(), String> {
    let Some(arch) = wanted() else { return Ok(()) };
    let own = if arm64 { "arm64" } else { "x86_64" };
    let matches = match arch {
        "x86_64" | "x86_64h" => !arm64,
        "arm64" | "arm64e" => arm64,
        _ => false,
    };
    if matches { Ok(()) } else { Err(format!("--arch {arch}: the input is a thin {own} binary")) }
}

/// The `stats` lines of a universal binary.
pub fn describe(universal: &Universal, out: &mut dyn Write) -> std::io::Result<()> {
    let read = &universal.slices[universal.selected];
    writeln!(out, "universal Mach-O: {} slices, read {}", universal.slices.len(), read.name())?;
    for (index, slice) in universal.slices.iter().enumerate() {
        let note = if index == universal.selected {
            "  (read)"
        } else if slice.supported() {
            ""
        } else {
            "  (not readable)"
        };
        writeln!(out, "slice {}  offset {:#x}  size {:#x}{note}", slice.name(), slice.offset, slice.size)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(entries: &[(u32, u32, u32, u32)], len: usize) -> Vec<u8> {
        let mut data = vec![0; len];
        data[..4].copy_from_slice(&FAT_MAGIC.to_be_bytes());
        data[4..8].copy_from_slice(&u32::try_from(entries.len()).unwrap_or_default().to_be_bytes());
        for (index, (cputype, subtype, offset, size)) in entries.iter().enumerate() {
            let at = 8 + index * 20;
            for (field, value) in [cputype, subtype, offset, size, &12].into_iter().enumerate() {
                data[at + field * 4..at + field * 4 + 4].copy_from_slice(&value.to_be_bytes());
            }
        }
        data
    }

    #[test]
    fn fat_slices_are_named_and_chosen() {
        let data = header(&[(7, 3, 0x100, 0x10), (CPU_TYPE_ARM64, 2, 0x200, 0x10)], 0x300);
        let found = slices(&data).and_then(Result::ok).unwrap_or_default();
        assert_eq!(listed(&found), "i386, arm64e");
        assert_eq!(choose(&found, Some("arm64")), Ok(1));
        assert_eq!(choose(&found, None), Ok(1));
        assert!(choose(&found, Some("i386")).is_err_and(|e| e.contains("not supported")));
        assert!(choose(&found, Some("x86_64")).is_err_and(|e| e.contains("no such slice")));
        let outside = header(&[(CPU_TYPE_X86_64, 3, 0x100, 0x1000)], 0x200);
        assert!(slices(&outside).is_some_and(|r| r.is_err()));
        assert!(slices(b"\x7fELF\x02\x01\x01\x00").is_none());
    }
}
