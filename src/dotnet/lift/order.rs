/*
 * XRef — values on the IL stack that a later statement would change, kept in temporaries (#447)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The stack holds expressions, printed where they are used. IL computed each where it was
//! pushed, so a statement printed in between must not change what a waiting expression reads:
//! `ldloc.0; ldc 255; stloc.0` leaves the old value of `V_0` on the stack. Every value carries
//! what it reads, stores and calls; before a statement prints, the waiting values its order
//! matters for go into temporaries (`var t1 = V_0;`), in the order IL computed them.

use super::super::deobf::effects::{Calls, Effect, Place};
use super::{Lifter, is_simple};

/// What an expression reads, stores and calls; its calls are looked into only when a statement
/// prints while the value waits.
#[derive(Clone, Debug, Default)]
pub(super) struct Uses {
    reads: Vec<Place>,
    writes: Vec<Place>,
    /// The call instructions and their tokens; token 0 is unknown code.
    calls: Vec<(&'static str, u32)>,
}

impl Uses {
    fn merge(&mut self, other: Self) {
        self.reads.extend(other.reads);
        self.writes.extend(other.writes);
        self.calls.extend(other.calls);
    }

    const fn is_empty(&self) -> bool {
        self.reads.is_empty() && self.writes.is_empty() && self.calls.is_empty()
    }
}

/// What gives a value its type, looked up when the value meets a constant.
#[derive(Clone, Copy, Debug)]
pub(super) enum Source {
    Arg(usize),
    Local(usize),
    Field(u32),
    /// What the method of this token returns.
    Call(u32),
}

/// An expression on the stack.
#[derive(Clone, Debug, Default)]
pub(super) struct Value {
    pub text: String,
    uses: Uses,
    /// For an address: the places it points into, from the variable or object inwards.
    pub place: Vec<Place>,
    /// The same number on the copies a `dup` made, 0 for none.
    pub twin: usize,
    /// Where its type stands.
    pub source: Option<Source>,
    /// It is a number in floating point, whatever `source` says.
    pub real: bool,
    /// For a comparison: its opposite, which the text alone does not tell when a side can be a NaN.
    pub opposite: Option<String>,
    /// For `x - n` with `x` of a known type: `x`, its type and `n`, as a `switch` on `x` reads it.
    pub minus: Option<Box<(String, Source, i64)>>,
    /// For a `new` expression, the token of the constructor, 0 for an array's.
    made: Option<u32>,
    /// The number of the temporary holding a new object.
    fresh: Option<usize>,
}

impl From<String> for Value {
    fn from(text: String) -> Self {
        Self { text, ..Self::default() }
    }
}

impl AsRef<str> for Value {
    fn as_ref(&self) -> &str {
        &self.text
    }
}

impl Value {
    /// The address `ref text` in `place`, computed already.
    pub fn address(text: &str, place: Vec<Place>) -> Self {
        Self { text: format!("ref {text}"), place, ..Self::default() }
    }

    /// Whether computing it runs code.
    pub const fn calls(&self) -> bool {
        !self.uses.calls.is_empty()
    }
}

impl Lifter<'_> {
    /// Push an expression made of the values this instruction popped.
    pub(super) fn push(&mut self, text: String) {
        let uses = std::mem::take(&mut self.uses);
        self.stack.push(Value { text, uses, ..Value::default() });
    }

    /// Push an expression whose type `source` gives.
    pub(super) fn push_from(&mut self, text: String, source: Source) {
        self.push(text);
        if let Some(value) = self.stack.last_mut() {
            value.source = Some(source);
        }
    }

    /// Push an expression that is a number in floating point when `real` holds.
    pub(super) fn push_number(&mut self, text: String, real: bool) {
        self.push(text);
        if let Some(value) = self.stack.last_mut() {
            value.real = real;
        }
    }

    /// Push the comparison `(holds, fails)`.
    pub(super) fn push_test(&mut self, (holds, fails): (String, String)) {
        self.push(holds);
        if let Some(value) = self.stack.last_mut() {
            value.opposite = Some(fails);
        }
    }

    /// Push a literal, whatever was popped to find it.
    pub(super) fn push_literal(&mut self, text: String) {
        self.uses = Uses::default();
        self.stack.push(text.into());
    }

    /// Push the address `ref text` of something in `place`.
    pub(super) fn push_ref(&mut self, text: &str, place: Vec<Place>) {
        let uses = std::mem::take(&mut self.uses);
        self.stack.push(Value { uses, ..Value::address(text, place) });
    }

    /// Push two copies of `value`, computed once.
    pub(super) fn push_twins(&mut self, mut value: Value) {
        self.twins += 1;
        value.twin = self.twins;
        self.uses = Uses::default();
        self.stack.push(value.clone());
        self.stack.push(value);
    }

    /// Push a `new` expression of the constructor `token`, or of an array (0).
    pub(super) fn push_new(&mut self, text: String, token: u32) {
        self.push(text);
        if let Some(value) = self.stack.last_mut() {
            value.made = Some(token);
        }
    }

    pub(super) fn pop_value(&mut self) -> Value {
        let value = self.pop_object();
        // From here on the new object may be known elsewhere.
        if let Some(temp) = value.fresh {
            self.reads(&[Place::Fresh(temp)]);
            self.shared.insert(temp);
        }
        value
    }

    /// Pop the object or the array the current instruction reads or stores a member of.
    pub(super) fn pop_object(&mut self) -> Value {
        let Some(value) = self.stack.pop() else { return "stack_underflow".to_owned().into() };
        self.uses.merge(value.uses.clone());
        value
    }

    /// The current instruction reads `place` in `object`.
    pub(super) fn reads_in(&mut self, object: &Value, place: Place) {
        self.reads(&object.place);
        self.uses.reads.push(place);
        self.uses.reads.extend(object.fresh.map(Place::Fresh));
    }

    /// The current instruction stores to `place` in `object`: only there when the object is new.
    pub(super) fn writes_in(&mut self, object: &Value, place: Place) {
        self.writes(&object.place);
        self.uses.writes.push(self.own(object).map_or(place, Place::Fresh));
    }

    /// The temporary of a new object no other code knows yet.
    pub(super) fn own(&self, object: &Value) -> Option<usize> {
        object.fresh.filter(|temp| !self.shared.contains(temp))
    }

    /// The current instruction calls the method `token` on `object`.
    pub(super) fn calls_on(&mut self, name: &'static str, token: u32, object: &Value) {
        if let Some(temp) = self.own(object)
            && let Some(effect) = self.deobf.effect_outside(name, token)
        {
            self.uses.reads.extend(effect.reads);
            self.uses.writes.extend(effect.writes);
            self.uses.reads.push(Place::Fresh(temp));
            self.uses.writes.push(Place::Fresh(temp));
            if effect.leaks {
                self.shared.insert(temp);
            }
        } else {
            self.uses.reads.extend(object.fresh.map(Place::Fresh));
            // Code nothing is known about may keep the object.
            self.shared.extend(object.fresh);
            self.calls(name, token);
        }
    }

    /// The temporary made last as a value, holding what `value` computed.
    pub(super) fn kept(&self, value: &Value) -> Value {
        let temp = format!("t{}", self.temps);
        if value.text.starts_with("ref ") {
            return Value::address(&temp, value.place.clone());
        }
        // Its constructor may have handed the object to other code.
        let private = |token: u32| {
            let effect = self.deobf.call_effect("newobj", token);
            token == 0 || !(effect.leaks || effect.calls == Calls::Own)
        };
        let fresh = value.made.filter(|&token| private(token)).map(|_| self.temps).or(value.fresh);
        // A temporary that holds a truth value is one itself.
        let opposite = value.opposite.as_ref().map(|_| format!("!{temp}"));
        Value { fresh, source: value.source, real: value.real, opposite, ..Value::from(temp) }
    }

    pub(super) fn pop(&mut self) -> String {
        self.pop_value().text
    }

    pub(super) fn pop_values(&mut self, count: usize) -> Vec<Value> {
        let mut values: Vec<Value> = (0..count).map(|_| self.pop_value()).collect();
        values.reverse();
        values
    }

    pub(super) fn pop_n(&mut self, count: usize) -> Vec<String> {
        self.pop_values(count).into_iter().map(|value| value.text).collect()
    }

    /// The current instruction reads `places`.
    pub(super) fn reads(&mut self, places: &[Place]) {
        self.uses.reads.extend(places);
    }

    /// The current instruction stores to `places`.
    pub(super) fn writes(&mut self, places: &[Place]) {
        self.uses.writes.extend(places);
    }

    /// The current instruction calls the method `token` (0: unknown code).
    pub(super) fn calls(&mut self, name: &'static str, token: u32) {
        self.uses.calls.push((name, token));
    }

    /// Store `value` to the argument or local `place`, printed as `target`.
    pub(super) fn store(&mut self, indent: usize, place: Place, target: &str, value: &str, twin: usize) {
        self.writes(&[place]);
        // `x = this.Next` with a copy of the value still on the stack: the copy reads `x`.
        let copied = twin != 0 && self.waiting().iter().any(|&slot| self.stack[slot].twin == twin);
        if copied {
            for copy in self.stack.iter_mut().filter(|copy| copy.twin == twin) {
                *copy =
                    Value { text: target.to_owned(), twin, source: copy.source, real: copy.real, ..Value::default() };
            }
        }
        self.push_line(indent, &format!("{target} = {value};"));
        if copied {
            for copy in self.stack.iter_mut().filter(|copy| copy.twin == twin) {
                copy.uses.reads.push(place);
            }
        }
    }

    /// The effect of `uses`, its calls looked into.
    fn effect(&self, uses: &Uses) -> Effect {
        let mut effect = Effect {
            reads: uses.reads.iter().copied().collect(),
            writes: uses.writes.iter().copied().collect(),
            ..Effect::default()
        };
        for &(name, token) in &uses.calls {
            effect.merge(&self.deobf.call_effect(name, token));
        }
        effect
    }

    /// The stack slots whose value must be computed before what the current instruction prints,
    /// from the top down.
    fn waiting(&self) -> Vec<usize> {
        if self.uses.is_empty() || self.stack.iter().all(|value| value.uses.is_empty()) {
            return Vec::new();
        }
        let mut later = self.effect(&self.uses);
        let mut slots = Vec::new();
        for (slot, value) in self.stack.iter().enumerate().rev().filter(|(_, value)| !value.uses.is_empty()) {
            let effect = self.effect(&value.uses);
            if self.deobf.ordered(&effect, &later) {
                later.merge(&effect);
                slots.push(slot);
            }
        }
        slots
    }

    /// Before the current instruction prints: the values it would change go into temporaries.
    pub(super) fn settle(&mut self, indent: usize) {
        for slot in self.waiting().into_iter().rev() {
            self.keep(indent, slot);
        }
    }

    /// Before the edge out of a block assigns the values on the stack in order: a plain value that
    /// may stay as it is goes into a temporary when a value above it changes what it reads.
    pub(super) fn settle_stack(&mut self, indent: usize) {
        let mut later = Effect::default();
        let mut slots = Vec::new();
        for (slot, value) in self.stack.iter().enumerate().rev().filter(|(_, value)| !value.uses.is_empty()) {
            let effect = self.effect(&value.uses);
            if is_simple(&value.text) && self.deobf.ordered(&effect, &later) {
                slots.push(slot);
            }
            later.merge(&effect);
        }
        for slot in slots.into_iter().rev() {
            self.keep(indent, slot);
        }
    }

    /// Put the value in `slot` into a temporary; its copies read the same one.
    fn keep(&mut self, indent: usize, slot: usize) {
        let value = self.stack[slot].clone();
        let temp = self.temp();
        if let Some(ty) = self.type_of(&value.text).map(str::to_owned) {
            self.temp_types.insert(temp.clone(), ty);
        }
        let pad = "    ".repeat(indent);
        let by_ref = if value.text.starts_with("ref ") { "ref " } else { "" };
        self.out.push(format!("{pad}{by_ref}var {temp} = {};", value.text));
        let kept = self.kept(&value);
        // Whether every value so far only reads: a second load of the same place gives the same.
        let mut quiet = true;
        for other in &mut self.stack[slot..] {
            quiet &= !other.calls() && other.uses.writes.is_empty();
            if (value.twin != 0 && other.twin == value.twin) || (quiet && other.text == value.text) {
                *other = kept.clone();
            }
        }
        self.stack[slot] = kept;
    }
}
