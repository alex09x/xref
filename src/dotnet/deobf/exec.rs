/*
 * XRef — the instruction loop of the IL evaluator
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! One method's instructions run over the evaluator's values: the stack, locals and
//! arguments, branches, arrays, fields, calls and the type instructions.

use super::eval::Machine;
use super::fold::{self, Const};
use super::runtime::{Array, Elem, Value};
use super::walk::{ldc, short_value};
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

    #[allow(clippy::too_many_lines)] // One arm per family of IL instructions.
    pub(super) fn run(&mut self, row: u32, mut args: Vec<Value>) -> Option<Value> {
        let analysis = self.analysis;
        let assembly = analysis.assembly;
        let method = assembly.methods.get(row.checked_sub(1)? as usize)?;
        let constructor = method.name == ".cctor";
        let code = analysis.code(row);
        // Locals start zeroed: an integer as 0, anything else as null.
        let local_types = self.local_types(row)?;
        let mut locals: Vec<Value> = local_types.iter().map(|ty| Elem::of(ty).zero()).collect();
        let mut stack: Vec<Value> = Vec::new();
        let mut at = 0_usize;
        let jump = |target: u32| code.binary_search_by_key(&target, |i| i.offset).ok();
        loop {
            self.steps += 1;
            if self.steps > self.budget {
                return None;
            }
            let instruction = code.get(at)?;
            at += 1;
            let name = instruction.name;
            if let Some(value) = ldc(instruction) {
                stack.push(Value::Int(value));
                continue;
            }
            let token = if let Operand::Token(token) = instruction.operand { token } else { 0 };
            self.last = (row, instruction.offset, name, token);
            let var = match instruction.operand {
                Operand::Var(index) => Some(usize::from(index)),
                Operand::None => short_value(name).and_then(|v| usize::try_from(v).ok()),
                _ => None,
            };
            match name {
                "nop" => {}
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
                // An integer through a double and back is an obfuscator's no-op the run keeps exact.
                "conv.r.un" | "conv.r8" | "conv.r4" => {
                    let value = to_float(name, &stack.pop()?)?;
                    stack.push(Value::Float(value.to_bits()));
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
                    let operands: Vec<Const> = stack
                        .split_off(stack.len().checked_sub(count)?)
                        .iter()
                        .map(Value::int)
                        .collect::<Option<_>>()?;
                    stack.push(Value::Int(fold::apply(name, &operands)?));
                }
                _ if name.starts_with("ldarg") && !name.starts_with("ldarga") => stack.push(args.get(var?)?.clone()),
                "starg" | "starg.s" => *args.get_mut(var?)? = stack.pop()?,
                _ if name.starts_with("ldloc") && !name.starts_with("ldloca") => {
                    let value = locals.get(var?)?.clone();
                    stack.push(self.by_value(value)?);
                }
                _ if name.starts_with("stloc") => *locals.get_mut(var?)? = stack.pop()?,
                "ldnull" => stack.push(Value::Null),
                "ldstr" => {
                    let text = assembly.md.heaps.user_string(row_of(token))?;
                    self.allocate(text.len())?;
                    stack.push(Value::Str(text));
                }
                "dup" => stack.push(stack.last()?.clone()),
                "pop" => {
                    stack.pop()?;
                }
                "ret" => return Some(stack.pop().unwrap_or(Value::Null)),
                "br" | "br.s" | "leave" | "leave.s" => {
                    let Operand::Target(target) = instruction.operand else { return None };
                    at = jump(target)?;
                }
                "brtrue" | "brtrue.s" | "brfalse" | "brfalse.s" => {
                    let Operand::Target(target) = instruction.operand else { return None };
                    let truth = match stack.pop()? {
                        Value::Int(value) => value.truth(),
                        Value::Null => false,
                        _ => true,
                    };
                    if truth == name.starts_with("brtrue") {
                        at = jump(target)?;
                    }
                }
                "switch" => {
                    let Operand::Targets(targets) = &instruction.operand else { return None };
                    let case = stack.pop()?.int()?;
                    if let Some(&target) = usize::try_from(case.wide()).ok().and_then(|case| targets.get(case)) {
                        at = jump(target)?;
                    }
                }
                "beq" | "beq.s" | "bne.un" | "bne.un.s"
                    if self.free && stack.len() >= 2 && stack[stack.len() - 2..].iter().any(|v| v.int().is_none()) =>
                {
                    let Operand::Target(target) = instruction.operand else { return None };
                    let right = stack.pop()?;
                    let left = stack.pop()?;
                    if (left == right) == name.starts_with("beq") {
                        at = jump(target)?;
                    }
                }
                _ if name.starts_with('b') && matches!(instruction.operand, Operand::Target(_)) => {
                    let Operand::Target(target) = instruction.operand else { return None };
                    let right = stack.pop()?.int()?;
                    let left = stack.pop()?.int()?;
                    if compare(name, left, right)? {
                        at = jump(target)?;
                    }
                }
                "newarr" => {
                    let count = stack.pop()?.index()?;
                    self.allocate(count)?;
                    let kind = Elem::of(&assembly.type_name(token));
                    self.arrays.push(Array { kind, items: vec![kind.zero(); count] });
                    stack.push(Value::Array(self.arrays.len() - 1));
                }
                "ldlen" => {
                    let Value::Array(index) = stack.pop()? else { return None };
                    let length = i32::try_from(self.arrays.get(index)?.items.len()).ok()?;
                    stack.push(Value::Int(Const::I32(length)));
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
                    if let Some(next) = code.get(at)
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
                        at += 1;
                        continue;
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
                    match self.struct_named(local_types.get(var)?) {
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
                        let value = match self.struct_named(local_types.get(local)?) {
                            Some(row) => self.new_struct(row)?,
                            None => Elem::of(local_types.get(local)?).zero(),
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
                _ if self.through_pointer(name, &stack) => self.pointer_op(name, &mut stack)?,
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
                        continue;
                    }
                    if let [_, Value::Local(local)] = call_args.as_slice()
                        && &*self.name(token) == "System.Threading.Monitor::Enter"
                    {
                        // `lock`: one thread, so the lock is taken and its `ref bool` set.
                        *locals.get_mut(*local)? = Value::Int(Const::I32(1));
                        continue;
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
        }
    }
}

/// `conv.r.un` (the integer read unsigned), `conv.r8` or `conv.r4` of `value`.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)] // As the IL converts.
fn to_float(name: &str, value: &Value) -> Option<f64> {
    let wide = match *value {
        Value::Int(value) if name == "conv.r.un" => value.unsigned() as f64,
        Value::Int(value) => value.wide() as f64,
        Value::Float(bits) => f64::from_bits(bits),
        _ => return None,
    };
    Some(if name == "conv.r4" { f64::from(wide as f32) } else { wide })
}

/// The integer part of `value` as a 64-bit constant for an integer `conv.*` to narrow; `None`
/// when it has none or does not fit, where the IL's result is unspecified.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)] // Range checked.
fn from_float(value: f64) -> Option<Const> {
    let whole = value.trunc();
    if !whole.is_finite() || whole < -(2_f64.powi(63)) || whole >= 2_f64.powi(64) {
        return None;
    }
    Some(Const::I64(if whole < 0.0 { whole as i64 } else { (whole as u64).cast_signed() }))
}

/// Whether the two-operand branch `name` jumps for `left` and `right`.
fn compare(name: &str, left: Const, right: Const) -> Option<bool> {
    let plain = name.strip_suffix(".s").unwrap_or(name);
    let (test, negate) = match plain {
        "beq" => ("ceq", false),
        "bne.un" => ("ceq", true),
        "bgt" => ("cgt", false),
        "bgt.un" => ("cgt.un", false),
        "blt" => ("clt", false),
        "blt.un" => ("clt.un", false),
        "bge" => ("clt", true),
        "bge.un" => ("clt.un", true),
        "ble" => ("cgt", true),
        "ble.un" => ("cgt.un", true),
        _ => return None,
    };
    Some(fold::apply(test, &[left, right])?.truth() != negate)
}

#[cfg(test)]
mod tests {
    use super::{Const, Value, fold, from_float, to_float};

    #[test]
    fn an_integer_through_a_double_and_back_keeps_its_value() {
        // `conv.r.un; conv.r8; conv.u4` of 0xffffffff, as an obfuscator's decryption loop writes it.
        let wide = to_float("conv.r.un", &Value::Int(Const::I32(-1)))
            .and_then(|value| to_float("conv.r8", &Value::Float(value.to_bits())));
        assert_eq!(wide, Some(4_294_967_295.0));
        let back = wide.and_then(from_float).and_then(|value| fold::apply("conv.u4", &[value]));
        assert_eq!(back, Some(Const::I32(-1)));
        // Read signed, -1 is -1.0; a fraction truncates; a value with no integer part stops.
        assert_eq!(to_float("conv.r8", &Value::Int(Const::I32(-1))), Some(-1.0));
        assert_eq!(from_float(2.75), Some(Const::I64(2)));
        assert_eq!(from_float(f64::NAN), None);
    }
}
