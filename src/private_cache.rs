/*
 * XRef — files xref keeps for itself: private, checksummed and replaced in one step
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A cached result is only an optimization: a file that is missing, damaged, too large or, on Unix,
//! readable by anyone but its owner is ignored, and a failure to write one is not an error. A file
//! holds an 8-byte magic, the content and the SHA-256 of both.

use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// The files of one cache.
pub struct Format {
    pub magic: [u8; 8],
    /// The largest file, with its magic and checksum.
    pub largest: u64,
}

/// Whether the on-disk results are off for this run (`XREF_NO_RESULT_CACHE`).
#[must_use]
pub fn disabled() -> bool {
    std::env::var_os("XREF_NO_RESULT_CACHE").is_some()
}

/// The directory xref keeps its caches in: `xref` under `$XDG_CACHE_HOME` or `~/.cache`, and on
/// Windows under `%LOCALAPPDATA%`, which only the user reads.
#[must_use]
pub fn root() -> Option<PathBuf> {
    let set = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let root = if cfg!(windows) {
        set("XDG_CACHE_HOME").or_else(|| set("LOCALAPPDATA"))?
    } else {
        set("XDG_CACHE_HOME").or_else(|| set("HOME").map(|home| home.join(".cache")))?
    };
    root.is_absolute().then(|| root.join("xref"))
}

/// Whether `path` is a directory (`dir`) or a file that only its owner may read.
fn private(path: &Path, dir: bool) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| {
        let kind = meta.file_type();
        #[cfg(unix)]
        let closed = std::os::unix::fs::PermissionsExt::mode(&meta.permissions()).trailing_zeros() >= 6;
        #[cfg(not(unix))]
        let closed = true;
        closed && if dir { kind.is_dir() } else { kind.is_file() }
    })
}

/// Create `directory` and its missing parents for the owner alone.
fn create(directory: &Path) -> std::io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.recursive(true).create(directory)
}

impl Format {
    /// The content of `path`, if the file is there, private and intact.
    #[must_use]
    pub fn load(&self, path: &Path) -> Option<Vec<u8>> {
        if !private(path.parent()?, true) || !private(path, false) {
            return None;
        }
        let mut bytes = Vec::new();
        std::fs::File::open(path).ok()?.take(self.largest + 1).read_to_end(&mut bytes).ok()?;
        let (content, checksum) = bytes.split_at_checked(bytes.len().checked_sub(32)?)?;
        let intact = bytes.len() as u64 <= self.largest
            && content.starts_with(&self.magic)
            && Sha256::digest(content)[..] == *checksum;
        if !intact {
            return None;
        }
        bytes.truncate(bytes.len() - 32);
        bytes.drain(..self.magic.len());
        Some(bytes)
    }

    /// Write `content` to `path`, replacing what is there in one step.
    pub fn store(&self, path: &Path, content: &[u8]) {
        let Some(directory) = path.parent() else { return };
        if content.len() as u64 + 40 > self.largest || create(directory).is_err() {
            return;
        }
        let checksum = Sha256::new().chain_update(self.magic).chain_update(content).finalize();
        let nonce =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |time| time.as_nanos());
        let temporary = directory.join(format!(".{}.{nonce}", std::process::id()));
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let Ok(mut file) = options.open(&temporary) else { return };
        let written = [&self.magic[..], content, &checksum].into_iter().all(|part| file.write_all(part).is_ok());
        drop(file);
        if written {
            let _ = std::fs::rename(&temporary, path);
        }
        let _ = std::fs::remove_file(temporary);
    }
}

#[cfg(test)]
mod tests {
    use super::Format;

    const FORMAT: Format = Format { magic: *b"XRFTEST1", largest: 64 };

    #[test]
    fn keeps_a_private_checksummed_file() -> std::io::Result<()> {
        let base = tempfile::tempdir()?;
        let path = base.path().join("results").join("key");
        FORMAT.store(&path, b"report body\n");
        assert_eq!(FORMAT.load(&path).as_deref(), Some(&b"report body\n"[..]));
        // What another format wrote, and a file past the limit, are not read.
        assert_eq!(Format { magic: *b"XRFTEST2", ..FORMAT }.load(&path), None);
        assert_eq!(Format { largest: 40, ..FORMAT }.load(&path), None);
        FORMAT.store(&path, &[0; 25]);
        assert_eq!(FORMAT.load(&path).as_deref(), Some(&b"report body\n"[..]));

        // A corrupted entry is rejected instead of replayed.
        let mut bytes = std::fs::read(&path)?;
        if let Some(byte) = bytes.get_mut(10) {
            *byte ^= 0xff;
        }
        std::fs::write(&path, &bytes)?;
        assert_eq!(FORMAT.load(&path), None);
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn a_file_others_can_read_is_ignored() -> std::io::Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let base = tempfile::tempdir()?;
        let path = base.path().join("results").join("key");
        FORMAT.store(&path, b"decrypted");
        let mode = |path: &std::path::Path| std::fs::metadata(path).map(|meta| meta.permissions().mode() & 0o777);
        assert_eq!((mode(&path)?, mode(&base.path().join("results"))?), (0o600, 0o700));
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644))?;
        assert_eq!(FORMAT.load(&path), None);
        Ok(())
    }
}
