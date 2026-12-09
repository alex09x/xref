/*
 * XRef — finding the allocator a live process calls: libc, Rust's global allocator, mimalloc, jemalloc
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The entry points `live alloc` puts its uprobes on. A C program calls `malloc` and `free`. A Rust
//! program calls the `__rust_alloc` shims, which go to its `#[global_allocator]`: the system
//! allocator (libc again), or one linked into the program, such as mimalloc (`mi_*`) or jemalloc
//! (`_rjem_mallocx` and the rest), which exports no `malloc` of its own. Each entry says which
//! registers hold the size, the count or the pointer it is given.

use object::{Object, ObjectSegment, ObjectSymbol};
use serde::Serialize;
use std::io::Read;

const MAX_MODULE_BYTES: u64 = 256 * 1024 * 1024;

/// Positions of `rcx`, `rsi` and `rdi` in the sampled registers (AX, BX, CX, DX, SI, DI, ...).
pub const CX: usize = 2;
pub const SI: usize = 4;
pub const DI: usize = 5;

/// What an entry does to the accounting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Call {
    /// A new block of the size in the first register.
    Malloc,
    /// A new block of count (first) times size (second).
    Calloc,
    /// The block of the first register moved to a block of the size in the second.
    Realloc,
    /// The block of the first register freed.
    Free,
}

/// One entry point: where its uprobe goes and which registers the accounting reads.
#[derive(Clone, Debug, Serialize)]
pub struct Entry {
    pub name: String,
    pub call: Call,
    /// File offset of the function in `Allocator::path`.
    #[serde(skip)]
    pub offset: u64,
    /// The registers of the first and second value `call` reads.
    #[serde(skip)]
    pub args: (usize, usize),
}

/// The allocator a process calls: its entry points in one mapped file.
#[derive(Clone, Debug, Serialize)]
pub struct Allocator {
    /// `libc` (an exported `malloc`), `rust` (the `__rust_*` shims), `mimalloc` or `jemalloc`.
    pub kind: &'static str,
    /// The file as the process maps it.
    pub path: String,
    /// The same file reached through the process's root (`/proc/PID/root/…`), checked to be the
    /// mapped device and inode: the path the uprobes are placed on.
    #[serde(skip)]
    pub probe_path: String,
    /// Other mapped files that also export `malloc` and `free` (a plugin, a second allocator):
    /// the process may call one of them instead, which this capture would not see.
    pub alternatives: Vec<String>,
    pub entries: Vec<Entry>,
}

type Table = &'static [(&'static str, Call, (usize, usize))];

const LIBC: Table = &[
    ("malloc", Call::Malloc, (DI, SI)),
    ("calloc", Call::Calloc, (DI, SI)),
    ("realloc", Call::Realloc, (DI, SI)),
    ("free", Call::Free, (DI, SI)),
];
/// `__rust_realloc(ptr, old_size, align, new_size)`: the new size is the fourth argument.
const RUST: Table = &[
    ("__rust_alloc", Call::Malloc, (DI, SI)),
    ("__rust_alloc_zeroed", Call::Malloc, (DI, SI)),
    ("__rust_realloc", Call::Realloc, (DI, CX)),
    ("__rust_dealloc", Call::Free, (DI, SI)),
];
const MIMALLOC: Table = &[
    ("mi_malloc", Call::Malloc, (DI, SI)),
    ("mi_zalloc", Call::Malloc, (DI, SI)),
    ("mi_malloc_aligned", Call::Malloc, (DI, SI)),
    ("mi_zalloc_aligned", Call::Malloc, (DI, SI)),
    ("mi_calloc", Call::Calloc, (DI, SI)),
    ("mi_realloc", Call::Realloc, (DI, SI)),
    ("mi_realloc_aligned", Call::Realloc, (DI, SI)),
    ("mi_free", Call::Free, (DI, SI)),
    ("mi_free_size", Call::Free, (DI, SI)),
    ("mi_free_aligned", Call::Free, (DI, SI)),
    ("mi_free_size_aligned", Call::Free, (DI, SI)),
];
/// jemalloc built with a prefix (`_rjem_` by tikv-jemalloc-sys, `je_`); unprefixed it is `libc`.
const JEMALLOC: Table = &[
    ("malloc", Call::Malloc, (DI, SI)),
    ("mallocx", Call::Malloc, (DI, SI)),
    ("calloc", Call::Calloc, (DI, SI)),
    ("realloc", Call::Realloc, (DI, SI)),
    ("rallocx", Call::Realloc, (DI, SI)),
    ("free", Call::Free, (DI, SI)),
    ("dallocx", Call::Free, (DI, SI)),
    ("sdallocx", Call::Free, (DI, SI)),
];
const JEMALLOC_PREFIXES: [&str; 2] = ["_rjem_", "je_"];

/// The name an entry table knows `symbol` by: a Rust path's last segment (`__rustc::__rust_alloc`,
/// mangled or not), jemalloc's name without its prefix, or the symbol itself.
fn table_name(kind: &str, symbol: &str) -> Option<String> {
    match kind {
        "rust" => {
            let path = format!("{:#}", rustc_demangle::demangle(symbol));
            Some(path.rsplit("::").next().unwrap_or(&path).to_owned())
        }
        "jemalloc" => JEMALLOC_PREFIXES.iter().find_map(|prefix| symbol.strip_prefix(prefix)).map(str::to_owned),
        _ => Some(symbol.to_owned()),
    }
}

/// The entries of `kind` among `symbols` (name, file offset); `None` without an allocation and a
/// free entry.
fn entries(kind: &str, symbols: impl Iterator<Item = (String, u64)>) -> Option<Vec<Entry>> {
    let table = match kind {
        "rust" => RUST,
        "mimalloc" => MIMALLOC,
        "jemalloc" => JEMALLOC,
        _ => LIBC,
    };
    let mut found: Vec<Entry> = Vec::new();
    for (symbol, offset) in symbols {
        let Some(name) = table_name(kind, &symbol) else { continue };
        if let Some((_, call, args)) = table.iter().find(|(entry, _, _)| *entry == name)
            && !found.iter().any(|entry| entry.offset == offset || entry.name == symbol)
        {
            found.push(Entry { name: symbol, call: *call, offset, args: *args });
        }
    }
    found.sort_by(|a, b| a.call.cmp(&b.call).then_with(|| a.name.cmp(&b.name)));
    let allocates = found.iter().any(|entry| entry.call != Call::Free);
    let frees = found.iter().any(|entry| entry.call == Call::Free);
    (allocates && frees).then_some(found)
}

/// The file offset of `address` through the load segment holding it.
fn file_offset(file: &object::File<'_>, address: u64) -> Option<u64> {
    file.segments().find_map(|segment| {
        let (offset, size) = segment.file_range();
        let start = segment.address();
        (address >= start && address < start.saturating_add(size)).then(|| offset + (address - start))
    })
}

/// The defined symbols of a file with their file offsets: the dynamic ones, and with `all` the
/// static ones too (an allocator linked into the program exports nothing).
fn symbols(file: &object::File<'_>, all: bool) -> Vec<(String, u64)> {
    let statics = all.then(|| file.symbols()).into_iter().flatten();
    file.dynamic_symbols()
        .chain(statics)
        .filter(|symbol| symbol.is_definition() && symbol.address() != 0)
        .filter_map(|symbol| Some((symbol.name().ok()?.to_owned(), file_offset(file, symbol.address())?)))
        .collect()
}

/// The allocator of `kind` in one file; `all` reads its static symbols too.
pub fn in_file(kind: &'static str, path: &str, data: &[u8], all: bool) -> Option<Allocator> {
    let file = object::File::parse(data).ok()?;
    let entries = entries(kind, symbols(&file, all).into_iter())?;
    Some(Allocator { kind, path: path.to_owned(), probe_path: path.to_owned(), alternatives: Vec::new(), entries })
}

/// The C library allocators a system `#[global_allocator]` ends in.
const LIBC_ALLOCATORS: [&str; 6] = ["malloc", "calloc", "realloc", "posix_memalign", "aligned_alloc", "memalign"];

/// Whether the program's Rust heap bypasses the C library: its `__rust_alloc` shim reaches neither
/// a C allocator through the PLT nor std's default (`__rdl_alloc`), so a custom
/// `#[global_allocator]` serves it.
fn heap_bypasses_libc(image: &crate::image::Image) -> bool {
    let shim =
        image.symbols.iter().find(|(_, name)| table_name("rust", name).is_some_and(|name| name == "__rust_alloc"));
    let Some(function) = shim.and_then(|(address, _)| image.function_at(*address)) else { return false };
    let Some(code) = image.code(&function) else { return false };
    let mut libc = false;
    crate::scan::decode(code, function.start, |instruction| {
        // Rust calls a C function through its GOT slot (`call [rip+slot]`), C through the PLT.
        if instruction.is_ip_rel_memory_operand() {
            let slot = instruction.ip_rel_memory_address();
            let named = image.imports.binary_search_by_key(&slot, |(address, _)| *address).ok();
            libc |= named.is_some_and(|index| LIBC_ALLOCATORS.contains(&image.imports[index].1.as_str()));
        }
        let Some(target) = crate::scan::branch_target(instruction) else { return };
        let import = crate::runtime::plt_import(image, target);
        let default = image
            .symbols
            .binary_search_by_key(&target, |(address, _)| *address)
            .ok()
            .and_then(|index| table_name("rust", &image.symbols[index].1))
            .is_some_and(|name| name.starts_with("__rdl_"));
        libc |= default || import.is_some_and(|name| LIBC_ALLOCATORS.contains(&name));
    });
    !libc
}

/// Search order for an exported `malloc`: the executable (a statically linked allocator), then
/// other libraries (an interposed jemalloc, mimalloc, tcmalloc), then the C library.
fn rank(path: &str, exe: &str) -> u8 {
    let name = std::path::Path::new(path).file_name().and_then(|n| n.to_str()).unwrap_or(path);
    if path == exe {
        0
    } else if name.starts_with("libc.so") || name.starts_with("libc-") || name.starts_with("ld-musl") {
        2
    } else {
        1
    }
}

/// `(major, minor)` of a `stat` device number.
const fn device(dev: u64) -> (u64, u64) {
    (((dev >> 8) & 0xfff) | ((dev >> 32) & !0xfff), (dev & 0xff) | ((dev >> 12) & !0xff))
}

/// The executable files the process maps, in the search order, each read through the process's
/// root and checked to be the mapped device and inode: (path, probe path, bytes).
/// A mapped file: its path, the path to probe it at, and its bytes.
type Mapped = (String, String, Vec<u8>);

fn mapped_files(session: &crate::live::procfs::LiveSession) -> (Option<String>, Vec<Mapped>) {
    use std::os::unix::fs::MetadataExt;
    let exe = session.regions.iter().find(|region| region.is_target_image).and_then(|r| r.pathname.clone());
    let mut files: Vec<(String, (u64, u64), u64)> = session
        .regions
        .iter()
        .filter(|region| region.perms.as_bytes().get(2) == Some(&b'x'))
        .filter_map(|region| {
            let path = region.pathname.clone()?;
            let (major, minor) = region.dev.split_once(':')?;
            let dev = (u64::from_str_radix(major, 16).ok()?, u64::from_str_radix(minor, 16).ok()?);
            Some((path, dev, region.inode))
        })
        .filter(|(path, _, _)| path.starts_with('/') && !path.ends_with(" (deleted)"))
        .collect();
    files.sort_by_key(|(path, _, _)| rank(path, exe.as_deref().unwrap_or("")));
    let mut seen = std::collections::BTreeSet::new();
    files.retain(|(path, _, _)| seen.insert(path.clone()));
    let read = files
        .into_iter()
        .filter_map(|(path, dev, inode)| {
            // Through the process's root: the file it maps, even in another mount namespace.
            let probe_path = format!("/proc/{}/root{path}", session.process.pid);
            let file = std::fs::File::open(&probe_path).ok()?;
            let metadata = file.metadata().ok()?;
            if device(metadata.dev()) != dev || metadata.ino() != inode {
                return None;
            }
            let mut data = Vec::new();
            file.take(MAX_MODULE_BYTES).read_to_end(&mut data).ok()?;
            Some((path, probe_path, data))
        })
        .collect();
    (exe, read)
}

/// The allocator to trace. `choice`: `auto` (or none), `libc`, `rust`, `mimalloc`, `jemalloc`, or
/// the path of a mapped file that exports `malloc` and `free`.
pub fn find(session: &crate::live::procfs::LiveSession, choice: Option<&str>) -> Result<Allocator, String> {
    let choice = choice.unwrap_or("auto");
    let (exe, files) = mapped_files(session);
    let is_exe = |path: &str| exe.as_deref() == Some(path);
    let with_probe = |mut allocator: Allocator, probe: &str| {
        probe.clone_into(&mut allocator.probe_path);
        allocator
    };
    // A kind linked into the program, or (mimalloc, jemalloc) loaded as a library exporting its API.
    let of_kind = |kind: &'static str| {
        files.iter().find_map(|(path, probe, data)| {
            let linked = is_exe(path);
            (linked || kind != "rust")
                .then(|| in_file(kind, path, data, linked))
                .flatten()
                .map(|a| with_probe(a, probe))
        })
    };
    match choice {
        "rust" | "mimalloc" | "jemalloc" => {
            let kind = match choice {
                "rust" => "rust",
                "mimalloc" => "mimalloc",
                _ => "jemalloc",
            };
            return of_kind(kind).ok_or_else(|| {
                format!("no_allocator: no {kind} entry points in the program's symbols or a mapped library's exports (a stripped program keeps none)")
            });
        }
        "auto" => {
            for kind in ["mimalloc", "jemalloc"] {
                if let Some(allocator) = of_kind(kind) {
                    return Ok(allocator);
                }
            }
            // A custom #[global_allocator] that is neither and does not end in libc: its heap is
            // seen at the shims.
            if heap_bypasses_libc(&session.image)
                && let Some(allocator) = of_kind("rust")
            {
                return Ok(allocator);
            }
        }
        _ => {}
    }
    let preferred = (!matches!(choice, "auto" | "libc")).then_some(choice);
    let mut chosen: Option<Allocator> = None;
    for (path, probe, data) in &files {
        if preferred.is_some_and(|wanted| wanted != path) {
            continue;
        }
        if let Some(allocator) = in_file("libc", path, data, false) {
            match &mut chosen {
                None => chosen = Some(with_probe(allocator, probe)),
                Some(first) => first.alternatives.push(path.clone()),
            }
        }
    }
    if let Some(allocator) = chosen {
        return Ok(allocator);
    }
    if let Some(wanted) = preferred {
        return Err(format!("no_allocator: {wanted} is not a file the process maps that exports malloc and free"));
    }
    Err("no_allocator: no mapped file exports malloc and free, and the program's symbols name no Rust, mimalloc or jemalloc entry points (a stripped program keeps none)".to_owned())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::{Call, entries, table_name};

    #[test]
    fn the_executable_then_other_libraries_then_libc_are_searched() {
        let exe = "/srv/app";
        assert_eq!(super::rank("/srv/app", exe), 0);
        assert_eq!(super::rank("/usr/lib/libjemalloc.so.2", exe), 1);
        assert_eq!(super::rank("/usr/lib/x86_64-linux-gnu/libc.so.6", exe), 2);
    }

    #[test]
    fn rust_shims_are_known_by_their_last_segment_mangled_or_not() {
        assert_eq!(table_name("rust", "__rust_alloc").as_deref(), Some("__rust_alloc"));
        assert_eq!(table_name("rust", "_RNvCsdBezedODhTA_7___rustc12___rust_alloc").as_deref(), Some("__rust_alloc"));
        assert_eq!(table_name("jemalloc", "_rjem_sdallocx").as_deref(), Some("sdallocx"));
        assert_eq!(table_name("jemalloc", "mallocx"), None);
    }

    #[test]
    fn entries_need_an_allocation_and_a_free_and_read_the_right_registers() {
        let symbols =
            |names: &[(&str, u64)]| names.iter().map(|(n, o)| ((*n).to_owned(), *o)).collect::<Vec<_>>().into_iter();
        let rust = entries(
            "rust",
            symbols(&[("__rust_alloc", 0x10), ("__rust_realloc", 0x20), ("__rust_dealloc", 0x30), ("other", 0x40)]),
        )
        .unwrap();
        assert_eq!(rust.len(), 3);
        let realloc = rust.iter().find(|entry| entry.call == Call::Realloc).unwrap();
        assert_eq!(realloc.args, (super::DI, super::CX), "the new size is the fourth argument");
        assert!(entries("rust", symbols(&[("__rust_alloc", 0x10)])).is_none());
        let mimalloc =
            entries("mimalloc", symbols(&[("mi_malloc_aligned", 1), ("mi_free", 2), ("mi_calloc", 3)])).unwrap();
        assert_eq!(
            mimalloc.iter().map(|entry| entry.call).collect::<Vec<_>>(),
            [Call::Malloc, Call::Calloc, Call::Free]
        );
    }
}
