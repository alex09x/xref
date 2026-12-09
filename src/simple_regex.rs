/*
 * XRef — a small regular-expression matcher (classes, quantifiers, anchors), with no dependency
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Used by `live probe --mark-regex` and by the frame patterns of `profile report`.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CharClass {
    Any,
    Literal(char),
    Set { chars: Vec<char>, ranges: Vec<(char, char)>, negated: bool },
}

impl CharClass {
    #[must_use]
    pub fn matches(&self, c: char) -> bool {
        match self {
            Self::Any => c != '\n' && c != '\r',
            Self::Literal(lit) => *lit == c,
            Self::Set { chars, ranges, negated } => {
                let found = chars.contains(&c) || ranges.iter().any(|(s, e)| c >= *s && c <= *e);
                if *negated { !found } else { found }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quantifier {
    ExactOne,
    ZeroOrMore,
    OneOrMore,
    ZeroOrOne,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegexAtom {
    pub class: CharClass,
    pub quant: Quantifier,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SimpleRegex {
    pub anchored_start: bool,
    pub anchored_end: bool,
    pub atoms: Vec<RegexAtom>,
}

impl SimpleRegex {
    pub fn compile(pattern: &str) -> Result<Self, String> {
        let mut chars = pattern.chars().peekable();
        let anchored_start = if chars.peek() == Some(&'^') {
            chars.next();
            true
        } else {
            false
        };

        let mut atoms = Vec::new();
        let mut anchored_end = false;

        while let Some(c) = chars.next() {
            if c == '$' && chars.peek().is_none() {
                anchored_end = true;
                break;
            }
            let class = match c {
                '.' => CharClass::Any,
                '\\' => {
                    let escaped = chars.next().ok_or("trailing escape in regular expression")?;
                    escape_class(escaped)?
                }
                '|' | '(' | ')' | '{' | '}' => {
                    return Err(format!(
                        "unsupported regular expression syntax '{c}': --mark-regex supports literals, ., [...], \\d \\w \\s, ^, $ and * + ?"
                    ));
                }
                '[' => {
                    let negated = if chars.peek() == Some(&'^') {
                        chars.next();
                        true
                    } else {
                        false
                    };
                    let mut set_chars = Vec::new();
                    let mut ranges = Vec::new();
                    let mut closed = false;
                    while let Some(ch) = chars.next() {
                        if ch == ']' && (!set_chars.is_empty() || !ranges.is_empty()) {
                            closed = true;
                            break;
                        }
                        if chars.peek() == Some(&'-') {
                            chars.next(); // consume '-'
                            if let Some(&end_ch) = chars.peek() {
                                if end_ch == ']' {
                                    set_chars.push(ch);
                                    set_chars.push('-');
                                } else {
                                    chars.next();
                                    ranges.push((ch, end_ch));
                                }
                            } else {
                                set_chars.push(ch);
                                set_chars.push('-');
                            }
                        } else {
                            set_chars.push(ch);
                        }
                    }
                    if !closed {
                        return Err("unclosed character class '[' in regular expression".to_owned());
                    }
                    CharClass::Set { chars: set_chars, ranges, negated }
                }
                _ => CharClass::Literal(c),
            };

            let quant = match chars.peek() {
                Some('*') => {
                    chars.next();
                    Quantifier::ZeroOrMore
                }
                Some('+') => {
                    chars.next();
                    Quantifier::OneOrMore
                }
                Some('?') => {
                    chars.next();
                    Quantifier::ZeroOrOne
                }
                _ => Quantifier::ExactOne,
            };

            atoms.push(RegexAtom { class, quant });
        }

        Ok(Self { anchored_start, anchored_end, atoms })
    }

    /// Linear-time NFA simulation (no backtracking): `O(len(text) * atoms)` for any pattern.
    /// `X+` runs as `X X*`; states are atom positions and epsilon moves only skip optional atoms.
    #[must_use]
    pub fn is_match(&self, text: &str) -> bool {
        let mut steps = Vec::with_capacity(self.atoms.len().saturating_mul(2));
        for atom in &self.atoms {
            if atom.quant == Quantifier::OneOrMore {
                steps.push((&atom.class, Quantifier::ExactOne));
                steps.push((&atom.class, Quantifier::ZeroOrMore));
            } else {
                steps.push((&atom.class, atom.quant));
            }
        }
        let accept = steps.len();
        let close = |set: &mut [bool]| {
            for i in 0..accept {
                if set[i] && steps[i].1 != Quantifier::ExactOne {
                    set[i + 1] = true;
                }
            }
        };
        let mut current = vec![false; accept + 1];
        current[0] = true;
        close(&mut current);
        if current[accept] && !self.anchored_end {
            return true;
        }
        for c in text.chars() {
            let mut next = vec![false; accept + 1];
            for (i, (class, quant)) in steps.iter().enumerate() {
                if current[i] && class.matches(c) {
                    let target = if *quant == Quantifier::ZeroOrMore { i } else { i + 1 };
                    next[target] = true;
                }
            }
            if !self.anchored_start {
                next[0] = true;
            }
            close(&mut next);
            if next[accept] && !self.anchored_end {
                return true;
            }
            current = next;
        }
        current[accept]
    }
}

/// Escaped atom: `\d`, `\w`, `\s` (and their negations) are classes; punctuation is literal.
/// Other escaped letters are rejected so an unsupported class never silently matches a literal.
fn escape_class(escaped: char) -> Result<CharClass, String> {
    let set =
        |c: &[char], r: &[(char, char)], negated| CharClass::Set { chars: c.to_vec(), ranges: r.to_vec(), negated };
    let word: &[(char, char)] = &[('a', 'z'), ('A', 'Z'), ('0', '9')];
    let space: &[char] = &[' ', '\t', '\r', '\n', '\x0b', '\x0c'];
    Ok(match escaped {
        'd' => set(&[], &[('0', '9')], false),
        'D' => set(&[], &[('0', '9')], true),
        'w' => set(&['_'], word, false),
        'W' => set(&['_'], word, true),
        's' => set(space, &[], false),
        'S' => set(space, &[], true),
        c if c.is_ascii_alphanumeric() => {
            return Err(format!("unsupported escape '\\{c}' in a regular expression"));
        }
        c => CharClass::Literal(c),
    })
}
