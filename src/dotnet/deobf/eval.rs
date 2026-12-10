/*
 * XRef — a small IL evaluator for string decryptors, inside xref and under a budget (#371)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The evaluator runs a static method on constant arguments the way the CLR would, for the
//! instructions a decryptor uses: integer arithmetic, locals, arguments, branches, arrays, static
//! fields a static constructor sets and calls to other static methods of the assembly. It stops
//! (and the call stays as it is) at anything else, after a million steps, or once its arrays and
//! strings pass four million elements. Starting with v0.13.1 it also runs a run-time initializer
//! that builds a delegate map: objects of the assembly's own types with instance fields and
//! methods, static fields that start zeroed, and the streams, readers and dictionaries of
//! `objects`, until the initializer stores its dictionary into a static field.

use std::collections::{HashMap, HashSet};

use super::Analysis;
use super::fold::{self, Const};
use super::objects::Stream;
use super::runtime::{Array, Elem, Value};
use super::walk::{ldc, short_value};
use crate::dotnet::il::Operand;
use crate::dotnet::tables::{FIELD, row_of, table_of};

/// The most instructions one evaluation runs.
const STEPS: u64 = 1_000_000;
/// The most instructions the run of a run-time initializer takes: it decrypts a resource that maps
/// every delegate field of the assembly, once per assembly.
const INITIALIZER_STEPS: u64 = 400_000_000;
/// The most array elements and string characters one evaluation makes.
const ALLOCATION: usize = 4 << 20;
/// The deepest call nesting.
const DEPTH: usize = 32;

pub struct Machine<'a, 'b> {
    pub(super) analysis: &'b Analysis<'a>,
    steps: u64,
    allocated: usize,
    depth: usize,
    pub(super) arrays: Vec<Array>,
    statics: HashMap<u32, Value>,
    /// The static constructors already run.
    ran: HashSet<u32>,
    /// The instance fields of the objects of the assembly's own types.
    objects: Vec<HashMap<u32, Value>>,
    pub(super) streams: Vec<Stream>,
    pub(super) dictionaries: Vec<Vec<(i32, i32)>>,
    /// Whether this runs a run-time initializer: it makes objects of the assembly's types, calls
    /// their instance methods, and reads and stores any static field, which starts zeroed.
    free: bool,
    /// The dictionary the initializer stored into a static field, where the run stopped.
    captured: Option<usize>,
}

impl<'a, 'b> Machine<'a, 'b> {
    pub fn new(analysis: &'b Analysis<'a>) -> Self {
        Self {
            analysis,
            steps: 0,
            allocated: 0,
            depth: 0,
            arrays: Vec::new(),
            statics: HashMap::new(),
            ran: HashSet::new(),
            objects: Vec::new(),
            streams: Vec::new(),
            dictionaries: Vec::new(),
            free: false,
            captured: None,
        }
    }

    /// Run the initializer `token` with the type handle `handle` until it stores a
    /// `Dictionary<int, int>` into a static field; that dictionary's entries.
    pub fn initializer_map(mut self, token: u32, handle: u32) -> Option<Vec<(i32, i32)>> {
        self.free = true;
        // The run never returns normally: it stops at the store or at what it does not model.
        let _ = self.invoke(token, vec![Value::Handle(handle)]);
        self.dictionaries.get(self.captured?).cloned()
    }

    /// The value a field of `token` starts with: zero or null by its type.
    fn zero(&self, token: u32) -> Option<Value> {
        if table_of(token) != FIELD {
            return None;
        }
        let assembly = self.analysis.assembly;
        let field = assembly.fields.get(row_of(token).checked_sub(1)? as usize)?;
        Some(Elem::of(&assembly.field_type(field)).zero())
    }

    /// The string the static method `token` returns for `args`.
    pub fn decrypt(mut self, token: u32, args: &[Const]) -> Option<String> {
        match self.invoke(token, args.iter().map(|&value| Value::Int(value)).collect())? {
            Value::Str(text) => Some(text),
            _ => None,
        }
    }

    /// Count `count` new elements against the allocation budget.
    pub(super) fn allocate(&mut self, count: usize) -> Option<()> {
        self.allocated = self.allocated.checked_add(count).filter(|&total| total <= ALLOCATION)?;
        Some(())
    }

    /// Run the method `token` of this assembly; `None` when the evaluation stops.
    fn invoke(&mut self, token: u32, args: Vec<Value>) -> Option<Value> {
        if self.depth >= DEPTH {
            return None;
        }
        self.depth += 1;
        let result = self.run(row_of(token), args);
        self.depth -= 1;
        result
    }

    /// The value of static field `field`: a known constant, or what its static constructor stores.
    fn load_static(&mut self, field: u32) -> Option<Value> {
        if let Some(value) = self.analysis.constants.get(&field) {
            return Some(Value::Int(*value));
        }
        if let Some(value) = self.statics.get(&field) {
            return Some(value.clone());
        }
        if let Some(home) = self.analysis.home(field) {
            if self.ran.insert(home) {
                // A static constructor that stops part-way still leaves the fields it stored.
                let _ = self.invoke((0x06 << 24) | home, Vec::new());
            }
            if let Some(value) = self.statics.get(&field) {
                return Some(value.clone());
            }
        }
        if self.free { self.zero(field) } else { None }
    }

    /// A call, `callvirt` or `newobj` of `token` with `args` (the receiver first): a library
    /// call, a method of the assembly, or `None` where the evaluation stops.
    fn call(&mut self, name: &str, token: u32, args: Vec<Value>, constructor: bool) -> Option<Value> {
        let assembly = self.analysis.assembly;
        let sig = assembly.method_sig(token)?;
        if let Some(result) = self.library(&assembly.method_name(token), &args) {
            return Some(result);
        }
        let own = assembly.method(token).filter(|method| method.body.is_some());
        if self.free && name == "newobj" && own.is_some() {
            self.allocate(1)?;
            self.objects.push(HashMap::new());
            let object = Value::Object(self.objects.len() - 1);
            let mut with_this = vec![object.clone()];
            with_this.extend(args);
            self.invoke(token, with_this)?;
            return Some(object);
        }
        if constructor && name == "newobj" {
            // An object a static constructor makes that no decryptor reads.
            return Some(Value::Opaque);
        }
        if self.free && sig.has_this && name != "newobj" && own.is_some() {
            return self.invoke(token, args);
        }
        if !sig.has_this && name == "call" && own.is_some_and(|m| m.name != ".cctor") {
            return self.invoke(token, args);
        }
        None
    }

    #[allow(clippy::too_many_lines)] // One arm per family of IL instructions.
    fn run(&mut self, row: u32, mut args: Vec<Value>) -> Option<Value> {
        let analysis = self.analysis;
        let assembly = analysis.assembly;
        let method = assembly.methods.get(row.checked_sub(1)? as usize)?;
        let constructor = method.name == ".cctor";
        let code = analysis.code(row);
        // Locals start zeroed: an integer as 0, anything else as null.
        let mut locals: Vec<Value> = assembly.locals(method).iter().map(|ty| Elem::of(ty).zero()).collect();
        let mut stack: Vec<Value> = Vec::new();
        let mut at = 0_usize;
        let jump = |target: u32| code.binary_search_by_key(&target, |i| i.offset).ok();
        loop {
            self.steps += 1;
            if self.steps > if self.free { INITIALIZER_STEPS } else { STEPS } {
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
            let var = match instruction.operand {
                Operand::Var(index) => Some(usize::from(index)),
                Operand::None => short_value(name).and_then(|v| usize::try_from(v).ok()),
                _ => None,
            };
            match name {
                "nop" => {}
                "conv.i" | "conv.u" | "conv.ovf.i" | "conv.ovf.u" => {
                    // A native-size index: kept as the value it is when it is not negative.
                    let value = stack.pop()?;
                    value.index()?;
                    stack.push(value);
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
                _ if name.starts_with("ldloc") && !name.starts_with("ldloca") => stack.push(locals.get(var?)?.clone()),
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
                _ if name.starts_with('b') => {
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
                    stack.push(self.arrays.get(array)?.items.get(index)?.clone());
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
                    let value = self.load_static(token)?;
                    stack.push(value);
                }
                "stsfld" if constructor && analysis.home(token) == Some(row) => {
                    let value = stack.pop()?;
                    self.statics.insert(token, value);
                }
                "stsfld" if self.free => {
                    let value = stack.pop()?;
                    if let Value::Dictionary(index) = value {
                        // The map is complete: stop before the reflection that uses it.
                        self.captured = Some(index);
                        return None;
                    }
                    self.statics.insert(token, value);
                }
                "ldfld" if self.free => {
                    let Value::Object(object) = stack.pop()? else { return None };
                    let value = match self.objects.get(object)?.get(&token) {
                        Some(value) => value.clone(),
                        None => self.zero(token)?,
                    };
                    stack.push(value);
                }
                "stfld" if self.free => {
                    let value = stack.pop()?;
                    let Value::Object(object) = stack.pop()? else { return None };
                    self.objects.get_mut(object)?.insert(token, value);
                }
                "ldloca" | "ldloca.s" if self.free => stack.push(Value::Local(var?)),
                "ldtoken" => stack.push(Value::Handle(token)),
                "ldftn" if constructor => stack.push(Value::Opaque),
                "call" | "callvirt" | "newobj" => {
                    let sig = assembly.method_sig(token)?;
                    let this = usize::from(sig.has_this && name != "newobj");
                    let call_args = stack.split_off(stack.len().checked_sub(sig.params.len() + this)?);
                    if assembly.method_name(token).ends_with("::TryGetValue")
                        && let Some((found, local, value)) = self.try_get_value(&call_args)
                    {
                        *locals.get_mut(local)? = value;
                        stack.push(found);
                        continue;
                    }
                    let result = self.call(name, token, call_args, constructor)?;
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
