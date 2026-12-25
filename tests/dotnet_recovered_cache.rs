/*
 * XRef — what a .NET recovery keeps on disk for the next command, and members written to files (#439)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{
    error::Error,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, SystemTime},
};

type Res<T = ()> = Result<T, Box<dyn Error>>;

/// A cache directory of the test's own.
struct Cache(tempfile::TempDir);

impl Cache {
    fn new() -> Res<Self> {
        Ok(Self(tempfile::tempdir()?))
    }

    /// `xref -b TARGET ARGS` over this cache, or with it off.
    fn run(&self, target: &Path, args: &[&str], off: bool) -> Res<String> {
        let mut command = Command::new(env!("CARGO_BIN_EXE_xref"));
        command.env("XDG_CACHE_HOME", self.0.path()).env_remove("XREF_NO_RESULT_CACHE");
        if off {
            command.env("XREF_NO_RESULT_CACHE", "1");
        }
        let output = command.arg("-b").arg(target).args(args).output()?;
        assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
        Ok(String::from_utf8(output.stdout)?)
    }

    /// The kept entries, one directory for each protected file.
    fn entries(&self) -> Res<Vec<PathBuf>> {
        let all = self.0.path().join("xref").join("recovered-v1");
        let mut entries = Vec::new();
        if all.is_dir() {
            for directory in std::fs::read_dir(all)? {
                for entry in std::fs::read_dir(directory?.path())? {
                    entries.push(entry?.path());
                }
            }
        }
        entries.sort();
        Ok(entries)
    }
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dotnet").join(name)
}

/// `Packed.dll!Lathe` and the like.
fn member(file: &Path, name: &str) -> PathBuf {
    PathBuf::from(format!("{}!{name}", file.display()))
}

#[test]
fn one_member_opened_keeps_every_member_for_the_next_command() -> Res {
    let cache = Cache::new()?;
    let packed = fixture("Packed.dll");
    let lathe = cache.run(&member(&packed, "Lathe"), &["sym", "Spindle"], false)?;
    assert!(lathe.contains("Xref.Lathe.Spindle::Turn"), "{lathe}");
    let entries = cache.entries()?;
    // Lathe, and Prism recovered with it; Quill has no assembly to keep.
    assert_eq!(entries.len(), 2, "{entries:?}");

    // The next command reads its entry, which marks the time, and answers the same.
    let past = SystemTime::now() - Duration::from_secs(24 * 3600);
    for entry in &entries {
        std::fs::File::options().write(true).open(entry)?.set_modified(past)?;
    }
    assert_eq!(cache.run(&member(&packed, "lathe.dll"), &["sym", "Spindle"], false)?, lathe);
    let used = |entry: &PathBuf| Ok(std::fs::metadata(entry)?.modified()? > past + Duration::from_secs(3600));
    let used = entries.iter().map(used).collect::<Res<Vec<bool>>>()?;
    assert_eq!(used.iter().filter(|used| **used).count(), 1, "{used:?}");
    let prism = cache.run(&member(&packed, "Prism"), &["sym", "Beam"], false)?;
    assert!(prism.contains("Xref.Prism.Beam::Split"), "{prism}");
    Ok(())
}

#[test]
fn a_listing_is_the_same_from_the_cache_with_it_off_and_from_a_damaged_entry() -> Res {
    let cache = Cache::new()?;
    let packed = fixture("Packed.dll");
    let off = cache.run(&packed, &["members"], true)?;
    assert!(cache.entries()?.is_empty(), "nothing is written with the cache off");
    let first = cache.run(&packed, &["members"], false)?;
    // Both libraries and why the third has none.
    let entries = cache.entries()?;
    assert_eq!((entries.len(), &first), (3, &off));
    assert_eq!(cache.run(&packed, &["members"], false)?, off);
    for entry in &entries {
        let mut bytes = std::fs::read(entry)?;
        let middle = bytes.len() / 2;
        bytes[middle] ^= 0xff;
        std::fs::write(entry, bytes)?;
    }
    assert_eq!(cache.run(&packed, &["members"], false)?, off);
    Ok(())
}

#[test]
fn restored_method_bodies_are_kept_and_cleared_with_their_file() -> Res {
    let cache = Cache::new()?;
    let bodies = fixture("JitBodies.dll");
    let off = cache.run(&bodies, &["stats"], true)?;
    assert!(off.contains("stub bodies restored: 6"), "{off}");
    assert_eq!(cache.run(&bodies, &["stats"], false)?, off);
    let entries = cache.entries()?;
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert_eq!(cache.run(&bodies, &["stats"], false)?, off);

    // The entries of another file stay.
    cache.run(&fixture("Packed.dll"), &["members"], false)?;
    let cleared = cache.run(&bodies, &["members", "--clear-cache"], false)?;
    assert!(cleared.contains("JitBodies.dll: 1 kept results deleted, "), "{cleared}");
    let left = cache.entries()?;
    assert!(left.len() == 3 && !left.contains(&entries[0]), "{left:?}");
    // A member is a target of its own: nothing is kept of Lathe, and its container's entries stay.
    let inside = cache.run(&member(&fixture("Packed.dll"), "Lathe"), &["members", "--clear-cache"], false)?;
    assert!(inside.contains("Packed.dll!Lathe: 0 kept results deleted"), "{inside}");
    assert_eq!(cache.entries()?, left);
    let again = cache.run(&bodies, &["members", "--clear-cache"], false)?;
    assert!(again.contains(": 0 kept results deleted, 0 bytes"), "{again}");
    Ok(())
}

#[cfg(unix)]
#[test]
fn only_the_owner_reads_what_is_kept() -> Res {
    use std::os::unix::fs::PermissionsExt;
    let cache = Cache::new()?;
    cache.run(&fixture("Packed.dll"), &["members"], false)?;
    for entry in cache.entries()? {
        let mode = |path: &Path| Ok::<u32, std::io::Error>(std::fs::metadata(path)?.permissions().mode() & 0o777);
        assert_eq!((mode(&entry)?, mode(entry.parent().unwrap())?), (0o600, 0o700), "{}", entry.display());
    }
    Ok(())
}

#[test]
fn a_file_next_to_the_assembly_is_not_answered_from_the_cache() -> Res {
    let cache = Cache::new()?;
    let dir = tempfile::tempdir()?;
    let packed = dir.path().join("Packed.dll");
    std::fs::copy(fixture("Packed.dll"), &packed)?;
    cache.run(&member(&packed, "Lathe"), &["stats"], false)?;
    // The CLR now loads Lathe from its file and never asks the handler for it.
    std::fs::write(dir.path().join("Lathe.dll"), b"MZ")?;
    let output = Command::new(env!("CARGO_BIN_EXE_xref"))
        .env("XDG_CACHE_HOME", cache.0.path())
        .arg("-b")
        .arg(member(&packed, "Lathe"))
        .arg("stats")
        .output()?;
    let error = String::from_utf8(output.stderr)?;
    assert!(!output.status.success() && error.contains("Lathe.dll, next to it: open that file"), "{error}");
    Ok(())
}

#[test]
fn members_are_written_to_files_that_open_as_targets() -> Res {
    let cache = Cache::new()?;
    let out = tempfile::tempdir()?;
    let dir = out.path().join("members");
    let packed = fixture("Packed.dll");
    let listed = cache.run(&packed, &["members", "--out", dir.to_str().unwrap()], true)?;
    let lathe = dir.join("Lathe.dll");
    assert!(listed.contains(&format!("4096 bytes  {}", lathe.display())), "{listed}");
    let stats = |target: &Path| cache.run(target, &["sym", "Spindle"], true);
    assert_eq!(stats(&lathe)?, stats(&member(&packed, "Lathe"))?);
    // Quill was not recovered.
    assert!(dir.join("Prism.dll").is_file() && !dir.join("Quill.dll").exists());
    Ok(())
}
