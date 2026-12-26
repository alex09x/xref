/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The jumps in the text of a block, `continue;` by its scope, and the conditions that prepare or
//! end the structuring of a region.

use crate::cfg::{Block, Term, can_fall, wrap_if};
use crate::reduce::{effective_jump, has_call, is_stub, trim_parens};

/// The lines of `stmts` that end with a `goto` to `head` and stand in no loop of their own.
fn open_gotos(stmts: &[String], head: u64) -> Vec<usize> {
    let needle = format!("goto L_{head:x};");
    let mut loop_scopes: Vec<bool> = Vec::new();
    let mut found = Vec::new();
    for (index, line) in stmts.iter().enumerate() {
        let trimmed = line.trim_start();
        if trimmed.starts_with('}') {
            loop_scopes.pop();
        }
        let is_loop = trimmed.starts_with("do {") || trimmed.starts_with("while (");
        if trimmed.ends_with('{') || trimmed.starts_with("switch (") {
            loop_scopes.push(is_loop);
        }
        if !loop_scopes.iter().any(|&b| b) && line.ends_with(&needle) {
            found.push(index);
        }
    }
    found
}

pub fn has_open_goto(stmts: &[String], head: u64) -> bool {
    !open_gotos(stmts, head).is_empty()
}

pub fn rewrite_continues(stmts: &mut [String], head: u64) -> bool {
    let found = open_gotos(stmts, head);
    for &index in &found {
        let line = &mut stmts[index];
        line.truncate(line.rfind("goto L_").unwrap_or(line.len()));
        line.push_str("continue;");
    }
    !found.is_empty()
}

pub fn stmt_gotos(stmts: &[String]) -> Vec<u64> {
    let mut out = Vec::new();
    for line in stmts {
        if let Some(pos) = line.find("goto L_")
            && let Some(hex) = line[pos + 7..].strip_suffix(';')
            && let Ok(addr) = u64::from_str_radix(hex, 16)
        {
            out.push(addr);
        }
    }
    out
}

pub fn block_targets(block: &Block) -> Vec<u64> {
    let mut out = match &block.term {
        Term::Jump(t) | Term::Cond { target: t, .. } => vec![*t],
        Term::Switch { arms, .. } => arms.clone(),
        Term::Fall | Term::Return(_) => Vec::new(),
    };
    out.extend(stmt_gotos(&block.stmts));
    out
}

pub fn step_cond_prep(blocks: &mut Vec<Block>, p: &[usize]) -> bool {
    for i in 0..blocks.len().saturating_sub(1) {
        // An empty last block stays: it is where a loop before it ends.
        let last = i + 2 == blocks.len();
        if !last && p[i + 1] == 0 && blocks[i + 1].stmts.is_empty() && blocks[i + 1].term == Term::Fall {
            blocks.remove(i + 1);
            return true;
        }
        if let Term::Cond { ref neg, target, .. } = blocks[i].term
            && p[i + 1] == 0
            && is_stub(&blocks[i + 1], true)
            && (blocks[i + 1].stmts.is_empty() || blocks.get(i + 2).is_none_or(|b| b.start != target))
            && let Term::Return(ref ret) = blocks[i + 1].term
            && !ret.is_empty()
        {
            let neg = neg.clone();
            let mut then = blocks.remove(i + 1);
            if let Term::Return(ret) = then.term {
                then.stmts.push(ret);
                blocks[i].stmts.extend(wrap_if(&neg, &then.stmts, None));
            }
            blocks[i].term = Term::Jump(target);
            return true;
        }
        if let Term::Cond { ref cond, ref neg, target } = blocks[i].term
            && p[i + 1] == 0
            && let Ok(t) = blocks.binary_search_by_key(&target, |b| b.start)
            && t != i
            && t != i + 1
            && t > 0
            && !can_fall(blocks, t)
            && p[t] == 1
            && blocks[t].stmts.len() == 1
            && blocks[i + 1].stmts.first() == blocks[t].stmts.first()
            && let Some(join) = effective_jump(blocks, t)
            && let Some((lhs, _)) = blocks[t].stmts[0].split_once(" = ")
            && lhs.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            && !has_call(&blocks[t].stmts[0])
            && !has_call(cond)
            && !cond.contains(['*', '['])
            && !cond.contains(lhs)
            && !neg.contains(lhs)
        {
            let (cond, neg) = (cond.clone(), neg.clone());
            let s0 = blocks[i + 1].stmts.remove(0);
            blocks.remove(t);
            let idx = i - usize::from(t < i);
            blocks[idx].stmts.push(s0);
            blocks[idx].term = Term::Cond { cond, neg, target: join };
            return true;
        }
    }
    false
}

pub fn step_cond_fallback(blocks: &mut Vec<Block>, p: &[usize]) -> bool {
    for i in (0..blocks.len().saturating_sub(1)).rev() {
        if let Term::Cond { ref cond, target, .. } = blocks[i].term
            && target > blocks[i].start
            && p[i + 1] == 0
        {
            if i + 2 < blocks.len()
                && target == blocks[i + 2].start
                && let Term::Cond { cond: ref c2, target: t2, .. } = blocks[i + 1].term
                && t2 != target
            {
                let line = format!("if ({}) goto L_{t2:x};", trim_parens(c2));
                blocks[i + 1].stmts.push(line);
                blocks[i + 1].term = Term::Fall;
                return true;
            }
            let line = format!("if ({}) goto L_{target:x};", trim_parens(cond));
            let next = blocks.remove(i + 1);
            blocks[i].stmts.push(line);
            blocks[i].stmts.extend(next.stmts);
            blocks[i].term = next.term;
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::rewrite_continues;
    use crate::cfg::{Block, Term, structure};
    use crate::loop_region::step_region_loop;

    fn blk(start: u64, stmts: &[&str], term: Term) -> Block {
        Block { start, stmts: stmts.iter().map(|s| (*s).to_owned()).collect(), term }
    }

    fn cond_blk(start: u64, stmts: &[&str], cond: &str, neg: &str, target: u64) -> Block {
        blk(start, stmts, Term::Cond { cond: cond.to_owned(), neg: neg.to_owned(), target })
    }

    #[test]
    fn structures_multiblock_while_dowhile_and_nested_continues() {
        let mut lines: Vec<String> =
            ["switch (x) {", "  case 0: goto L_10;", "}", "while (y) {", "  if (z) goto L_10;", "}"]
                .into_iter()
                .map(str::to_owned)
                .collect();
        assert!(rewrite_continues(&mut lines, 0x10));
        assert!(lines[1].ends_with("continue;") && lines[4].contains("goto L_10;"));

        let mut non_single_entry = vec![
            cond_blk(0x00, &[], "ext", "!ext", 0x20),
            blk(0x10, &["a = 1;"], Term::Fall),
            blk(0x20, &["b = 2;"], Term::Jump(0x10)),
        ];
        assert!(!step_region_loop(&mut non_single_entry));

        let blocks = vec![
            cond_blk(0x10, &[], "i >= n", "i < n", 0x60),
            cond_blk(0x20, &["if (skip) goto L_10;"], "fast", "!fast", 0x40),
            cond_blk(0x30, &["if (err) goto L_70;", "x = 1;"], "retry", "!retry", 0x10),
            cond_blk(0x40, &["step();"], "stop", "!stop", 0x60),
            blk(0x50, &["i = i + 1;"], Term::Jump(0x10)),
            cond_blk(0x60, &["after();"], "ok", "!ok", 0x80),
            blk(0x70, &[], Term::Return("return -1;".to_owned())),
            blk(0x80, &[], Term::Return("return i;".to_owned())),
        ];
        let text = structure(blocks).join("\n");
        assert!(text.contains("while (i < n) {") && text.contains("continue;") && text.contains("break;"), "{text}");

        let mut inf = vec![
            blk(0x10, &["tick();"], Term::Cond { cond: "done".to_owned(), neg: "!done".to_owned(), target: 0x50 }),
            blk(0x18, &["f();"], Term::Fall),
            blk(0x20, &["t1();"], Term::Jump(0x10)),
            blk(0x28, &[], Term::Return("return 9;".to_owned())),
            blk(0x30, &["t2();"], Term::Jump(0x50)),
            blk(0x38, &["t3();"], Term::Jump(0x60)),
            blk(0x40, &["t4();"], Term::Jump(0x10)),
            blk(0x50, &[], Term::Return("return 1;".to_owned())),
            blk(0x60, &[], Term::Return("return 2;".to_owned())),
        ];
        assert!(step_region_loop(&mut inf));
        assert!(inf[0].stmts.join("\n").contains("while (1) {"));
        let mut sw_in_loop = vec![
            blk(0x10, &[], Term::Switch { idx: "k".to_owned(), base: 0, arms: vec![0x20] }),
            blk(0x20, &[], Term::Jump(0x10)),
        ];
        assert!(!step_region_loop(&mut sw_in_loop));
        let mut inner_back = vec![
            blk(0x10, &[], Term::Cond { cond: "e".to_owned(), neg: "!e".to_owned(), target: 0x30 }),
            blk(0x20, &[], Term::Fall),
            blk(0x30, &[], Term::Cond { cond: "c".to_owned(), neg: "!c".to_owned(), target: 0x20 }),
            blk(0x40, &[], Term::Jump(0x10)),
        ];
        assert!(!step_region_loop(&mut inner_back));

        // Multi-block do-while latch
        let dw = vec![
            blk(0x10, &["a();"], Term::Cond { cond: "skip".to_owned(), neg: "!skip".to_owned(), target: 0x30 }),
            blk(0x20, &["if (bad) goto L_40;", "b();"], Term::Jump(0x30)),
            blk(0x30, &["c();"], Term::Cond { cond: "more".to_owned(), neg: "!more".to_owned(), target: 0x10 }),
            blk(0x40, &[], Term::Return("return 0;".to_owned())),
        ];
        let dw_text = structure(dw).join("\n");
        assert!(dw_text.contains("do {") && dw_text.contains("} while (more);"), "{dw_text}");

        // Common-prefix hoist + empty-Return cond inversion + header-exit preference
        let hoisted = structure(vec![
            blk(0x10, &[], Term::Cond { cond: "n != 1".to_owned(), neg: "n == 1".to_owned(), target: 0x30 }),
            blk(0x18, &["c = *p;"], Term::Cond { cond: "c == 43".to_owned(), neg: "c != 43".to_owned(), target: 0x60 }),
            blk(0x20, &[], Term::Fall),
            blk(0x28, &[], Term::Jump(0x40)),
            blk(0x30, &["c = *p;"], Term::Fall),
            blk(0x40, &["use(c);"], Term::Return("return 1;".to_owned())),
            blk(0x60, &[], Term::Return("return 0;".to_owned())),
        ])
        .join("\n");
        assert!(hoisted.contains("c = *p;\n  if (n != 1 || c != 43) {\n    use(c);"), "{hoisted}");
    }
}
