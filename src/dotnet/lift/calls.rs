/*
 * XRef — calls in pseudo-C#: methods, constructors, property accessors, indexers (#343)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Calls read as C# calls (`obj.Method(a, b)`, `Type.Method(a)`, `new Type(a)`), with property
//! accessors as properties and `get_Item` and `set_Item` as indexers.

use super::super::signature::Reader;
use super::super::tables::{METHOD_DEF, STAND_ALONE_SIG, row_of, table_of};
use super::Lifter;
use super::idioms::is_temp;
use super::ops::{receiver, short_type};
use super::order::Source;

impl Lifter<'_> {
    /// A call, `newobj` or `jmp`: pops its arguments (and receiver), pushes its result or states it.
    pub(super) fn call(&mut self, indent: usize, name: &'static str, token: u32) {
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
        let args = self.pop_values(sig.params.len());
        // An address passed on: the call may read and store there.
        for arg in &args {
            self.reads(&arg.place);
            self.writes(&arg.place);
        }
        let mut arg_list: Vec<String> = args.into_iter().map(|arg| arg.text).collect();
        let (shown, via) = self.call_target(token);
        // A stub taking its delegate last: the target takes the other arguments.
        let delegate_last = via.is_some() && self.deobf.takes_delegate(token);
        if delegate_last {
            arg_list.pop();
        }
        let decryptor = if delegate_last { shown } else { token };
        if let Some(text) = self.decrypted(name, decryptor, &arg_list) {
            // The call reads as the string it returns; the note says it is not a literal in the IL.
            self.push_literal(format!("{text:?} /* decrypted */"));
            return;
        }
        // A constant passed to a `bool` or enum parameter reads as one, with a generic instance's
        // type arguments put in (#400).
        let types = if name == "calli" { None } else { assembly.instance_params(token) };
        let types = types.as_ref().unwrap_or(&sig.params);
        let arg_list: Vec<String> = arg_list
            .into_iter()
            .enumerate()
            .map(|(at, arg)| match types.get(at) {
                Some(ty) => self.typed(ty, arg),
                None => arg,
            })
            .collect();
        let args = arg_list.join(", ");
        let mut note = via.map_or_else(String::new, |via| format!(" {via}"));
        let full = assembly.method_name(shown);
        let (owner, method) = full.rsplit_once("::").unwrap_or(("", &full));
        let owner_short = short_type(owner).to_owned();
        if name == "newobj" {
            self.calls(name, shown);
            self.push_new(format!("new {owner_short}({args})"), shown);
            return;
        }
        let this = if sig.has_this && name != "calli" {
            let base = name == "call" && method != ".ctor" && self.calls_base(shown, owner, method);
            let object = self.receiver_of(name, shown);
            if base && self.skips_a_base(owner, method) {
                note = format!("{note} /* {owner_short}::{method} */");
            }
            Some(if base { "base".to_owned() } else { object })
        } else {
            self.calls(name, shown);
            None
        };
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
                self.push_line(indent, &format!("{}[{}] = {value}{note};", receiver(object), index.join(", ")));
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
                self.push_line(indent, &format!("{}.{} = {args}{note};", receiver(object), &method[4..]));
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
        let text = format!("{text}{note}");
        if sig.ret == "void" || name == "jmp" {
            self.push_line(indent, &format!("{text};"));
        } else {
            self.push_from(text, Source::Call(shown));
        }
    }

    /// Whether a `call` of `owner::method` on the top of the stack reads as `base.method` (#502):
    /// the receiver is `this`, also through a temporary, the method is one of another type, and
    /// this type declares one of the same name, which the call skips and a `callvirt` would run.
    fn calls_base(&self, token: u32, owner: &str, method: &str) -> bool {
        let assembly = self.assembly;
        let Some(current) = assembly.method(self.current) else { return false };
        let Some(ty) = assembly.type_def(current.owner) else { return false };
        // A generic type may print its own name in another form than its methods name it.
        if table_of(token) == METHOD_DEF && assembly.method(token).is_some_and(|m| m.owner == current.owner) {
            return false;
        }
        // In a static method argument 0 is a parameter.
        let has_this = current.flags & 0x10 == 0;
        let on_this = self.stack.last().is_some_and(|object| {
            matches!(object.text.as_str(), "this" | "*this")
                || matches!(object.source, Some(Source::Arg(0)))
                || (is_temp(&object.text) && self.only_this(&object.text))
        });
        has_this
            && on_this
            && assembly.def_name(ty) != owner
            && ty.methods.clone().filter_map(|row| assembly.methods.get(row as usize - 1)).any(|m| m.name == method)
    }

    /// Whether a type between this one and `owner` has a `method` of its own, which `base.method` names
    /// in C#. The IL can call past it.
    fn skips_a_base(&self, owner: &str, method: &str) -> bool {
        let assembly = self.assembly;
        let of_type = |token: u32| super::super::slots::own_type(assembly, token);
        let mut ty = assembly.method(self.current).and_then(|m| assembly.type_def(m.owner)).map_or(0, |ty| ty.extends);
        for _ in 0..super::super::slots::MOST {
            let Some(base) = of_type(ty) else { return false };
            if assembly.type_name(ty) == owner || assembly.def_name(base) == owner {
                return false;
            }
            if base.methods.clone().filter_map(|row| assembly.methods.get(row as usize - 1)).any(|m| m.name == method) {
                return true;
            }
            ty = base.extends;
        }
        false
    }

    /// Whether every edge into a join stored `this` in the temporary `temp`, as when a `?:` in an
    /// argument stands behind the receiver.
    fn only_this(&self, temp: &str) -> bool {
        self.entry.iter().any(|(offset, slots)| {
            slots.iter().position(|slot| slot.text == temp).is_some_and(|slot| {
                let handed = self.seen.get(offset).and_then(|seen| seen.get(slot));
                handed.is_some_and(|values| !values.is_empty() && values.keys().all(|text| text == "this"))
            })
        })
    }

    /// The object the method `token` is called on. A method of a structure in a variable may change
    /// the structure; one of a plain value only reads it.
    fn receiver_of(&mut self, name: &'static str, token: u32) -> String {
        let object = self.pop_object();
        self.calls_on(name, token, &object);
        self.reads(&object.place);
        let plain = object.text.strip_prefix("ref ").and_then(|name| self.type_of(name)).is_some_and(|ty| {
            super::conditions::INTEGERS.contains(&ty)
                || matches!(ty, "bool" | "float" | "double" | "decimal" | "string" | "object")
        });
        if !plain && !object.place.is_empty() && !self.deobf.only_reads(name, token) {
            self.writes(&object.place);
        }
        object.text
    }
}
