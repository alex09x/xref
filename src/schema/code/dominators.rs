/*
 * XRef — serde type shapes: dominators and cycles of one function's instructions
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `a` dominates `b` when every way from the function's entry to `b` goes through `a`. The head
//! of a loop dominates everything in it, so the code of one arm of a match in a loop ends where
//! an instruction that dominates the arm comes next.

use iced_x86::FlowControl;

use super::Body;

/// The immediate dominator of each instruction a function's entry reaches.
pub struct Dominators {
    parent: Vec<Option<usize>>,
}

impl Dominators {
    pub fn new(body: &Body) -> Self {
        let start: &[usize] = if body.listing.is_empty() { &[] } else { &[0] };
        let order = body.forward_order(start, &vec![true; body.listing.len()]);
        let mut rank = vec![usize::MAX; body.listing.len()];
        for (place, at) in order.iter().enumerate() {
            rank[*at] = place;
        }
        let before = body.all_predecessors();
        let mut parent: Vec<Option<usize>> = vec![None; body.listing.len()];
        let Some(entry) = order.first().copied() else { return Self { parent } };
        parent[entry] = Some(entry);
        let mut changed = true;
        while changed {
            changed = false;
            for at in order.iter().skip(1) {
                let known = before[*at].iter().copied().filter(|from| parent[*from].is_some());
                let common = known.reduce(|a, b| Self::meet(&parent, &rank, a, b));
                if common.is_some() && parent[*at] != common {
                    parent[*at] = common;
                    changed = true;
                }
            }
        }
        parent[entry] = None;
        Self { parent }
    }

    const fn meet(parent: &[Option<usize>], rank: &[usize], mut a: usize, mut b: usize) -> usize {
        while a != b {
            while rank[a] > rank[b] {
                let Some(up) = parent[a] else { return b };
                a = up;
            }
            while rank[b] > rank[a] {
                let Some(up) = parent[b] else { return a };
                b = up;
            }
        }
        a
    }

    /// `at` and every instruction that dominates it, nearest first.
    pub fn above(&self, at: usize) -> Vec<usize> {
        std::iter::successors(Some(at), |at| self.parent[*at]).collect()
    }
}

impl Body {
    /// Every instruction control may go to after `listing[at]`, the arms of known tables too.
    pub fn next_of(&self, at: usize) -> impl Iterator<Item = usize> + '_ {
        self.successors(at).into_iter().flatten().chain(self.jumps.get(&at).into_iter().flatten().copied())
    }

    /// The instructions control may come from, for every instruction.
    pub fn all_predecessors(&self) -> Vec<Vec<usize>> {
        let mut before = vec![Vec::new(); self.listing.len()];
        for at in 0..self.listing.len() {
            for next in self.next_of(at) {
                before[next].push(at);
            }
        }
        before
    }

    /// The instructions of `within` that `starts` reach, each before the ones that only follow it.
    pub fn forward_order(&self, starts: &[usize], within: &[bool]) -> Vec<usize> {
        let mut order = Vec::new();
        let mut seen = vec![false; self.listing.len()];
        let mut stack: Vec<(usize, bool)> = starts.iter().map(|start| (*start, false)).collect();
        while let Some((at, done)) = stack.pop() {
            if done {
                order.push(at);
            } else if within[at] && !std::mem::replace(&mut seen[at], true) {
                stack.push((at, true));
                stack.extend(self.next_of(at).filter(|next| !seen[*next]).map(|next| (next, false)));
            }
        }
        order.reverse();
        order
    }
}

/// Whether each instruction of `within` is in a loop that calls something, as a loop over the
/// elements of a list does and one over the digits of a number does not. Tarjan's components,
/// without recursion.
pub fn in_cycles(body: &Body, within: &[bool]) -> Vec<bool> {
    let count = body.listing.len();
    let mut search = Search {
        body,
        within,
        index: vec![usize::MAX; count],
        low: vec![usize::MAX; count],
        open: vec![false; count],
        path: Vec::new(),
        stack: Vec::new(),
        clock: 0,
    };
    let mut looped = vec![false; count];
    for root in (0..count).filter(|at| within[*at]) {
        if search.index[root] == usize::MAX {
            search.enter(root);
            search.run(&mut looped);
        }
    }
    looped
}

struct Search<'b> {
    body: &'b Body,
    within: &'b [bool],
    index: Vec<usize>,
    low: Vec<usize>,
    /// On `path`: its component is not closed yet.
    open: Vec<bool>,
    path: Vec<usize>,
    /// Instructions being looked at, each with the ways from it still to follow.
    stack: Vec<(usize, Vec<usize>)>,
    clock: usize,
}

impl Search<'_> {
    fn calls(&self, at: usize) -> bool {
        matches!(self.body.listing[at].flow_control(), FlowControl::Call | FlowControl::IndirectCall)
    }

    fn enter(&mut self, at: usize) {
        self.index[at] = self.clock;
        self.low[at] = self.clock;
        self.clock += 1;
        self.open[at] = true;
        self.path.push(at);
        self.stack.push((at, self.body.next_of(at).filter(|next| self.within[*next]).collect()));
    }

    fn run(&mut self, looped: &mut [bool]) {
        while let Some((at, ways)) = self.stack.last_mut() {
            let at = *at;
            if let Some(next) = ways.pop() {
                if self.index[next] == usize::MAX {
                    self.enter(next);
                } else if self.open[next] {
                    self.low[at] = self.low[at].min(self.index[next]);
                }
                continue;
            }
            self.stack.pop();
            if let Some((above, _)) = self.stack.last() {
                self.low[*above] = self.low[*above].min(self.low[at]);
            }
            if self.low[at] == self.index[at] {
                let from = self.path.iter().rposition(|other| *other == at).unwrap_or(0);
                let component = self.path.split_off(from);
                let calls = component.len() > 1 && component.iter().any(|member| self.calls(*member));
                for member in &component {
                    self.open[*member] = false;
                    looped[*member] |= calls;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Body, Dominators, in_cycles};

    /// A loop over calls, then a loop that calls nothing.
    const LOOPS: &[u8] = &[
        0xe8, 0x00, 0x10, 0x00, 0x00, // 0: call
        0x84, 0xc0, // 1: test al, al
        0x74, 0x05, // 2: je 5
        0x48, 0xff, 0xc3, // 3: inc rbx
        0xeb, 0xf2, // 4: jmp 0
        0x48, 0xff, 0xc9, // 5: dec rcx
        0x75, 0xfb, // 6: jne 5
        0xc3, // 7: ret
    ];

    fn body() -> Body {
        Body::from_code(LOOPS, 0x1000)
    }

    #[test]
    fn schema_an_instruction_is_dominated_by_all_that_must_run_before_it() {
        let dominators = Dominators::new(&body());
        assert_eq!(dominators.above(4), [4, 3, 2, 1, 0]);
        // The way out of the first loop does not go through its body.
        assert_eq!(dominators.above(5), [5, 2, 1, 0]);
    }

    #[test]
    fn schema_only_a_loop_that_calls_something_reads_elements() {
        let body = body();
        let looped = in_cycles(&body, &vec![true; body.listing.len()]);
        assert_eq!(looped, [true, true, true, true, true, false, false, false]);
    }
}
