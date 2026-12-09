/*
 * XRef — the flow of a function's pseudo-C as far as naming Free Pascal fields needs it (#328)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A register temporary often holds several values in turn (`ptr_10 = &arg_0->Content`, later
//! `ptr_10 = arg_0->Order`), so a temporary's value is followed from the assignment that reaches a
//! line: the last one above it in the same or an enclosing block (blocks by indentation), unless a
//! loop around the line assigns the temporary again after the value came in.

use std::collections::HashMap;

/// One line of pseudo-C.
pub struct Line<'t> {
    pub text: &'t str,
    /// Leading spaces: the block depth.
    pub indent: usize,
}

/// The lines of `text`, split at `\n` (joining them with `\n` gives `text` back).
pub fn lines(text: &str) -> Vec<Line<'_>> {
    text.split('\n').map(|text| Line { text, indent: text.bytes().take_while(|&b| b == b' ').count() }).collect()
}

/// `var = value;` or `T var = value;`: the temporary and the value; a store (`*(T *)(p) = v`,
/// `a->b = v`) is none.
pub fn assignment(line: &str) -> Option<(&str, &str)> {
    let (lhs, rhs) = line.trim().split_once(" = ")?;
    let var = lhs.rsplit([' ', '*']).next()?;
    if var.is_empty()
        || !var.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        || lhs.contains(['(', '[', '-', '.'])
    {
        return None;
    }
    Some((var, rhs.split(';').next().unwrap_or(rhs).trim()))
}

/// The loops of `lines`: from a `while (`, `for (` or `do` header to the `}` at its indentation
/// that closes it, both included.
pub fn loops(lines: &[Line<'_>]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for (start, line) in lines.iter().enumerate() {
        let head = line.text.trim_start();
        if !(head.starts_with("while (") || head.starts_with("for (") || head == "do {" || head.starts_with("do {")) {
            continue;
        }
        let end = lines
            .iter()
            .enumerate()
            .skip(start + 1)
            .find(|(_, other)| other.indent == line.indent && other.text.trim_start().starts_with('}'))
            .map_or_else(|| lines.len().saturating_sub(1), |(end, _)| end);
        out.push((start, end));
    }
    out
}

/// The lines each temporary is assigned on.
pub fn assigned<'t>(lines: &[Line<'t>]) -> HashMap<&'t str, Vec<usize>> {
    let mut out: HashMap<&str, Vec<usize>> = HashMap::new();
    for (index, line) in lines.iter().enumerate() {
        if let Some((var, _)) = assignment(line.text) {
            out.entry(var).or_default().push(index);
        }
    }
    out
}

/// What each temporary holds at the line being read, block by block: a value assigned in a block
/// is forgotten when the block ends; the value from before an `if` still holds in its `else`, and
/// after the whole `if` it is unknown when any branch assigned the temporary.
pub struct Values<V> {
    /// Per temporary, from the outermost block in: the value (none when unknown), the indentation
    /// and the line of the assignment.
    stacks: HashMap<String, Vec<(Option<V>, usize, usize)>>,
    /// A temporary assigned in an earlier branch of the `if` chain at this indentation.
    branches: std::collections::HashSet<(String, usize)>,
}

impl<V: Copy> Values<V> {
    pub fn new() -> Self {
        Self { stacks: HashMap::new(), branches: std::collections::HashSet::new() }
    }

    /// Reading `line` (line `index`): forget what the blocks it leaves assigned.
    pub fn enter(&mut self, line: &Line<'_>, index: usize) {
        let another_branch = line.text.trim_start().starts_with("} else");
        let branches = &mut self.branches;
        for (var, stack) in &mut self.stacks {
            let mut left = false;
            while stack.last().is_some_and(|&(_, indent, _)| indent > line.indent) {
                stack.pop();
                left = true;
            }
            let ended: Vec<(String, usize)> = branches
                .iter()
                .filter(|(other, indent)| {
                    other == var && (*indent > line.indent || (*indent == line.indent && !another_branch))
                })
                .cloned()
                .collect();
            for key in &ended {
                branches.remove(key);
            }
            if left && another_branch {
                branches.insert((var.clone(), line.indent));
            } else if left || !ended.is_empty() {
                stack.push((None, line.indent, index));
            }
        }
    }

    /// `var` assigned `value` (none: unknown) on line `index` at `indent`.
    pub fn assign(&mut self, var: &str, value: Option<V>, indent: usize, index: usize) {
        let stack = self.stacks.entry(var.to_owned()).or_default();
        while stack.last().is_some_and(|&(_, depth, _)| depth >= indent) {
            stack.pop();
        }
        stack.push((value, indent, index));
    }

    /// The value `var` holds and the line that assigned it.
    pub fn get(&self, var: &str) -> Option<(V, usize)> {
        let &(value, _, line) = self.stacks.get(var)?.last()?;
        Some((value?, line))
    }
}

/// Whether the value `var` got on line `def` is the one it holds on line `at` below it: no loop
/// around `at` that started after `def` assigns `var`, which would bring that value back round.
pub fn reaches(
    loops: &[(usize, usize)],
    assigned: &HashMap<&str, Vec<usize>>,
    var: &str,
    def: usize,
    at: usize,
) -> bool {
    let lines = assigned.get(var).map_or(&[][..], Vec::as_slice);
    !loops.iter().any(|&(start, end)| {
        def < start && start <= at && at <= end && lines.iter().any(|&line| (start..=end).contains(&line))
    })
}

#[cfg(test)]
mod tests {
    use super::{Values, assigned, assignment, lines, loops, reaches};

    #[test]
    fn assignments_loops_and_what_reaches_a_line() {
        assert_eq!(assignment("  void *ptr_1 = (arg_0 + 0x28);"), Some(("ptr_1", "(arg_0 + 0x28)")));
        assert_eq!(assignment("  ptr_1 = arg_0->Order;"), Some(("ptr_1", "arg_0->Order")));
        assert_eq!(assignment("  *(u64 *)(ptr_1 + 8) = 0;"), None);
        assert_eq!(assignment("  arg_0->Count = 1;"), None);
        let text = "  p = a;\n  while (x) {\n    use(p);\n    p = b;\n  }\n  use(p);\n  q = c;\n  do {\n    use(q);\n  } while (y);";
        let lines = lines(text);
        assert_eq!(loops(&lines), [(1, 4), (7, 9)]);
        let assigned = assigned(&lines);
        // p from line 0 does not reach the loop body, which assigns p again; q does, as nothing in
        // its loop assigns it.
        assert!(!reaches(&loops(&lines), &assigned, "p", 0, 2));
        assert!(reaches(&loops(&lines), &assigned, "q", 6, 8));
        assert!(reaches(&loops(&lines), &assigned, "p", 3, 3));
    }

    #[test]
    fn a_value_holds_in_the_else_branch_and_is_unknown_after_the_if() {
        let text = "  p = a;\n  if (x) {\n    p = b;\n  } else {\n    use(p);\n  }\n  use(p);";
        let lines = lines(text);
        let mut values = Values::new();
        let mut seen = Vec::new();
        for (index, line) in lines.iter().enumerate() {
            values.enter(line, index);
            seen.push(values.get("p").map(|(value, _)| value));
            if let Some((var, value)) = assignment(line.text) {
                values.assign(var, Some(value.chars().next().unwrap_or('?')), line.indent, index);
            }
        }
        assert_eq!(seen, [None, Some('a'), Some('a'), Some('a'), Some('a'), None, None]);
    }
}
