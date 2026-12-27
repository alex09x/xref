/*
 * XRef — pseudo-C# for the IL instructions with a token and for the operators (#343)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Field instructions read as `obj.Field` and `Type.Field`; casts, boxing,
//! arrays and `typeof` as C# writes them; the stack operators as C# operators.

use super::super::deobf::effects::Place;
use super::super::il::Instruction;
use super::super::signature::Reader;
use super::super::tables::{TYPE_SPEC, row_of, table_of};
use super::Lifter;
use super::order::{Source, Value};

/// A type's name without its namespace: `List<int>` for `System.Collections.Generic.List<int>`.
pub fn short_type(full: &str) -> &str {
    let plain = full.find('<').map_or(full, |at| &full[..at]);
    plain.rfind('.').map_or(full, |at| &full[at + 1..])
}

/// `obj` as the receiver of a member access: a `ref x` address reads as `x`.
pub(super) fn receiver(value: &str) -> String {
    let value = value.strip_prefix("ref ").unwrap_or(value);
    if value.contains(' ') && !value.starts_with('(') { format!("({value})") } else { value.to_owned() }
}

/// The places an address points into; memory for a pointer or a `ref` parameter.
fn pointed(address: &Value) -> Vec<Place> {
    if address.place.is_empty() { vec![Place::Memory] } else { address.place.clone() }
}

impl Lifter<'_> {
    /// An instruction whose operand is a token.
    pub(super) fn token(&mut self, indent: usize, instruction: &Instruction, token: u32) {
        let assembly = self.assembly;
        let name = instruction.name;
        let member = |text: String| text.rsplit("::").next().unwrap_or_default().to_owned();
        self.offset = instruction.offset;
        match name {
            "call" | "callvirt" | "newobj" | "jmp" | "calli" => self.call(indent, name, token),
            "ldfld" | "ldflda" | "stfld" | "ldsfld" | "ldsflda" | "stsfld" => self.field(indent, name, token),
            "box" => {
                // Boxing is implicit in C#.
            }
            "unbox.any" | "castclass" => {
                let value = self.pop();
                let ty = self.type_text(token);
                self.push_number(format!("(({}){value})", short_type(&ty)), matches!(ty.as_str(), "float" | "double"));
            }
            "unbox" => {
                let value = self.pop();
                let text = format!("(({}){value})", short_type(&self.type_text(token)));
                self.push_ref(&text, vec![Place::Memory]);
            }
            "isinst" => {
                let value = self.pop();
                self.push(format!("({value} as {})", short_type(&self.type_text(token))));
            }
            "newarr" => {
                let count = self.pop();
                self.push_new(format!("new {}[{count}]", short_type(&self.type_text(token))), 0);
            }
            "ldelema" | "ldelem" => {
                let index = self.pop();
                let array = self.pop_object();
                let text = format!("{}[{index}]", receiver(&array.text));
                if name == "ldelema" {
                    let inside = self.own(&array).map_or(Place::Memory, Place::Fresh);
                    self.push_ref(&text, vec![inside]);
                } else {
                    self.reads_in(&array, Place::Memory);
                    let real = matches!(self.type_text(token).as_str(), "float" | "double");
                    self.push_number(text, real);
                }
            }
            "stelem" => self.store_element(indent),
            "ldobj" => {
                let address = self.pop_value();
                self.reads(&pointed(&address));
                let real = matches!(self.type_text(token).as_str(), "float" | "double");
                self.push_number(self.deref(&address.text), real);
            }
            "stobj" => {
                let value = self.pop();
                let address = self.pop_value();
                self.writes(&pointed(&address));
                self.push_line(indent, &format!("{} = {value};", self.deref(&address.text)));
            }
            "initobj" => {
                let address = self.pop_value();
                let ty = short_type(&self.type_text(token)).to_owned();
                self.writes(&pointed(&address));
                self.push_line(indent, &format!("{} = default({ty});", self.deref(&address.text)));
            }
            "cpobj" => {
                let source = self.pop_value();
                let target = self.pop_value();
                self.reads(&pointed(&source));
                self.writes(&pointed(&target));
                self.push_line(indent, &format!("{} = {};", self.deref(&target.text), self.deref(&source.text)));
            }
            "ldtoken" => self.push(format!("typeof({})", short_type(&assembly.token_text(token)))),
            "ldftn" => self.push(format!("&{}", assembly.method_name(token))),
            "ldvirtftn" => {
                let object = self.pop();
                self.push(format!("&{}.{}", receiver(&object), member(assembly.method_name(token))));
            }
            "sizeof" => self.push(format!("sizeof({})", short_type(&self.type_text(token)))),
            "mkrefany" | "refanyval" => {
                let value = self.pop();
                self.push(format!("__{}({value}, {})", name.replace('.', "_"), assembly.type_name(token)));
            }
            _ => self.push_line(indent, &format!("/* {name} {} */", assembly.token_text(token))),
        }
    }

    /// A field instruction.
    fn field(&mut self, indent: usize, name: &str, token: u32) {
        let full = self.assembly.token_text(token);
        let (owner, member) = full.rsplit_once("::").unwrap_or(("", &full));
        let place = self.deobf.field_place(token);
        match name {
            "ldfld" | "ldflda" => {
                let object = self.pop_object();
                if name == "ldfld"
                    && let Some(value) = self.struct_constant(&object.text, token)
                {
                    self.push_literal(value);
                    return;
                }
                let text = format!("{}.{member}", receiver(&object.text));
                if name == "ldflda" {
                    let inside = self.own(&object).map_or(place, Place::Fresh);
                    let mut places = object.place;
                    places.push(inside);
                    self.push_ref(&text, places);
                } else {
                    self.reads_in(&object, place);
                    self.push_from(text, Source::Field(token));
                }
            }
            "stfld" => {
                let value = self.pop();
                let value = self.field_typed(token, value);
                let object = self.pop_object();
                self.writes_in(&object, place);
                self.push_line(indent, &format!("{}.{member} = {value};", receiver(&object.text)));
            }
            _ => {
                let text = format!("{}.{member}", short_type(owner));
                if name != "stsfld" {
                    let pushed = if name == "ldsflda" { format!("ref {text}") } else { text.clone() };
                    self.last_static = Some((token, pushed));
                }
                match name {
                    "stsfld" => {
                        let value = self.pop();
                        let value = self.field_typed(token, value);
                        self.writes(&[place]);
                        self.push_line(indent, &format!("{text} = {value};"));
                    }
                    "ldsflda" => self.push_ref(&text, vec![place]),
                    _ => {
                        if let Some(value) = self.static_constant(token) {
                            self.push_literal(value);
                        } else {
                            self.reads(&[place]);
                            self.push_from(text, Source::Field(token));
                        }
                    }
                }
            }
        }
    }

    /// The value at an address: `x` for `ref x` or for a `ref` parameter or local `x`, else `*p`.
    pub(super) fn deref(&self, address: &str) -> String {
        if let Some(place) = address.strip_prefix("ref ") {
            return place.to_owned();
        }
        if self.type_of(address).is_some_and(|ty| ty.starts_with("ref ")) {
            return address.to_owned();
        }
        format!("*{address}")
    }

    /// The type a token names, with the generic parameters of the method being lifted by name.
    fn type_text(&self, token: u32) -> String {
        let assembly = self.assembly;
        if table_of(token) == TYPE_SPEC
            && let Some(method) = assembly.method(self.current)
        {
            let blob = assembly.md.heaps.blob(assembly.md.tables.get(TYPE_SPEC, row_of(token), 0));
            let mut reader = Reader::new(blob, |inner| assembly.type_name(inner));
            reader.method_params.clone_from(&method.generic_params);
            reader.type_params =
                assembly.type_def(method.owner).map(|ty| ty.generic_params.clone()).unwrap_or_default();
            if let Some(text) = reader.read_type() {
                return text;
            }
        }
        assembly.type_name(token)
    }

    fn store_element(&mut self, indent: usize) {
        let value = self.pop();
        let index = self.pop();
        let array = self.pop_object();
        self.writes_in(&array, Place::Memory);
        self.push_line(indent, &format!("{}[{index}] = {value};", receiver(&array.text)));
    }

    /// `ceq`, `cgt` or `clt`: a truth value that knows its opposite, which is what `== 0` makes of it.
    fn test(&mut self, name: &str) {
        let right = self.pop_value();
        let left = self.pop_value();
        if name == "ceq"
            && right.text == "0"
            && let Some(opposite) = left.opposite
        {
            return self.push_test((opposite, left.text));
        }
        let (holds, fails) = self.compared(name, left, right);
        self.push_test((format!("({holds})"), format!("({fails})")));
    }

    /// An instruction without an operand that `step` leaves to operators.
    pub(super) fn operator(&mut self, indent: usize, name: &str) {
        if self.fold(name) {
            return;
        }
        let plain = name.trim_end_matches(".un").trim_end_matches(".ovf");
        let binary = match plain {
            "add" | "add.ovf" => Some("+"),
            "sub" | "sub.ovf" => Some("-"),
            "mul" | "mul.ovf" => Some("*"),
            "div" => Some("/"),
            "rem" => Some("%"),
            "and" => Some("&"),
            "or" => Some("|"),
            "xor" => Some("^"),
            "shl" => Some("<<"),
            "shr" => Some(">>"),
            _ => None,
        };
        if matches!(plain, "ceq" | "cgt" | "clt") {
            return self.test(name);
        }
        if let Some(op) = binary {
            let right = self.pop_value();
            let left = self.pop_value();
            // `kind & 4` of a flags enum is of the enum too.
            let source = if matches!(op, "&" | "|" | "^") { left.source.or(right.source) } else { None };
            let minus = (op == "-")
                .then(|| Some(Box::new((left.text.clone(), left.source?, right.text.parse().ok()?))))
                .flatten();
            let real = self.is_real(&left) || self.is_real(&right);
            let (left, right) = self.named_constants(op, left, right);
            let text = format!("({left} {op} {right})");
            self.push_number(if name.contains(".ovf") { format!("checked{text}") } else { text }, real);
            if let Some(value) = self.stack.last_mut() {
                value.source = source;
                value.minus = minus;
            }
            return;
        }
        if let Some(ty) = conversion(name) {
            let value = self.pop();
            let text = format!("(({ty}){value})");
            let text = if name.starts_with("conv.ovf") { format!("checked{text}") } else { text };
            self.push_number(text, matches!(ty, "float" | "double"));
            return;
        }
        match name {
            "neg" => {
                let value = self.pop_value();
                self.push_number(format!("-{value}", value = value.text), self.is_real(&value));
            }
            "not" => {
                let value = self.pop();
                self.push(format!("~{value}"));
            }
            "ldlen" => {
                let array = self.pop();
                self.push(format!("{}.Length", receiver(&array)));
            }
            "localloc" => {
                let size = self.pop();
                self.push(format!("stackalloc byte[{size}]"));
            }
            "ckfinite" => {}
            _ if name.starts_with("ldelem.") => {
                let index = self.pop();
                let array = self.pop_object();
                self.reads_in(&array, Place::Memory);
                self.push_number(format!("{}[{index}]", receiver(&array.text)), is_real_form(name));
            }
            _ if name.starts_with("stelem.") => self.store_element(indent),
            _ if name.starts_with("ldind.") => {
                let address = self.pop_value();
                self.reads(&pointed(&address));
                self.push_number(self.deref(&address.text), is_real_form(name));
            }
            _ if name.starts_with("stind.") => {
                let value = self.pop();
                let address = self.pop_value();
                self.writes(&pointed(&address));
                self.push_line(indent, &format!("{} = {value};", self.deref(&address.text)));
            }
            _ => self.push_line(indent, &format!("/* {name} */")),
        }
    }
}

/// Whether the load `name` is one of a number in floating point: `ldelem.r8`.
fn is_real_form(name: &str) -> bool {
    matches!(name.rsplit('.').next(), Some("r4" | "r8"))
}

/// The C# type a `conv` instruction converts to.
fn conversion(name: &str) -> Option<&'static str> {
    let target = name.strip_prefix("conv.ovf.").or_else(|| name.strip_prefix("conv."))?;
    Some(match target.trim_end_matches(".un") {
        "i1" => "sbyte",
        "i2" => "short",
        "i4" => "int",
        "i8" => "long",
        "u1" => "byte",
        "u2" => "ushort",
        "u4" => "uint",
        "u8" => "ulong",
        "r4" => "float",
        "r8" | "r" => "double",
        "i" => "nint",
        "u" => "nuint",
        _ => return None,
    })
}
