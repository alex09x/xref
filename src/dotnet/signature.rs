/*
 * XRef — ECMA-335 signatures read as C# types (#343)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A signature blob (II.23.2) encodes types as element-type bytes: primitives, `class` or
//! `valuetype` with a type token, arrays, pointers, by-refs, generic instances and generic
//! parameters. A method signature adds a calling convention, the generic parameter and parameter
//! counts, the return type and the parameter types; a locals signature lists the local types.

use std::cell::RefCell;

use super::heaps::compressed;
use super::tables::type_def_or_ref;

/// A method's signature, with its types as C# text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MethodSig {
    pub has_this: bool,
    pub generic_count: u32,
    pub ret: String,
    pub params: Vec<String>,
}

/// Reads types out of a signature blob, naming the type tokens it meets with `name`.
pub struct Reader<'a, F: Fn(u32) -> String> {
    bytes: &'a [u8],
    at: usize,
    name: F,
    /// The names of the type's and the method's generic parameters, when known.
    pub type_params: Vec<String>,
    pub method_params: Vec<String>,
}

impl<'a, F: Fn(u32) -> String> Reader<'a, F> {
    pub const fn new(bytes: &'a [u8], name: F) -> Self {
        Self { bytes, at: 0, name, type_params: Vec::new(), method_params: Vec::new() }
    }

    fn byte(&mut self) -> Option<u8> {
        let byte = *self.bytes.get(self.at)?;
        self.at += 1;
        Some(byte)
    }

    /// The offset of the next byte to read.
    pub const fn offset(&self) -> usize {
        self.at
    }

    /// A compressed unsigned number.
    pub fn compressed(&mut self) -> Option<u32> {
        self.number()
    }

    fn number(&mut self) -> Option<u32> {
        let (value, len) = compressed(self.bytes.get(self.at..)?)?;
        self.at += len;
        Some(value)
    }

    /// The next type, as C# text.
    pub fn read_type(&mut self) -> Option<String> {
        nested(None, || self.read_type_inner())
    }

    fn read_type_inner(&mut self) -> Option<String> {
        let element = self.byte()?;
        Some(match element {
            0x01 => "void".to_owned(),
            0x02 => "bool".to_owned(),
            0x03 => "char".to_owned(),
            0x04 => "sbyte".to_owned(),
            0x05 => "byte".to_owned(),
            0x06 => "short".to_owned(),
            0x07 => "ushort".to_owned(),
            0x08 => "int".to_owned(),
            0x09 => "uint".to_owned(),
            0x0a => "long".to_owned(),
            0x0b => "ulong".to_owned(),
            0x0c => "float".to_owned(),
            0x0d => "double".to_owned(),
            0x0e => "string".to_owned(),
            0x0f => format!("{}*", self.read_type()?),
            0x10 => format!("ref {}", self.read_type()?),
            0x11 | 0x12 => {
                let token = type_def_or_ref(self.number()?);
                (self.name)(token)
            }
            0x13 => {
                let index = self.number()? as usize;
                self.type_params.get(index).cloned().unwrap_or_else(|| in_scope(index, false))
            }
            0x1e => {
                let index = self.number()? as usize;
                self.method_params.get(index).cloned().unwrap_or_else(|| in_scope(index, true))
            }
            0x14 => {
                let element = self.read_type()?;
                let rank = self.number()?;
                for _ in 0..self.number()? {
                    self.number()?;
                }
                for _ in 0..self.number()? {
                    self.number()?;
                }
                format!("{element}[{}]", ",".repeat(rank.saturating_sub(1) as usize))
            }
            0x15 => {
                let _class_or_valuetype = self.byte()?;
                let token = type_def_or_ref(self.number()?);
                let generic = (self.name)(token);
                let count = self.number()?;
                let args = (0..count).map(|_| self.read_type()).collect::<Option<Vec<_>>>()?;
                instance(&generic, &args)
            }
            0x16 => "TypedReference".to_owned(),
            0x18 => "nint".to_owned(),
            0x19 => "nuint".to_owned(),
            0x1b => {
                let sig = self.method()?;
                format!("delegate*<{}>", sig.params.iter().chain([&sig.ret]).cloned().collect::<Vec<_>>().join(", "))
            }
            0x1c => "object".to_owned(),
            0x1d => format!("{}[]", self.read_type()?),
            // Custom modifiers (`modreq`, `modopt`) do not change how the type reads.
            0x1f | 0x20 => {
                self.number()?;
                self.read_type()?
            }
            // `pinned`, a vararg sentinel and a native value type mark the type that follows.
            0x41 | 0x45 | 0x3d => self.read_type()?,
            // ReadyToRun extensions: a shared generic argument, a type of another module, a
            // generic variable by number, a native value type.
            0x3e => "__Canon".to_owned(),
            0x3f => {
                let module = self.number()?;
                let ty = Reader::new(self.bytes.get(self.at..)?, unnamed as fn(u32) -> String).skip_type()?;
                self.at += ty;
                format!("module{module}_type")
            }
            0x3b => format!("T{}", self.number()?),
            _ => return None,
        })
    }

    /// The length of the next type, read without naming it.
    fn skip_type(mut self) -> Option<usize> {
        self.read_type()?;
        Some(self.at)
    }

    /// A method signature (`MethodDefSig`, `MethodRefSig` or `StandAloneMethodSig`).
    pub fn method(&mut self) -> Option<MethodSig> {
        let convention = self.byte()?;
        let generic_count = if convention & 0x10 != 0 { self.number()? } else { 0 };
        let count = self.number()?;
        let ret = self.read_type()?;
        let mut params = Vec::new();
        for _ in 0..count {
            // A vararg call site lists the extra arguments after a sentinel.
            if self.bytes.get(self.at) == Some(&0x41) {
                self.at += 1;
            }
            params.push(self.read_type()?);
        }
        Some(MethodSig { has_this: convention & 0x20 != 0, generic_count, ret, params })
    }

    /// The type of a field signature.
    pub fn field(&mut self) -> Option<String> {
        (self.byte()? == 0x06).then_some(())?;
        self.read_type()
    }

    /// The types of a locals signature.
    pub fn locals(&mut self) -> Option<Vec<String>> {
        (self.byte()? == 0x07).then_some(())?;
        let count = self.number()?;
        (0..count).map(|_| self.read_type()).collect()
    }

    /// The type arguments of a generic type instance (a `TypeSpec` blob of `GENERICINST`).
    pub fn generic_args(&mut self) -> Option<Vec<String>> {
        (self.byte()? == 0x15).then_some(())?;
        let _class_or_valuetype = self.byte()?;
        let _generic = self.number()?;
        let count = self.number()?;
        (0..count).map(|_| self.read_type()).collect()
    }

    /// The type arguments of a `MethodSpec` instantiation.
    pub fn instantiation(&mut self) -> Option<Vec<String>> {
        (self.byte()? == 0x0a).then_some(())?;
        let count = self.number()?;
        (0..count).map(|_| self.read_type()).collect()
    }

    /// A property signature's type.
    pub fn property(&mut self) -> Option<String> {
        (self.byte()? & 0x08 != 0).then_some(())?;
        let count = self.number()?;
        let ty = self.read_type()?;
        for _ in 0..count {
            self.read_type()?;
        }
        Some(ty)
    }
}

/// The generic type `name` with the type arguments `args`. Each part of the name takes as many as it
/// has parameters, which a backtick and a number or the names in brackets say: the `Enumerator`
/// of `List<string>` is `List<string>.Enumerator` (#475).
fn instance(name: &str, args: &[String]) -> String {
    let mut left = args;
    let mut take = |count: usize| {
        let (taken, rest) = left.split_at(count.min(left.len()));
        left = rest;
        if taken.is_empty() { String::new() } else { format!("<{}>", taken.join(", ")) }
    };
    let mut out = String::with_capacity(name.len());
    let mut rest = name;
    while let Some(at) = rest.find(['`', '<']) {
        out.push_str(&rest[..at]);
        let tail = &rest[at + 1..];
        if rest[at..].starts_with('`') {
            let digits = tail.len() - tail.trim_start_matches(|c: char| c.is_ascii_digit()).len();
            out.push_str(&take(tail[..digits].parse().unwrap_or(0)));
            rest = &tail[digits..];
            continue;
        }
        let Some(close) = closing(tail) else { break };
        // The brackets of a name the compiler made (`<Main>d__0`) follow no letter.
        if out.ends_with(|c: char| c.is_alphanumeric() || c == '_') {
            out.push_str(&take(top_commas(&tail[..close]) + 1));
        } else {
            out.push_str(&rest[at..at + close + 2]);
        }
        rest = &tail[close + 1..];
    }
    out.push_str(rest);
    out + &take(usize::MAX)
}

/// Where the bracket opened right before `text` closes.
fn closing(text: &str) -> Option<usize> {
    let mut depth = 1;
    text.char_indices().find_map(|(at, c)| {
        depth += i32::from(c == '<') - i32::from(c == '>');
        (depth == 0).then_some(at)
    })
}

fn top_commas(text: &str) -> usize {
    let mut depth = 0;
    text.chars()
        .filter(|&c| {
            depth += i32::from(c == '<') - i32::from(c == '>');
            c == ',' && depth == 0
        })
        .count()
}

/// The names of the generic parameters of a type and of a method.
type Params = (Vec<String>, Vec<String>);

thread_local! {
    static SCOPE: RefCell<Params> = const { RefCell::new((Vec::new(), Vec::new())) };
}

/// While it lives, the tokens this thread reads name generic parameters as the code of one method
/// does: a token in it says only their number.
pub struct Scope(Params);

impl Scope {
    pub fn of(type_params: &[String], method_params: &[String]) -> Self {
        Self(SCOPE.with(|scope| scope.replace((type_params.to_vec(), method_params.to_vec()))))
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        SCOPE.with(|scope| scope.replace(std::mem::take(&mut self.0)));
    }
}

/// The name of the generic parameter `index` of the method (`of_method`) or type whose code is read.
fn in_scope(index: usize, of_method: bool) -> String {
    let known = SCOPE.with(|scope| {
        let scope = scope.borrow();
        if of_method { scope.1.get(index).cloned() } else { scope.0.get(index).cloned() }
    });
    known.unwrap_or_else(|| format!("{}{index}", if of_method { 'M' } else { 'T' }))
}

thread_local! {
    static DEPTH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// How deep types are read and named: nested types, type references and signatures of damaged
/// metadata can refer to themselves.
const MAX_DEPTH: u32 = 64;

/// `read()`, or `fallback` when this thread is already `MAX_DEPTH` types deep.
pub fn nested<T>(fallback: T, read: impl FnOnce() -> T) -> T {
    let depth = DEPTH.with(std::cell::Cell::get);
    if depth >= MAX_DEPTH {
        return fallback;
    }
    DEPTH.with(|cell| cell.set(depth + 1));
    let value = read();
    DEPTH.with(|cell| cell.set(depth));
    value
}

/// A name for any token: for reading past a type without naming it.
pub const fn unnamed(_token: u32) -> String {
    String::new()
}

#[cfg(test)]
mod tests {
    use super::{MethodSig, Reader, instance};

    #[test]
    fn each_part_of_a_generic_name_takes_its_own_arguments() {
        let args = |list: &[&str]| list.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>();
        for (name, list, expected) in [
            ("List`1.Enumerator", &["string"][..], "List<string>.Enumerator"),
            ("Map`2.Node`1", &["K", "V", "int"], "Map<K, V>.Node<int>"),
            ("Outer<T, U>.Inner", &["int", "List<A, B>"], "Outer<int, List<A, B>>.Inner"),
            ("P.<Run>d__3<T>", &["int"], "P.<Run>d__3<int>"),
            ("P.<<Run>b__0>d", &["int"], "P.<<Run>b__0>d<int>"),
            ("a.b", &["int", "long"], "a.b<int, long>"),
        ] {
            assert_eq!(instance(name, &args(list)), expected);
        }
    }

    #[test]
    fn generic_parameters_read_by_the_names_of_the_code_around_them() {
        // Box<!0, !!1>
        let blob = [0x15, 0x12, 0x09, 2, 0x13, 0, 0x1e, 1];
        let read = || Reader::new(&blob, |_| "Box`2".to_owned()).read_type().unwrap_or_default();
        assert_eq!(read(), "Box<T0, M1>");
        let names = |list: &[&str]| list.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();
        {
            let _scope = super::Scope::of(&names(&["TKey"]), &names(&["A", "B"]));
            assert_eq!(read(), "Box<TKey, B>");
        }
        assert_eq!(read(), "Box<T0, M1>");
    }

    #[test]
    fn method_field_and_locals_signatures() {
        let name = |token: u32| format!("T{token:08x}");
        // instance string (int32, float64[], class 0x01000002)
        let method = [0x20, 3, 0x0e, 0x08, 0x1d, 0x0d, 0x12, 0x09];
        let sig = Reader::new(&method, name).method();
        let expected = MethodSig {
            has_this: true,
            generic_count: 0,
            ret: "string".to_owned(),
            params: vec!["int".to_owned(), "double[]".to_owned(), "T01000002".to_owned()],
        };
        assert_eq!(sig, Some(expected));
        // field: List`1<int> where List`1 is TypeRef 3.
        let field = [0x06, 0x15, 0x12, 0x0d, 1, 0x08];
        let named = |token: u32| if token == 0x0100_0003 { "List`1".to_owned() } else { String::new() };
        assert_eq!(Reader::new(&field, named).field().as_deref(), Some("List<int>"));
        // locals: bool, !!0 (with the method's parameter named T)
        let locals = [0x07, 2, 0x02, 0x1e, 0];
        let mut reader = Reader::new(&locals, name);
        reader.method_params = vec!["T".to_owned()];
        assert_eq!(reader.locals(), Some(vec!["bool".to_owned(), "T".to_owned()]));
    }
}

#[cfg(test)]
mod depth_tests {
    use super::{Reader, unnamed};

    /// A signature of pointers to pointers, deeper than any real one, ends instead of
    /// overflowing the stack.
    #[test]
    fn a_damaged_signature_ends() {
        let mut deep = vec![0x0f_u8; 100_000];
        deep.push(0x08);
        assert_eq!(Reader::new(&deep, unnamed as fn(u32) -> String).read_type(), None);
        let shallow = [0x0f, 0x0f, 0x08];
        assert_eq!(Reader::new(&shallow, unnamed as fn(u32) -> String).read_type().as_deref(), Some("int**"));
    }
}
