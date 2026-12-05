/*
 * XRef — `changes`: how the lines of a source file moved between two builds
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! An edit near the top of a file moves every panic location below it, so a changed function
//! of that file has no location left that is the same in both builds. A function whose code is
//! the same in both refers to the same source lines in the same order: its locations say where
//! each of those lines went. The locations of the OLD functions still unpaired are rewritten to
//! NEW's lines before pass 2 looks for a function of NEW with the same location.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::pairing::alone;
use crate::matching::FnSig;

/// For each file, the lines of OLD seen in NEW, by old line: `(old line, new line)`, the new
/// line being `None` when two functions place the old one at different lines.
#[derive(Debug, Default)]
pub struct Lines {
    moved: HashMap<String, Vec<(u32, Option<u32>)>>,
}

/// Where a line of OLD is in NEW.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// No unchanged function refers to the file: nothing says that its lines moved.
    Unseen,
    /// At this line.
    At(u32),
    /// At one of these two. The seen lines below and above it moved differently, so an edit
    /// lies between them: under this line, which then moved as the one below, or over it. Both
    /// lines look candidates up; one of them counts in a score (see [`Moved::against`]).
    Either(u32, u32),
    /// Not known: unchanged functions place the line, or a seen line next to it, at several
    /// lines of NEW.
    Lost,
}

impl Lines {
    /// Read from the pairs with the same code, `same`, whose code no other function of either
    /// build has: copies of one code are paired in address order and may be other functions. A
    /// function lists each location once, so its k-th location is the same one in both builds
    /// only when its instructions refer to their locations in the same order in both.
    pub fn read(old: &[FnSig], new: &[FnSig], same: &[(usize, usize)]) -> Self {
        let (alone_old, alone_new) = (alone(old), alone(new));
        let mut seen: HashMap<&str, BTreeMap<u32, BTreeSet<u32>>> = HashMap::new();
        for &(o, n) in same.iter().filter(|&&(o, n)| alone_old[o] && alone_new[n]) {
            let (was, is) = (&old[o].locs, &new[n].locs);
            let same_order = old[o].loc_order == new[n].loc_order;
            if !same_order || was.len() != is.len() {
                continue;
            }
            for ((file, line), (other, moved)) in was.iter().zip(is) {
                if file == other && !file.starts_with("/rustc/") {
                    seen.entry(file).or_default().entry(*line).or_default().insert(*moved);
                }
            }
        }
        let known = |lines: BTreeMap<u32, BTreeSet<u32>>| -> Vec<(u32, Option<u32>)> {
            lines.into_iter().map(|(line, to)| (line, to.first().copied().filter(|_| to.len() == 1))).collect()
        };
        Self { moved: seen.into_iter().map(|(file, lines)| (file.to_owned(), known(lines))).collect() }
    }

    /// Where `line` of `file` is in NEW: at the line it is seen at, or as far from its own as
    /// the nearest seen lines below and above it moved. With a seen line on one side only, as
    /// far as that one.
    pub fn place(&self, file: &str, line: u32) -> Place {
        let Some(known) = self.moved.get(file) else { return Place::Unseen };
        let at = known.partition_point(|&(was, _)| was < line);
        let (below, here) = (at.checked_sub(1).and_then(|before| known.get(before)), known.get(at));
        if let Some(&(_, is)) = here.filter(|(was, _)| *was == line) {
            return is.map_or(Place::Lost, Place::At);
        }
        // `line` moved as far as a seen line: `Err` when that one is placed at several lines, and
        // `Ok(None)` when the move would take `line` before the first line of the file. Lines
        // deleted below a seen line move it up: `line` above them did not move as far.
        let with = |&(was, is): &(u32, Option<u32>)| -> Result<Option<u32>, ()> {
            let by = i64::from(is.ok_or(())?) - i64::from(was);
            Ok(u32::try_from(i64::from(line) + by).ok().filter(|&to| to > 0))
        };
        match (below.map(with), here.map(with)) {
            (Some(Ok(Some(under))), Some(Ok(Some(over)))) if under == over => Place::At(under),
            (Some(Ok(Some(under))), Some(Ok(Some(over)))) => Place::Either(under, over),
            (Some(Ok(Some(only))), None | Some(Ok(None))) | (None | Some(Ok(None)), Some(Ok(Some(only)))) => {
                Place::At(only)
            }
            _ => Place::Lost,
        }
    }

    /// `sig` with its locations at NEW's lines. One whose line is not known is left out: at its
    /// old line it would stand for other code. Two locations that end at one line are one
    /// location.
    pub fn rewrite(&self, sig: &FnSig) -> Moved {
        let mut moved = Moved { sig: sig.clone(), either: Vec::new() };
        let mut seen: HashSet<(String, u32)> = HashSet::new();
        for (file, line) in std::mem::take(&mut moved.sig.locs) {
            let to = match self.place(&file, line) {
                Place::Unseen => line,
                Place::At(to) => to,
                Place::Either(under, over) => {
                    let two = (file, under, over);
                    if !moved.either.contains(&two) {
                        moved.either.push(two);
                    }
                    continue;
                }
                Place::Lost => continue,
            };
            if seen.insert((file.clone(), to)) {
                moved.sig.locs.push((file, to));
            }
        }
        moved
    }
}

/// An OLD function as pass 2 reads it.
pub struct Moved {
    /// The function with the locations whose line in NEW is known, at that line.
    pub sig: FnSig,
    /// The locations that are at one of two lines of NEW: the file and the two lines. A function
    /// of NEW with either line is a candidate.
    pub either: Vec<(String, u32, u32)>,
}

impl Moved {
    /// The function as it is scored against `candidate`. A location that is at one of two lines
    /// is one piece of evidence: it counts at the line nearer to a location the candidate has
    /// in that file. Of two lines as near, it counts at one the function does not hold yet.
    pub fn against(&self, candidate: &FnSig) -> Cow<'_, FnSig> {
        if self.either.is_empty() {
            return Cow::Borrowed(&self.sig);
        }
        let mut sig = self.sig.clone();
        for (file, under, over) in &self.either {
            let far = |line: u32| {
                let theirs = candidate.locs.iter().filter(|(other, _)| other == file);
                theirs.map(|(_, at)| at.abs_diff(line)).min()
            };
            let held = |line: u32| sig.locs.iter().any(|(other, at)| other == file && *at == line);
            let line = match far(*over).cmp(&far(*under)) {
                Ordering::Less => *over,
                Ordering::Equal if held(*under) => *over,
                Ordering::Equal | Ordering::Greater => *under,
            };
            if !held(line) {
                sig.locs.push((file.clone(), line));
            }
        }
        Cow::Owned(sig)
    }
}
