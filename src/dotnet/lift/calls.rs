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
use super::super::tables::{STAND_ALONE_SIG, row_of, table_of};
use super::Lifter;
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
        let notes: Vec<String> = via.into_iter().collect();
        let full = assembly.method_name(shown);
        let (owner, method) = full.rsplit_once("::").unwrap_or(("", &full));
        let owner_short = short_type(owner).to_owned();
        if name == "newobj" {
            self.calls(name, shown);
            self.push_new(format!("new {owner_short}({args})"), shown);
            return;
        }
        let this = if sig.has_this && name != "calli" {
            Some(self.receiver_of(name, shown))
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
            self.push_from(text, Source::Call(shown));
        }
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
