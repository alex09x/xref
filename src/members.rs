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
//! is read as a member only when no file has that path and `FILE` is one. What a recovery gave is
//! kept for the next command (`recovered_cache`, #439).

use std::error::Error;
use std::io::{ErrorKind, Write};
use std::path::{Component, Path, PathBuf};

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

/// The file on disk the target `path` is read from: `FILE` for a member `FILE!NAME`.
pub fn source(path: &Path) -> PathBuf {
    if path.exists() { None } else { split(path) }.map_or_else(|| path.to_path_buf(), |(file, _)| file)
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
    let data = std::fs::read(file)?;
    if let Some(bytes) = crate::dotnet::bundle::member_bytes(&data, name)? {
        return Ok(bytes);
    }
    let shown = file.display();
    let digest = crate::recovered_cache::digest(&data);
    let found = match crate::dotnet::kept_member(file, &digest, name) {
        Some(member) => Some(member),
        None => crate::dotnet::embedded_members(&Image::load(file)?, Some(name))
            .into_iter()
            .find(|member| named(member, name)),
    };
    match found {
        Some(Member { bytes: Ok(bytes), .. }) => Ok(bytes),
        Some(Member { bytes: Err(reason), .. }) => Err(format!("{shown}!{name}: not recovered: {reason}").into()),
        None => {
            let missing = || format!("{shown} has no member {name}; `xref -b {shown} members` lists them");
            let own = |own: PathBuf| format!("{shown} loads {name} from {}, next to it: open that file", own.display());
            Err(crate::dotnet::beside(file, name).map_or_else(missing, own).into())
        }
    }
}

/// `xref members --clear-cache`: delete what is kept of the target `path`, itself perhaps a member.
pub fn clear_cache(path: &Path, out: &mut dyn Write) -> Res {
    let (entries, bytes) = crate::recovered_cache::clear(&crate::recovered_cache::digest(&read(path)?))?;
    writeln!(out, "{}: {entries} kept results deleted, {bytes} bytes", path.display())?;
    Ok(())
}

/// Write the member `name` of the file `from` below `dir`; the path of the file. The name comes
/// from the image: one that leaves `dir`, or that would replace `from` itself, is refused.
pub fn save(from: &Path, dir: &Path, name: &str, bytes: &[u8]) -> Result<PathBuf, Box<dyn Error>> {
    // A bundle made on Windows may separate its paths with backslashes.
    let name = PathBuf::from(name.replace('\\', "/"));
    let inside = name.file_name().is_some() && name.components().all(|part| matches!(part, Component::Normal(_)));
    if !inside {
        return Err(format!("member {} not written: its name leads out of {}", name.display(), dir.display()).into());
    }
    let file = dir.join(name);
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if std::fs::canonicalize(&file).is_ok_and(|there| std::fs::canonicalize(from).is_ok_and(|from| from == there)) {
        return Err(format!("{} not written: it is the file its member would replace", file.display()).into());
    }
    std::fs::write(&file, bytes)?;
    Ok(file)
}

/// The extension of the assembly `bytes`: its PE header says whether it is a library.
fn extension(bytes: &[u8]) -> &'static str {
    let header = bytes.get(0x3c..0x40).and_then(|at| Some(u32::from_le_bytes(at.try_into().ok()?) as usize));
    let high = header.and_then(|at| bytes.get(at.checked_add(23)?));
    if high.is_some_and(|flags| flags & 0x20 == 0) { "exe" } else { "dll" }
}

/// `xref members`: each member with its source and size, or why it could not be recovered; written
/// below `dir` when given.
pub fn run(image: &Image, dir: Option<&Path>, out: &mut dyn Write) -> Res {
    let members = list(image);
    let from = crate::dotnet::assembly(image).and_then(|assembly| assembly.location.as_deref());
    let from = from.unwrap_or_else(|| Path::new("FILE"));
    let file = from.file_name().unwrap_or_default().to_string_lossy();
    let mut recovered = 0;
    for member in &members {
        let source = match &member.source {
            Some(Source::Resource(resource)) => format!("resource {resource}"),
            None => "no source".to_owned(),
        };
        match &member.bytes {
            Ok(bytes) => {
                recovered += 1;
                let opens = match dir {
                    Some(dir) => {
                        save(from, dir, &format!("{}.{}", member.name, extension(bytes)), bytes)?.display().to_string()
                    }
                    None => format!("-b {file}!{}", member.name),
                };
                writeln!(out, "{}  {source}  {} bytes  {opens}", member.name, bytes.len())?;
            }
            Err(reason) => writeln!(out, "{}  {source}  not recovered: {reason}", member.name)?,
        }
    }
    writeln!(out, "{} members, {recovered} recovered", members.len())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Member, extension, named, save};

    #[test]
    fn a_member_is_named_with_or_without_its_extension() {
        let member = Member { name: "Ledger".to_owned(), source: None, bytes: Ok(Vec::new()) };
        assert!(named(&member, "Ledger") && named(&member, "ledger.dll") && named(&member, "Ledger.exe"));
        assert!(!named(&member, "Ledg"));
    }

    #[test]
    fn a_member_is_written_below_the_directory_or_not_at_all() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;
        let app = dir.path().join("app");
        std::fs::write(&app, b"bundle")?;
        let written = save(&app, dir.path(), r"runtimes\linux-x64/x.so", b"ELF").ok();
        assert_eq!(written, Some(dir.path().join("runtimes/linux-x64/x.so")));
        for name in ["../x.dll", "/x.dll", "a/../../x.dll", "", "app"] {
            assert!(save(&app, dir.path(), name, b"MZ").is_err(), "{name}");
        }
        assert_eq!(std::fs::read(&app)?, b"bundle");
        Ok(())
    }

    #[test]
    fn the_pe_header_names_the_extension() {
        let mut bytes = vec![0; 0x80];
        bytes[0x3c] = 0x40;
        assert_eq!(extension(&bytes), "exe");
        bytes[0x40 + 23] = 0x20;
        assert_eq!(extension(&bytes), "dll");
    }
}
