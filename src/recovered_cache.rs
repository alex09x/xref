/*
 * XRef — what a recovery from a protected .NET assembly gave, kept for the next command (#439)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Running a protector's module initializer and its `AssemblyResolve` handler in the IL evaluator
//! takes seconds to minutes and gives the same answer each time. The method bodies and the
//! assemblies it gave are kept in `recovered-v1` in xref's cache directory, in one directory per
//! protected file, named by the file's SHA-256: a file with other bytes never finds them. Each
//! entry's name covers what it holds and the xref executable that wrote it, so a new build
//! recovers again. The content is decrypted code: only its owner may read it, an entry not used
//! for 30 days goes when the next one is written, and so do the oldest past 1 GiB. `members
//! --clear-cache` deletes what is kept for a file, `XREF_NO_RESULT_CACHE=1` neither reads nor
//! writes.

use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::private_cache::{Format, disabled, root};
use crate::trace_analysis::index::hex_bytes;

const FORMAT: Format = Format { magic: *b"XRFREC01", largest: 512 << 20 };
/// How long an entry stays after its last use, and how much all of them may take.
const UNUSED: Duration = Duration::from_secs(30 * 24 * 3600);
const TOTAL: u64 = 1 << 30;

/// The SHA-256 of a file's bytes, which names what is kept for it.
pub type FileDigest = [u8; 32];

#[must_use]
pub fn digest(data: &[u8]) -> FileDigest {
    Sha256::digest(data).into()
}

/// What is kept for one protected file.
pub struct Kept {
    directory: PathBuf,
    /// The executable that wrote the entries: its version, size and modification time, and on Unix
    /// its inode and change time, which a package manager that sets old times cannot repeat.
    build: Vec<u8>,
}

impl Kept {
    /// The entries of the file with `digest`; `None` when the cache is off or has no place.
    #[must_use]
    pub fn of(digest: &FileDigest) -> Option<Self> {
        if disabled() {
            return None;
        }
        let executable = std::fs::metadata(std::env::current_exe().ok()?).ok()?;
        let written = executable.modified().ok()?.duration_since(SystemTime::UNIX_EPOCH).ok()?;
        let mut build = env!("CARGO_PKG_VERSION").as_bytes().to_vec();
        build.extend_from_slice(&executable.len().to_le_bytes());
        build.extend_from_slice(&written.as_nanos().to_le_bytes());
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            for value in [executable.ino().cast_signed(), executable.ctime(), executable.ctime_nsec()] {
                build.extend_from_slice(&value.to_le_bytes());
            }
        }
        Some(Self { directory: directory(digest)?, build })
    }

    fn path(&self, what: &str) -> PathBuf {
        let name = Sha256::new()
            .chain_update((self.build.len() as u64).to_le_bytes())
            .chain_update(&self.build)
            .chain_update(what)
            .finalize();
        self.directory.join(hex_bytes(&name))
    }

    /// The parts stored as `what`.
    #[must_use]
    pub fn get(&self, what: &str) -> Option<Vec<Vec<u8>>> {
        let path = self.path(what);
        let parts = split(&FORMAT.load(&path)?)?;
        // The time of the last use, which `prune` goes by.
        if let Ok(file) = std::fs::OpenOptions::new().write(true).open(&path) {
            let _ = file.set_modified(SystemTime::now());
        }
        Some(parts)
    }

    /// Store `parts` as `what`.
    pub fn put(&self, what: &str, parts: &[&[u8]]) {
        let mut content = Vec::with_capacity(parts.iter().map(|part| part.len() + 8).sum());
        for part in parts {
            content.extend_from_slice(&(part.len() as u64).to_le_bytes());
            content.extend_from_slice(part);
        }
        FORMAT.store(&self.path(what), &content);
        if let Some(all) = self.directory.parent() {
            prune(all, SystemTime::now(), TOTAL);
        }
    }
}

/// Where the entries of the file with `digest` are.
fn directory(digest: &FileDigest) -> Option<PathBuf> {
    Some(root()?.join("recovered-v1").join(hex_bytes(digest)))
}

/// Delete what is kept for the file with `digest`: how many entries, and their size.
pub fn clear(digest: &FileDigest) -> std::io::Result<(usize, u64)> {
    let Some(directory) = directory(digest).filter(|directory| directory.is_dir()) else { return Ok((0, 0)) };
    let entries = files(&directory);
    std::fs::remove_dir_all(&directory)?;
    Ok((entries.len(), entries.iter().map(|entry| entry.size).sum()))
}

fn split(mut content: &[u8]) -> Option<Vec<Vec<u8>>> {
    let mut parts = Vec::new();
    while !content.is_empty() {
        let (length, rest) = content.split_first_chunk::<8>()?;
        let (part, rest) = rest.split_at_checked(usize::try_from(u64::from_le_bytes(*length)).ok()?)?;
        parts.push(part.to_vec());
        content = rest;
    }
    Some(parts)
}

struct Entry {
    path: PathBuf,
    used: SystemTime,
    size: u64,
}

/// The files directly in `directory`.
fn files(directory: &Path) -> Vec<Entry> {
    let Ok(entries) = std::fs::read_dir(directory) else { return Vec::new() };
    entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let meta = entry.metadata().ok()?;
            meta.is_file().then(|| Some(Entry { path: entry.path(), used: meta.modified().ok()?, size: meta.len() }))?
        })
        .collect()
}

/// Delete the entries below `all` unused for `UNUSED` at `now`, then the longest unused until the
/// rest takes at most `total` bytes, and the directories left empty.
fn prune(all: &Path, now: SystemTime, total: u64) {
    let Ok(directories) = std::fs::read_dir(all) else { return };
    let directories: Vec<PathBuf> = directories.filter_map(|entry| Some(entry.ok()?.path())).collect();
    let mut entries: Vec<Entry> = directories.iter().flat_map(|directory| files(directory)).collect();
    entries.sort_by_key(|entry| std::cmp::Reverse(entry.used));
    let mut kept = 0;
    for entry in entries {
        kept += entry.size;
        if kept > total || now.duration_since(entry.used).is_ok_and(|unused| unused > UNUSED) {
            let _ = std::fs::remove_file(entry.path);
        }
    }
    for directory in directories {
        // Fails, as it should, for one that still holds entries.
        let _ = std::fs::remove_dir(directory);
    }
}

#[cfg(test)]
mod tests {
    use super::{Kept, UNUSED, prune, split};
    use std::time::{Duration, SystemTime};

    fn kept(directory: std::path::PathBuf, build: &[u8]) -> Kept {
        Kept { directory, build: build.to_vec() }
    }

    #[test]
    fn an_entry_is_found_by_what_it_holds_and_the_build_that_wrote_it() -> std::io::Result<()> {
        let base = tempfile::tempdir()?;
        let first = kept(base.path().join("aa"), b"build 1");
        first.put("member lathe", &[b"Lathe", b"", b"MZ"]);
        assert_eq!(first.get("member lathe"), Some(vec![b"Lathe".to_vec(), Vec::new(), b"MZ".to_vec()]));
        assert_eq!(first.get("member prism"), None);
        assert_eq!(kept(base.path().join("aa"), b"build 2").get("member lathe"), None);
        assert_eq!(kept(base.path().join("bb"), b"build 1").get("member lathe"), None);
        // A length past the end is no list of parts.
        assert_eq!(split(&[9, 0, 0, 0, 0, 0, 0, 0, 1]), None);
        Ok(())
    }

    #[test]
    fn unused_entries_go_first_and_empty_directories_with_them() -> std::io::Result<()> {
        let base = tempfile::tempdir()?;
        let now = SystemTime::now();
        let entries = [
            ("old", UNUSED + Duration::from_secs(60)),
            ("day", Duration::from_secs(24 * 3600)),
            ("new", Duration::ZERO),
        ];
        for (name, unused) in entries {
            let entry = kept(base.path().join(name), b"");
            entry.put("x", &[&[0; 100]]);
            std::fs::File::options().write(true).open(entry.path("x"))?.set_modified(now - unused)?;
        }
        let left = || ["old", "day", "new"].map(|name| base.path().join(name).is_dir());
        prune(base.path(), now, 1 << 20);
        assert_eq!(left(), [false, true, true]);
        // Room for one entry of 148 bytes: the one used last stays.
        prune(base.path(), now, 200);
        assert_eq!(left(), [false, false, true]);
        Ok(())
    }
}
