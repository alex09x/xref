/*
 * XRef — the generic collections and reflection an obfuscator's virtual machine uses, modelled
 * inside the IL evaluator
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! An obfuscator that virtualizes code ships an interpreter of its own bytecode in the assembly.
//! That interpreter keeps its instructions in `List<T>`, finds the original method, fields and
//! types by token through reflection, and calls them back. The evaluator models those library
//! types over its own values, so it can run the interpreter without running the assembly.

use super::eval::Machine;
use super::fold::Const;
use super::runtime::Value;

/// The method part of `List<T>::Method` for any `T`.
fn list_member(name: &str) -> Option<&str> {
    let (owner, method) = name.rsplit_once("::")?;
    owner.starts_with("System.Collections.Generic.List<").then_some(method)
}

/// The owners of the primitive types' methods, as the evaluator names them.
pub const PRIMITIVE_OWNERS: [&str; 12] =
    ["bool", "char", "sbyte", "byte", "short", "ushort", "int", "uint", "long", "ulong", "double", "float"];

/// `CompareTo`, `Equals` and `GetHashCode` of a primitive integer.
fn primitive_call(name: &str, args: &[Value]) -> Option<Value> {
    let (owner, method) = name.split_once("::")?;
    if !PRIMITIVE_OWNERS.contains(&owner) {
        return None;
    }
    let unsigned = matches!(owner, "byte" | "ushort" | "uint" | "ulong" | "char" | "bool");
    let number = |value: &Value| -> Option<i128> {
        let value = value.int()?;
        Some(if unsigned { i128::from(value.unsigned()) } else { i128::from(value.wide()) })
    };
    Some(match (method, args) {
        ("CompareTo", [left, right]) => Value::Int(Const::I32(match number(left)?.cmp(&number(right)?) {
            std::cmp::Ordering::Less => -1,
            std::cmp::Ordering::Equal => 0,
            std::cmp::Ordering::Greater => 1,
        })),
        ("Equals", [left, right]) => Value::Int(Const::I32(i32::from(number(left)? == number(right)?))),
        ("GetHashCode", [value]) if owner == "int" => value.clone(),
        _ => return None,
    })
}

impl Machine<'_, '_> {
    /// A call on the library types above; `None` for one it does not model.
    pub(super) fn clr_call(&mut self, name: &str, args: &[Value]) -> Option<Value> {
        if let Some(Value::Enumerator(index)) = args.first() {
            return self.enumerator_call(name.rsplit_once("::")?.1, *index);
        }
        if let Some(method) = list_member(name) {
            return self.list_call(method, args);
        }
        if let Some(result) = primitive_call(name, args) {
            return Some(result);
        }
        if let Some(result) = self.bcl_call(name, args) {
            return Some(result);
        }
        self.reflection_call(name, args)
    }

    fn enumerator_call(&mut self, member: &str, index: usize) -> Option<Value> {
        let (source, position) = self.enumerators.get(index)?.clone();
        let length = match &source {
            Value::List(list) => self.lists.get(*list)?.len(),
            Value::Array(array) => self.arrays.get(*array)?.items.len(),
            _ => return None,
        };
        Some(match member {
            "MoveNext" => {
                let next = position + 1;
                self.enumerators.get_mut(index)?.1 = next;
                Value::Int(Const::I32(i32::from(usize::try_from(next).ok()? < length)))
            }
            "get_Current" => {
                let at = usize::try_from(position).ok()?;
                match &source {
                    Value::List(list) => self.lists.get(*list)?.get(at)?.clone(),
                    Value::Array(array) => self.arrays.get(*array)?.items.get(at)?.clone(),
                    _ => return None,
                }
            }
            "Dispose" => Value::Null,
            "Reset" => {
                self.enumerators.get_mut(index)?.1 = -1;
                Value::Null
            }
            _ => return None,
        })
    }

    fn list_call(&mut self, method: &str, args: &[Value]) -> Option<Value> {
        if method == ".ctor" {
            return match args {
                [] | [Value::Int(_)] => {
                    self.allocate(1)?;
                    self.lists.push(Vec::new());
                    Some(Value::List(self.lists.len() - 1))
                }
                _ => None,
            };
        }
        let [Value::List(index), rest @ ..] = args else { return None };
        let index = *index;
        Some(match (method, rest) {
            ("Add", [value]) => {
                self.allocate(1)?;
                self.lists.get_mut(index)?.push(value.clone());
                Value::Null
            }
            ("AddRange", [Value::Array(source)]) => {
                let items = self.arrays.get(*source)?.items.clone();
                self.allocate(items.len())?;
                self.lists.get_mut(index)?.extend(items);
                Value::Null
            }
            ("AddRange", [Value::List(source)]) => {
                let items = self.lists.get(*source)?.clone();
                self.allocate(items.len())?;
                self.lists.get_mut(index)?.extend(items);
                Value::Null
            }
            ("get_Count", []) => Value::Int(Const::I32(i32::try_from(self.lists.get(index)?.len()).ok()?)),
            ("get_Item", [at]) => self.lists.get(index)?.get(at.index()?)?.clone(),
            ("set_Item", [at, value]) => {
                *self.lists.get_mut(index)?.get_mut(at.index()?)? = value.clone();
                Value::Null
            }
            ("Clear", []) => {
                self.lists.get_mut(index)?.clear();
                Value::Null
            }
            ("Contains", [value]) => Value::Int(Const::I32(i32::from(self.lists.get(index)?.contains(value)))),
            ("IndexOf", [value]) => {
                let found = self.lists.get(index)?.iter().position(|item| item == value);
                Value::Int(Const::I32(found.map_or(Some(-1), |at| i32::try_from(at).ok())?))
            }
            ("Sort", [comparison @ (Value::Delegate(..) | Value::Method(_))]) => {
                // An insertion sort: stable, and every comparison runs the delegate.
                let comparison = comparison.clone();
                let mut items = self.lists.get(index)?.clone();
                for end in 1..items.len() {
                    let mut at = end;
                    while at > 0 {
                        let order = self.call_delegate(&comparison, vec![items[at - 1].clone(), items[at].clone()])?;
                        if order.int()?.wide() <= 0 {
                            break;
                        }
                        items.swap(at - 1, at);
                        at -= 1;
                    }
                }
                *self.lists.get_mut(index)? = items;
                Value::Null
            }
            ("GetEnumerator", []) => {
                self.allocate(1)?;
                self.enumerators.push((Value::List(index), -1));
                Value::Enumerator(self.enumerators.len() - 1)
            }
            ("ToArray", []) => {
                let items = self.lists.get(index)?.clone();
                self.allocate(items.len())?;
                self.arrays.push(super::runtime::Array { kind: super::runtime::Elem::Ref, items });
                Value::Array(self.arrays.len() - 1)
            }
            ("RemoveAt", [at]) => {
                let list = self.lists.get_mut(index)?;
                let at = at.index()?;
                if at >= list.len() {
                    return None;
                }
                list.remove(at);
                Value::Null
            }
            _ => return None,
        })
    }
}
