/*
 * XRef — the integer expressions division by a constant is written in (#282)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A parser for the pseudo-C a magic division lifts to: variables, constants, integer casts,
//! `*`, `/ N`, `+`, `-` and `>> N`, with C's precedence; anything else (a call, a comparison, an
//! index) is not read. A temporary assigned once is read through its assignment.

/// The most temporaries followed into one another.
const MAX_DEPTH: usize = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expr {
    Var(String),
    Const(u128),
    /// An integer cast: its width and signedness.
    Cast(u32, bool, Box<Self>),
    Mul(Box<Self>, Box<Self>),
    /// `x / N`, as an earlier pass wrote it.
    Div(Box<Self>, u64),
    Add(Box<Self>, Box<Self>),
    Sub(Box<Self>, Box<Self>),
    Shr(Box<Self>, u32),
}

/// A temporary's declared type, right-hand side and line, by its name and the line that reads it. The
/// name of a variable that has none is read where it stands: the answer is `None`. The last argument says that the
/// search ends here, so that the name stays whatever it has.
pub type Resolve<'a> = dyn FnMut(&str, usize, bool) -> Option<(Option<String>, String, usize)> + 'a;

/// The width and signedness of an integer type name.
pub fn int_type(name: &str) -> Option<(u32, bool)> {
    Some(match name {
        "i8" => (8, true),
        "i16" => (16, true),
        "i32" => (32, true),
        "i64" | "isize" => (64, true),
        "i128" => (128, true),
        "u8" => (8, false),
        "u16" => (16, false),
        "u32" => (32, false),
        "u64" | "usize" => (64, false),
        "u128" => (128, false),
        _ => return None,
    })
}

/// `text` at the line `line` as an expression, its temporaries read through `resolve`.
pub fn parse(text: &str, line: usize, resolve: &mut Resolve<'_>) -> Option<Expr> {
    let tokens = tokens(text)?;
    let mut parser = Parser { tokens: &tokens, at: 0, line, resolve, depth: 0 };
    let tree = parser.shift()?;
    (parser.at == tokens.len()).then_some(tree)
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Token {
    Open,
    Close,
    Word(String),
    Number(u128),
    Op(&'static str),
}

fn tokens(text: &str) -> Option<Vec<Token>> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let byte = bytes[at];
        let rest = &text[at..];
        if byte == b' ' {
            at += 1;
        } else if byte == b'(' {
            out.push(Token::Open);
            at += 1;
        } else if byte == b')' {
            out.push(Token::Close);
            at += 1;
        } else if let Some(op) = ["<<", ">>", "*", "/", "+", "-"].into_iter().find(|op| rest.starts_with(op)) {
            if op == "<<" {
                return None;
            }
            out.push(Token::Op(op));
            at += op.len();
        } else if byte.is_ascii_digit() {
            let len = rest.bytes().take_while(u8::is_ascii_alphanumeric).count();
            let word = &rest[..len];
            let number =
                word.strip_prefix("0x").map_or_else(|| word.parse().ok(), |hex| u128::from_str_radix(hex, 16).ok())?;
            out.push(Token::Number(number));
            at += len;
        } else if byte.is_ascii_alphabetic() || byte == b'_' {
            let len = rest.bytes().take_while(|b| b.is_ascii_alphanumeric() || *b == b'_').count();
            out.push(Token::Word(rest[..len].to_owned()));
            at += len;
        } else {
            return None;
        }
    }
    Some(out)
}

struct Parser<'t, 'r, 'a> {
    tokens: &'t [Token],
    at: usize,
    line: usize,
    resolve: &'r mut Resolve<'a>,
    depth: usize,
}

impl Parser<'_, '_, '_> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at)
    }

    fn eat(&mut self, token: &Token) -> bool {
        let found = self.peek() == Some(token);
        self.at += usize::from(found);
        found
    }

    fn number(&mut self) -> Option<u128> {
        let Some(Token::Number(n)) = self.peek().cloned() else { return None };
        self.at += 1;
        Some(n)
    }

    fn shift(&mut self) -> Option<Expr> {
        let mut left = self.additive()?;
        while self.eat(&Token::Op(">>")) {
            left = Expr::Shr(Box::new(left), u32::try_from(self.number()?).ok()?);
        }
        Some(left)
    }

    fn additive(&mut self) -> Option<Expr> {
        let mut left = self.multiplicative()?;
        loop {
            if self.eat(&Token::Op("+")) {
                left = Expr::Add(Box::new(left), Box::new(self.multiplicative()?));
            } else if self.eat(&Token::Op("-")) {
                left = Expr::Sub(Box::new(left), Box::new(self.multiplicative()?));
            } else {
                return Some(left);
            }
        }
    }

    fn multiplicative(&mut self) -> Option<Expr> {
        let mut left = self.unary()?;
        loop {
            if self.eat(&Token::Op("*")) {
                left = Expr::Mul(Box::new(left), Box::new(self.unary()?));
            } else if self.eat(&Token::Op("/")) {
                left = Expr::Div(Box::new(left), u64::try_from(self.number()?).ok()?);
            } else {
                return Some(left);
            }
        }
    }

    fn unary(&mut self) -> Option<Expr> {
        match self.peek()?.clone() {
            Token::Number(n) => {
                self.at += 1;
                Some(Expr::Const(n))
            }
            Token::Word(name) => {
                self.at += 1;
                // A call is not read.
                if self.peek() == Some(&Token::Open) {
                    return None;
                }
                self.variable(&name)
            }
            Token::Open => {
                // A cast: `(i64)x`.
                if let (Some(Token::Word(name)), Some(Token::Close)) =
                    (self.tokens.get(self.at + 1), self.tokens.get(self.at + 2))
                    && let Some((bits, signed)) = int_type(name)
                {
                    self.at += 3;
                    let inner = self.unary()?;
                    // `(u64)(i64)(i32)x` is the sign extension the machine makes before it multiplies.
                    let extends = |inner: &Expr| matches!(inner, Expr::Cast(64, true, x) if matches!(**x, Expr::Cast(32, true, _)));
                    return Some(if (bits, signed) == (64, false) && extends(&inner) {
                        inner
                    } else {
                        Expr::Cast(bits, signed, Box::new(inner))
                    });
                }
                self.at += 1;
                let inner = self.shift()?;
                self.eat(&Token::Close).then_some(inner)
            }
            _ => None,
        }
    }

    /// A name: a temporary assigned once reads as its value, cast to its declared type.
    fn variable(&mut self, name: &str) -> Option<Expr> {
        let deep = self.depth >= MAX_DEPTH;
        let Some((ty, rhs, line)) = (self.resolve)(name, self.line, deep) else {
            return Some(Expr::Var(name.to_owned()));
        };
        // `y / 5` of a `u64 y = (i32)x;` divides without a sign.
        let unsigned = ty.as_deref().and_then(int_type) == Some((64, false));
        if unsigned && self.peek() == Some(&Token::Op("/")) && rhs.contains("(i") {
            return Some(Expr::Var(name.to_owned()));
        }
        let tokens = tokens(&rhs)?;
        let mut inner = Parser { tokens: &tokens, at: 0, line, resolve: &mut *self.resolve, depth: self.depth + 1 };
        let value = inner.shift()?;
        if inner.at != tokens.len() {
            return None;
        }
        // A signed declared type truncates (`i64 v = (u64)(hi)` is the high half read as signed), and so
        // does one of 32 bits or less. A longer unsigned one is not trusted: a sign-extended copy (`movsxd`) is
        // declared `usize`.
        Some(match ty.as_deref().and_then(int_type) {
            Some((bits, signed)) if signed || bits <= 32 => Expr::Cast(bits, signed, Box::new(value)),
            // `y = 1` of 64 bits makes a product of 64 bits.
            Some((64, false)) if matches!(value, Expr::Const(_)) => Expr::Cast(64, false, Box::new(value)),
            _ => value,
        })
    }
}

impl Expr {
    /// Without the casts around it.
    pub fn uncast(&self) -> &Self {
        match self {
            Self::Cast(_, _, inner) => inner.uncast(),
            other => other,
        }
    }

    fn children(&self) -> Vec<&Self> {
        match self {
            Self::Var(_) | Self::Const(_) => Vec::new(),
            Self::Cast(_, _, inner) | Self::Div(inner, _) | Self::Shr(inner, _) => vec![inner],
            Self::Mul(a, b) | Self::Add(a, b) | Self::Sub(a, b) => vec![a, b],
        }
    }

    fn any(&self, test: &dyn Fn(&Self) -> bool) -> bool {
        test(self) || self.children().into_iter().any(|child| child.any(test))
    }

    /// Whether the expression has more than `most` parts.
    pub fn is_longer(&self, most: usize) -> bool {
        let mut open = vec![self];
        let mut count = 0;
        while let Some(part) = open.pop() {
            count += 1;
            if count > most {
                return true;
            }
            open.extend(part.children());
        }
        false
    }

    /// The one variable the expression reads, when it reads exactly one.
    pub fn single_variable(&self) -> Option<String> {
        let mut names = Vec::new();
        self.variables(&mut names);
        names.dedup();
        match names.as_slice() {
            [name] => Some(name.clone()),
            _ => None,
        }
    }

    fn variables(&self, names: &mut Vec<String>) {
        if let Self::Var(name) = self
            && !names.contains(name)
        {
            names.push(name.clone());
        }
        for child in self.children() {
            child.variables(names);
        }
    }

    pub fn has_cast(&self, bits: u32) -> bool {
        self.any(&|node| matches!(node, Self::Cast(width, _, _) if *width == bits))
    }

    /// This without the casts to a `u32`.
    pub fn uncut(&self) -> Self {
        let inner = |value: &Self| Box::new(value.uncut());
        match self {
            Self::Var(_) | Self::Const(_) => self.clone(),
            Self::Cast(32, false, value) => value.uncut(),
            Self::Cast(bits, signed, value) => Self::Cast(*bits, *signed, inner(value)),
            Self::Div(value, by) => Self::Div(inner(value), *by),
            Self::Shr(value, by) => Self::Shr(inner(value), *by),
            Self::Mul(a, b) => Self::Mul(inner(a), inner(b)),
            Self::Add(a, b) => Self::Add(inner(a), inner(b)),
            Self::Sub(a, b) => Self::Sub(inner(a), inner(b)),
        }
    }

    /// Whether C computes this in more than 32 bits; `bits` are those of the variable.
    pub fn is_long(&self, bits: u32) -> bool {
        match self {
            Self::Var(_) => bits > 32,
            Self::Const(number) => *number > u128::from(u32::MAX),
            Self::Cast(width, ..) => *width > 32,
            Self::Mul(a, b) | Self::Add(a, b) | Self::Sub(a, b) => a.is_long(bits) || b.is_long(bits),
            Self::Div(inner, _) | Self::Shr(inner, _) => inner.is_long(bits),
        }
    }

    /// Whether a quotient that was found before is a part of this.
    pub fn divides(&self) -> bool {
        self.any(&|node| matches!(node, Self::Div(..)))
    }

    /// Whether one of those quotients is without a sign.
    pub fn divides_unsigned(&self, negative: &dyn Fn(&str) -> bool) -> bool {
        self.any(&|node| matches!(node, Self::Div(inner, _) if inner.is_unsigned(negative)))
    }

    /// Whether every reader of the variable takes it as a number without a sign: `(u64)x`.
    pub fn drops_sign(&self) -> bool {
        match self {
            Self::Var(_) => false,
            Self::Cast(_, false, inner) if matches!(**inner, Self::Var(_)) => true,
            _ => self.children().into_iter().all(Self::drops_sign),
        }
    }

    /// Whether this reads more of the variable than its low half.
    pub fn reads_whole(&self) -> bool {
        match self {
            Self::Var(_) => true,
            Self::Cast(..=32, ..) => false,
            _ => self.children().into_iter().any(Self::reads_whole),
        }
    }

    /// Whether the low half of `x >> 8` is taken, and not that of `x`.
    pub fn cuts_a_part(&self) -> bool {
        self.any(&|node| {
            matches!(node, Self::Cast(..=32, _, inner) if !matches!(inner.uncast(), Self::Var(_)) && inner.reads_whole())
        })
    }

    /// Whether a value is read with a sign before it is multiplied as one of `bits` bits.
    pub fn has_signed_cast(&self, bits: u32) -> bool {
        self.any(&|node| matches!(node, Self::Cast(width, true, _) if *width == bits))
    }

    /// Whether C computes this without a sign; `negative` says it of a variable.
    pub fn is_unsigned(&self, negative: &dyn Fn(&str) -> bool) -> bool {
        match self {
            Self::Var(name) => !negative(name),
            Self::Const(_) => false,
            Self::Cast(bits, signed, _) => *bits >= 32 && !signed,
            Self::Mul(a, b) | Self::Add(a, b) | Self::Sub(a, b) => a.is_unsigned(negative) || b.is_unsigned(negative),
            Self::Div(inner, _) | Self::Shr(inner, _) => inner.is_unsigned(negative),
        }
    }

    /// `x >> by` of the variable itself: the sign fix of a signed division.
    pub fn shifts_variable_by(&self, by: u32) -> bool {
        self.any(&|node| matches!(node, Self::Shr(inner, k) if *k == by && matches!(inner.uncast(), Self::Var(_))))
    }

    /// `… >> by` of anything: of the product, it is the sign of the dividend too.
    pub fn shifts_by(&self, by: u32) -> bool {
        self.any(&|node| matches!(node, Self::Shr(_, places) if *places == by))
    }

    /// A multiply by a constant wider than a byte: the magic number.
    pub fn multiplies_by_constant(&self) -> bool {
        self.any(&|node| match node {
            Self::Mul(a, b) => [a, b].iter().any(|side| matches!(side.uncast(), Self::Const(c) if *c > 0xff)),
            _ => false,
        })
    }

    /// The value for `name = value`, in 128-bit arithmetic with each cast's truncation.
    pub fn eval(&self, name: &str, value: i128) -> Option<i128> {
        Some(match self {
            Self::Var(var) => (var == name).then_some(value)?,
            // A constant past `i64::MAX` is a negative 64-bit immediate (`imul rax, rax, -n`).
            Self::Const(c) => match u64::try_from(*c) {
                Ok(word) if word > i64::MAX as u64 => i128::from(word.cast_signed()),
                _ => i128::try_from(*c).ok()?,
            },
            Self::Cast(bits, signed, inner) => truncate(inner.eval(name, value)?, *bits, *signed),
            Self::Mul(a, b) => a.eval(name, value)?.checked_mul(b.eval(name, value)?)?,
            Self::Div(a, n) => a.eval(name, value)?.checked_div(i128::from(*n))?,
            // `q + (x >> 31)` adds 1 for a negative `x`: the shift is `shr`, which the pseudo-C
            // writes as `>>` too (a `sar` fix is subtracted: `q - (x >> 31)`).
            Self::Add(a, b) => {
                let sign_fix = |side: &Self| match side.uncast() {
                    Self::Shr(inner, 31 | 63) if matches!(inner.uncast(), Self::Var(var) if var == name) => {
                        Some(i128::from(value < 0))
                    }
                    _ => None,
                };
                let left = sign_fix(a).map_or_else(|| a.eval(name, value), Some)?;
                let right = sign_fix(b).map_or_else(|| b.eval(name, value), Some)?;
                left.checked_add(right)?
            }
            Self::Sub(a, b) => a.eval(name, value)?.checked_sub(b.eval(name, value)?)?,
            Self::Shr(a, k) => a.eval(name, value)? >> (*k).min(127),
        })
    }

    /// The value for `name = value` where nothing has a sign and a sum of 64 bits wraps, none where something has one.
    pub fn eval_unsigned(&self, name: &str, value: u128) -> Option<u128> {
        let of = |part: &Self| part.eval_unsigned(name, value);
        let sum = |a: &Self, b: &Self, sum: fn(u128, u128) -> u128| {
            let whole = sum(of(a)?, of(b)?);
            Some(if a.is_wide() || b.is_wide() { whole } else { whole & u128::from(u64::MAX) })
        };
        match self {
            Self::Var(var) => (var == name).then_some(value),
            Self::Const(number) => Some(*number),
            Self::Cast(_, true, _) => None,
            Self::Cast(bits, false, inner) => of(inner).map(|of| of & u128::MAX >> (128 - (*bits).clamp(1, 128))),
            Self::Mul(a, b) => sum(a, b, u128::wrapping_mul),
            Self::Add(a, b) => sum(a, b, u128::wrapping_add),
            Self::Sub(a, b) => sum(a, b, u128::wrapping_sub),
            Self::Div(a, n) => of(a)?.checked_div(u128::from(*n)),
            Self::Shr(a, by) => Some(of(a)? >> (*by).min(127)),
        }
    }

    /// Whether C computes this in 128 bits.
    fn is_wide(&self) -> bool {
        match self {
            Self::Var(_) | Self::Const(_) => false,
            Self::Cast(bits, ..) => *bits > 64,
            _ => self.children().into_iter().any(Self::is_wide),
        }
    }
}

/// `value` cut to `bits`, read as signed or not.
pub const fn truncate(value: i128, bits: u32, signed: bool) -> i128 {
    if bits >= 128 {
        return value;
    }
    let modulus = 1_i128 << bits;
    let low = value.rem_euclid(modulus);
    if signed && low >= modulus / 2 { low - modulus } else { low }
}

/// The length of the parenthesized group `text` starts with, its parentheses included.
pub fn group_len(text: &str) -> Option<usize> {
    let mut depth = 0_usize;
    for (index, byte) in text.bytes().enumerate() {
        match byte {
            b'(' => depth += 1,
            b')' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(index + 1);
                }
            }
            b'\n' | b';' | b'{' => return None,
            _ => {}
        }
    }
    None
}

/// Whether `line` names `var` as a whole word.
pub fn mentions(line: &str, var: &str) -> bool {
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    line.match_indices(var).any(|(at, _)| {
        let before = at.checked_sub(1).and_then(|i| line.as_bytes().get(i)).is_none_or(|&b| !word(b));
        let after = line.as_bytes().get(at + var.len()).is_none_or(|&b| !word(b));
        before && after
    })
}
