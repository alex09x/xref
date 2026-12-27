/*
 * XRef — names that the condition of a `do` loop reads
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The condition of a `do` loop stands outside of its body, where C does not know the names of the body.
//! One that the condition reads is declared in front of the loop (#545).

use crate::goto_elim::leading_pad;
use crate::idents::has_ident;

/// The type and the name that `line` declares together with a value: `u64 lhs_40 = v_2;`.
fn declared(line: &str) -> Option<(&str, &str)> {
    let (left, _) = line.trim_start().split_once(" = ")?;
    let (ty, name) = left.rsplit_once(' ')?;
    let types = ["u8", "u16", "u32", "u64", "u128", "i32", "i64", "i128", "f32", "f64"];
    types.contains(&ty).then_some((ty, name))
}

/// Moves the declarations out of the bodies of the `do` loops in `lines`.
pub fn hoist(lines: &mut Vec<String>) {
    let mut end = 0;
    while end < lines.len() {
        let pad = leading_pad(&lines[end]).to_owned();
        let Some(condition) = lines[end].trim_start().strip_prefix("} while (").map(str::to_owned) else {
            end += 1;
            continue;
        };
        let head = (0..end).rev().find(|&at| leading_pad(&lines[at]) == pad && lines[at].trim() == "do {");
        let Some(head) = head else {
            end += 1;
            continue;
        };
        let mut names = Vec::new();
        for line in &mut lines[head + 1..end] {
            let Some((ty, name)) = declared(line).filter(|(_, name)| has_ident(&condition, name)) else { continue };
            names.push(format!("{pad}{ty} {name};"));
            let start = leading_pad(line).len();
            line.replace_range(start..=start + ty.len(), "");
        }
        names.sort_unstable();
        names.dedup();
        end += names.len() + 1;
        lines.splice(head..head, names);
    }
}

#[cfg(test)]
mod tests {
    use super::hoist;

    #[test]
    fn a_name_that_the_condition_reads_is_declared_in_front_of_the_loop() {
        let mut lines: Vec<String> = [
            "if (a) {",
            "  do {",
            "    do {",
            "      u32 rhs_10 = v_1;",
            "    } while (v_1 != rhs_10);",
            "    u64 lhs_20 = v_2;",
            "    u64 lhs_28 = v_2;",
            "    v_2 = v_3;",
            "    if ((u8)lhs_28 == 0) break;",
            "  } while ((u8)lhs_20 != 0);",
            "}",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        hoist(&mut lines);
        assert_eq!(
            lines,
            [
                "if (a) {",
                "  u64 lhs_20;",
                "  do {",
                "    u32 rhs_10;",
                "    do {",
                "      rhs_10 = v_1;",
                "    } while (v_1 != rhs_10);",
                "    lhs_20 = v_2;",
                "    u64 lhs_28 = v_2;",
                "    v_2 = v_3;",
                "    if ((u8)lhs_28 == 0) break;",
                "  } while ((u8)lhs_20 != 0);",
                "}",
            ]
        );
    }
}
