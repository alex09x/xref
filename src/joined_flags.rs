/*
 * XRef — flags that more than one block leaves for a condition
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A compiler joins the ends of two blocks: `cmp ecx, 3; jmp L` and `cmp ebx, edx; L: cmovb eax, ecx`. The
//! condition at `L` depends on the way there. So it gets a name, `cc_b_401a1d`, and each block that leads to `L`
//! says what it is.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use iced_x86::ConditionCode;

use crate::cfg::{Block, Term};
use crate::cond::{Flags, cond_expr};

const CONDITIONS: [(ConditionCode, &str); 8] = [
    (ConditionCode::o, "o"),
    (ConditionCode::b, "b"),
    (ConditionCode::e, "e"),
    (ConditionCode::be, "be"),
    (ConditionCode::s, "s"),
    (ConditionCode::p, "p"),
    (ConditionCode::l, "l"),
    (ConditionCode::le, "le"),
];

/// The condition `cc` of the flags that the block at `start` finds, by name.
pub fn condition(cc: ConditionCode, start: u64) -> Option<String> {
    let (opposite, not) = match cc {
        ConditionCode::no => (ConditionCode::o, "!"),
        ConditionCode::ae => (ConditionCode::b, "!"),
        ConditionCode::ne => (ConditionCode::e, "!"),
        ConditionCode::a => (ConditionCode::be, "!"),
        ConditionCode::ns => (ConditionCode::s, "!"),
        ConditionCode::np => (ConditionCode::p, "!"),
        ConditionCode::ge => (ConditionCode::l, "!"),
        ConditionCode::g => (ConditionCode::le, "!"),
        _ => (cc, ""),
    };
    let (_, name) = CONDITIONS.iter().find(|(known, _)| *known == opposite)?;
    Some(format!("{not}cc_{name}_{start:x}"))
}

/// The condition and the block of a name that [`condition`] gives.
fn parsed(name: &str) -> Option<(ConditionCode, u64)> {
    let (cc, start) = name.strip_prefix("cc_")?.split_once('_')?;
    let (cc, _) = CONDITIONS.iter().find(|(_, known)| *known == cc)?;
    Some((*cc, u64::from_str_radix(start, 16).ok()?))
}

fn texts(block: &mut Block) -> impl Iterator<Item = &mut String> {
    let ends: Vec<&mut String> = match &mut block.term {
        Term::Cond { cond, neg, .. } => vec![cond, neg],
        Term::Switch { idx, .. } => vec![idx],
        Term::Return(text) => vec![text],
        _ => Vec::new(),
    };
    block.stmts.iter_mut().chain(ends)
}

/// The names in `text`, sorted.
fn names(text: &str) -> BTreeSet<String> {
    if !text.contains("cc_") {
        return BTreeSet::new();
    }
    crate::c::line_idents(text).into_iter().filter(|name| parsed(name).is_some()).collect()
}

/// The names that the `lines` of a function give a value to, declared.
pub fn declarations(lines: &[String]) -> impl Iterator<Item = String> {
    let set = lines.iter().filter_map(|line| line.trim_start().split_once(" = ")).map(|(name, _)| name);
    let set: BTreeSet<&str> = set.filter(|name| parsed(name).is_some()).collect();
    set.into_iter().map(|name| format!("  u8 {name};")).collect::<Vec<_>>().into_iter()
}

/// The ways to each block, with the block that they come from and the flags at its end.
#[derive(Default)]
pub struct Exits(BTreeMap<u64, Vec<(u64, Option<Flags>)>>);

impl Exits {
    pub fn add(&mut self, from: u64, to: u64, flags: Option<&Flags>) {
        self.0.entry(to).or_default().push((from, flags.cloned()));
    }

    /// What each block before the one at `start` says of the condition `cc` there; none when one of them does not know.
    fn values(&self, cc: ConditionCode, start: u64, ways: usize) -> Option<Vec<(u64, String)>> {
        let from = self.0.get(&start).filter(|from| from.len() == ways)?;
        from.iter().map(|(from, flags)| Some((*from, cond_expr(cc, Some(flags.as_ref()?))))).collect()
    }

    /// Gives the names in `blocks` their values. One without a value on some way is again a condition that is not
    /// known: `cc_b`. `ways` says how many blocks lead to each.
    pub fn name(&self, blocks: &mut [Block], ways: &HashMap<u64, usize>) {
        let mut wanted: Vec<String> = blocks.iter_mut().flat_map(texts).flat_map(|text| names(text)).collect();
        let mut values: BTreeMap<String, Option<Vec<(u64, String)>>> = BTreeMap::new();
        while let Some(name) = wanted.pop() {
            let Some((cc, start)) = parsed(&name).filter(|_| !values.contains_key(&name)) else { continue };
            let found = self.values(cc, start, ways.get(&start).copied().unwrap_or(0));
            let known = |text: &String| !text.contains("cc_") || !names(text).is_empty();
            let shown = |from: u64| blocks.iter().any(|block| block.start == from);
            let found = found.filter(|found| found.iter().all(|(from, text)| known(text) && shown(*from)));
            wanted.extend(found.iter().flatten().flat_map(|(_, text)| names(text)));
            values.insert(name, found);
        }
        loop {
            let lost = |text: &str| names(text).iter().any(|name| values.get(name).is_some_and(Option::is_none));
            let more: Vec<String> = (values.iter())
                .filter(|(_, found)| found.iter().flatten().any(|(_, text)| lost(text)))
                .map(|(name, _)| name.clone())
                .collect();
            if more.is_empty() {
                break;
            }
            values.extend(more.into_iter().map(|name| (name, None)));
        }
        for block in blocks {
            for text in texts(block) {
                for name in names(text) {
                    if values.get(&name).is_some_and(Option::is_none) {
                        let short = name.rsplit_once('_').map_or("cc", |(short, _)| short);
                        *text = crate::idents::replace_ident(text, &name, short);
                    }
                }
            }
            for (name, found) in &values {
                let value = found.iter().flatten().find(|(from, _)| *from == block.start);
                if let Some((_, text)) = value.filter(|(_, text)| text != name) {
                    block.stmts.push(format!("{name} = {text};"));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use iced_x86::ConditionCode;

    use super::{Exits, condition, declarations};
    use crate::cfg::{Block, Term};
    use crate::cond::Flags;

    fn block(start: u64, stmts: &[&str]) -> Block {
        Block { start, stmts: stmts.iter().map(|&line| line.to_owned()).collect(), term: Term::Fall }
    }

    #[test]
    fn each_block_before_the_condition_says_what_it_is() {
        let used = condition(ConditionCode::ae, 0x30).unwrap_or_default();
        assert_eq!(used, "!cc_b_30");
        let mut blocks = [block(0x10, &[]), block(0x20, &[]), block(0x30, &["v_1 = (!cc_b_30 ? 1 : 2);"])];
        let mut exits = Exits::default();
        exits.add(0x10, 0x30, Some(&Flags::cmp("v_2".to_owned(), "3".to_owned())));
        exits.add(0x20, 0x30, Some(&Flags::cmp("v_3".to_owned(), "v_4".to_owned())));
        exits.name(&mut blocks, &HashMap::from([(0x30, 2)]));
        assert_eq!(blocks[0].stmts, ["cc_b_30 = v_2 < 3;"]);
        assert_eq!(blocks[1].stmts, ["cc_b_30 = v_3 < v_4;"]);
        assert_eq!(declarations(&blocks[0].stmts).collect::<Vec<_>>(), ["  u8 cc_b_30;"]);
    }

    #[test]
    fn a_way_without_flags_leaves_the_condition_unknown() {
        let mut blocks = [block(0x10, &[]), block(0x30, &["v_1 = cc_b_30;"])];
        let mut exits = Exits::default();
        exits.add(0x10, 0x30, Some(&Flags::cmp("v_2".to_owned(), "3".to_owned())));
        exits.name(&mut blocks, &HashMap::from([(0x30, 2)]));
        assert_eq!((blocks[0].stmts.len(), &*blocks[1].stmts[0]), (0, "v_1 = cc_b;"));
    }
}
