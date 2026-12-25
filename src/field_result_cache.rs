/*
 * XRef — persistent result cache for repeated `field` queries
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A repeated `xref -b BIN field ...` with the same arguments on an unchanged input returns the stored
//! report without loading or hashing the image (#76: tens of milliseconds instead of a full search).
//!
//! The key covers every command-line argument, the canonical input path and its file metadata
//! (device, inode, size, modification and change times in nanoseconds), and the same metadata of the
//! running xref executable. Any change to the input, to xref or to an argument misses. Entries live
//! next to the field index (`$XDG_CACHE_HOME/xref/field-index-v1/results`, private, checksummed).
//! Set `XREF_NO_RESULT_CACHE=1` to bypass it.

use std::path::{Path, PathBuf};

use crate::private_cache::Format;

const FORMAT: Format = Format { magic: *b"XRFRES01", largest: 64 * 1024 * 1024 };

#[cfg(unix)]
fn stat_bytes(path: &Path) -> Option<Vec<u8>> {
    use std::os::unix::fs::MetadataExt;
    let canonical = std::fs::canonicalize(path).ok()?;
    let meta = std::fs::metadata(&canonical).ok()?;
    let mut bytes = canonical.as_os_str().as_encoded_bytes().to_vec();
    bytes.push(0);
    for value in [meta.dev(), meta.ino(), meta.size()] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    for value in [meta.mtime(), meta.mtime_nsec(), meta.ctime(), meta.ctime_nsec()] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    Some(bytes)
}

/// Cache path for this exact invocation, or `None` when caching is unavailable or disabled.
#[cfg(unix)]
#[must_use]
pub fn path_for(bin: &Path) -> Option<PathBuf> {
    use sha2::{Digest, Sha256};
    if crate::private_cache::disabled() {
        return None;
    }
    let mut digest = Sha256::new();
    digest.update(FORMAT.magic);
    digest.update(stat_bytes(bin)?);
    digest.update(stat_bytes(&std::env::current_exe().ok()?)?);
    for argument in std::env::args_os() {
        digest.update(argument.as_encoded_bytes());
        digest.update([0]);
    }
    let key = crate::trace_analysis::index::hex_bytes(&digest.finalize());
    Some(crate::private_cache::root()?.join("field-index-v1").join("results").join(key))
}

#[cfg(not(unix))]
#[must_use]
pub const fn path_for(_bin: &Path) -> Option<PathBuf> {
    None
}

/// The stored report, if present, private and intact.
#[must_use]
pub fn load(path: &Path) -> Option<Vec<u8>> {
    FORMAT.load(path)
}

/// Store a report atomically with private permissions; failures are ignored (the cache is optional).
pub fn store(path: &Path, report: &[u8]) {
    FORMAT.store(path, report);
}

/// Set whenever a cooperative wall-clock budget was found exhausted in this process, at any point of
/// the search (including after warnings were collected), so the report depends on timing.
static TIME_BUDGET_HIT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Record that a wall-clock budget expired; the report of this process will not be stored.
pub fn note_time_budget_hit() {
    TIME_BUDGET_HIT.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// A report that depends on wall-clock budgets must not be replayed: neither one whose search observed
/// an expired budget (structured state), nor one whose text names that warning.
#[must_use]
pub fn cacheable(report: &[u8]) -> bool {
    !TIME_BUDGET_HIT.load(std::sync::atomic::Ordering::Relaxed)
        && !report.windows(b"cooperative_30_second".len()).any(|window| window == b"cooperative_30_second")
        && !report.windows(b"cooperative_time_budget".len()).any(|window| window == b"cooperative_time_budget")
}

#[cfg(test)]
mod tests {
    use super::cacheable;

    #[test]
    fn time_budget_reports_are_not_cached() {
        assert!(!cacheable(b"warning: cooperative_30_second_analysis_budget_exhausted\n"));
        assert!(!cacheable(b"{\"budget_reasons\":[\"cooperative_time_budget_exhausted\"]}"));
    }

    /// The deadline can expire after the warning list was built (e.g. during key diagnostics); the
    /// structured flag still blocks storing a report whose text carries no warning.
    #[test]
    fn a_budget_hit_anywhere_in_the_search_blocks_storing() {
        super::note_time_budget_hit();
        assert!(!cacheable(b"layout 0: ...\n"));
    }
}
