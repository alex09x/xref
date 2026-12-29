/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Folds single-use float temporaries (`f64 fp_X = EXPR;`) into the statement that reads them, so
//! `x as f64 / d` reads `return (f64)(u64)(arg_0) / arg_f0;` instead of a chain of `fp_*` copies.
//!
//! A temporary is folded only into the next statement of the same straight-line run: everything
//! between definition and use must itself be a call-free float temporary definition (which reads
//! but never writes memory or variables), and an expression with a call or a memory read is not
//! moved across or into another call.

use std::collections::HashMap;

use crate::c::{find_comment_outside_str, line_idents};

struct Def<'a> {
    indent: usize,
    /// The value has 80 bits, the parts of the expression can have less.
    long: bool,
    name: &'a str,
    rhs: &'a str,
}

fn parse_def(line: &str) -> Option<Def<'_>> {
    let body = line.trim_start();
    let indent = line.len() - body.len();
    let long = body.strip_prefix("f80 ");
    let rest = long.or_else(|| body.strip_prefix("f64 ")).or_else(|| body.strip_prefix("f32 "))?;
    let (name, rhs) = rest.split_once(" = ")?;
    let rhs = rhs.strip_suffix(';')?;
    let valid_name = name.starts_with("fp_") && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    (valid_name && find_comment_outside_str(line).is_none() && !rhs.contains('"')).then_some(Def {
        indent,
        long: long.is_some(),
        name,
        rhs,
    })
}

/// An identifier directly followed by `(`, other than the pure math builtins the lifter emits.
pub fn has_call(code: &str) -> bool {
    let bytes = code.as_bytes();
    (0..bytes.len()).any(|i| {
        if bytes[i] != b'(' || i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_') {
            return false;
        }
        let start = code[..i].rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).map_or(0, |p| p + 1);
        !matches!(&code[start..i], "sqrt" | "sqrtf" | "isnan") && !crate::fpu::text::is_function(&code[start..i])
    })
}

fn reads_memory(code: &str) -> bool {
    code.contains("*(") || code.contains('[') || code.contains("->") || code.contains("slot_")
}

/// Whether the statement `code` loads from memory next to the value `name`. C does not say whether a call in the place of
/// `name` runs before that, and the callee can change what is there (#606).
fn loads_beside(code: &str, name: &str, open: &[String]) -> bool {
    let around = crate::idents::replace_ident(code, name, crate::inlined_calls::CALL);
    let value = around.split_once(" = ").map_or(around.as_str(), |(_, value)| value);
    let changed = |slot: &String| crate::idents::has_ident(value, slot);
    crate::inlined_calls::loads(&around) || open.iter().any(changed) || crate::idents::has_global(value)
}

/// Whether `line` runs once and as a whole; `tests` says that the head of an `if` counts.
fn is_plain_statement(line: &str, tests: bool) -> bool {
    let code = find_comment_outside_str(line).map_or(line, |idx| &line[..idx]).trim();
    if tests && code.starts_with("if (") && code.ends_with('{') {
        return true;
    }
    let control = ["if ", "if(", "while", "for ", "for(", "do ", "do{", "switch", "case ", "default", "else", "goto "];
    code.ends_with(';') && !code.starts_with('}') && !control.iter().any(|kw| code.starts_with(kw))
}

/// Replaces the single occurrence of identifier `name` in the code part of `line`.
fn substitute(line: &str, name: &str, rhs: &str) -> Option<String> {
    let end = find_comment_outside_str(line).unwrap_or(line.len());
    let code = &line[..end];
    let is_ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let hits: Vec<usize> = code
        .match_indices(name)
        .map(|(pos, _)| pos)
        .filter(|&pos| !code[..pos].ends_with(is_ident) && !code[pos + name.len()..].starts_with(is_ident))
        .collect();
    let [pos] = hits[..] else { return None };
    let mut depth = 0i32;
    let top_level_space = rhs.chars().any(|c| {
        depth += i32::from(c == '(') - i32::from(c == ')');
        c == ' ' && depth == 0
    });
    let value = if top_level_space { format!("({rhs})") } else { rhs.to_owned() };
    Some(format!("{}{value}{}", &line[..pos], &line[pos + name.len()..]))
}

/// Folds the temporaries of `lines`; `open` are the variables on the stack whose addresses a callee can have.
pub fn inline_float_temps(lines: &mut Vec<String>, open: &[String]) {
    let mut uses: HashMap<String, Vec<usize>> = HashMap::new();
    for (l, line) in lines.iter().enumerate() {
        for id in line_idents(line).into_iter().filter(|id| id.starts_with("fp_")) {
            uses.entry(id).or_default().push(l);
        }
    }
    let mut removed = vec![false; lines.len()];
    for i in (0..lines.len()).rev() {
        let Some(def) = parse_def(&lines[i]) else { continue };
        let (name, long) = (def.name.to_owned(), def.long);
        let rhs = if long { crate::fpu::text::converted(def.rhs) } else { def.rhs.to_owned() };
        let Some(&[j]) =
            uses.get(&name).map(|ls| ls.iter().copied().filter(|&l| l != i).collect::<Vec<_>>()).as_deref()
        else {
            continue;
        };
        let use_line = &lines[j];
        let use_indent = use_line.len() - use_line.trim_start().len();
        if j <= i || j - i > 64 || use_indent != def.indent || !is_plain_statement(use_line, long) {
            continue;
        }
        let between: Vec<usize> = (i + 1..j).filter(|&l| !removed[l]).collect();
        let (rhs_call, rhs_mem) = (has_call(&rhs), reads_memory(&rhs));
        let use_code = find_comment_outside_str(use_line).map_or(use_line.as_str(), |idx| &use_line[..idx]);
        if line_idents(&rhs).contains(&name)
            || (rhs_call && !between.is_empty())
            // C does not always compute what stands behind `&&`, `||` or `?`.
            || (rhs_call && ["&&", "||", " ? "].iter().any(|operator| use_code.contains(operator)))
            || ((rhs_call || rhs_mem) && has_call(use_code))
            || (rhs_call && loads_beside(use_code, &name, open))
            || !between.iter().all(|&l| parse_def(&lines[l]).is_some_and(|d| !has_call(d.rhs)))
        {
            continue;
        }
        let Some(new_line) = substitute(use_line, &name, &rhs) else { continue };
        lines[j] = new_line;
        removed[i] = true;
        // `return v_1; /* xmm0 = fp_1000 (f64) */` names the value too.
        let note = format!("/* xmm0 = {name} (");
        for line in lines.iter_mut().filter(|line| line.contains(&note)) {
            *line = line.replace(&note, &format!("/* xmm0 = {rhs} ("));
        }
        for id in line_idents(&rhs).into_iter().filter(|id| id.starts_with("fp_")) {
            if let Some(ls) = uses.get_mut(&id) {
                for l in ls.iter_mut().filter(|l| **l == i) {
                    *l = j;
                }
                ls.sort_unstable();
                ls.dedup();
            }
        }
    }
    let mut keep = removed.iter().map(|r| !r);
    lines.retain(|_| keep.next().unwrap_or(true));
}

/// Drops the type of a temporary where the name is declared already: a block that the listing repeats behind a
/// `goto` can stand twice in the same braces.
pub fn declare_once(lines: &mut [String]) {
    let mut scopes: Vec<Vec<String>> = vec![Vec::new()];
    for line in lines {
        let body = line.trim_start();
        if body.starts_with('}') && scopes.len() > 1 {
            scopes.pop();
        }
        if let Some(name) = parse_def(line).map(|def| def.name.to_owned()) {
            if scopes.iter().flatten().any(|known| *known == name) {
                let indent = line.len() - line.trim_start().len();
                line.replace_range(indent..indent + 4, "");
            } else if let Some(scope) = scopes.last_mut() {
                scope.push(name);
            }
        }
        if crate::text_lines::opens_block(line) {
            scopes.push(Vec::new());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{declare_once, inline_float_temps};

    fn run(src: &[&str]) -> Vec<String> {
        let mut lines: Vec<String> = src.iter().map(|s| (*s).to_owned()).collect();
        inline_float_temps(&mut lines, &["slot_8".to_owned()]);
        lines
    }

    #[test]
    fn f64_abi_folds_single_use_chain_into_return() {
        let out = run(&[
            "  f64 fp_10 = (f64)(u64)(arg_0);",
            "  f64 fp_31 = (fp_10 / arg_f0);",
            "  f64 fp_35 = fp_31;",
            "  return fp_35;",
        ]);
        assert_eq!(out, vec!["  return ((f64)(u64)(arg_0) / arg_f0);".to_owned()]);
    }

    #[test]
    fn a_call_keeps_its_line_next_to_what_the_callee_can_change() {
        for beside in ["*(f64 *)(arg_0)", "slot_8", "weight"] {
            let lines = [String::from("  f64 fp_1 = mean(arg_f0);"), format!("  return (fp_1 * {beside});")];
            assert_eq!(run(&lines.each_ref().map(|line| &**line)), lines);
        }
        assert_eq!(
            run(&["  f64 fp_1 = mean(arg_f0);", "  return (fp_1 * slot_10);"]),
            ["  return (mean(arg_f0) * slot_10);"]
        );
    }

    #[test]
    fn a_repeated_block_declares_its_values_once() {
        let lines =
            ["  f80 fp_1 = a;", "  if (x) {", "    f80 fp_1 = b;", "    f80 fp_2 = b;", "  }", "  f80 fp_2 = c;"];
        let mut lines = lines.map(str::to_owned);
        declare_once(&mut lines);
        assert_eq!(lines[2], "    fp_1 = b;");
        assert_eq!((&*lines[3], &*lines[5]), ("    f80 fp_2 = b;", "  f80 fp_2 = c;"));
    }

    #[test]
    fn f64_abi_keeps_multi_use_calls_across_statements_and_control_flow() {
        let out = run(&[
            "  f64 fp_1 = arg_f0;",
            "  f64 fp_3 = fn_1000(arg_0);",
            "  *(u64 *)(arg_1) = 0;",
            "  f64 fp_2 = (fp_1 * fp_1);",
            "  f64 fp_4 = (fp_3 + fp_2);",
            "  if (fp_4 > 1.0) {",
        ]);
        assert_eq!(out[0], "  f64 fp_1 = arg_f0;");
        assert!(out.iter().any(|l| l == "  f64 fp_3 = fn_1000(arg_0);"), "{out:?}");
        assert!(out.iter().any(|l| l.starts_with("  f64 fp_4 = (fp_3 + (fp_1 * fp_1))")), "{out:?}");
        assert!(out.iter().any(|l| l == "  if (fp_4 > 1.0) {"), "{out:?}");
    }

    #[test]
    fn f64_abi_does_not_move_memory_reads_into_calls() {
        let out = run(&["  f64 fp_1 = *(f64 *)(arg_0);", "  fn_2000(arg_0, fp_1);"]);
        assert_eq!(out.len(), 2, "{out:?}");
        let out = run(&["  f64 fp_1 = fn_1000(arg_0);", "  f64 fp_2 = (fp_1 * 2.0);", "  return fp_2;"]);
        assert_eq!(out, vec!["  return (fn_1000(arg_0) * 2.0);".to_owned()]);
    }
}
