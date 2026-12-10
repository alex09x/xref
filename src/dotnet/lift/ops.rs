/*
 * XRef — pseudo-C# for the IL instructions with a token and for the operators (#343)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Calls read as C# calls (`obj.Method(a, b)`, `Type.Method(a)`, `new Type(a)`), with property
//! accessors as properties; field instructions as `obj.Field` and `Type.Field`; casts, boxing,
//! arrays and `typeof` as C# writes them; the stack operators as C# operators.

use super::super::il::Instruction;
use super::super::signature::Reader;
use super::super::tables::{STAND_ALONE_SIG, TYPE_SPEC, row_of, table_of};
use super::Lifter;

/// A type's name without its namespace: `List<int>` for `System.Collections.Generic.List<int>`.
pub fn short_type(full: &str) -> &str {
    let plain = full.find('<').map_or(full, |at| &full[..at]);
    plain.rfind('.').map_or(full, |at| &full[at + 1..])
}

/// `obj` as the receiver of a member access: a `ref x` address reads as `x`.
fn receiver(value: &str) -> String {
    let value = value.strip_prefix("ref ").unwrap_or(value);
    if value.contains(' ') && !value.starts_with('(') { format!("({value})") } else { value.to_owned() }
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
            "ldfld" | "ldflda" => {
                let object = self.pop();
                if name == "ldfld"
                    && let Some(value) = self.struct_constant(&object, token)
                {
                    self.stack.push(value);
                    return;
                }
                let field = member(assembly.token_text(token));
                let prefix = if name == "ldflda" { "ref " } else { "" };
                self.stack.push(format!("{prefix}{}.{field}", receiver(&object)));
            }
            "stfld" => {
                let value = self.pop();
                let value = match self.field_type_of(token) {
                    Some(ty) => self.typed(&ty, value),
                    None => value,
                };
                let object = self.pop();
                let field = member(assembly.token_text(token));
                self.push_line(indent, &format!("{}.{field} = {value};", receiver(&object)));
            }
            "ldsfld" | "ldsflda" | "stsfld" => {
                let full = assembly.token_text(token);
                let (owner, field) = full.rsplit_once("::").unwrap_or(("", &full));
                let text = format!("{}.{field}", short_type(owner));
                if name != "stsfld" {
                    let pushed = if name == "ldsflda" { format!("ref {text}") } else { text.clone() };
                    self.last_static = Some((token, pushed));
                }
                match name {
                    "stsfld" => {
                        let value = self.pop();
                        let value = match self.field_type_of(token) {
                            Some(ty) => self.typed(&ty, value),
                            None => value,
                        };
                        self.push_line(indent, &format!("{text} = {value};"));
                    }
                    "ldsflda" => self.stack.push(format!("ref {text}")),
                    _ => self.stack.push(self.static_constant(token).unwrap_or(text)),
                }
            }
            "box" => {
                // Boxing is implicit in C#.
            }
            "unbox.any" | "castclass" => {
                let value = self.pop();
                self.stack.push(format!("(({}){value})", short_type(&self.type_text(token))));
            }
            "unbox" => {
                let value = self.pop();
                self.stack.push(format!("ref (({}){value})", short_type(&self.type_text(token))));
            }
            "isinst" => {
                let value = self.pop();
                self.stack.push(format!("({value} as {})", short_type(&self.type_text(token))));
            }
            "newarr" => {
                let count = self.pop();
                self.stack.push(format!("new {}[{count}]", short_type(&self.type_text(token))));
            }
            "ldelema" | "ldelem" => {
                let index = self.pop();
                let array = self.pop();
                let prefix = if name == "ldelema" { "ref " } else { "" };
                self.stack.push(format!("{prefix}{}[{index}]", receiver(&array)));
            }
            "stelem" => self.store_element(indent),
            "ldobj" => {
                let address = self.pop();
                self.stack.push(self.deref(&address));
            }
            "stobj" => {
                let value = self.pop();
                let address = self.pop();
                self.push_line(indent, &format!("{} = {value};", self.deref(&address)));
            }
            "initobj" => {
                let address = self.pop();
                let ty = short_type(&self.type_text(token)).to_owned();
                self.push_line(indent, &format!("{} = default({ty});", self.deref(&address)));
            }
            "cpobj" => {
                let source = self.pop();
                let target = self.pop();
                self.push_line(indent, &format!("{} = {};", self.deref(&target), self.deref(&source)));
            }
            "ldtoken" => self.stack.push(format!("typeof({})", short_type(&assembly.token_text(token)))),
            "ldftn" => self.stack.push(format!("&{}", assembly.method_name(token))),
            "ldvirtftn" => {
                let object = self.pop();
                self.stack.push(format!("&{}.{}", receiver(&object), member(assembly.method_name(token))));
            }
            "sizeof" => self.stack.push(format!("sizeof({})", short_type(&self.type_text(token)))),
            "mkrefany" | "refanyval" => {
                let value = self.pop();
                self.stack.push(format!("__{}({value}, {})", name.replace('.', "_"), assembly.type_name(token)));
            }
            _ => self.push_line(indent, &format!("/* {name} {} */", assembly.token_text(token))),
        }
    }

    /// A call, `newobj` or `jmp`: pops its arguments (and receiver), pushes its result or states it.
    fn call(&mut self, indent: usize, name: &str, token: u32) {
        let assembly = self.assembly;
        let sig = if name == "calli" {
            let blob = (table_of(token) == STAND_ALONE_SIG)
                .then(|| assembly.md.heaps.blob(assembly.md.tables.get(STAND_ALONE_SIG, row_of(token), 0)));
            blob.and_then(|blob| Reader::new(blob, |inner| assembly.type_name(inner)).method())
        } else {
            assembly.method_sig(token)
        }
        .unwrap_or_default();
        let target = if name == "calli" { Some(self.pop()) } else { None };
        let mut arg_list = self.pop_n(sig.params.len());
        let (shown, via) = self.call_target(token);
        // A stub taking its delegate last: the target takes the other arguments.
        let delegate_last = via.is_some() && self.deobf.takes_delegate(token);
        if delegate_last {
            arg_list.pop();
        }
        let decryptor = if delegate_last { shown } else { token };
        if let Some(text) = self.decrypted(name, decryptor, &arg_list) {
            // The call reads as the string it returns; the note says it is not a literal in the IL.
            self.stack.push(format!("{text:?} /* decrypted */"));
            return;
        }
        // A constant passed to a `bool` or enum parameter reads as one (#400).
        let arg_list: Vec<String> =
            arg_list.into_iter().enumerate().map(|(at, arg)| match sig.params.get(at) {
                Some(ty) => self.typed(ty, arg),
                None => arg,
            }).collect();
        let args = arg_list.join(", ");
        let notes: Vec<String> = via.into_iter().collect();
        let full = assembly.method_name(shown);
        let (owner, method) = full.rsplit_once("::").unwrap_or(("", &full));
        let owner_short = short_type(owner).to_owned();
        if name == "newobj" {
            self.stack.push(format!("new {owner_short}({args})"));
            return;
        }
        let this = if sig.has_this && name != "calli" { Some(self.pop()) } else { None };
        let text = match (&this, method) {
            (_, _) if name == "calli" => format!("{}({args})", target.unwrap_or_default()),
            (Some(object), ".ctor") if object == "this" => {
                let own = assembly
                    .method(self.current)
                    .and_then(|m| assembly.type_def(m.owner))
                    .map(|ty| assembly.def_name(ty));
                if own.as_deref() == Some(owner) { format!("this({args})") } else { format!("base({args})") }
            }
            // Indexers: `obj[i]` and `obj[i] = v`.
            (Some(object), "get_Item") if !sig.params.is_empty() => format!("{}[{args}]", receiver(object)),
            (Some(object), "set_Item") if arg_list.len() >= 2 => {
                let (value, index) = arg_list.split_last().unwrap_or((&arg_list[0], &[]));
                self.push_line(indent, &format!("{}[{}] = {value};", receiver(object), index.join(", ")));
                return;
            }
            // A value type built in place: `call T::.ctor(ref x, ...)`.
            (Some(object), ".ctor") => {
                let place = self.deref(object);
                self.push_line(indent, &format!("{place} = new {owner_short}({args});"));
                return;
            }
            (Some(object), _) if method.starts_with("get_") && sig.params.is_empty() => {
                format!("{}.{}", receiver(object), &method[4..])
            }
            (Some(object), _) if method.starts_with("set_") && sig.params.len() == 1 => {
                self.push_line(indent, &format!("{}.{} = {args};", receiver(object), &method[4..]));
                return;
            }
            (Some(object), _) => format!("{}.{method}({args})", receiver(object)),
            (None, _) if method.starts_with("get_") && sig.params.is_empty() => {
                format!("{owner_short}.{}", &method[4..])
            }
            // A static property of any type, the library's included: `Console.ForegroundColor = v`.
            (None, _) if method.starts_with("set_") && sig.params.len() == 1 && sig.ret == "void" => {
                self.push_line(indent, &format!("{owner_short}.{} = {args};", &method[4..]));
                return;
            }
            (None, _) => format!("{owner_short}.{method}({args})"),
        };
        let text = if notes.is_empty() { text } else { format!("{text} {}", notes.join(" ")) };
        if sig.ret == "void" || name == "jmp" {
            self.push_line(indent, &format!("{text};"));
        } else {
            self.stack.push(text);
        }
    }

    /// The value at an address: `x` for `ref x` or for a `ref` parameter or local `x`, else `*p`.
    fn deref(&self, address: &str) -> String {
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
        let array = self.pop();
        self.push_line(indent, &format!("{}[{index}] = {value};", receiver(&array)));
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
            "ceq" => Some("=="),
            "cgt" => Some(">"),
            "clt" => Some("<"),
            _ => None,
        };
        if let Some(op) = binary {
            let right = self.pop();
            let left = self.pop();
            // `x > null` (cgt.un) is how C# compiles `x != null`.
            let op = if op == ">" && right == "null" { "!=" } else { op };
            let text = format!("({left} {op} {right})");
            self.stack.push(if name.contains(".ovf") { format!("checked{text}") } else { text });
            return;
        }
        if let Some(ty) = conversion(name) {
            let value = self.pop();
            let text = format!("(({ty}){value})");
            self.stack.push(if name.starts_with("conv.ovf") { format!("checked{text}") } else { text });
            return;
        }
        match name {
            "neg" => {
                let value = self.pop();
                self.stack.push(format!("-{value}"));
            }
            "not" => {
                let value = self.pop();
                self.stack.push(format!("~{value}"));
            }
            "ldlen" => {
                let array = self.pop();
                self.stack.push(format!("{}.Length", receiver(&array)));
            }
            "localloc" => {
                let size = self.pop();
                self.stack.push(format!("stackalloc byte[{size}]"));
            }
            "ckfinite" => {}
            _ if name.starts_with("ldelem.") => {
                let index = self.pop();
                let array = self.pop();
                self.stack.push(format!("{}[{index}]", receiver(&array)));
            }
            _ if name.starts_with("stelem.") => self.store_element(indent),
            _ if name.starts_with("ldind.") => {
                let address = self.pop();
                self.stack.push(self.deref(&address));
            }
            _ if name.starts_with("stind.") => {
                let value = self.pop();
                let address = self.pop();
                self.push_line(indent, &format!("{} = {value};", self.deref(&address)));
            }
            _ => self.push_line(indent, &format!("/* {name} */")),
        }
    }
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
