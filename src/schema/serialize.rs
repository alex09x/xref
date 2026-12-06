/*
 * XRef — serde type shapes: what a serializer shows (key order, fields left out under a condition)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A derived `Serialize` writes its keys in declaration order, and a field with
//! `skip_serializing_if` is written under a branch that goes around it:
//!
//! ```text
//! cmp qword ptr [rsp+0x48], -1      ; Option::is_none(&self.nick_name)
//! je  after
//! lea rsi, [nickName]; mov edx, 8; call serialize_entry
//! after:
//! ```
//!
//! Only a serializer that writes keys shows this: a positional writer loads no names.
//!
//! Nothing in the binary names the serializer of a type. It is known by the names it writes,
//! so a name that goes anywhere else is not counted: one compared with a key that was read, one
//! reported in a `missing field` message, one put into a JSON Schema. What is left is still a
//! guess for a type with one or two fields.

use std::collections::{BTreeMap, HashMap};

use super::code::{Body, Shut};
use super::guard::{Deciding, Guard, deciding, deciding_past, guard, one_setting};
use super::index::Index;
use crate::tables::tables;

/// Instructions after a key write within which a branch around it comes back.
const AFTER_WRITE: usize = 96;
/// Error exits looked past above the last key write for the branch that tests its field.
const ERROR_EXITS: usize = 4;
/// Names a run of key writes must hold to be taken for a type's serializer inside a function
/// that writes other keys too.
const TELLING_NAMES: usize = 3;

/// What one serializer shows for the names of a type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Emission {
    pub function: u64,
    /// The names in the order they are written.
    pub order: Vec<String>,
    /// For each name of `order`: whether its write can be gone around; `None` when undecided.
    pub skipped: Vec<Option<bool>>,
    /// Address of each key load, in `order`.
    pub sites: Vec<u64>,
    /// A skip was told from an error check by what the branch tests, not by the paths alone.
    pub guessed: bool,
}

/// Whether the last key write, at `site`, sits under a branch that goes around it.
///
/// The nearest branch with a way out may be the error exit of a write that comes first (the
/// comma before the key, say), with the test of the field above it:
///
/// ```text
/// cmp qword ptr [rbx+0x30], 0 ; je after      the field is left out
/// call write_comma; test rax, rax; jne fail   an error exit: looked past
/// lea rsi, [name]; mov edx, 4; call serialize_entry
/// ```
fn trailing_skip(body: &Body, previous: Option<usize>, site: usize) -> (Option<bool>, bool) {
    let mut exits: Vec<Shut> = Vec::new();
    let mut below = site;
    for _ in 0..=ERROR_EXITS {
        let around = body.flood_past(previous, &[site], &exits);
        if !body.way_out(&around, &exits) {
            return (Some(false), false);
        }
        let (branch, other_way) = match deciding_past(body, previous, site, below, &exits) {
            Deciding::Nothing => return (Some(false), false),
            Deciding::Unknown => return (None, false),
            Deciding::Branch(branch, other_way) => (branch, other_way),
        };
        // The way around must come straight back to where the write goes on to. A branch
        // that leads elsewhere guards more than this write: the arm of an enum, a struct
        // inside an `Option`.
        let rejoins = other_way.is_some_and(|at| body.straight_after(site, AFTER_WRITE).contains(&at));
        match guard(body, branch) {
            Guard::Predicate if rejoins => return (Some(true), true),
            Guard::ErrorCheck => {
                exits.push((branch, other_way));
                below = branch;
            }
            _ => return (None, false),
        }
    }
    (None, false)
}

/// Whether the way around the key write at `site` on to the one at `next` leaves the field out:
/// it is the other way of a branch on the data, taken just before the write, and it comes
/// straight back to where the write goes on to. Any other way around says nothing of the
/// field. A serializer that writes a struct in more than one form (D-Bus, by the signature it
/// is given) has such ways for every key.
fn skipped_by_test(body: &Body, previous: Option<usize>, site: usize, next: usize) -> Option<bool> {
    match deciding(body, previous, site) {
        Deciding::Branch(branch, Some(other_way)) if guard(body, branch) == Guard::Predicate => {
            let rejoins = body.straight_after(site, AFTER_WRITE).contains(&other_way);
            (rejoins && body.flood_at(other_way, &[site])[next]).then_some(true)
        }
        _ => None,
    }
}

/// Key loads of one function: the address of each and the index of the name it loads.
pub type Sites = Vec<(u64, usize)>;

/// Key loads of `names` in each function that loads every one of them, without the loads a
/// deserializer makes for its messages.
pub fn candidates(index: &Index<'_>, names: &[String]) -> BTreeMap<u64, Sites> {
    let mut loads: BTreeMap<u64, Sites> = BTreeMap::new();
    let mut reports: HashMap<u64, bool> = HashMap::new();
    for (name, text) in names.iter().enumerate() {
        for load in index.strings.key_loads(text) {
            // `missing_field("name")` out of line takes the name as a write of a key does.
            let reported = load
                .callee
                .is_some_and(|callee| *reports.entry(callee).or_insert_with(|| index.reports_a_field(callee)));
            if !reported {
                loads.entry(load.function).or_default().push((load.ip, name));
            }
        }
    }
    let every_name = |sites: &Sites| (0..names.len()).all(|name| sites.iter().any(|(_, found)| *found == name));
    loads.retain(|_, sites| every_name(sites));
    for (function, sites) in &mut loads {
        let Some(range) = index.image.function_at(*function) else { continue };
        if index.reads_a_map(&range) {
            let told = index.names_in(&range).named;
            sites.retain(|(ip, _)| !told.iter().any(|name| name.loads.contains(ip)));
        }
        sites.sort_unstable();
    }
    // A reader's own loads are gone now: what is left must still name every key.
    loads.retain(|_, sites| every_name(sites));
    loads
}

/// The name every function writing all of `names` loads first, with one such function.
pub fn first_written(index: &Index<'_>, names: &[String]) -> Option<(u64, usize)> {
    let writers = candidates(index, names);
    let firsts: Vec<(u64, usize)> =
        writers.iter().filter_map(|(function, sites)| Some((*function, sites.first()?.1))).collect();
    let (function, first) = *firsts.first()?;
    firsts.iter().all(|(_, other)| *other == first).then_some((function, first))
}

/// Whether each key write of `sites` can be gone around, with whether a skip was told from what
/// a branch tests. The ways are followed from `entry` (the write of a variant's name, which
/// starts the arm of an enum's serializer that writes the keys), or from the function's entry.
pub fn skips(body: &Body, entry: Option<usize>, sites: &[usize]) -> (Vec<Option<bool>>, bool) {
    // Under a setting of the serializer every key is gone around and its value is not: only a
    // way that goes around the test of the setting too leaves the field out.
    let setting = one_setting(body, sites);
    let mut skipped = Vec::with_capacity(sites.len());
    let mut guessed = false;
    for (at, site) in sites.iter().enumerate() {
        let previous = at.checked_sub(1).map(|before| sites[before]).or(entry);
        let avoiding: Vec<usize> =
            std::iter::once(*site).chain(setting.as_ref().map(|branches| branches[at])).collect();
        if let Some(next) = sites.get(at + 1) {
            let around = previous.map_or_else(|| body.flood_from_entry(&avoiding), |from| body.flood(from, &avoiding));
            skipped.push(match (around[*next], setting.is_some()) {
                (false, _) => Some(false),
                (true, true) => Some(true),
                (true, false) => skipped_by_test(body, previous, *site, *next),
            });
        } else if setting.is_some() {
            skipped.push(None);
        } else {
            let (skip, by_test) = trailing_skip(body, previous, *site);
            guessed |= by_test;
            skipped.push(skip);
        }
    }
    (skipped, guessed)
}

/// The function at `start` with its jump tables and the calls that never come back known: a
/// serializer with an enum inlined jumps through a table between two key writes.
pub fn flow_of(index: &Index<'_>, start: u64) -> Option<Body> {
    let range = index.image.function_at(start)?;
    Some(Body::new(index.image, &range).with_tables(&tables(index.image, &range)).with_dead_ends(index.image))
}

/// The key loads of `window` as instruction indices, when they stand in the order of the
/// writes. The loads are in address order, which is that order only when each one is reached
/// from the one before it without another of them in between.
pub fn write_order(body: &Body, window: &[(u64, usize)]) -> Option<Vec<usize>> {
    let sites: Vec<usize> = window.iter().map(|(ip, _)| body.at(*ip)).collect::<Option<_>>()?;
    let next_written = |at: usize| {
        let others: Vec<usize> =
            sites.iter().copied().filter(|site| *site != sites[at] && *site != sites[at + 1]).collect();
        body.flood(sites[at], &others)[sites[at + 1]]
    };
    (0..sites.len().saturating_sub(1)).all(next_written).then_some(sites)
}

/// Whether `window`, the key loads of one writer, puts each name whose index is `known` at that
/// index.
pub fn agrees(window: &[(u64, usize)], names: &[String], known: &[Option<&str>]) -> bool {
    window.iter().zip(known).all(|((_, name), want)| want.is_none_or(|want| want == names[*name]))
}

/// The serializer evidence for a type whose field names are `names`. `known` is the name at each
/// index as far as it is known: only a serializer writing those names there counts.
pub fn emission(index: &Index<'_>, names: &[String], known: &[Option<&str>]) -> Option<Emission> {
    if names.is_empty() {
        return None;
    }
    // Each run of key loads naming every name once: its span, its function and the loads.
    let mut windows: Vec<(u64, u64, Sites)> = Vec::new();
    for (function, sites) in candidates(index, names) {
        for window in sites.windows(names.len()) {
            let each_once = (0..names.len()).all(|name| window.iter().filter(|(_, found)| *found == name).count() == 1);
            if each_once && agrees(window, names, known) {
                windows.push((window[window.len() - 1].0 - window[0].0, function, window.to_vec()));
            }
        }
    }
    // A run of loads on ways that shut each other out is no run of writes: it may neither
    // outrank one that is nor speak against its order.
    let mut bodies: HashMap<u64, Option<Body>> = HashMap::new();
    if names.len() >= TELLING_NAMES {
        windows.retain(|(_, function, window)| {
            let body = bodies.entry(*function).or_insert_with(|| flow_of(index, *function));
            body.as_ref().is_some_and(|body| write_order(body, window).is_some())
        });
    }
    windows.sort();
    let written = |window: &[(u64, usize)]| window.iter().map(|(_, name)| *name).collect::<Vec<_>>();
    let (_, function, window) = windows.first()?.clone();
    if windows.iter().any(|(_, _, other)| written(other) != written(&window)) {
        return None;
    }
    // One or two names are too few to tell a serializer from a function that writes those keys
    // for another type, unless it writes no other.
    let alone = names.len() > 1 && index.strings.names_loaded_in(function) == names.len();
    if names.len() < TELLING_NAMES && !alone {
        return None;
    }
    let body = bodies.remove(&function).unwrap_or_else(|| flow_of(index, function))?;
    let sites = write_order(&body, &window)?;
    let (skipped, guessed) = skips(&body, None, &sites);
    Some(Emission {
        function,
        order: window.iter().map(|(_, name)| names[*name].clone()).collect(),
        skipped,
        sites: window.iter().map(|(ip, _)| *ip).collect(),
        guessed,
    })
}

#[cfg(test)]
mod tests {
    use iced_x86::Mnemonic;

    use super::*;
    use crate::image::{Image, Segment};
    use crate::image_format::{LoadSegment, Metadata};

    #[derive(Clone, Copy)]
    enum Op {
        Bytes(&'static [u8]),
        /// A short jump with this opcode to a label further on.
        Jump(u8, &'static str),
        Label(&'static str),
    }

    /// `lea rsi, [rip+0x100]`: the load of a key.
    const KEY: [Op; 1] = [Op::Bytes(&[0x48, 0x8d, 0x35, 0x00, 0x01, 0x00, 0x00])];
    /// `call` out of the function, `test rax, rax`, `jne fail`: a write and its error exit.
    const WRITE: [Op; 2] = [Op::Bytes(&[0xe8, 0x00, 0x10, 0x00, 0x00, 0x48, 0x85, 0xc0]), Op::Jump(0x75, "fail")];
    /// `cmp qword ptr [rbx+0x30], 0`, `je after`: the test of a field.
    const TEST: [Op; 2] = [Op::Bytes(&[0x48, 0x83, 0x7b, 0x30, 0x00]), Op::Jump(0x74, "after")];
    /// `after: xor eax, eax; ret` and `fail: ret`.
    const END: [Op; 4] = [Op::Label("after"), Op::Bytes(&[0x31, 0xc0, 0xc3]), Op::Label("fail"), Op::Bytes(&[0xc3])];

    /// The function `ops` assemble to, at 0x1000, with the indices of its two key loads.
    fn serializer(ops: &[Op]) -> (Body, usize, usize) {
        let mut code: Vec<u8> = Vec::new();
        let mut labels: HashMap<&str, usize> = HashMap::new();
        let mut jumps: Vec<(usize, &str)> = Vec::new();
        for op in ops {
            match *op {
                Op::Bytes(bytes) => code.extend_from_slice(bytes),
                Op::Jump(opcode, to) => {
                    code.extend([opcode, 0]);
                    jumps.push((code.len(), to));
                }
                Op::Label(name) => {
                    labels.insert(name, code.len());
                }
            }
        }
        for (after, to) in jumps {
            // A short jump forward: the distance fits one byte.
            code[after - 1] = (labels[to] - after).to_le_bytes()[0];
        }
        let size = code.len();
        let bytes = u64::try_from(size).unwrap_or_default();
        let function = 0x1000..0x1000 + bytes;
        let whole = LoadSegment {
            va: 0x1000,
            file_offset: 0,
            file_size: bytes,
            mem_size: bytes,
            executable: true,
            writable: false,
        };
        let image = Image {
            data: code,
            segments: vec![Segment { va: 0x1000, offset: 0, size }],
            functions: vec![function.clone()],
            metadata: Metadata { load_segments: vec![whole], ..Metadata::default() },
            ..Image::default()
        };
        let body = Body::new(&image, &function);
        let keys: Vec<usize> =
            (0..body.listing.len()).filter(|at| body.listing[*at].mnemonic() == Mnemonic::Lea).collect();
        assert_eq!(keys.len(), 2, "{} instructions", body.listing.len());
        (body, keys[0], keys[1])
    }

    #[test]
    fn schema_last_key_is_judged_past_the_error_exit_before_it() {
        // The test of the field stands above the write of the comma and its error exit.
        let skipped = [&KEY[..], &WRITE, &TEST, &WRITE, &KEY, &WRITE, &END].concat();
        let (body, previous, site) = serializer(&skipped);
        assert_eq!(trailing_skip(&body, Some(previous), site), (Some(true), true));
        // With no test of the field the error exits are the only ways out.
        let always = [&KEY[..], &WRITE, &WRITE, &KEY, &WRITE, &END].concat();
        let (body, previous, site) = serializer(&always);
        assert_eq!(trailing_skip(&body, Some(previous), site), (Some(false), false));
    }

    #[test]
    fn schema_a_writer_is_held_to_the_indices_known_before() {
        let names = ["id".to_owned(), "label".to_owned(), "trace".to_owned()];
        let known = [None, Some("label"), None];
        // One writer puts `label` second, as the field identifier does; another puts it first.
        assert!(agrees(&[(0x10, 0), (0x20, 1), (0x30, 2)], &names, &known));
        assert!(!agrees(&[(0x10, 1), (0x20, 0), (0x30, 2)], &names, &known));
        // With nothing known every order agrees, and with all known only that one.
        assert!(agrees(&[(0x10, 2), (0x20, 0), (0x30, 1)], &names, &[]));
        let every = [Some("id"), Some("label"), Some("trace")];
        assert!(!agrees(&[(0x10, 0), (0x20, 2), (0x30, 1)], &names, &every));
    }
}
