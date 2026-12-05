/*
 * XRef — `errors --diff`: pairing the variants of two builds of one enum by template text
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Rows are paired by template text: at the same index first, then in order when a template
//! repeats. Runs of paired rows with the same index difference become unchanged (`0`) or shifted
//! ranges; between two pairs, as many unpaired rows on each side are changed texts; the rest
//! exist on one side only. Rows without text are not compared.

use std::collections::{HashMap, HashSet, VecDeque};
use std::ops::RangeInclusive;

use super::Row;

/// A run of consecutive `this` indices whose rows sit `delta` indices later on the other side.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub this: RangeInclusive<usize>,
    pub delta: i64,
}

impl Run {
    /// The same run in the other side's indices.
    pub fn other(&self) -> RangeInclusive<usize> {
        let shift = |i: usize| i.checked_add_signed(isize::try_from(self.delta).unwrap_or(0)).unwrap_or(i);
        shift(*self.this.start())..=shift(*self.this.end())
    }
}

/// Two rows at the same relative position whose texts differ.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changed {
    pub this: Row,
    pub other: Row,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Diff {
    pub unchanged: Vec<Run>,
    pub shifted: Vec<Run>,
    pub only_this: Vec<Row>,
    pub only_other: Vec<Row>,
    pub changed: Vec<Changed>,
    /// Rows without text on each side, left out of the comparison.
    pub untexted: (usize, usize),
    /// Gaps between pairs where both sides have unpaired rows but not as many: their rows are
    /// listed as only in this or only in other because no one-to-one pairing is supported.
    pub ambiguous: usize,
}

fn signed(i: usize) -> i64 {
    i64::try_from(i).unwrap_or(i64::MAX)
}

/// `this` index -> other index, in `this` order: a row whose text the other side has at the same
/// index stays there; the others take the other side's remaining rows of their text in order.
fn pair(this: &[Row], other: &[Row]) -> Vec<(usize, usize)> {
    let at: HashMap<usize, &str> = other.iter().filter_map(|r| Some((r.index, r.template.as_deref()?))).collect();
    let same = |row: &Row| row.template.as_deref().is_some_and(|t| at.get(&row.index) == Some(&t));
    let reserved: HashSet<usize> = this.iter().filter(|r| same(r)).map(|r| r.index).collect();
    let mut queue: HashMap<&str, VecDeque<usize>> = HashMap::new();
    for row in other.iter().filter(|r| !reserved.contains(&r.index)) {
        if let Some(t) = row.template.as_deref() {
            queue.entry(t).or_default().push_back(row.index);
        }
    }
    this.iter()
        .filter_map(|row| {
            if reserved.contains(&row.index) {
                return Some((row.index, row.index));
            }
            row.template.as_deref().and_then(|t| queue.get_mut(t)).and_then(VecDeque::pop_front).map(|j| (row.index, j))
        })
        .collect()
}

/// The texted rows of `rows` (sorted by index) after `from` up to the next paired one.
fn gap<'a>(rows: &'a [Row], paired: &HashSet<usize>, from: Option<usize>) -> Vec<&'a Row> {
    let start = from.map_or(0, |i| rows.partition_point(|r| r.index <= i));
    rows[start..].iter().take_while(|r| !paired.contains(&r.index)).filter(|r| r.template.is_some()).collect()
}

pub fn compare(this: &[Row], other: &[Row]) -> Diff {
    let pairs = pair(this, other);
    let mut diff = Diff {
        untexted: (
            this.iter().filter(|r| r.template.is_none()).count(),
            other.iter().filter(|r| r.template.is_none()).count(),
        ),
        ..Diff::default()
    };
    let mut runs: Vec<Run> = Vec::new();
    for &(i, j) in &pairs {
        let delta = signed(j) - signed(i);
        match runs.last_mut() {
            Some(run) if run.delta == delta && *run.this.end() + 1 == i => run.this = *run.this.start()..=i,
            _ => runs.push(Run { this: i..=i, delta }),
        }
    }
    let (unchanged, shifted): (Vec<Run>, Vec<Run>) = runs.into_iter().partition(|run| run.delta == 0);
    (diff.unchanged, diff.shifted) = (unchanged, shifted);
    // Unpaired rows between one pair (or the start) and the next pair on each side: when both
    // sides hold as many, they pair in order as changed texts; when the counts differ, which row
    // was reworded and which added or removed is open, so none is paired and the gap is counted.
    let paired_this: HashSet<usize> = pairs.iter().map(|&(i, _)| i).collect();
    let paired_other: HashSet<usize> = pairs.iter().map(|&(_, j)| j).collect();
    let mut taken_other: HashSet<usize> = HashSet::new();
    let anchors = std::iter::once(None).chain(pairs.iter().map(|&p| Some(p)));
    for anchor in anchors {
        let mine = gap(this, &paired_this, anchor.map(|(i, _)| i));
        let theirs: Vec<&Row> = gap(other, &paired_other, anchor.map(|(_, j)| j))
            .into_iter()
            .filter(|o| !taken_other.contains(&o.index))
            .collect();
        if mine.is_empty() {
            continue;
        }
        if mine.len() == theirs.len() {
            for (row, o) in mine.into_iter().zip(theirs) {
                taken_other.insert(o.index);
                diff.changed.push(Changed { this: row.clone(), other: o.clone() });
            }
        } else {
            diff.ambiguous += usize::from(!theirs.is_empty());
            diff.only_this.extend(mine.into_iter().cloned());
        }
    }
    diff.only_other = other
        .iter()
        .filter(|o| o.template.is_some() && !paired_other.contains(&o.index) && !taken_other.contains(&o.index))
        .cloned()
        .collect();
    diff
}

#[cfg(test)]
mod tests {
    use super::{Run, compare};
    use crate::errors_table::Row;

    fn rows(texts: &[&str]) -> Vec<Row> {
        texts
            .iter()
            .enumerate()
            .map(|(index, t)| Row {
                index,
                template: (!t.is_empty()).then(|| (*t).to_owned()),
                placeholders: t.matches("{}").count(),
            })
            .collect()
    }

    #[test]
    fn errors_table_diff_finds_an_insertion_and_the_shift_after_it() {
        let this = rows(&["a", "b {}", "c", "d"]);
        let other = rows(&["a", "b {}", "new one", "new two", "c", "d"]);
        let diff = compare(&this, &other);
        assert_eq!(diff.unchanged, [Run { this: 0..=1, delta: 0 }]);
        assert_eq!(diff.shifted, [Run { this: 2..=3, delta: 2 }]);
        assert_eq!(diff.shifted[0].other(), 4..=5);
        let only: Vec<_> = diff.only_other.iter().map(|r| (r.index, r.template.as_deref())).collect();
        assert_eq!(only, [(2, Some("new one")), (3, Some("new two"))]);
        assert!(diff.only_this.is_empty() && diff.changed.is_empty());
    }

    #[test]
    fn errors_table_diff_pairs_a_reworded_row_and_skips_rows_without_text() {
        let this = rows(&["a", "old {}", "c", "", "gone"]);
        let other = rows(&["c", "a", "new {}", ""]);
        let diff = compare(&this, &other);
        assert_eq!(diff.shifted, [Run { this: 0..=0, delta: 1 }, Run { this: 2..=2, delta: -2 }]);
        // "old {}" follows the pair 0 -> 1, so it lines up with other index 2.
        assert_eq!(diff.changed.len(), 1);
        assert_eq!((diff.changed[0].this.index, diff.changed[0].other.index), (1, 2));
        assert_eq!(diff.only_this.iter().map(|r| r.index).collect::<Vec<_>>(), [4]);
        assert_eq!(diff.only_other.len(), 0);
        assert_eq!(diff.untexted, (1, 1));
    }

    #[test]
    fn errors_table_diff_reads_a_rewording_the_same_from_both_sides() {
        let (left, right) = (rows(&["a", "old", "b"]), rows(&["b", "a", "new"]));
        let there = compare(&left, &right);
        assert_eq!((there.changed.len(), there.only_this.len(), there.only_other.len()), (1, 0, 0));
        let back = compare(&right, &left);
        assert_eq!((back.changed.len(), back.only_this.len(), back.only_other.len()), (1, 0, 0));
        assert_eq!(back.changed[0].this.template.as_deref(), Some("new"));
    }

    #[test]
    fn errors_table_diff_leaves_an_uneven_gap_unpaired() {
        let diff = compare(&rows(&["a", "deleted", "old", "z"]), &rows(&["a", "new", "z"]));
        assert!(diff.changed.is_empty(), "{diff:?}");
        assert_eq!(diff.only_this.iter().map(|r| r.index).collect::<Vec<_>>(), [1, 2]);
        assert_eq!(diff.only_other.iter().map(|r| r.index).collect::<Vec<_>>(), [1]);
        assert_eq!(diff.ambiguous, 1);
    }

    #[test]
    fn errors_table_diff_keeps_a_repeated_template_at_its_index() {
        let diff = compare(&rows(&["x", "a", "x"]), &rows(&["y", "a", "x"]));
        assert_eq!(diff.unchanged, [Run { this: 1..=2, delta: 0 }]);
        assert!(diff.shifted.is_empty() && diff.only_this.is_empty() && diff.only_other.is_empty());
        assert_eq!((diff.changed[0].this.index, diff.changed[0].other.index), (0, 0));
        assert_eq!(diff.ambiguous, 0);
    }
}
