/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Structured text of small control-flow graphs.

use super::{Block, Term, structure, trim_parens};

fn blk(start: u64, stmt: &str, term: Term) -> Block {
    Block { start, stmts: if stmt.is_empty() { Vec::new() } else { vec![stmt.to_owned()] }, term }
}

fn cnd(start: u64, stmt: &str, cond: &str, neg: &str, target: u64) -> Block {
    blk(start, stmt, Term::Cond { cond: cond.to_owned(), neg: neg.to_owned(), target })
}

#[test]
fn structures_diamonds_loops_cold_returns_and_switches() {
    assert_eq!(trim_parens("(a == 0) || (b == 0)"), "(a == 0) || (b == 0)");
    let sw = Term::Switch { idx: "k".to_owned(), base: 0x2000, arms: vec![0x78, 0x78, 0x7c, 0x84, 0x94, 0x98] };
    let blocks = vec![
        cnd(0x10, "a = 1;", "x == 0", "x != 0", 0x30),
        blk(0x20, "b = 2;", Term::Jump(0x34)),
        blk(0x30, "b = 3;", Term::Fall),
        cnd(0x34, "chk();", "ok != 0", "ok == 0", 0x40),
        blk(0x38, "fail();", Term::Return("return 0;".to_owned())),
        cnd(0x40, "i += 1;", "i > 9", "i <= 9", 0x90),
        cnd(0x50, "s += i;", "i < 5", "i >= 5", 0x40),
        cnd(0x60, "c = 4;", "err != 0", "err == 0", 0x80),
        cnd(0x68, "c2 = 4;", "cold != 0", "cold == 0", 0x88),
        blk(0x70, "d = 5;", sw),
        blk(0x78, "e = 6;", Term::Jump(0x90)),
        blk(0x7c, "e2 = 7;", Term::Jump(0x98)),
        blk(0x80, "cleanup();", Term::Return("unreachable();".to_owned())),
        blk(0x84, "done();", Term::Return("return 3;".to_owned())),
        blk(0x88, "log_cold();", Term::Jump(0x70)),
        blk(0x90, "f = 7;", Term::Fall),
        cnd(0x94, "g = 8;", "g > 0", "g <= 0", 0x90),
        blk(0x98, "g2 = 8;", Term::Jump(0x90)),
    ];
    let text = structure(blocks).join("\n");
    assert!(text.contains("if (x != 0) {\n    b = 2;\n  } else {\n    b = 3;\n  }"));
    assert!(text.contains("do {\n    i += 1;\n    if (i > 9) goto L_90;\n    s += i;\n  } while (i < 5);"));
    assert!(text.contains("cleanup();\n    unreachable();") && text.contains("if (g > 0) goto L_90;"));
    assert!(text.contains("case 0 (0x0): case 1 (0x1):\n      e = 6;\n      break;"));
    let text2 = structure(vec![
        cnd(0x10, "a = 0;", "p == 0", "p != 0", 0x50),
        cnd(0x18, "b = 1;", "q != 0", "q == 0", 0x40),
        cnd(0x20, "c = 2;", "r == 0", "r != 0", 0x50),
        blk(0x28, "d = 3;", Term::Fall),
        blk(0x30, "r8 = 1;", Term::Jump(0x52)),
        cnd(0x40, "work();", "ok == 0", "ok != 0", 0x30),
        blk(0x50, "r8 = 0;", Term::Fall),
        cnd(0x52, "mid();", "n == 0", "n != 0", 0x5c),
        cnd(0x56, "chk2();", "m != 0", "m == 0", 0x88),
        blk(0x5c, "r9 = 0;", Term::Fall),
        cnd(0x60, "use(r8);", "z == 0", "z != 0", 0x80),
        cnd(0x61, "g0();", "v == 0", "v != 0", 0x64),
        blk(0x62, "g1();", Term::Fall),
        cnd(0x64, "chk3();", "u == 0", "u != 0", 0x99),
        cnd(0x66, "chk4();", "u2 == 0", "u2 != 0", 0x80),
        cnd(0x68, "more();", "w != 0", "w == 0", 0x78),
        blk(0x70, "fin();", Term::Jump(0x80)),
        blk(0x78, "alt();", Term::Jump(0x80)),
        blk(0x80, "", Term::Return("return rax;".to_owned())),
        blk(0x88, "only();", Term::Jump(0x60)),
    ])
    .join("\n");
    assert!(text2.contains("r8 = 1;") && text2.contains("g1();") && text2.contains("only();"), "{text2}");
}
