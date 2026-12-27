/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A type parameter of the calling code can stand for any type: `IStore<T>::Put` in generic code may be
//! `IStore<int>::Put` (#509, #511). Names read in an open scope mark each such parameter, and `fits`
//! lets a mark stand for any type.

use super::signature::Scope;

/// The mark that starts the name of a parameter read in an open scope.
const MARK: char = '\u{1}';
/// The most parameters of a type or a method that get a mark.
const MOST: usize = 32;

/// While it lives, the generic parameters of the code read are marked instead of named.
pub fn open_scope() -> Scope {
    let marks = |first: usize| (first..first + MOST).map(|index| format!("{MARK}{index}")).collect::<Vec<_>>();
    Scope::of(&marks(0), &marks(MOST))
}

/// Whether `pattern`, a name read in an open scope, can be `text`: each mark stands for one type, the
/// same one wherever it stands.
pub fn fits(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    fits_chars(&pattern, &text, &mut Vec::new())
}

/// `bound` has the parameters that stand for a type already, by the digits behind their mark.
fn fits_chars<'t>(pattern: &'t [char], text: &'t [char], bound: &mut Vec<(&'t [char], &'t [char])>) -> bool {
    match pattern.first() {
        None => text.is_empty(),
        Some(&MARK) => {
            let digits = pattern[1..].iter().take_while(|c| c.is_ascii_digit()).count();
            let (name, rest) = pattern[1..].split_at(digits);
            if let Some(&(_, ty)) = bound.iter().find(|(known, _)| *known == name) {
                return text.strip_prefix(ty).is_some_and(|text| fits_chars(rest, text, bound));
            }
            // A type is one balanced run of the text: `List<int>`, `int[]`, never `int, string`.
            let mut depth = 0i32;
            for (index, &c) in text.iter().enumerate() {
                match c {
                    '<' | '[' | '(' => depth += 1,
                    '>' | ']' | ')' => depth -= 1,
                    ',' if depth == 0 => return false,
                    _ => {}
                }
                if depth < 0 {
                    return false;
                }
                if depth == 0 {
                    let known = bound.len();
                    bound.push((name, &text[..=index]));
                    if fits_chars(rest, &text[index + 1..], bound) {
                        return true;
                    }
                    bound.truncate(known);
                }
            }
            false
        }
        Some(c) => text.first() == Some(c) && fits_chars(&pattern[1..], &text[1..], bound),
    }
}

/// Whether `pattern` or one of its ends after a `.` or `::` can be `spec`: a name given on the command
/// line may leave out the namespace and the type.
pub fn fits_end(pattern: &str, spec: &str) -> bool {
    if fits(pattern, spec) {
        return true;
    }
    let mut depth = 0i32;
    for (index, c) in pattern.char_indices() {
        match c {
            '<' | '[' | '(' => depth += 1,
            '>' | ']' | ')' => depth -= 1,
            '.' | ':' if depth == 0 => {
                let rest = &pattern[index + 1..];
                if !rest.starts_with(':') && fits(rest, spec) {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::{MARK, fits, fits_end};

    #[test]
    fn a_mark_stands_for_one_type() {
        let open = format!("N.IStore<{MARK}0>::Put");
        assert!(fits(&open, "N.IStore<int>::Put"));
        assert!(fits(&open, "N.IStore<List<int>>::Put"));
        assert!(fits(&open, "N.IStore<T>::Put"));
        assert!(!fits(&open, "N.IStore<int, int>::Put"));
        assert!(!fits(&format!("N.IStore<List<{MARK}0>>::Put"), "N.IStore<int>::Put"));
        assert!(!fits("N.IStore<string>::Put", "N.IStore<int>::Put"));
        // One parameter is one type.
        let pair = format!("N.IPair<{MARK}0, {MARK}0>::Put");
        assert!(fits(&pair, "N.IPair<List<int>, List<int>>::Put") && !fits(&pair, "N.IPair<int, string>::Put"));
        assert!(fits(&format!("N.IPair<{MARK}0, {MARK}1>::Put"), "N.IPair<int, string>::Put"));
        assert!(fits_end(&open, "IStore<int>::Put"));
        assert!(fits_end(&open, "Put"));
        assert!(!fits_end(&open, "Store<int>::Put"));
    }
}
