/*
 * XRef — fields of Free Pascal objects through chains and temporaries in pseudo-C (#276)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! An expression whose value is known reads its fields by name. A value is an object of a class
//! (`arg_0` in a method, a class-typed field, the result of `x as TClass`) or the address of a
//! record (a typed-pointer field such as `^TOrder`, or `&arg_0->Content` for a record held in
//! place). A temporary takes the value of the assignment that reaches each line (`super::flow`), or
//! of all its assignments when they agree. `*(f64 *)(arg_0->Market + 0x10)` becomes
//! `arg_0->Market->Price`, `(arg_0 + 0x28)` becomes `&arg_0->Content`, and a read through that
//! address `ptr_1->Found`.

use std::collections::{BTreeMap, HashMap};

use super::access::{address, chain_len, deref, is_word};
use super::flow;
use super::record_paths::{record_address, record_path};
use super::{Classes, Field, Member};

/// The most rounds of naming and typing temporaries.
const ROUNDS: usize = 8;

/// What an expression holds: an object of the class at a VMT, or the address of the record whose
/// RTTI is at an address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    Object(u64),
    Record(u64),
}

/// Where a chain leads: a value, or a record held in place (reached with `.`).
#[derive(Clone, Copy)]
enum At {
    Value(Value),
    Inline(u64),
    /// A dynamic array of objects of the class at a VMT.
    Array(u64),
}

/// The values of expressions in one function.
struct Types<'a> {
    classes: &'a Classes,
    /// Temporaries every assignment of which gives the same value, and `arg_0` in a method.
    vars: HashMap<String, Value>,
    /// What the reader states variables and members to hold (`super::stated`): it wins over what
    /// the listing gives.
    stated: &'a HashMap<String, Value>,
    fields: HashMap<u64, BTreeMap<u64, Member<'a>>>,
    /// The class of the object each function named returns, by VMT.
    results: &'a HashMap<String, u64>,
}

impl<'a> Types<'a> {
    fn fields(&mut self, class: u64) -> &BTreeMap<u64, Member<'a>> {
        let classes = self.classes;
        self.fields.entry(class).or_insert_with(|| classes.fields(class))
    }

    /// What a field of a record holds.
    fn field_at(&self, field: &Field) -> Option<At> {
        let classes = self.classes;
        match field.type_info {
            Some(type_info) if classes.record(type_info).is_some() => Some(At::Inline(type_info)),
            _ if field.class.is_some() => field.class.map(|class| At::Value(Value::Object(class))),
            type_info => {
                type_info.and_then(|type_info| classes.pointee(type_info)).map(|r| At::Value(Value::Record(r)))
            }
        }
    }

    /// Where `chain` (`var`, `var->A->B`, `var->A.B`) leads, its temporary's value taken from
    /// `local` (the assignment reaching this line) or `vars`.
    fn place(&mut self, chain: &str, local: &dyn Fn(&str) -> Option<Value>) -> Option<At> {
        let classes = self.classes;
        let word = |text: &str| text.bytes().take_while(|&b| is_word(b)).count();
        // The longest part of the chain the reader stated a class for, else its variable.
        let stated = self
            .stated
            .iter()
            .filter_map(|(part, &value)| Some((chain.strip_prefix(part.as_str())?, value)))
            .filter(|(rest, _)| !rest.bytes().next().is_some_and(is_word))
            .min_by_key(|(rest, _)| rest.len());
        let (value, mut rest) = if let Some((rest, value)) = stated {
            (value, rest)
        } else {
            let (var, rest) = chain.split_at(word(chain));
            (local(var).or_else(|| self.vars.get(var).copied())?, rest)
        };
        let mut at = At::Value(value);
        while !rest.is_empty() {
            // `[index]` takes an element of a dynamic array of objects.
            if let Some(after) = rest.strip_prefix('[') {
                let At::Array(class) = at else { return None };
                rest = after.split_once(']')?.1;
                at = At::Value(Value::Object(class));
                continue;
            }
            let (arrow, after) = match rest.strip_prefix("->") {
                Some(after) => (true, after),
                None => (false, rest.strip_prefix('.')?),
            };
            let (name, next) = after.split_at(word(after));
            rest = next;
            at = match (at, arrow) {
                (At::Value(Value::Object(class)), true) => {
                    let member = self.fields(class).values().find(|member| member.name == name).copied()?;
                    if let Some(elements) = member.elements {
                        at = At::Array(elements);
                        continue;
                    }
                    match (member.record, member.class, member.points_to) {
                        (Some(record), _, _) => At::Inline(record),
                        (None, Some(class), _) => At::Value(Value::Object(class)),
                        (None, None, Some(record)) => At::Value(Value::Record(record)),
                        _ => return None,
                    }
                }
                (At::Value(Value::Record(record)), true) | (At::Inline(record), false) => {
                    let field = classes.record(record)?.fields.iter().find(|field| field.name == name)?;
                    self.field_at(field)?
                }
                _ => return None,
            };
        }
        Some(at)
    }

    /// The value `expression` gives: a chain, the address of a record held in place (`&chain`), or
    /// `x as TClass`.
    fn value_of(&mut self, expression: &str, local: &dyn Fn(&str) -> Option<Value>) -> Option<Value> {
        if let Some(chain) = expression.strip_prefix('&').filter(|chain| chain_len(chain) == chain.len()) {
            return match self.place(chain, local)? {
                At::Inline(record) => Some(Value::Record(record)),
                At::Value(_) | At::Array(_) => None,
            };
        }
        if chain_len(expression) == expression.len() {
            return match self.place(expression, local)? {
                At::Value(value) => Some(value),
                At::Inline(_) | At::Array(_) => None,
            };
        }
        as_cast(expression, self.classes)
            .or_else(|| super::results::call_result(expression, self.results))
            .map(Value::Object)
    }

    /// What `offset` read through a base holding `value` names: a field, through records held in
    /// place (`Content.Price`), and `f_<offset>` in a record past what its RTTI names.
    fn name_in(&mut self, value: Value, offset: u64) -> Option<String> {
        let classes = self.classes;
        match value {
            Value::Object(class) => {
                let (&start, &member) = self.fields(class).range(..=offset).next_back()?;
                match member.record.and_then(|record| classes.record(record)) {
                    Some(record) => {
                        Some(format!("{}.{}", member.name, record_path(classes, record, offset - start, 0)?))
                    }
                    None => (start == offset).then(|| member.name.to_owned()),
                }
            }
            Value::Record(record) => record_path(classes, classes.record(record)?, offset, 0),
        }
    }

    /// The field starting `offset` past a base holding `value`, outermost first (a record held in
    /// place rather than its first field), and the address's value when that field is a record.
    fn address_in(&mut self, value: Value, offset: u64) -> Option<(String, Option<Value>)> {
        let classes = self.classes;
        match value {
            Value::Object(class) => {
                let (&start, &member) = self.fields(class).range(..=offset).next_back()?;
                if start == offset {
                    return Some((member.name.to_owned(), member.record.map(Value::Record)));
                }
                let record = classes.record(member.record?)?;
                let (path, value) = record_address(classes, record, offset - start, 0)?;
                Some((format!("{}.{path}", member.name), value))
            }
            Value::Record(record) => record_address(classes, classes.record(record)?, offset, 0),
        }
    }
}

/// `text` with the fields of `arg_0`, an object of the class at `vmt` in a method, and of
/// everything reached from it, cast with `as` or pointed to by a typed pointer, named.
#[cfg(test)]
pub fn name_fields(text: &str, classes: &Classes, vmt: Option<u64>) -> String {
    name_typed(text, classes, vmt, &HashMap::new(), &HashMap::new(), &|_, _| None)
}

/// The fields of `text` named as `name_fields` names them; the result of a call to a function
/// `results` names is an object of its class too, and the temporary declared with it its type.
/// `stated` holds what the reader says variables hold. A call through a VMT slot ends with what
/// `slot_note` says of the slot's offset and the class of the object, when that is known.
pub fn name_typed(
    text: &str,
    classes: &Classes,
    vmt: Option<u64>,
    results: &HashMap<String, u64>,
    stated: &HashMap<String, Value>,
    slot_note: &dyn Fn(u64, Option<u64>) -> Option<String>,
) -> String {
    let vars = vmt.map(|vmt| ("arg_0".to_owned(), Value::Object(vmt))).into_iter().collect();
    let mut types = Types { classes, vars, stated, fields: HashMap::new(), results };
    let mut text = text.to_owned();
    for _ in 0..ROUNDS {
        // Each pass names the innermost access of a nested one: repeat until nothing changes.
        for _ in 0..ROUNDS * 4 {
            let Some(next) = flow_pass(&text, &mut types, &name_line) else { break };
            text = next;
        }
        let found = typed_vars(&text, &mut types);
        if found.iter().all(|(var, value)| types.vars.get(var) == Some(value)) {
            break;
        }
        types.vars.extend(found);
    }
    let noted = flow_pass(&text, &mut types, &|line, types, local| {
        let (object, offset) = super::c_names::slot_call(line)?;
        let class = match types.place(object, local) {
            Some(At::Value(Value::Object(class))) => Some(class),
            _ => None,
        };
        Some(format!("{line} /* {} */", slot_note(offset, class)?))
    });
    let text = noted.unwrap_or(text);
    super::results::declare(&text, |value| super::results::call_result(value, results), classes)
}

/// The value of a temporary at a line.
type Local<'l> = dyn Fn(&str) -> Option<Value> + 'l;
/// What a pass makes of a line; none leaves it as it is.
type Edit<'e> = dyn Fn(&str, &mut Types<'_>, &Local<'_>) -> Option<String> + 'e;

/// `line` with its fields and the elements of its arrays named.
fn name_line(line: &str, types: &mut Types<'_>, local: &Local<'_>) -> Option<String> {
    let text = rewrite_line(line, types, local);
    let text = first_fields(text.as_deref().unwrap_or(line), types, local).or(text);
    let indexed = super::results::index_elements(text.as_deref().unwrap_or(line), |chain| {
        matches!(types.place(chain, local), Some(At::Array(_)))
    });
    indexed.or(text)
}

/// One pass of `edit` over the lines, each temporary taking the value of the assignment that
/// reaches the line; none when nothing changes.
fn flow_pass(text: &str, types: &mut Types<'_>, edit: &Edit<'_>) -> Option<String> {
    let lines = flow::lines(text);
    let loops = flow::loops(&lines);
    let assigned = flow::assigned(&lines);
    let mut values = flow::Values::new();
    let mut out = Vec::with_capacity(lines.len());
    let mut changed = false;
    for (index, line) in lines.iter().enumerate() {
        values.enter(line, index);
        let local = |var: &str| {
            values
                .get(var)
                .filter(|&(_, def)| flow::reaches(&loops, &assigned, var, def, index))
                .map(|(value, _)| value)
        };
        let text = edit(line.text, types, &local);
        changed |= text.is_some();
        let text = text.unwrap_or_else(|| line.text.to_owned());
        let assigned_here = flow::assignment(line.text).map(|(var, value)| {
            let assignment = flow::assignment(&text).map_or(value, |(_, value)| value);
            (var, types.value_of(assignment, &local))
        });
        if let Some((var, value)) = assigned_here {
            values.assign(var, value, line.indent, index);
        }
        out.push(text);
    }
    changed.then(|| out.join("\n"))
}

/// `line` with every `*(T *)(BASE + OFF)` read and every `BASE + OFF` address whose BASE's value
/// names OFF written by name; none when nothing changes.
fn rewrite_line(line: &str, types: &mut Types<'_>, local: &dyn Fn(&str) -> Option<Value>) -> Option<String> {
    let mut out = String::with_capacity(line.len());
    let mut copied = 0;
    let mut changed = false;
    let mut from = 0;
    while let Some(found) = line[from..].find(" + ") {
        let plus = from + found;
        from = plus + 3;
        // A read: `*(T *)(BASE + OFF)`, BASE starting after the cast's `)(`.
        let read = line[..plus].rfind("*(").filter(|&start| start >= copied).and_then(|start| {
            let (base, offset, end) = deref(&line[start..])?;
            (start + end > plus).then_some((start, base, offset, end))
        });
        if let Some((start, base, offset, end)) = read {
            let Some(At::Value(value)) = types.place(base, local) else { continue };
            let Some(name) = types.name_in(value, offset) else { continue };
            out.push_str(&line[copied..start]);
            out.push_str(base);
            out.push_str("->");
            out.push_str(&name);
            copied = start + end;
            from = copied;
            changed = true;
            continue;
        }
        // An address: `(BASE + OFF)`, or `BASE + OFF` as an argument or an assigned value.
        let Some((start, end, base, offset)) = address(line, plus).filter(|&(start, ..)| start >= copied) else {
            continue;
        };
        let Some(At::Value(value)) = types.place(base, local) else { continue };
        let Some((name, _)) = types.address_in(value, offset).filter(|(name, _)| !name.contains("f_")) else {
            continue;
        };
        out.push_str(&line[copied..start]);
        out.push('&');
        out.push_str(base);
        out.push_str("->");
        out.push_str(&name);
        copied = end;
        from = copied;
        changed = true;
    }
    out.push_str(&line[copied..]);
    changed.then_some(out)
}

/// `line` with every `*(T *)(BASE)` read whose BASE holds the address of a record as its first
/// field; none when nothing changes. At the start of an object stands its VMT.
fn first_fields(line: &str, types: &mut Types<'_>, local: &Local<'_>) -> Option<String> {
    let mut out = String::with_capacity(line.len());
    let mut copied = 0;
    for (start, _) in line.match_indices("*(") {
        let Some(at) = line[start..].find(" *)(").map(|at| start + at + 4) else { break };
        let base = &line[at..at + chain_len(&line[at..])];
        let cast = &line[start + 2..at - 4];
        let end = at + base.len();
        if start < copied || base.is_empty() || !cast.bytes().all(is_word) || !line[end..].starts_with(')') {
            continue;
        }
        let Some(At::Value(value @ Value::Record(_))) = types.place(base, local) else { continue };
        let Some(name) = types.name_in(value, 0).filter(|name| name != "f_0" && !name.ends_with(".f_0")) else {
            continue;
        };
        out.push_str(&line[copied..start]);
        out.push_str(base);
        out.push_str("->");
        out.push_str(&name);
        copied = end + 1;
    }
    (copied > 0).then(|| out + &line[copied..])
}

/// `fpc_do_as(VMT, x)` (Free Pascal) or `System.@AsClass(x, VMT)` (Delphi), the code of
/// `x as TClass`: an object of the class at VMT.
fn as_cast(value: &str, classes: &Classes) -> Option<u64> {
    let (callee, args) = value.strip_suffix(')')?.split_once('(')?;
    let callee = callee.trim_start_matches('$');
    let class_arg = if callee.eq_ignore_ascii_case("fpc_do_as") {
        0
    } else if callee.ends_with("@AsClass") {
        1
    } else {
        return None;
    };
    let text = args.split(',').nth(class_arg)?.trim();
    // Delphi loads the class reference from its VMT's self pointer: `*(u64 *)(VMT - 0xc8)`.
    let through_self = (class_arg == 1)
        .then(|| text.strip_prefix("*(u64 *)"))
        .flatten()
        .and_then(super::c_names::parse_offset)
        .and_then(|at| at.checked_add(super::delphi::SELF_PTR));
    let class = super::c_names::parse_offset(text)
        .and_then(|vmt| classes.at(vmt))
        .or_else(|| through_self.and_then(|vmt| classes.at(vmt)))?;
    Some(class.vmt)
}

/// The temporaries every assignment of which gives one value.
fn typed_vars(text: &str, types: &mut Types<'_>) -> HashMap<String, Value> {
    let mut seen: HashMap<String, Option<Value>> = HashMap::new();
    let none = |_: &str| None;
    for line in text.lines() {
        let Some((var, value)) = flow::assignment(line) else { continue };
        if var == "arg_0" {
            continue;
        }
        let value = types.value_of(value, &none);
        let entry = seen.entry(var.to_owned()).or_insert(value);
        if *entry != value {
            *entry = None;
        }
    }
    seen.into_iter().filter_map(|(var, value)| Some((var, value?))).collect()
}
