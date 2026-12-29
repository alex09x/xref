/*
 * XRef — the assignment of a temporary that reaches a line of pseudo-C (#282)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A division idiom spreads over a few temporaries, and a compiler reuses one in every branch
//! (`v = (x >> 31)` three times over). The value a line reads is the nearest assignment above it
//! in its own block or one around it; one inside a block closed in between makes it unknown. A `goto` can
//! come to a label with another value, and so can `switch` to a `case` (#607).

use crate::text_lines::opens_block;

/// The lines of one function's pseudo-C.
pub struct Defs<'a> {
    lines: Vec<&'a str>,
}

/// `T var = rhs;` or `var = rhs;` as `(T, var, rhs)`.
fn assignment(line: &str) -> Option<(Option<&str>, &str, &str)> {
    let (lhs, rhs) = line.split_once(" = ")?;
    let rhs = rhs.strip_suffix(';')?;
    let words: Vec<&str> = lhs.split_whitespace().collect();
    let (ty, var) = match words.as_slice() {
        [var] => (None, *var),
        [ty, var] => (Some(*ty), *var),
        _ => return None,
    };
    var.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_').then_some((ty, var, rhs))
}

/// Whether `line` gives `var` a value, also under a condition or together with another one.
fn assigns(line: &str, var: &str) -> bool {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    line.match_indices(var).any(|(at, _)| {
        let behind = &line[at + var.len()..];
        let tuple = line.starts_with('(') && behind.split_once(") = ").is_some_and(|(names, _)| !names.contains('('));
        !line[..at].ends_with(word) && (behind.starts_with(" = ") || (!behind.starts_with(word) && tuple))
    })
}

/// Whether `rhs` is a step of a division idiom: a copy, a shift, a wide product or constant, or a
/// division already found. Another value (the dividend's own computation) is not followed.
fn idiom(rhs: &str) -> bool {
    let copy = rhs.strip_prefix("(i32)").unwrap_or(rhs).bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    let wide = ["(i64)", "(i128)", "(u128)", "(u64)(", "(u32)("].iter().any(|cast| rhs.contains(cast));
    let constant = rhs.split(|c: char| !c.is_ascii_hexdigit() && c != 'x').any(|word| {
        word.strip_prefix("0x").is_some_and(|hex| hex.len() >= 5) || word.parse::<u64>().is_ok_and(|n| n > 0xffff)
    });
    copy || wide || constant || rhs.contains(" >> ") || rhs.contains(" / ")
}

/// The number that `line` assigns.
fn number(line: &str) -> Option<&str> {
    let (_, _, value) = assignment(line)?;
    (value.starts_with(|c: char| c.is_ascii_digit()) && !value.contains(' ')).then_some(value)
}

/// Whether `line` is the target of a `goto`.
fn is_label(line: &str) -> bool {
    line.starts_with("L_") && line.ends_with(':')
}

fn is_case(line: &str) -> bool {
    line.starts_with("case ") || line.starts_with("default:")
}

impl<'a> Defs<'a> {
    pub fn new(text: &'a str) -> Self {
        Self { lines: text.lines().collect() }
    }

    /// Whether `var` can have more than one value, so that another way to a label can bring another one.
    fn has_values(&self, var: &str) -> bool {
        let mut sets = self.lines.iter().map(|line| line.trim()).filter(|line| assigns(line, var));
        let Some(first) = sets.next() else { return false };
        // The same number again, a magic constant, is no other value. A parameter has one from the caller.
        let same = |line: &str| number(first).is_some() && number(line) == number(first);
        var.starts_with("arg_") || !sets.all(same)
    }

    /// Whether the loop that opens at the line `open` assigns `var` somewhere.
    fn loop_changes(&self, open: usize, var: &str) -> bool {
        let header = self.lines[open].trim();
        if !["while ", "do {", "for "].iter().any(|word| header.starts_with(word)) {
            return false;
        }
        let mut depth = 0_i32;
        self.lines[open..]
            .iter()
            .map(|line| line.trim())
            .take_while(|line| {
                depth += i32::from(opens_block(line)) - i32::from(line.starts_with('}'));
                depth > 0
            })
            .any(|line| assigns(line, var))
    }

    /// Whether `var` has the value at the line `to` that it has at the line `from` above it.
    pub fn is_kept(&self, var: &str, from: usize, to: usize) -> bool {
        let Some(between) = self.lines.get(from..to) else { return false };
        let mut depth = 0_i32;
        // The loops around `to` that open behind `from` can run again before it.
        let again = between.iter().enumerate().rev().any(|(index, line)| {
            let line = line.trim();
            depth += i32::from(line.starts_with('}'));
            if !opens_block(line) {
                return false;
            }
            depth -= 1;
            let around = depth < 0;
            depth = depth.max(0);
            around && self.loop_changes(from + index, var)
        });
        let joins = |line: &str| is_label(line.trim()) || is_case(line.trim());
        let changes = again || between.iter().any(|line| assigns(line.trim(), var));
        !changes && (!between.iter().any(|line| joins(line)) || !self.has_values(var))
    }

    /// The declared type and value of `var` that line `at` reads, when it is an idiom step, and the
    /// line that sets it.
    pub fn reaching(&self, at: usize, var: &str) -> Option<(Option<String>, String, usize)> {
        if var.starts_with("arg_") {
            return None;
        }
        // Blocks closed between the definition and the use, walking up.
        let mut closed = 0_usize;
        for (index, line) in self.lines.get(..at)?.iter().enumerate().rev() {
            let line = line.trim();
            if is_label(line) && self.has_values(var) {
                return None;
            }
            let (ends_block, starts_block) = (line.starts_with('}'), opens_block(line));
            if ends_block && starts_block {
                // `} else {`: above it is the other branch, which does not run before this one.
                closed = closed.max(1);
                continue;
            }
            if ends_block {
                closed += 1;
                continue;
            }
            if starts_block {
                // The header of a closed block, or of the one around: what is above it runs first.
                if closed == 0 && self.loop_changes(index, var) {
                    // The value from the pass before (#480).
                    return None;
                }
                closed = closed.saturating_sub(1);
                continue;
            }
            if is_case(line) {
                // The case above runs before this one only when it has no `break`.
                closed = closed.max(1);
            }
            let Some((ty, _, rhs)) = assignment(line).filter(|&(_, name, _)| name == var) else {
                // `if (c) v_1 = 5;`
                if assigns(line, var) {
                    return None;
                }
                continue;
            };
            // The quotient a multiply back reads is defined above this definition: the search
            // moves up each time, so `v = v * 7` cannot loop (#357).
            let step = idiom(rhs) || self.multiplies_back(index, rhs);
            return (closed == 0 && step).then(|| (ty.map(str::to_owned), rhs.to_owned(), index));
        }
        None
    }

    /// `q * N` (or `N * q`) of a quotient `q` already found: the multiply back of a remainder.
    fn multiplies_back(&self, at: usize, rhs: &str) -> bool {
        let rhs = rhs.trim_start_matches('(').trim_end_matches(')');
        let Some((left, right)) = rhs.split_once(" * ") else { return false };
        let word = |text: &str| text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        let number = |text: &str| text.bytes().next().is_some_and(|b| b.is_ascii_digit());
        let quotient = match (number(left), number(right)) {
            (false, true) => left,
            (true, false) => right,
            _ => return false,
        };
        word(quotient) && self.reaching(at, quotient).is_some_and(|(_, value, _)| value.contains(" / "))
    }
}

#[cfg(test)]
mod tests {
    use super::Defs;

    #[test]
    fn the_nearest_assignment_in_reach_is_read() {
        let text = "\
  v_1 = (x >> 31);
  if (a) {
    v_1 = (y >> 31);
  }
  u = v_1;
  if (b) {
    v_2 = (x >> 31);
  } else {
    v_2 = (y >> 31);
    w = v_2;
  }
  z = v_2;
  v_3 = (p - q);
  t = v_3;
";
        let defs = Defs::new(text);
        // An assignment inside a closed block may or may not have run: unknown.
        assert_eq!(defs.reaching(4, "v_1"), None);
        // Inside the else branch, its own assignment; the then branch does not count.
        assert_eq!(defs.reaching(9, "v_2"), Some((None, "(y >> 31)".to_owned(), 8)));
        assert_eq!(defs.reaching(11, "v_2"), None);
        // The dividend's own computation is not an idiom step.
        assert_eq!(defs.reaching(13, "v_3"), None);
    }

    /// #480: a loop that assigns the variable gives the next pass another value.
    #[test]
    fn an_assignment_above_a_loop_that_changes_the_variable_is_not_read() {
        let defs = Defs::new(
            "\
  v_1 = arg_0;
  do {
    u = v_1;
    if (c) v_1 = (arg_0 / 10);
  } while (a);
  while (b) {
    (v_2, v_3) = f();
    w = v_1;
  }
",
        );
        assert_eq!(defs.reaching(2, "v_1"), None);
        assert!(!defs.is_kept("v_1", 0, 2) && defs.is_kept("v_1", 2, 3) && !defs.is_kept("v_1", 2, 7));
        assert!(defs.is_kept("v_1", 5, 7) && !defs.is_kept("v_3", 5, 7) && !defs.is_kept("v_2", 5, 6));
    }

    /// #607: `goto` and `switch` bring other values to the lines behind a label.
    #[test]
    fn an_assignment_above_a_label_is_one_of_several() {
        let defs = Defs::new(
            "\
  switch (a) {
    case 0 (0x0):
      v_1 = 255;
      goto L_10;
    case 1 (0x1):
      u = v_1;
      break;
  }
  v_1 = (arg_0 >> 7);
  v_2 = (arg_1 >> 3);
L_10:
  u = v_1 + v_2;
  if (b) v_2 = 5;
  w = v_2;
",
        );
        assert_eq!(defs.reaching(9, "v_1"), Some((None, "(arg_0 >> 7)".to_owned(), 8)));
        assert_eq!(defs.reaching(11, "v_1"), None);
        assert_eq!(defs.reaching(5, "v_1"), None);
        assert_eq!(defs.reaching(13, "v_2"), None);
        assert!(!defs.is_kept("v_1", 9, 11) && defs.is_kept("arg_0", 8, 11) && defs.is_kept("v_1", 9, 10));
        let magic = "  v_3 = 0xcccccccd;\nL_10:\n  u = v_3;\n  v_3 = 0xcccccccd;\n  goto L_10;\n";
        assert_eq!(Defs::new(magic).reaching(2, "v_3"), Some((None, "0xcccccccd".to_owned(), 0)));
        // With one value, the way does not matter.
        let one = Defs::new("  v_2 = (x >> 3);\nL_10:\n  u = v_2;\n");
        assert_eq!(one.reaching(2, "v_2"), Some((None, "(x >> 3)".to_owned(), 0)));
    }

    /// #357: a variable multiplied by a constant into itself, read later, ends the search
    /// instead of looking up its own definition again and again.
    #[test]
    fn a_self_multiply_does_not_recurse() {
        let defs = Defs::new("  v_1 = (v_1 * 7);\n  w = v_1;\n");
        assert_eq!(defs.reaching(1, "v_1"), None);
        let defs = Defs::new("  q = (x / 3);\n  q = (q * 3);\n  r = q;\n");
        assert_eq!(defs.reaching(2, "q"), Some((None, "(q * 3)".to_owned(), 1)));
    }
}
