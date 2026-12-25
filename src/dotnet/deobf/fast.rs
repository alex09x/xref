/*
 * XRef — the evaluator's inner loop over the steps a method was read into (#439)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! One step over integers, slots, arrays and branches: what nearly every instruction of a
//! decryption loop is. A step that finds operands it does not take (a struct to copy, a pointer
//! to move, a float, an operator that may throw) changes nothing and answers `Ran::No`: `exec`
//! then runs the instruction by its name, which is the one definition of what it does.

// Loads and stores reinterpret bytes as the IL does: the casts are the IL's.
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap)]

use super::eval::{DEPTH, Machine};
use super::fold::Const;
use super::lower::{Callee, Lowered, Step};
use super::operator::{Two, from_float};
use super::runtime::{Elem, Value};

/// A method's run: its stack, slots and the index of the next instruction.
pub struct Frame {
    pub stack: Vec<Value>,
    pub locals: Vec<Value>,
    pub args: Vec<Value>,
    pub at: usize,
}

/// What a step did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ran {
    Yes,
    /// Nothing: the instruction runs by its name.
    No,
    Return,
    /// A method it called could not be evaluated.
    Stop,
}

/// Take `count` values off `stack`. An integer owns nothing: leaving it undropped spares the inner
/// loop a call for each, which adds up to a sixth of a long run.
#[inline]
fn discard(stack: &mut Vec<Value>, count: usize) {
    for _ in 0..count {
        match stack.pop() {
            Some(value @ Value::Int(_)) => std::mem::forget(value),
            other => drop(other),
        }
    }
}

/// Store `value` in `slot`, in place where both are integers (`discard`).
#[inline]
fn put(slot: &mut Value, value: Value) {
    if let (Value::Int(old), Value::Int(new)) = (&mut *slot, &value) {
        *old = *new;
        std::mem::forget(value);
    } else {
        *slot = value;
    }
}

/// A copy of `value`; `None` for an object, which may be a struct to copy.
#[inline]
fn plain(value: &Value) -> Option<Value> {
    match value {
        Value::Int(value) => Some(Value::Int(*value)),
        Value::Object(_) => None,
        other => Some(other.clone()),
    }
}

/// The value as an index or a count, when it is a plain integer.
#[inline]
fn index(value: &Value) -> Option<usize> {
    if let Value::Int(value) = value { usize::try_from(value.wide()).ok() } else { None }
}

impl Machine<'_, '_> {
    /// Run the method in `MethodDef` row `row` with `args`: what it returns (null for a void one),
    /// or `None` where the evaluation stops.
    pub(super) fn run(&mut self, row: u32, args: Vec<Value>) -> Option<Value> {
        let analysis = self.analysis;
        let method = analysis.lower(row)?;
        // Locals start zeroed: an integer as 0, anything else as null.
        let mut frame = Frame { stack: self.buffer(), locals: self.buffer(), args, at: 0 };
        frame.locals.extend(method.locals.iter().map(|kind| kind.zero()));
        loop {
            self.steps += 1;
            if self.steps > self.budget {
                return None;
            }
            let step = *method.steps.get(frame.at)?;
            frame.at += 1;
            match self.fast(method, step, &mut frame) {
                Ran::Yes => {}
                Ran::No => self.named(row, method, &mut frame)?,
                Ran::Return => {
                    // Where a run that returned nothing useful ended (`stopped_at`).
                    let offset = analysis.code(row).get(frame.at - 1).map_or(0, |ret| ret.offset);
                    self.last = (row, offset, "ret", 0);
                    let result = frame.stack.pop().unwrap_or(Value::Null);
                    for mut used in [frame.stack, frame.locals, frame.args] {
                        used.clear();
                        self.spare.push(used);
                    }
                    return Some(result);
                }
                Ran::Stop => return None,
            }
        }
    }

    /// An empty stack or slot list, one a finished call left when there is one.
    fn buffer(&mut self) -> Vec<Value> {
        self.spare.pop().unwrap_or_default()
    }

    /// Call `callee`, a method of the assembly, with what it takes from `stack`. `Ran::No`, with
    /// nothing changed, where `exec` must look at the arguments first or the call cannot start.
    fn call_own(&mut self, callee: Callee, stack: &mut Vec<Value>) -> Ran {
        let Some(from) = stack.len().checked_sub(callee.takes) else { return Ran::No };
        // A struct of the library is called through its local's address, and only the run-time
        // pass calls an instance method.
        let instance = callee.has_this && (!self.free || matches!(stack.get(from), Some(Value::Local(_))));
        if instance || self.depth >= DEPTH || self.resolving.as_ref().is_some_and(|capture| capture.loaded.is_some()) {
            return Ran::No;
        }
        let mut args = self.buffer();
        args.extend(stack.drain(from..));
        if self.free && !callee.has_this {
            self.initialize_type(callee.owner);
        }
        let Some(result) = self.invoke(callee.token, args) else { return Ran::Stop };
        if callee.returns {
            stack.push(result);
        }
        Ran::Yes
    }

    /// Run `step` over `frame`, whose `at` is already past it.
    #[inline]
    pub(super) fn fast(&mut self, method: &Lowered, step: Step, frame: &mut Frame) -> Ran {
        let ran = match step {
            Step::Named => None,
            Step::Nop => Some(()),
            Step::Return => return Ran::Return,
            Step::Const(value) => {
                frame.stack.push(Value::Int(value));
                Some(())
            }
            Step::Null => {
                frame.stack.push(Value::Null);
                Some(())
            }
            Step::Two(operator) => two(operator, &mut frame.stack, self.free),
            Step::One(operator) => match frame.stack.last_mut() {
                Some(Value::Int(value)) => {
                    *value = operator.of(*value);
                    Some(())
                }
                Some(top @ Value::Float(_)) if operator.converts() => real(top).and_then(from_float).map(|value| {
                    *top = Value::Int(operator.of(value));
                }),
                _ => None,
            },
            Step::Real(kind) => {
                frame.stack.last_mut().and_then(|top| kind.of(top).map(|value| *top = Value::Float(value.to_bits())))
            }
            Step::Call(index) => match method.calls.get(index as usize) {
                Some(&callee) => return self.call_own(callee, &mut frame.stack),
                None => None,
            },
            Step::Native => match frame.stack.last() {
                Some(Value::Int(value)) if value.wide() >= 0 => Some(()),
                Some(Value::ElemAddr(..)) => Some(()),
                _ => None,
            },
            Step::LoadLocal(..)
            | Step::LoadArg(..)
            | Step::StoreLocal(..)
            | Step::StoreArg(..)
            | Step::Dup
            | Step::Pop => slots(step, frame),
            Step::Jump(..) | Step::JumpIf(..) | Step::JumpTwo(..) | Step::Switch(..) => branch(method, step, frame),
            Step::Length
            | Step::LoadElement
            | Step::StoreElement
            | Step::LoadIndirect(..)
            | Step::StoreIndirect(..) => self.element(step, &mut frame.stack),
        };
        if ran.is_some() { Ran::Yes } else { Ran::No }
    }

    /// A load or store of an array's element, by its index or through its address.
    #[inline]
    fn element(&mut self, step: Step, stack: &mut Vec<Value>) -> Option<()> {
        match (step, stack.as_slice()) {
            (Step::Length, [.., Value::Array(array)]) => {
                let length = i32::try_from(self.arrays.get(*array)?.items.len()).ok()?;
                *stack.last_mut()? = Value::Int(Const::I32(length));
            }
            (Step::LoadElement, [.., Value::Array(array), at]) => {
                let value = plain(self.arrays.get(*array)?.items.get(index(at)?)?)?;
                discard(stack, 1);
                put(stack.last_mut()?, value);
            }
            (Step::StoreElement, [.., Value::Array(array), at, value]) => {
                let array = self.arrays.get_mut(*array)?;
                let slot = array.items.get_mut(index(at)?)?;
                let value = match (array.kind, value) {
                    (Elem::Ref, value) => value.clone(),
                    (kind, Value::Int(value)) => Value::Int(kind.keep(*value)),
                    _ => return None,
                };
                put(slot, value);
                discard(stack, 3);
            }
            (Step::LoadIndirect(width, signed), [.., Value::ElemAddr(array, at)]) if self.free => {
                let array = self.arrays.get(*array)?;
                let value = if width == 1 || !array.kind.is_byte() {
                    plain(array.items.get(*at)?)?
                } else {
                    let mut bytes = [0_u8; 8];
                    for (byte, item) in bytes.iter_mut().zip(array.items.get(*at..*at + usize::from(width))?) {
                        *byte = item.int()?.wide() as u8;
                    }
                    let raw = u64::from_le_bytes(bytes);
                    Value::Int(match (width, signed) {
                        (2, true) => Const::I32(i32::from(raw as i16)),
                        (2, false) => Const::I32(i32::from(raw as u16)),
                        (4, _) => Const::I32(raw as i32),
                        _ => Const::I64(raw as i64),
                    })
                };
                *stack.last_mut()? = value;
            }
            (Step::StoreIndirect(width), [.., Value::ElemAddr(array, at), Value::Int(value)])
                if self.free && width > 1 =>
            {
                let array = self.arrays.get_mut(*array).filter(|array| array.kind.is_byte())?;
                let slots = array.items.get_mut(*at..*at + usize::from(width))?;
                for (slot, byte) in slots.iter_mut().zip(value.wide().to_le_bytes()) {
                    *slot = Value::Int(Const::I32(i32::from(byte)));
                }
                discard(stack, 2);
            }
            _ => return None,
        }
        Some(())
    }
}

/// The number a floating-point value holds.
#[inline]
const fn real(value: &Value) -> Option<f64> {
    if let Value::Float(bits) = value { Some(f64::from_bits(*bits)) } else { None }
}

/// An operator over the two values on top of `stack`: integers, or two nulls compared, which a run
/// with references (`free`) has.
#[inline]
fn two(operator: Two, stack: &mut Vec<Value>, free: bool) -> Option<()> {
    let result = match stack.as_slice() {
        [.., Value::Int(left), Value::Int(right)] => operator.of(*left, *right)?,
        [.., Value::Null, Value::Null] if free => match operator {
            Two::Ceq => Const::I32(1),
            Two::CgtUn | Two::CltUn => Const::I32(0),
            _ => return None,
        },
        _ => return None,
    };
    discard(stack, 1);
    put(stack.last_mut()?, Value::Int(result));
    Some(())
}

/// A step between the stack and the slots.
#[inline]
fn slots(step: Step, frame: &mut Frame) -> Option<()> {
    match step {
        Step::LoadLocal(slot) => frame.stack.push(plain(frame.locals.get(usize::from(slot))?)?),
        Step::LoadArg(slot) => frame.stack.push(frame.args.get(usize::from(slot))?.clone()),
        Step::Dup => frame.stack.push(frame.stack.last()?.clone()),
        Step::Pop => {
            frame.stack.last()?;
            discard(&mut frame.stack, 1);
        }
        Step::StoreLocal(slot) | Step::StoreArg(slot) => {
            let slots = if matches!(step, Step::StoreLocal(_)) { &mut frame.locals } else { &mut frame.args };
            let slot = slots.get_mut(usize::from(slot))?;
            put(slot, frame.stack.pop()?);
        }
        _ => return None,
    }
    Some(())
}

/// A branch: moves `frame.at` when it is taken.
#[inline]
fn branch(method: &Lowered, step: Step, frame: &mut Frame) -> Option<()> {
    match step {
        Step::Jump(target) => frame.at = target as usize,
        Step::JumpIf(wanted, target) => {
            let truth = match frame.stack.last()? {
                Value::Int(value) => value.truth(),
                Value::Null => false,
                _ => true,
            };
            discard(&mut frame.stack, 1);
            if truth == wanted {
                frame.at = target as usize;
            }
        }
        Step::JumpTwo(test, negate, target) => {
            let [.., Value::Int(left), Value::Int(right)] = frame.stack.as_slice() else { return None };
            let holds = test.of(*left, *right)?.truth();
            discard(&mut frame.stack, 2);
            if holds != negate {
                frame.at = target as usize;
            }
        }
        Step::Switch(list) => {
            let Some(Value::Int(case)) = frame.stack.last() else { return None };
            let targets = method.switches.get(list as usize)?;
            let target = usize::try_from(case.wide()).ok().and_then(|case| targets.get(case));
            if let Some(&target) = target {
                frame.at = target as usize;
            }
            discard(&mut frame.stack, 1);
        }
        _ => return None,
    }
    Some(())
}
