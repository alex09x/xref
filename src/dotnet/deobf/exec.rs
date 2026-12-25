/*
 * XRef — the instruction loop of the IL evaluator
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! One instruction run by its name over the evaluator's values: arrays, fields, calls, the type
//! instructions, and whatever a step of `fast` left alone.

use super::eval::Machine;
use super::fast::Frame;
use super::fold::{self, Const};
use super::lower::Lowered;
use super::operator::{Two, from_float};
use super::runtime::{Array, Elem, Value};
use super::walk::short_value;
use crate::dotnet::il::Operand;
use crate::dotnet::tables::{FIELD, row_of, table_of};

impl Machine<'_, '_> {
    /// Where a run that gave up stopped: `Type::Method at IL_0012: call Type::Member`, or the step
    /// budget.
    pub(super) fn stopped_at(&self) -> String {
        let budget = self.budget;
        if self.steps > budget {
            return format!("the step budget of {budget} ran out");
        }
        let (row, offset, name, token) = self.last;
        if row == 0 {
            return "before its first instruction".to_owned();
        }
        let assembly = self.analysis.assembly;
        let method = assembly.method_name(0x0600_0000 | row);
        let operand = match table_of(token) {
            0x06 | 0x0a | 0x2b => format!(" {}", assembly.method_name(token)),
            _ if token != 0 => format!(" {token:#010x}"),
            _ => String::new(),
        };
        format!("{method} at IL_{offset:04x}: {name}{operand}")
    }

    /// Run by its name the instruction before `frame.at` of the method in `MethodDef` row `row`:
    /// one that has no step of its own, or whose step did not take what is on the stack. `None`
    /// where the evaluation stops.
    #[allow(clippy::too_many_lines)] // One arm per family of IL instructions.
    #[inline(never)]
    pub(super) fn named(&mut self, row: u32, method: &Lowered, frame: &mut Frame) -> Option<()> {
        let analysis = self.analysis;
        let assembly = analysis.assembly;
        let constructor = assembly.methods.get(row.checked_sub(1)? as usize)?.name == ".cctor";
        let code = analysis.code(row);
        let Frame { stack, locals, at, .. } = frame;
        let jump = |target: u32| code.binary_search_by_key(&target, |i| i.offset).ok();
        let instruction = code.get(at.checked_sub(1)?)?;
        let name = instruction.name;
        let token = if let Operand::Token(token) = instruction.operand { token } else { 0 };
        self.last = (row, instruction.offset, name, token);
        let var = match instruction.operand {
            Operand::Var(index) => Some(usize::from(index)),
            Operand::None => short_value(name).and_then(|v| usize::try_from(v).ok()),
            _ => None,
        };
        match name {
            "conv.i" | "conv.u" | "conv.ovf.i" | "conv.ovf.u" => {
                // A native-size index: kept as the value it is when it is not negative; a
                // pointer into a pinned array (`fixed`) stays that pointer.
                let value = stack.pop()?;
                if !matches!(value, Value::ElemAddr(..)) {
                    value.index()?;
                }
                stack.push(value);
            }
            "add" | "sub"
                if self.free
                    && stack.len() >= 2
                    && stack[stack.len() - 2..].iter().any(|v| matches!(v, Value::ElemAddr(..))) =>
            {
                let right = stack.pop()?;
                let left = stack.pop()?;
                stack.push(self.pinned_arith(name, &left, &right)?);
            }
            _ if name.starts_with("conv.") && matches!(stack.last(), Some(Value::Float(_))) => {
                let Some(Value::Float(bits)) = stack.pop() else { return None };
                stack.push(Value::Int(fold::apply(name, &[from_float(f64::from_bits(bits))?])?));
            }
            // Comparisons of references: identity, and null as the smallest.
            "ceq" | "cgt.un" | "clt.un"
                if self.free && stack.len() >= 2 && stack[stack.len() - 2..].iter().any(|v| v.int().is_none()) =>
            {
                let right = stack.pop()?;
                let left = stack.pop()?;
                let holds = match name {
                    "ceq" => left == right,
                    "cgt.un" => left != right && right == Value::Null,
                    _ => left != right && left == Value::Null,
                };
                stack.push(Value::Int(Const::I32(i32::from(holds))));
            }
            _ if fold::arity(name).is_some() => {
                let count = fold::arity(name)?;
                let operands: Vec<Const> =
                    stack.split_off(stack.len().checked_sub(count)?).iter().map(Value::int).collect::<Option<_>>()?;
                stack.push(Value::Int(fold::apply(name, &operands)?));
            }
            _ if name.starts_with("ldloc") && !name.starts_with("ldloca") => {
                let value = locals.get(var?)?.clone();
                stack.push(self.by_value(value)?);
            }
            "ldstr" => {
                let text = assembly.md.heaps.user_string(row_of(token))?;
                self.allocate(text.len())?;
                stack.push(Value::Str(text));
            }
            "switch" => {
                let Operand::Targets(targets) = &instruction.operand else { return None };
                let case = stack.pop()?.int()?;
                if let Some(&target) = usize::try_from(case.wide()).ok().and_then(|case| targets.get(case)) {
                    *at = jump(target)?;
                }
            }
            "beq" | "beq.s" | "bne.un" | "bne.un.s"
                if self.free && stack.len() >= 2 && stack[stack.len() - 2..].iter().any(|v| v.int().is_none()) =>
            {
                let Operand::Target(target) = instruction.operand else { return None };
                let right = stack.pop()?;
                let left = stack.pop()?;
                if (left == right) == name.starts_with("beq") {
                    *at = jump(target)?;
                }
            }
            _ if name.starts_with('b') && matches!(instruction.operand, Operand::Target(_)) => {
                let Operand::Target(target) = instruction.operand else { return None };
                let right = stack.pop()?.int()?;
                let left = stack.pop()?.int()?;
                let (test, negate) = Two::branch(name)?;
                if test.of(left, right)?.truth() != negate {
                    *at = jump(target)?;
                }
            }
            "newarr" => {
                let count = stack.pop()?.index()?;
                self.allocate(count)?;
                let kind = Elem::of(&assembly.type_name(token));
                self.arrays.push(Array { kind, items: vec![kind.zero(); count] });
                stack.push(Value::Array(self.arrays.len() - 1));
            }
            _ if name.starts_with("ldelem") && name != "ldelema" => {
                let index = stack.pop()?.index()?;
                let Value::Array(array) = stack.pop()? else { return None };
                let value = self.arrays.get(array)?.items.get(index)?.clone();
                stack.push(self.by_value(value)?);
            }
            _ if name.starts_with("stelem") => {
                let value = stack.pop()?;
                let index = stack.pop()?.index()?;
                let Value::Array(array) = stack.pop()? else { return None };
                let array = self.arrays.get_mut(array)?;
                let value = array.kind.store(value)?;
                *array.items.get_mut(index)? = value;
            }
            "ldsfld" => {
                let token = if self.free { self.own_member(token) } else { token };
                // `Holder.Instance.Field` the key folding already read from the object a
                // static constructor built (#414): its value, without running that constructor.
                // The run-time keys count once a module initializer run computed them (never
                // computed here: this run may be that one).
                if let Some(next) = code.get(*at)
                    && next.name == "ldfld"
                    && let Operand::Token(inner) = next.operand
                    && let Some(value) = analysis
                        .fields
                        .get(&(token, inner))
                        .or_else(|| analysis.runtime.get().and_then(|runtime| runtime.fields.get(&(token, inner))))
                {
                    // The first access still runs the holder's static constructor, as the CLR
                    // does: a protector starts its runtime there (#413). If it stops, the value
                    // read before stands.
                    if self.free
                        && let Some(field) = assembly.fields.get(row_of(token).wrapping_sub(1) as usize)
                    {
                        self.initialize_type(field.owner);
                    }
                    stack.push(Value::Int(*value));
                    *at += 1;
                    return Some(());
                }
                let value = self.load_static(token)?;
                let value = if self.free { self.by_value(value)? } else { value };
                stack.push(value);
            }
            "stsfld" if constructor && analysis.home(token) == Some(row) => {
                let value = stack.pop()?;
                self.statics.insert(token, value);
            }
            "stsfld" if self.free => {
                let token = self.own_member(token);
                if let Some(owner) = (table_of(token) == FIELD)
                    .then(|| assembly.fields.get(row_of(token).wrapping_sub(1) as usize))
                    .flatten()
                {
                    self.initialize_type(owner.owner);
                }
                let value = stack.pop()?;
                if self.capture_map
                    && let Value::Dictionary(index) = value
                {
                    // The map is complete: stop before the reflection that uses it.
                    self.captured = Some(index);
                    return None;
                }
                self.statics.insert(token, value);
            }
            "ldfld" if self.free => {
                let token = self.own_member(token);
                let receiver = stack.pop()?;
                let object = self.object_at(&receiver)?;
                let value = self.field_value(object, token)?;
                stack.push(self.by_value(value)?);
            }
            "stfld" if self.free => {
                let token = self.own_member(token);
                let value = stack.pop()?;
                let receiver = stack.pop()?;
                let object = self.object_at(&receiver)?;
                if self.union_store(object, token, &value).is_none() {
                    self.objects.get_mut(object)?.1.insert(token, value);
                }
            }
            "ldloca" | "ldloca.s" if self.free => {
                let var = var?;
                // A struct local is its object: a call or store through its address changes it.
                match self.struct_named(method.types.get(var)?) {
                    Some(row) => {
                        if !matches!(locals.get(var)?, Value::Object(_)) {
                            *locals.get_mut(var)? = self.new_struct(row)?;
                        }
                        stack.push(locals.get(var)?.clone());
                    }
                    None => stack.push(Value::Local(var)),
                }
            }
            "ldflda" if self.free => {
                let token = self.own_member(token);
                let receiver = stack.pop()?;
                let object = self.object_at(&receiver)?;
                match self.struct_field(token) {
                    Some(_) => stack.push(self.field_value(object, token)?),
                    None => stack.push(Value::FieldAddr(object, token)),
                }
            }
            "ldsflda" if self.free => {
                let token = self.own_member(token);
                if let Some(row) = self.struct_field(token) {
                    let held = self.load_static(token)?;
                    let value = if let Value::Object(_) = held {
                        held
                    } else {
                        let object = self.new_struct(row)?;
                        self.statics.insert(token, object.clone());
                        object
                    };
                    stack.push(value);
                } else {
                    stack.push(Value::StaticAddr(token));
                }
            }
            "initobj" if self.free => match stack.pop()? {
                Value::Object(object) => self.clear(object)?,
                Value::Local(local) => {
                    let value = match self.struct_named(method.types.get(local)?) {
                        Some(row) => self.new_struct(row)?,
                        None => Elem::of(method.types.get(local)?).zero(),
                    };
                    *locals.get_mut(local)? = value;
                }
                address => {
                    let zero = Elem::of(&self.analysis.assembly.type_name(token)).zero();
                    self.store_at(&address, zero)?;
                }
            },
            "ldelema" if self.free => {
                let index = stack.pop()?.index()?;
                let Value::Array(array) = stack.pop()? else { return None };
                self.arrays.get(array)?.items.get(index)?;
                stack.push(Value::ElemAddr(array, index));
            }
            _ if self.through_pointer(name, stack) => self.pointer_op(name, stack)?,
            _ if self.free && (name.starts_with("ldind.") || name == "ldobj") => {
                let address = stack.pop()?;
                let value = match address {
                    Value::Local(local) => locals.get(local)?.clone(),
                    other => match self.pinned_load(&other, name) {
                        Some(value) => value,
                        None => self.deref(&other)?,
                    },
                };
                stack.push(value);
            }
            _ if self.free && (name.starts_with("stind.") || name == "stobj") => {
                let value = stack.pop()?;
                match stack.pop()? {
                    Value::Local(local) => *locals.get_mut(local)? = value,
                    other => {
                        if self.pinned_store(&other, name, &value).is_none() {
                            self.store_at(&other, value)?;
                        }
                    }
                }
            }
            "ldtoken" => stack.push(Value::Handle(token)),
            // A boxed value is the value itself; the kinds the evaluator keeps tell them apart.
            "box" if self.free => {
                let value = stack.pop()?;
                let boxed = match value {
                    Value::Int(_) | Value::Float(_) => Value::Boxed(Box::new(value), assembly.type_name(token)),
                    other => other,
                };
                stack.push(boxed);
            }
            "unbox.any" | "unbox" if self.free => {
                let value = stack.pop()?.unboxed();
                stack.push(value);
            }
            "isinst" | "castclass" if self.free => {
                let value = stack.pop()?;
                match self.instance_of(&value, token)? {
                    true => stack.push(value),
                    false if name == "isinst" || value == Value::Null => stack.push(Value::Null),
                    // A failed cast throws.
                    false => return None,
                }
            }
            "ldftn" if self.free => stack.push(Value::Method(self.own_member(self.generic_target(token)))),
            "ldvirtftn" if self.free => {
                let receiver = stack.pop()?;
                stack.push(Value::Method(self.dispatch(token, Some(&receiver))));
            }
            "ldftn" if constructor => stack.push(Value::Opaque),
            "call" | "callvirt" | "newobj" => {
                let sig = self.sig(token)?;
                let this = usize::from(sig.has_this && name != "newobj");
                let call_args = stack.split_off(stack.len().checked_sub(sig.params.len() + this)?);
                if self.name(token).ends_with("::TryGetValue")
                    && let Some((found, local, value)) = self.try_get_value(&call_args)
                {
                    *locals.get_mut(local)? = value;
                    stack.push(found);
                    return Some(());
                }
                if let [_, Value::Local(local)] = call_args.as_slice()
                    && &*self.name(token) == "System.Threading.Monitor::Enter"
                {
                    // `lock`: one thread, so the lock is taken and its `ref bool` set.
                    *locals.get_mut(*local)? = Value::Int(Const::I32(1));
                    return Some(());
                }
                let mut call_args = call_args;
                // A library struct a local holds (an enumerator, an `IntPtr`) is called through
                // its address.
                if let Some(Value::Local(local)) = call_args.first()
                    && let Some(held @ (Value::Enumerator(_) | Value::Int(_))) = locals.get(*local)
                    && sig.has_this
                {
                    call_args[0] = held.clone();
                }
                let result = match self.call(name, token, call_args, constructor) {
                    Some(result) => result,
                    None => self.pass_over(name, token, &sig.ret)?,
                };
                if sig.ret != "void" || name == "newobj" {
                    stack.push(result);
                }
            }
            _ => return None,
        }
        Some(())
    }
}
