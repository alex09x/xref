/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Parallel whole-binary call graph, shortest call chains (`path`) and caller/callee trees (`tree`).

mod indirect;
pub mod reach;
mod vtable_paths;
pub use vtable_paths::vtable_methods;

use std::collections::{HashMap, VecDeque};
use std::error::Error;
use std::io::Write;
use std::ops::Range;

use iced_x86::Instruction;
use rayon::prelude::*;

use crate::cli::parse_number;
use crate::commands::{Res, function};
use crate::debug_lines::LineTable;
use crate::image::{Image, Slot};
use crate::listing::{goes_out, is_call};
use crate::locations::{Location, locations};
use crate::scan::{branch_target, decode, memory_address};
use crate::source::location_at;
use indirect::{SlotLoads, write_entries, write_unfollowed};

pub fn call_target(image: &Image, instruction: &Instruction) -> Option<u64> {
    branch_target(instruction).or_else(|| {
        if let Some(place) = memory_address(instruction)
            && let Some(Slot::Pointer(t)) = image.slot(place)
        {
            Some(t)
        } else {
            None
        }
    })
}

#[derive(Default)]
pub struct CallGraph {
    pub callees: HashMap<u64, Vec<(u64, u64)>>,
    pub callers: HashMap<u64, Vec<(u64, u64)>>,
    /// Indirect calls (`call reg`, `call [reg+off]`) with no static target, by calling function.
    pub unresolved: HashMap<u64, Vec<u64>>,
    /// Code taking a function's address (`lea r, [rip+fn]`), by function: where it may be called
    /// indirectly from.
    pub taken: HashMap<u64, Vec<u64>>,
    /// Pointer slots named by `rip`-relative code: called through (`call [slot]`), or read as data
    /// (the pointer travels on). A slot only called through adds no way in beyond its edges.
    pub slots_called: std::collections::HashSet<u64>,
    pub slots_read: std::collections::HashSet<u64>,
}

enum Site {
    Edge(u64, u64, u64),
    Unresolved(u64, u64),
    Taken(u64, u64),
    SlotCalled(u64),
    SlotRead(u64),
}

impl CallGraph {
    pub fn build(image: &Image) -> Self {
        // AArch64 code: the calls `calls` lists (#347).
        if image.metadata.arm64 {
            return crate::arm64::graph::build(image);
        }
        let sites: Vec<Site> = image
            .functions
            .par_iter()
            .filter_map(|f| Some((f, image.code(f)?)))
            .flat_map_iter(|(f, bytes)| {
                let mut out = Vec::new();
                let mut loaded = SlotLoads::default();
                decode(bytes, f.start, |instruction| {
                    let slot = loaded.call_slot(instruction);
                    loaded.step(instruction);
                    let target = call_target(image, instruction).or_else(|| match slot.and_then(|s| image.slot(s)) {
                        Some(Slot::Pointer(t)) => Some(t),
                        _ => None,
                    });
                    let memory = memory_address(instruction);
                    let external = slot.or(memory);
                    let external = external.is_some_and(|s| matches!(image.slot(s), Some(Slot::Import(_))));
                    let callee = target.and_then(|t| image.function_at(t));
                    if let Some(place) = memory
                        && image.slot(place).is_some()
                    {
                        out.push(if is_call(instruction, f) { Site::SlotCalled(place) } else { Site::SlotRead(place) });
                    }
                    if goes_out(instruction, f)
                        && let Some(callee) = callee
                    {
                        out.push(Site::Edge(f.start, instruction.ip(), callee.start));
                    } else if instruction.mnemonic() == iced_x86::Mnemonic::Lea
                        && let Some(place) = memory
                        && image.function_at(place).is_some_and(|g| g.start == place)
                    {
                        out.push(Site::Taken(place, instruction.ip()));
                    } else if callee.is_none()
                        && !external
                        && instruction.flow_control() == iced_x86::FlowControl::IndirectCall
                    {
                        out.push(Site::Unresolved(f.start, instruction.ip()));
                    }
                });
                out
            })
            .collect();
        let mut out_edges: HashMap<u64, Vec<(u64, u64)>> = HashMap::new();
        let mut in_edges: HashMap<u64, Vec<(u64, u64)>> = HashMap::new();
        let mut unresolved: HashMap<u64, Vec<u64>> = HashMap::new();
        let mut taken: HashMap<u64, Vec<u64>> = HashMap::new();
        let (mut slots_called, mut slots_read) = (std::collections::HashSet::new(), std::collections::HashSet::new());
        for site in sites {
            match site {
                Site::Edge(from, ip, to) => {
                    out_edges.entry(from).or_default().push((ip, to));
                    in_edges.entry(to).or_default().push((ip, from));
                }
                Site::Unresolved(caller, ip) => unresolved.entry(caller).or_default().push(ip),
                Site::Taken(target, ip) => taken.entry(target).or_default().push(ip),
                Site::SlotCalled(place) => {
                    slots_called.insert(place);
                }
                Site::SlotRead(place) => {
                    slots_read.insert(place);
                }
            }
        }
        Self { callees: out_edges, callers: in_edges, unresolved, taken, slots_called, slots_read }
    }

    /// Functions reachable from `from` within `depth` hops, with their hop count.
    pub fn reachable(&self, from: u64, depth: usize) -> HashMap<u64, usize> {
        let mut dist = HashMap::from([(from, 0)]);
        let mut queue = VecDeque::from([from]);
        while let Some(cur) = queue.pop_front() {
            let d = dist[&cur];
            if d >= depth {
                continue;
            }
            for &(_, callee) in self.callees.get(&cur).map_or(&[][..], Vec::as_slice) {
                if let std::collections::hash_map::Entry::Vacant(e) = dist.entry(callee) {
                    e.insert(d + 1);
                    queue.push_back(callee);
                }
            }
        }
        dist
    }
}

pub fn resolve_addr(image: &Image, spec: &str) -> Result<u64, Box<dyn Error>> {
    // Report labels name the module (`target:...`) and print unsymbolized code as `fn_<hex>`.
    let spec = spec.strip_prefix("target:").unwrap_or(spec);
    if let Ok(addr) = parse_number(spec) {
        return Ok(addr);
    }
    // Rust names as reports print them (`<my_crate::state::State>::load`, with or without the impl
    // brackets) are matched against the demangled symbols. Most specific first: raw exact,
    // demangled exact, a whole trailing path (`State::load` is `my_crate::state::State::load`, not
    // its `::{{closure}}` or `load_helper`), and only then a substring, raw before demangled.
    let plain = |text: &str| text.chars().filter(|c| !matches!(c, '<' | '>')).collect::<String>();
    let wanted = plain(spec);
    let suffix = format!("::{wanted}");
    let demangled: Vec<(u64, String)> = image
        .symbols
        .iter()
        .map(|(addr, name)| (*addr, plain(&format!("{:#}", rustc_demangle::demangle(name)))))
        .collect();
    image
        .symbols
        .iter()
        .find(|(_, name)| name == spec)
        .map(|(addr, _)| *addr)
        .or_else(|| demangled.iter().find(|(_, name)| *name == wanted).map(|(addr, _)| *addr))
        .or_else(|| demangled.iter().find(|(_, name)| name.ends_with(&suffix)).map(|(addr, _)| *addr))
        .or_else(|| image.symbols.iter().find(|(_, name)| name.contains(spec)).map(|(addr, _)| *addr))
        .or_else(|| demangled.iter().find(|(_, name)| name.contains(&wanted)).map(|(addr, _)| *addr))
        // An unsymbolized report label, last: `fn_b` may also be part of a symbol name.
        .or_else(|| spec.strip_prefix("fn_").and_then(|hex| u64::from_str_radix(hex, 16).ok()))
        .ok_or_else(|| format!("no function matches {spec:?}").into())
}

pub fn resolve(image: &Image, spec: &str) -> Result<Range<u64>, Box<dyn Error>> {
    function(image, resolve_addr(image, spec)?)
}

fn unique_edges(list: &[(u64, u64)]) -> Vec<(u64, u64, usize)> {
    let mut out: Vec<(u64, u64, usize)> = Vec::new();
    for &(ip, target) in list {
        if let Some(entry) = out.iter_mut().find(|(_, t, _)| *t == target) {
            entry.2 += 1;
        } else {
            out.push((ip, target, 1));
        }
    }
    out
}

struct PathSearch<'a> {
    to: u64,
    target_hops: usize,
    graph: &'a CallGraph,
    dist: &'a HashMap<u64, usize>,
    /// Candidate edges through vtable calls (`--via-vtables`): caller -> `(call address, callee)`.
    guessed: &'a HashMap<u64, Vec<(u64, u64)>>,
}

fn dfs_paths(
    u: u64,
    search: &PathSearch<'_>,
    nodes: &mut Vec<u64>,
    sites: &mut Vec<u64>,
    chains: &mut Vec<(Vec<u64>, Vec<u64>)>,
) {
    if sites.len() == search.target_hops {
        if u == search.to && chains.len() < 32 {
            chains.push((nodes.clone(), sites.clone()));
        }
        return;
    }
    let direct = search.graph.callees.get(&u).map(|list| unique_edges(list)).unwrap_or_default();
    let guessed = search.guessed.get(&u).into_iter().flatten().map(|&(ip, v)| (ip, v, 1));
    let edges: Vec<(u64, u64, usize)> = direct.into_iter().chain(guessed).collect();
    for (ip, v, _) in edges {
        if !nodes.contains(&v) && search.dist.get(&v).is_some_and(|&d| sites.len() + 1 + d <= search.target_hops) {
            nodes.push(v);
            sites.push(ip);
            dfs_paths(v, search, nodes, sites, chains);
            sites.pop();
            nodes.pop();
        }
    }
}

#[cfg(test)]
pub fn path(image: &Image, from_spec: &str, to_spec: &str, depth: usize, out: &mut dyn Write) -> Res {
    path_with(image, from_spec, to_spec, depth, false, out)
}

/// `path`, with `via_vtables` also taking every `call [reg+off]` as a candidate caller of each
/// vtable method stored at `off` (marked `?` in the output).
pub fn path_with(
    image: &Image,
    from_spec: &str,
    to_spec: &str,
    depth: usize,
    via_vtables: bool,
    out: &mut dyn Write,
) -> Res {
    let from = resolve(image, from_spec)?.start;
    let mut graph = CallGraph::build(image);
    // An import (`memcpy`, its GOT slot or PLT stub) is one node, at its slot, reached by every call
    // through the slot or a stub.
    let mut import_name = None;
    let to = match resolve(image, to_spec) {
        Ok(function) => function.start,
        Err(error) => {
            let import = import_named(image, to_spec).filter(|_| !image.metadata.arm64);
            let Some(import) = import else { return Err(error) };
            let Some(&node) = import.slots.first().or_else(|| import.stubs.first()) else { return Err(error) };
            for (ip, caller) in import_calls(image, &import) {
                graph.callers.entry(node).or_default().push((ip, caller));
                graph.callees.entry(caller).or_default().push((ip, node));
            }
            import_name = Some(import.name);
            node
        }
    };
    let candidates = via_vtables.then(|| vtable_paths::Candidates::build(image, &graph));
    let mut guessed: HashMap<u64, Vec<(u64, u64)>> = HashMap::new();
    let mut dist: HashMap<u64, usize> = HashMap::new();
    let mut queue = VecDeque::new();
    dist.insert(to, 0);
    queue.push_back(to);
    while let Some(cur) = queue.pop_front() {
        let d = dist[&cur];
        if d >= depth {
            continue;
        }
        let direct = graph.callers.get(&cur).into_iter().flatten().copied();
        let vtable = candidates.as_ref().map(|c| c.callers(cur)).unwrap_or_default();
        for &(ip, caller) in &vtable {
            guessed.entry(caller).or_default().push((ip, cur));
        }
        for (_, caller) in direct.chain(vtable) {
            if let std::collections::hash_map::Entry::Vacant(e) = dist.entry(caller) {
                e.insert(d + 1);
                queue.push_back(caller);
            }
        }
    }
    let mut chains = Vec::new();
    if let Some(&min_hops) = dist.get(&from) {
        let max_hops = depth.min(min_hops + 2);
        let mut nodes = vec![from];
        let mut sites = Vec::new();
        for target_hops in min_hops..=max_hops {
            let search = PathSearch { to, target_hops, graph: &graph, dist: &dist, guessed: &guessed };
            dfs_paths(from, &search, &mut nodes, &mut sites, &mut chains);
        }
    }
    let is_guess = |caller: u64, ip: u64| guessed.get(&caller).is_some_and(|edges| edges.iter().any(|e| e.0 == ip));
    let mut any_guess = false;
    for (nodes, sites) in &chains {
        let nodes_str: Vec<String> = nodes
            .iter()
            .map(|&n| match &import_name {
                Some(name) if n == to => format!("{n:#x} {name} (import)"),
                _ => format!("{n:#x}{}", crate::names::suffix(image, n)),
            })
            .collect();
        let sites_str: Vec<String> = nodes
            .iter()
            .zip(sites)
            .map(|(&caller, &ip)| {
                let guess =
                    is_guess(caller, ip) && !graph.callees.get(&caller).is_some_and(|e| e.iter().any(|d| d.0 == ip));
                any_guess |= guess;
                if guess { format!("{ip:#x}?") } else { format!("{ip:#x}") }
            })
            .collect();
        writeln!(out, "{}  (via {})", nodes_str.join(" -> "), sites_str.join(", "))?;
    }
    writeln!(out, "{} paths", chains.len())?;
    if let Some(candidates) = &candidates {
        writeln!(out, "{}", candidates.summary())?;
    }
    if any_guess && let Some(candidates) = &candidates {
        writeln!(
            out,
            "? = a call through a vtable slot ({}): the next function is one of the methods stored at that offset of some vtable, not proven to be the one called",
            candidates.form()
        )?;
    }
    if chains.is_empty() {
        write_unfollowed(&graph, from, depth, out)?;
        write_entries(image, &graph, &dist, to, out)?;
    }
    Ok(())
}

fn first_loc(image: &Image, all_locations: &[Location], lines: Option<&LineTable>, f: &Range<u64>) -> String {
    if let Some(place) = lines.and_then(|table| table.at(f.start)) {
        return format!("  {place}");
    }
    if image.metadata.arm64 {
        return crate::arm64::graph::first_location(image, all_locations, f)
            .map(|loc| format!("  {}:{}:{}", loc.file, loc.line, loc.col))
            .unwrap_or_default();
    }
    let Some(bytes) = image.code(f) else { return String::new() };
    let mut found = None;
    decode(bytes, f.start, |instruction| {
        if found.is_some() || !instruction.is_ip_rel_memory_operand() {
            return;
        }
        if let Some(loc) = location_at(all_locations, instruction.ip_rel_memory_address()) {
            found = Some(format!("  {}:{}:{}", loc.file, loc.line, loc.col));
        }
    });
    found.unwrap_or_default()
}

struct TreeCtx<'a> {
    image: &'a Image,
    adj: &'a HashMap<u64, Vec<(u64, u64)>>,
    locations: &'a [Location],
    lines: Option<&'a LineTable>,
    depth: usize,
}

fn write_tree(ctx: &TreeCtx<'_>, node: u64, level: usize, ancestors: &mut Vec<u64>, out: &mut dyn Write) -> Res {
    if level > ctx.depth {
        return Ok(());
    }
    let Some(list) = ctx.adj.get(&node) else { return Ok(()) };
    let indent = "  ".repeat(level);
    for (ip, next, count) in unique_edges(list) {
        let f = ctx.image.function_at(next).unwrap_or(next..next);
        let mult = if count > 1 { format!(" x{count}") } else { String::new() };
        let name = crate::names::suffix(ctx.image, f.start);
        if ancestors.contains(&next) {
            writeln!(out, "{indent}{:#x}..{:#x}{name}  at {ip:#x}{mult} (cycle)", f.start, f.end)?;
        } else {
            let src = first_loc(ctx.image, ctx.locations, ctx.lines, &f);
            writeln!(out, "{indent}{:#x}..{:#x}{name}  at {ip:#x}{mult}{src}", f.start, f.end)?;
            ancestors.push(next);
            write_tree(ctx, next, level + 1, ancestors, out)?;
            ancestors.pop();
        }
    }
    Ok(())
}

pub fn tree(image: &Image, spec: &str, callers_mode: bool, depth: usize, out: &mut dyn Write) -> Res {
    let root = resolve(image, spec)?;
    let graph = CallGraph::build(image);
    let all_locations = locations(image);
    let lines = crate::debug_lines::unless_panic_locations(image, &all_locations, None);
    let adj = if callers_mode { &graph.callers } else { &graph.callees };
    writeln!(
        out,
        "{:#x}..{:#x}{}{}",
        root.start,
        root.end,
        crate::names::suffix(image, root.start),
        first_loc(image, &all_locations, lines.as_ref(), &root)
    )?;
    let ctx = TreeCtx { image, adj, locations: &all_locations, lines: lines.as_ref(), depth };
    let mut ancestors = vec![root.start];
    write_tree(&ctx, root.start, 1, &mut ancestors, out)
}

/// How the calls to an import are made: through the PLT stubs that jump via its GOT slot, or
/// through the slot itself (`call [rip+slot]`, as Rust and `-fno-plt` code call).
#[derive(Clone, Debug, Default)]
pub struct ImportTargets {
    pub name: String,
    pub slots: Vec<u64>,
    pub stubs: Vec<u64>,
}

impl ImportTargets {
    /// Whether `instruction` (a call or jump) goes to the import.
    pub fn matches(&self, instruction: &Instruction) -> bool {
        branch_target(instruction).is_some_and(|target| self.stubs.contains(&target))
            || memory_address(instruction).is_some_and(|place| self.slots.contains(&place))
    }
}

/// The import named `name` (`memcpy`, or `memcpy@GLIBC_2.14` as a version is printed): its GOT slots
/// and the PLT stubs the program calls it through; `None` when the binary imports no such name.
pub fn import_targets(image: &Image, name: &str) -> Option<ImportTargets> {
    let bare = |text: &str| text.split('@').next().unwrap_or(text).to_owned();
    let wanted = bare(name);
    let slots: Vec<u64> =
        image.imports.iter().filter(|(_, import)| bare(import) == wanted).map(|(slot, _)| *slot).collect();
    if slots.is_empty() {
        return None;
    }
    let mut stubs: Vec<u64> = image
        .functions
        .par_iter()
        .filter_map(|function| Some((function, image.code(function)?)))
        .flat_map_iter(|(function, code)| {
            let mut found = Vec::new();
            crate::scan::decode(code, function.start, |instruction| {
                if let Some(target) = branch_target(instruction)
                    && !function.contains(&target)
                    && crate::runtime::plt_import(image, target).is_some_and(|import| bare(import) == wanted)
                {
                    found.push(target);
                }
            });
            found
        })
        .collect();
    stubs.sort_unstable();
    stubs.dedup();
    Some(ImportTargets { name: wanted, slots, stubs })
}

/// The import an address stands for: one of its GOT slots, or a PLT stub jumping through one.
pub fn import_at(image: &Image, address: u64) -> Option<ImportTargets> {
    let by_slot = image
        .imports
        .binary_search_by_key(&address, |(slot, _)| *slot)
        .ok()
        .map(|index| image.imports[index].1.as_str());
    let name = by_slot.or_else(|| crate::runtime::plt_import(image, address))?.to_owned();
    import_targets(image, &name)
}

/// The import `spec` names: an address of one of its slots or stubs, or its name when no symbol
/// of the binary has that exact name.
pub fn import_named(image: &Image, spec: &str) -> Option<ImportTargets> {
    if let Ok(address) = parse_number(spec) {
        return import_at(image, address);
    }
    if image.symbols.iter().any(|(_, name)| name == spec) {
        return None;
    }
    import_targets(image, spec)
}

/// The calls and tail jumps of an import, outside its own stubs: `(ip, calling function's start)`.
pub fn import_calls(image: &Image, import: &ImportTargets) -> Vec<(u64, u64)> {
    let mut calls: Vec<(u64, u64)> = image
        .functions
        .par_iter()
        .filter(|f| !import.stubs.iter().any(|stub| f.contains(stub)))
        .filter_map(|f| Some((f, image.code(f)?)))
        .flat_map_iter(|(f, bytes)| {
            let mut calls = Vec::new();
            crate::scan::decode(bytes, f.start, |instruction| {
                use iced_x86::FlowControl::{Call, IndirectBranch, IndirectCall, UnconditionalBranch};
                if matches!(instruction.flow_control(), Call | IndirectCall | UnconditionalBranch | IndirectBranch)
                    && import.matches(instruction)
                {
                    calls.push((instruction.ip(), f.start));
                }
            });
            calls
        })
        .collect();
    calls.sort_unstable();
    calls
}

#[cfg(test)]
mod tests {
    use super::{path, resolve, tree};
    use crate::image::{Image, Segment};

    #[test]
    fn finds_shortest_paths_and_renders_trees_with_cycles_and_locations() {
        let mut data = vec![0xc3u8; 0x300];
        // 0x1000 (fn_a): call 0x1020 (2x), call [rip + ...] -> 0x1200 (Pointer to 0x1040), ret
        data[0x00..0x05].copy_from_slice(&[0xe8, 0x1b, 0x00, 0x00, 0x00]); // 0x1000: call 0x1020
        data[0x05..0x0a].copy_from_slice(&[0xe8, 0x16, 0x00, 0x00, 0x00]); // 0x1005: call 0x1020
        data[0x0a..0x10].copy_from_slice(&[0xff, 0x15, 0xea, 0x01, 0x00, 0x00]); // 0x100a: call [0x11fa] -> 0x1040
        // 0x1020 (fn_b): call 0x1000 (cycle), jmp 0x1040 (tail call)
        data[0x20..0x25].copy_from_slice(&[0xe8, 0xdb, 0xff, 0xff, 0xff]); // 0x1020: call 0x1000
        data[0x25..0x2a].copy_from_slice(&[0xe9, 0x16, 0x00, 0x00, 0x00]); // 0x1025: jmp 0x1040
        // 0x1040 (fn_c): lea rdi, [rip + 0x1b9] -> 0x1200 (panic Location "src/lib.rs":10:5), ret
        data[0x40..0x47].copy_from_slice(&[0x48, 0x8d, 0x3d, 0xb9, 0x01, 0x00, 0x00]);
        data[0x208..0x210].copy_from_slice(&10u64.to_le_bytes());
        data[0x210..0x214].copy_from_slice(&10u32.to_le_bytes());
        data[0x214..0x218].copy_from_slice(&5u32.to_le_bytes());
        data[0x220..0x22a].copy_from_slice(b"src/lib.rs");

        let image = Image {
            data,
            segments: vec![Segment { va: 0x1000, offset: 0, size: 0x300 }],
            functions: vec![0x1000..0x1011, 0x1020..0x102a, 0x1040..0x1048],
            pointers: vec![(0x11fa, 0x1040), (0x1200, 0x1220)],
            imports: Vec::new(),
            symbols: vec![(0x1000, "fn_a".to_owned()), (0x1020, "prefix_fn_b".to_owned()), (0x1040, "fn_c".to_owned())],
            metadata: crate::image_format::Metadata::default(),
        };

        assert!(resolve(&image, "fn_a").is_ok());
        assert!(resolve(&image, "fn_b").is_ok());
        assert!(resolve(&image, "missing").is_err());
        // Rust names as reports print them resolve through the demangled symbols.
        let rust = Image {
            data: vec![0xc3; 0x10],
            segments: vec![Segment { va: 0x1040, offset: 0, size: 0x10 }],
            functions: Vec::new(),
            pointers: Vec::new(),
            imports: Vec::new(),
            // A helper and the closure sort around it: a suffix must still pick the function itself.
            symbols: vec![
                (0x1030, "_ZN8my_crate5state5State11load_helper17h2222222222222222E".to_owned()),
                (0x1048, "_ZN8my_crate5state5State4load28_$u7b$$u7b$closure$u7d$$u7d$17h1111111111111111E".to_owned()),
                (0x1040, "_ZN8my_crate5state5State4load17h0123456789abcdefE".to_owned()),
            ],
            metadata: crate::image_format::Metadata::default(),
        };
        assert_eq!(super::resolve_addr(&rust, "my_crate::state::State::load").ok(), Some(0x1040));
        assert_eq!(super::resolve_addr(&rust, "<my_crate::state::State>::load").ok(), Some(0x1040));
        assert_eq!(super::resolve_addr(&rust, "State::load").ok(), Some(0x1040));
        assert_eq!(super::resolve_addr(&rust, "target:my_crate::state::State::load").ok(), Some(0x1040));
        assert_eq!(super::resolve_addr(&rust, "target:fn_1048").ok(), Some(0x1048));

        let mut path_buf = Vec::new();
        assert!(path(&image, "fn_a", "0x1040", 4, &mut path_buf).is_ok());
        let p_text = String::from_utf8_lossy(&path_buf);
        assert!(p_text.contains("0x1000 fn_a -> 0x1040 fn_c  (via 0x100a)"), "{p_text}");
        assert!(p_text.contains("0x1000 fn_a -> 0x1020 prefix_fn_b -> 0x1040 fn_c  (via 0x1000, 0x1025)"), "{p_text}");

        let mut empty_buf = Vec::new();
        assert!(path(&image, "0x1040", "0x1000", 1, &mut empty_buf).is_ok());
        assert!(String::from_utf8_lossy(&empty_buf).contains("0 paths"));

        let mut t_out = Vec::new();
        assert!(tree(&image, "fn_a", false, 2, &mut t_out).is_ok());
        let t_text = String::from_utf8_lossy(&t_out);
        assert!(t_text.contains("0x1020..0x102a prefix_fn_b  at 0x1000 x2") && t_text.contains("(cycle)"), "{t_text}");
        assert!(t_text.contains("src/lib.rs:10:5"), "{t_text}");

        let mut callers_out = Vec::new();
        assert!(tree(&image, "fn_c", true, 1, &mut callers_out).is_ok());
        assert!(String::from_utf8_lossy(&callers_out).contains("0x1000..0x1011"));
    }
}
