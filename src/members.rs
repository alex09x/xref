/*
 * XRef — members an image carries inside it, listed by `members` and opened as `-b FILE!NAME` (#412)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A member is a whole file an image holds: an entry of a .NET single-file bundle (#411), read
//! from the bundle manifest, or an assembly a .NET `AssemblyResolve` handler loads from an
//! encrypted manifest resource, recovered by the IL evaluator (#412). `-b FILE!NAME` opens either;
//! `members` lists a bundle from its manifest and the other members from the image. `FILE!NAME`
//! is read as a member only when no file has that path and `FILE` is one.

use std::error::Error;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use crate::commands::Res;
use crate::image::Image;

/// Where a member's bytes come from.
pub enum Source {
    /// A manifest resource of a .NET assembly, by name.
    Resource(String),
}

/// A file an image carries.
pub struct Member {
    pub name: String,
    /// Where it comes from, when that is known.
    pub source: Option<Source>,
    /// Its bytes, or why they could not be recovered.
    pub bytes: Result<Vec<u8>, String>,
}

/// Every member of `image`.
pub fn list(image: &Image) -> Vec<Member> {
    crate::dotnet::embedded_members(image, None)
}

/// The bytes of the target `path`: the file, or the member `NAME` of the file `FILE` for a path
/// `FILE!NAME` that is no file itself.
pub fn read(path: &Path) -> Result<Vec<u8>, Box<dyn Error>> {
    match std::fs::read(path) {
        Ok(data) => Ok(data),
        Err(error) if error.kind() == ErrorKind::NotFound => match split(path) {
            Some((file, name)) => member(&file, &name),
            None => Err(error.into()),
        },
        Err(error) => Err(error.into()),
    }
}

/// `FILE!NAME` as the file and the member's name, when `FILE` is a file.
fn split(path: &Path) -> Option<(PathBuf, String)> {
    let (file, name) = path.to_str()?.rsplit_once('!')?;
    let file = PathBuf::from(file);
    // A bundle member's name is a relative path (`runtimes/linux-x64/native/x.so`).
    (!name.is_empty() && file.is_file()).then(|| (file, name.to_owned()))
}

/// Whether `member` is the one `name` asks for: its name, with or without `.dll` or `.exe`, in
/// any case.
fn named(member: &Member, name: &str) -> bool {
    let plain = name.strip_suffix(".dll").or_else(|| name.strip_suffix(".exe")).unwrap_or(name);
    member.name.eq_ignore_ascii_case(name) || member.name.eq_ignore_ascii_case(plain)
}

fn member(file: &Path, name: &str) -> Result<Vec<u8>, Box<dyn Error>> {
    if let Some(bytes) = crate::dotnet::bundle::member_bytes(&std::fs::read(file)?, name)? {
        return Ok(bytes);
    }
    let image = Image::load(file)?;
    let shown = file.display();
    let found = crate::dotnet::embedded_members(&image, Some(name)).into_iter().find(|member| named(member, name));
    match found {
        Some(Member { bytes: Ok(bytes), .. }) => Ok(bytes),
        Some(Member { bytes: Err(reason), .. }) => Err(format!("{shown}!{name}: not recovered: {reason}").into()),
        None => Err(format!("{shown} has no member {name}; `xref -b {shown} members` lists them").into()),
    }
}

/// `xref members`: each member with its source and size, or why it could not be recovered.
pub fn run(image: &Image, out: &mut dyn Write) -> Res {
    let members = list(image);
    let file = crate::dotnet::assembly(image)
        .and_then(|assembly| assembly.location.as_deref())
        .and_then(Path::file_name)
        .map_or_else(|| "FILE".to_owned(), |name| name.to_string_lossy().into_owned());
    let mut recovered = 0;
    for member in &members {
        let source = match &member.source {
            Some(Source::Resource(resource)) => format!("resource {resource}"),
            None => "no source".to_owned(),
        };
        match &member.bytes {
            Ok(bytes) => {
                recovered += 1;
                writeln!(out, "{}  {source}  {} bytes  -b {file}!{}", member.name, bytes.len(), member.name)?;
            }
            Err(reason) => writeln!(out, "{}  {source}  not recovered: {reason}", member.name)?,
        }
    }
    writeln!(out, "{} members, {recovered} recovered", members.len())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Member, named};

    #[test]
    fn a_member_is_named_with_or_without_its_extension() {
        let member = Member { name: "Ledger".to_owned(), source: None, bytes: Ok(Vec::new()) };
        assert!(named(&member, "Ledger") && named(&member, "ledger.dll") && named(&member, "Ledger.exe"));
        assert!(!named(&member, "Ledg"));
    }
}
