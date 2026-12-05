/*
 * XRef — Maximum pairing of differing callees between two functions
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Pairs left items with right items over the pairs that qualify, as many as possible
//! (maximum-cardinality bipartite matching by augmenting paths). Each left item tries its
//! better-scoring partners first, so among equal-size pairings the stronger pairs are kept
//! where an augmenting path does not force otherwise. The number of pairs does not depend on
//! which side is the left one.

/// `scores[l][r]`: the score of a qualifying pair, `None` when the pair does not qualify.
/// Returns, for each left item, the right item it is paired with.
pub(super) fn max_pairing(scores: &[Vec<Option<f64>>]) -> Vec<Option<usize>> {
    let width = scores.iter().map(Vec::len).max().unwrap_or(0);
    let order: Vec<Vec<usize>> = scores
        .iter()
        .map(|row| {
            let mut v: Vec<usize> = (0..row.len()).filter(|&r| row[r].is_some()).collect();
            v.sort_by(|&a, &b| {
                let (x, y) = (row[a].unwrap_or(0.0), row[b].unwrap_or(0.0));
                y.total_cmp(&x).then(a.cmp(&b))
            });
            v
        })
        .collect();
    let mut right_of: Vec<Option<usize>> = vec![None; width];
    for l in 0..scores.len() {
        let mut seen = vec![false; width];
        augment(l, &order, &mut right_of, &mut seen);
    }
    let mut left = vec![None; scores.len()];
    for (r, l) in right_of.iter().enumerate() {
        if let Some(l) = *l {
            left[l] = Some(r);
        }
    }
    left
}

/// Tries to pair `l`, re-pairing earlier left items along an augmenting path.
fn augment(l: usize, order: &[Vec<usize>], right_of: &mut [Option<usize>], seen: &mut [bool]) -> bool {
    for &r in &order[l] {
        if seen[r] {
            continue;
        }
        seen[r] = true;
        let free = right_of[r].is_none_or(|other| augment(other, order, right_of, seen));
        if free {
            right_of[r] = Some(l);
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::max_pairing;

    #[test]
    fn twins_pairing_keeps_both_pairs_where_greedy_pairs_one() {
        // A-X .95, A-Y .85, B-X .90, B-Y does not qualify: greedy A-X leaves B alone.
        let scores = vec![vec![Some(0.95), Some(0.85)], vec![Some(0.90), None]];
        assert_eq!(max_pairing(&scores), vec![Some(1), Some(0)]);
        // The same from the other side.
        let flipped = vec![vec![Some(0.95), Some(0.90)], vec![Some(0.85), None]];
        assert_eq!(max_pairing(&flipped), vec![Some(1), Some(0)]);
        // Without a conflict each takes its best partner.
        let easy = vec![vec![Some(0.8), Some(0.95)], vec![Some(0.9), Some(0.8)]];
        assert_eq!(max_pairing(&easy), vec![Some(1), Some(0)]);
        assert_eq!(max_pairing(&[vec![None]]), vec![None]);
    }
}
