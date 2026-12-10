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
//! in its own block or one around it; one inside a block closed in between makes it unknown.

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

/// Whether `rhs` is a step of a division idiom: a copy, a shift, a wide product or constant, or a
/// division already found. Another value (the dividend's own computation) is not followed.
fn idiom(rhs: &str) -> bool {
    let copy = rhs.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    let wide = ["(i64)", "(i128)", "(u128)", "(u64)(", "(u32)("].iter().any(|cast| rhs.contains(cast));
    let constant = rhs.split(|c: char| !c.is_ascii_hexdigit() && c != 'x').any(|word| {
        word.strip_prefix("0x").is_some_and(|hex| hex.len() >= 5) || word.parse::<u64>().is_ok_and(|n| n > 0xffff)
    });
    copy || wide || constant || rhs.contains(" >> ") || rhs.contains(" / ")
}

impl<'a> Defs<'a> {
    pub fn new(text: &'a str) -> Self {
        Self { lines: text.lines().collect() }
    }

    /// The declared type and value of `var` that line `at` reads, when it is an idiom step.
    pub fn reaching(&self, at: usize, var: &str) -> Option<(Option<String>, String)> {
        if var.starts_with("arg_") {
            return None;
        }
        // Blocks closed between the definition and the use, walking up.
        let mut closed = 0_usize;
        for (index, line) in self.lines.get(..at)?.iter().enumerate().rev() {
            let line = line.trim();
            let (ends_block, starts_block) = (line.starts_with('}'), line.ends_with('{'));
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
                closed = closed.saturating_sub(1);
                continue;
            }
            let Some((ty, name, rhs)) = assignment(line) else { continue };
            if name != var {
                continue;
            }
            // The quotient a multiply back reads is defined above this definition: the search
            // moves up each time, so `v = v * 7` cannot loop (#357).
            let step = idiom(rhs) || self.multiplies_back(index, rhs);
            return (closed == 0 && step).then(|| (ty.map(str::to_owned), rhs.to_owned()));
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
        word(quotient) && self.reaching(at, quotient).is_some_and(|(_, value)| value.contains(" / "))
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
        assert_eq!(defs.reaching(9, "v_2"), Some((None, "(y >> 31)".to_owned())));
        assert_eq!(defs.reaching(11, "v_2"), None);
        // The dividend's own computation is not an idiom step.
        assert_eq!(defs.reaching(13, "v_3"), None);
    }

    /// #357: a variable multiplied by a constant into itself, read later, ends the search
    /// instead of looking up its own definition again and again.
    #[test]
    fn a_self_multiply_does_not_recurse() {
        let defs = Defs::new("  v_1 = (v_1 * 7);\n  w = v_1;\n");
        assert_eq!(defs.reaching(1, "v_1"), None);
        let defs = Defs::new("  q = (x / 3);\n  q = (q * 3);\n  r = q;\n");
        assert_eq!(defs.reaching(2, "q"), Some((None, "(q * 3)".to_owned())));
    }
}
