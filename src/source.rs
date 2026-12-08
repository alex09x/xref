/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Machine code to source: `src`, `where` and `files`. Rust code names its source through panic
//! locations; any other binary with DWARF, through its line table (`crate::debug_lines`).

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;

use crate::commands::{Res, function};
use crate::debug_lines::{LineTable, unless_panic_locations};
use crate::image::Image;
use crate::locations::{Location, locations};
use crate::scan::{self, Query, decode};

/// Size of a `core::panic::Location` (file pointer, file length, line, column).
const LOCATION_SIZE: u64 = 24;

/// The location whose struct holds `addr`, from locations sorted by place.
pub fn location_at(locations: &[Location], addr: u64) -> Option<&Location> {
    let end = locations.partition_point(|l| l.place <= addr);
    locations[..end].last().filter(|l| addr < l.place + LOCATION_SIZE)
}

pub fn src(image: &Image, addr: u64, out: &mut dyn Write) -> Res {
    if image.metadata.arm64 {
        return crate::arm64::listing::src(image, addr, out);
    }
    let f = function(image, addr)?;
    let code = image.code(&f).ok_or("function outside the image")?;
    let all = locations(image);
    let mut lines = Vec::new();
    if let Some(table) = unless_panic_locations(image, &all, Some(&f)) {
        lines.extend(table.within(&f).into_iter().map(|(at, place)| format!("{at:#x}  {place}")));
    }
    decode(code, f.start, |instruction| {
        if instruction.is_ip_rel_memory_operand()
            && let Some(l) = location_at(&all, instruction.ip_rel_memory_address())
        {
            lines.push(format!("{:#x}  {}:{}:{}", instruction.ip(), l.file, l.line, l.col));
        }
    });
    crate::listing::heading(image, &f, out)?;
    for line in &lines {
        writeln!(out, "{line}")?;
    }
    writeln!(out, "{} locations", lines.len())?;
    Ok(())
}

pub fn places(image: &Image, pattern: &str, line: Option<u32>, out: &mut dyn Write) -> Res {
    let all = locations(image);
    if let Some(table) = unless_panic_locations(image, &all, None) {
        return line_places(image, &table, pattern, line, out);
    }
    let matched: Vec<&Location> =
        all.iter().filter(|l| l.file.contains(pattern) && line.is_none_or(|wanted| l.line == wanted)).collect();
    let mut addresses: Vec<u64> = matched.iter().map(|l| l.place).collect();
    addresses.sort_unstable();
    let hits = scan::search(image, &Query::Ref(addresses));
    let mut by_function: BTreeMap<(u64, u64), Vec<String>> = BTreeMap::new();
    for hit in &hits {
        if let Some(l) = hit.memory.and_then(|addr| location_at(&all, addr)) {
            by_function
                .entry((hit.function.start, hit.function.end))
                .or_default()
                .push(format!("{}:{}", l.file, l.line));
        }
    }
    for ((start, end), mut lines) in by_function {
        lines.sort_unstable();
        lines.dedup();
        writeln!(out, "{start:#x}..{end:#x}  {}", lines.join("  "))?;
    }
    writeln!(out, "{} locations, {} references", matched.len(), hits.len())?;
    Ok(())
}

/// `where` over the line table: the functions whose code a matching source line compiled to.
fn line_places(image: &Image, table: &LineTable, pattern: &str, line: Option<u32>, out: &mut dyn Write) -> Res {
    let mut by_function: BTreeMap<(u64, u64), BTreeSet<String>> = BTreeMap::new();
    let mut rows = 0_usize;
    for (address, place) in table.rows() {
        if !place.file.contains(pattern) || line.is_some_and(|wanted| place.line != wanted) {
            continue;
        }
        rows += 1;
        if let Some(f) = image.function_at(address) {
            by_function.entry((f.start, f.end)).or_default().insert(format!("{}:{}", place.file, place.line));
        }
    }
    for ((start, end), lines) in &by_function {
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        writeln!(out, "{start:#x}..{end:#x}{}  {}", crate::names::suffix(image, *start), lines.join("  "))?;
    }
    let plural = |count: usize| if count == 1 { "" } else { "s" };
    let functions = by_function.len();
    writeln!(out, "{rows} line table row{} in {functions} function{}", plural(rows), plural(functions))?;
    Ok(())
}

pub fn files(image: &Image, pattern: Option<&str>, out: &mut dyn Write) -> Res {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    let all = locations(image);
    if let Some(table) = unless_panic_locations(image, &all, None) {
        // The lines of each file that compiled to code.
        let mut lines: BTreeMap<&str, BTreeSet<u32>> = BTreeMap::new();
        for (_, place) in table.rows().filter(|(_, place)| pattern.is_none_or(|p| place.file.contains(p))) {
            lines.entry(place.file).or_default().insert(place.line);
        }
        for (file, lines) in &lines {
            writeln!(out, "{:>6}  {file}", lines.len())?;
        }
        writeln!(out, "{} files (lines with code, from the DWARF line table)", lines.len())?;
        return Ok(());
    }
    for l in all.iter().filter(|l| pattern.is_none_or(|p| l.file.contains(p))) {
        *counts.entry(l.file.as_str()).or_default() += 1;
    }
    for (file, count) in &counts {
        writeln!(out, "{count:>6}  {file}")?;
    }
    writeln!(out, "{} files", counts.len())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::location_at;
    use crate::locations::Location;

    #[test]
    fn an_address_inside_a_location_struct_maps_to_it() {
        let at = |place, line| Location { place, file: "src/image.rs".to_owned(), line, col: 1 };
        let all = [at(0x100, 7), at(0x200, 9)];
        assert_eq!(location_at(&all, 0x100).map(|l| l.line), Some(7));
        assert_eq!(location_at(&all, 0x117).map(|l| l.line), Some(7));
        assert!(location_at(&all, 0x118).is_none());
        assert!(location_at(&all, 0xff).is_none());
        assert_eq!(location_at(&all, 0x210).map(|l| l.line), Some(9));
    }
}
