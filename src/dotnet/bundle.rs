/*
 * XRef — .NET single-file bundles: the members an apphost carries after its bundle manifest (#411)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A .NET app published as a single file keeps its assemblies inside the apphost. The apphost holds
//! the bundle signature, preceded by the 8-byte offset of the bundle header (zero in an apphost
//! without a bundle). The header names the bundle and lists each member's offset, size, compressed
//! size (major version 6 and later; 0 when stored as is), kind and relative path. A compressed
//! member is raw deflate. The apphost itself stays the native image it is; `-b APP!MEMBER` opens a
//! member as the target.

use std::error::Error;
use std::io::Write;
use std::path::{Path, PathBuf};

/// The 32 bytes the .NET host looks for in an apphost to find its bundle.
pub const SIGNATURE: [u8; 32] = [
    0x8b, 0x12, 0x02, 0xb9, 0x6a, 0x61, 0x20, 0x38, 0x72, 0x7b, 0x93, 0x02, 0x14, 0xd7, 0xa0, 0x32, 0x13, 0xf5, 0xb9,
    0xe6, 0xef, 0xae, 0x33, 0x18, 0xee, 0x3b, 0x2d, 0xce, 0x24, 0xb3, 0x6a, 0xae,
];

/// A member's kind, as the bundle records it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Unknown,
    Assembly,
    Native,
    DepsJson,
    RuntimeConfigJson,
    Symbols,
}

impl Kind {
    const fn from_byte(byte: u8) -> Self {
        match byte {
            1 => Self::Assembly,
            2 => Self::Native,
            3 => Self::DepsJson,
            4 => Self::RuntimeConfigJson,
            5 => Self::Symbols,
            _ => Self::Unknown,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Assembly => "assembly",
            Self::Native => "native",
            Self::DepsJson => "deps-json",
            Self::RuntimeConfigJson => "runtimeconfig-json",
            Self::Symbols => "symbols",
        }
    }
}

/// One file in the bundle.
#[derive(Clone, Debug)]
pub struct Member {
    pub offset: usize,
    pub size: usize,
    /// The deflated size, 0 when the member is stored as is.
    pub compressed: usize,
    pub kind: Kind,
    pub path: String,
}

/// The bundle manifest of an apphost.
#[derive(Clone, Debug)]
pub struct Bundle {
    pub major: u32,
    pub minor: u32,
    pub id: String,
    pub members: Vec<Member>,
}

fn malformed(what: impl std::fmt::Display) -> Box<dyn Error> {
    format!("malformed .NET bundle: {what}").into()
}

/// A little-endian reader that reports reads past the end as a malformed bundle.
struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], Box<dyn Error>> {
        let end = self.at.checked_add(n).filter(|end| *end <= self.data.len());
        let end =
            end.ok_or_else(|| malformed(format!("the manifest runs past the end of the file at {:#x}", self.at)))?;
        let bytes = &self.data[self.at..end];
        self.at = end;
        Ok(bytes)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], Box<dyn Error>> {
        let mut out = [0; N];
        out.copy_from_slice(self.take(N)?);
        Ok(out)
    }

    fn u32(&mut self) -> Result<u32, Box<dyn Error>> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    fn i64(&mut self) -> Result<i64, Box<dyn Error>> {
        Ok(i64::from_le_bytes(self.array()?))
    }

    /// A non-negative 64-bit offset or size.
    fn size(&mut self, what: &str) -> Result<usize, Box<dyn Error>> {
        let value = self.i64()?;
        usize::try_from(value).map_err(|_| malformed(format!("{what} {value} is negative")))
    }

    /// A string with a 7-bit encoded length prefix, as .NET's `BinaryWriter` writes it.
    fn string(&mut self) -> Result<String, Box<dyn Error>> {
        let mut length = 0usize;
        for shift in (0..35).step_by(7) {
            let byte = self.array::<1>()?[0];
            length |= usize::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                let bytes = self.take(length)?;
                return String::from_utf8(bytes.to_vec()).map_err(|_| malformed("a path that is not UTF-8"));
            }
        }
        Err(malformed("a string length longer than five bytes"))
    }
}

/// The offset of the bundle header, when `data` holds the bundle signature with a non-zero one.
fn header_offset(data: &[u8]) -> Option<(usize, i64)> {
    let at = data.windows(SIGNATURE.len()).position(|window| window == SIGNATURE)?;
    let start = at.checked_sub(8)?;
    let offset = i64::from_le_bytes(data[start..at].try_into().ok()?);
    (offset != 0).then_some((at, offset))
}

impl Bundle {
    /// The bundle in an apphost's bytes: `Ok(None)` when there is none, an error when the manifest
    /// does not read.
    pub fn find(data: &[u8]) -> Result<Option<Self>, Box<dyn Error>> {
        let Some((_, offset)) = header_offset(data) else { return Ok(None) };
        let header = usize::try_from(offset).ok().filter(|header| *header < data.len()).ok_or_else(|| {
            malformed(format!("header offset {offset} is past the end of the file ({} bytes)", data.len()))
        })?;
        let mut reader = Reader { data, at: header };
        let major = reader.u32()?;
        let minor = reader.u32()?;
        let count = reader.u32()?;
        let id = reader.string()?;
        if major >= 2 {
            // The deps json and runtimeconfig json locations and the flags are listed again below.
            reader.take(5 * 8)?;
        }
        // Each entry takes at least 8 + 8 + 1 + 1 bytes: a larger count cannot fit in the file.
        let entry = if major >= 6 { 26 } else { 18 };
        if count as usize > (data.len() - reader.at) / entry {
            return Err(malformed(format!(
                "{count} members cannot fit in the {} bytes after the header",
                data.len() - reader.at
            )));
        }
        let mut members = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let offset = reader.size("member offset")?;
            let size = reader.size("member size")?;
            let compressed = if major >= 6 { reader.size("compressed size")? } else { 0 };
            let kind = Kind::from_byte(reader.array::<1>()?[0]);
            let path = reader.string()?;
            let stored = if compressed == 0 { size } else { compressed };
            if offset.checked_add(stored).is_none_or(|end| end > data.len()) {
                return Err(malformed(format!("{path} ({stored} bytes at {offset:#x}) runs past the end of the file")));
            }
            members.push(Member { offset, size, compressed, kind, path });
        }
        Ok(Some(Self { major, minor, id, members }))
    }

    /// The member named `name` (its relative path, or that path's file name).
    pub fn member(&self, name: &str) -> Option<&Member> {
        let file_name = |path: &str| path.rsplit(['/', '\\']).next().unwrap_or(path).to_owned();
        self.members
            .iter()
            .find(|member| member.path == name)
            .or_else(|| self.members.iter().find(|member| file_name(&member.path) == name))
    }
}

impl Member {
    /// The member's bytes, inflated when it is compressed.
    pub fn bytes(&self, data: &[u8]) -> Result<Vec<u8>, Box<dyn Error>> {
        if self.compressed == 0 {
            return Ok(data[self.offset..self.offset + self.size].to_vec());
        }
        let raw = &data[self.offset..self.offset + self.compressed];
        let bytes = miniz_oxide::inflate::decompress_to_vec_with_limit(raw, self.size)
            .map_err(|error| malformed(format!("{} does not inflate: {error:?}", self.path)))?;
        if bytes.len() != self.size {
            return Err(malformed(format!("{} inflates to {} bytes, not {}", self.path, bytes.len(), self.size)));
        }
        Ok(bytes)
    }
}

/// The bytes of the target at `path`: a file, or `APP!MEMBER`, a member of the bundle in the
/// apphost APP when no file has the whole name.
pub fn read_target(path: &Path) -> Result<Vec<u8>, Box<dyn Error>> {
    match split_member(path) {
        Some((app, name)) => {
            let data = std::fs::read(&app)?;
            let bundle =
                Bundle::find(&data)?.ok_or_else(|| format!("{}: no .NET single-file bundle", app.display()))?;
            let member = bundle
                .member(&name)
                .ok_or_else(|| format!("{}: the bundle has no member {name} (see `members`)", app.display()))?;
            member.bytes(&data)
        }
        None => Ok(std::fs::read(path)?),
    }
}

/// `APP!MEMBER` split in two, when no file is named `path` but APP is one.
fn split_member(path: &Path) -> Option<(PathBuf, String)> {
    if path.exists() {
        return None;
    }
    let text = path.to_str()?;
    let (app, name) = text.rsplit_once('!')?;
    let app = PathBuf::from(app);
    (app.is_file() && !name.is_empty()).then(|| (app, name.to_owned()))
}

/// `members`: every file in the bundle of the apphost at `path`.
pub fn run_members(path: &Path, out: &mut dyn Write) -> Result<(), Box<dyn Error>> {
    let data = std::fs::read(path)?;
    let bundle = Bundle::find(&data)?.ok_or_else(|| format!("{}: no .NET single-file bundle", path.display()))?;
    writeln!(out, "bundle {}.{} id {}, {} members", bundle.major, bundle.minor, bundle.id, bundle.members.len())?;
    let width = bundle.members.iter().map(|member| member.path.len()).max().unwrap_or(0);
    for member in &bundle.members {
        let storage =
            if member.compressed == 0 { "stored".to_owned() } else { format!("deflate {}", member.compressed) };
        writeln!(out, "{:<width$}  {:<18}  {:>10}  {storage}", member.path, member.kind.name(), member.size)?;
    }
    Ok(())
}
