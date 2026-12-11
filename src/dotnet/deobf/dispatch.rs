/*
 * XRef — calls the evaluator routes: reflection, delegates, virtual dispatch and type tests
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! How a call reaches its method: `MethodBase.Invoke` and `ConstructorInfo.Invoke`, delegates
//! closed over a target or open, `callvirt` on an object of the assembly's own types, and the
//! `isinst` and `castclass` tests over the evaluator's values.

use super::eval::Machine;
use super::runtime::Value;
use crate::dotnet::tables::{TYPE_DEF, row_of, table_of};

impl Machine<'_, '_> {
    /// `MethodBase.Invoke(target, args)` (or `ConstructorInfo.Invoke(args)` when `target` is
    /// `None`): the method `method` called the way the CLR's reflection calls it.
    pub(super) fn invoke_reflected(&mut self, method: u32, target: Option<Value>, args: &Value) -> Option<Value> {
        let args = match args {
            // Reflection unboxes the arguments for the parameters they fill.
            Value::Array(index) => self.arrays.get(*index)?.items.iter().cloned().map(Value::unboxed).collect(),
            Value::Null => Vec::new(),
            _ => return None,
        };
        let has_this = self.analysis.assembly.method_sig(method)?.has_this;
        let constructor = self.analysis.assembly.method_name(method).ends_with("::.ctor");
        let result = match target {
            None if constructor => self.call("newobj", method, args, false)?,
            Some(target) if has_this => {
                let mut with_this = vec![target];
                with_this.extend(args);
                self.call("callvirt", method, with_this, false)?
            }
            _ => self.call("call", method, args, false)?,
        };
        // `Invoke` returns an `object`: a number comes back boxed as the method's return type.
        let ret = self.analysis.assembly.method_sig(method)?.ret;
        Some(match result {
            Value::Int(_) | Value::Float(_) if !constructor && ret != "void" => Value::Boxed(Box::new(result), ret),
            other => other,
        })
    }

    /// Call the delegate `delegate` with `args`: its method, on its target when it has one.
    pub(super) fn call_delegate(&mut self, delegate: &Value, args: Vec<Value>) -> Option<Value> {
        let (target, method) = match delegate {
            Value::Method(method) => (Value::Null, *method),
            Value::Delegate(target, method) => ((**target).clone(), *method),
            _ => return None,
        };
        let has_this = self.analysis.assembly.method_sig(method)?.has_this;
        let mut with_this = Vec::with_capacity(args.len() + 1);
        // A delegate closed over a target passes it as `this`; an open one (no target) takes
        // `this` as its first argument.
        if has_this && target != Value::Null {
            with_this.push(target);
        }
        with_this.extend(args);
        self.call(if has_this { "callvirt" } else { "call" }, method, with_this, false)
    }

    /// The method a `callvirt` of `token` on `receiver` runs: for an object of the assembly's own
    /// types, the method of the same name and signature in its type or the nearest base that has
    /// a body; any other call as it is.
    pub(super) fn dispatch(&mut self, token: u32, receiver: Option<&Value>) -> u32 {
        let assembly = self.analysis.assembly;
        let Some(Value::Object(object)) = receiver else { return token };
        let Some(&(mut ty, _)) = self.objects.get(*object) else { return token };
        if let Some(&found) = self.dispatched.get(&(token, ty)) {
            return found;
        }
        let start = ty;
        let Some((_, name)) = assembly.method_name(token).rsplit_once("::").map(|(o, n)| (o.to_owned(), n.to_owned()))
        else {
            return token;
        };
        let sig = assembly.method_sig(token);
        for _ in 0..64 {
            let Some(def) = assembly.type_def(ty) else { break };
            let found = def.methods.clone().find_map(|row| {
                let method = assembly.methods.get(row.checked_sub(1)? as usize)?;
                (method.name == name && method.body.is_some() && assembly.method_sig(method.token) == sig)
                    .then_some(method.token)
            });
            if let Some(found) = found {
                self.dispatched.insert((token, start), found);
                return found;
            }
            if table_of(def.extends) != TYPE_DEF {
                break;
            }
            ty = row_of(def.extends);
        }
        token
    }

    /// Whether the type named `name` is a delegate type: one of the assembly's, or a library one.
    pub(super) fn delegate_type(&self, name: &str) -> bool {
        let assembly = self.analysis.assembly;
        ["System.Func<", "System.Action", "System.Comparison<", "System.Predicate<", "System.Converter<"]
            .iter()
            .any(|p| name.starts_with(p))
            || assembly.types.iter().any(|ty| {
                assembly.def_name(ty) == name
                    && ty.extends != 0
                    && assembly.type_name(ty.extends) == "System.MulticastDelegate"
            })
    }

    /// Whether `value` is an instance of the type `token` names (`isinst`, `castclass`); `None`
    /// where the evaluator cannot tell.
    #[allow(clippy::too_many_lines)] // One arm per kind of value.
    pub(super) fn instance_of(&mut self, value: &Value, token: u32) -> Option<bool> {
        let assembly = self.analysis.assembly;
        let target = assembly.type_name(token);
        if target == "object" {
            return Some(true);
        }
        Some(match value {
            Value::Null => false,
            Value::Str(_) => target == "string",
            Value::Int(_) => matches!(
                target.as_str(),
                "int" | "uint" | "long" | "ulong" | "short" | "ushort" | "byte" | "sbyte" | "bool" | "char"
            ),
            Value::Float(_) => matches!(target.as_str(), "double" | "float"),
            Value::Method(method) => {
                let constructor =
                    assembly.method_name(*method).rsplit("::").next().is_some_and(|m| m == ".ctor" || m == ".cctor");
                match target.as_str() {
                    "System.Reflection.MethodBase" | "System.Reflection.MemberInfo" => true,
                    "System.Reflection.MethodInfo" => !constructor,
                    "System.Reflection.ConstructorInfo" => constructor,
                    _ => false,
                }
            }
            Value::Field(_) => {
                matches!(target.as_str(), "System.Reflection.FieldInfo" | "System.Reflection.MemberInfo")
            }
            Value::Type(_) | Value::Named(_) => {
                matches!(target.as_str(), "System.Type" | "System.Reflection.TypeInfo" | "System.Reflection.MemberInfo")
            }
            Value::Object(object) => {
                let start = self.objects.get(*object)?.0;
                if let Some(&known) = self.instances.get(&(start, token)) {
                    return Some(known);
                }
                let mut ty = start;
                for _ in 0..64 {
                    let def = assembly.type_def(ty)?;
                    if (u32::try_from(TYPE_DEF).ok()? << 24 | ty) == token || assembly.def_name(def) == target {
                        self.instances.insert((start, token), true);
                        return Some(true);
                    }
                    if table_of(def.extends) != TYPE_DEF {
                        let found = assembly.type_name(def.extends) == target;
                        self.instances.insert((start, token), found);
                        return Some(found);
                    }
                    ty = row_of(def.extends);
                }
                false
            }
            Value::Array(_) => target.ends_with("[]") || target == "System.Array",
            Value::Stream(_) => {
                matches!(target.as_str(), "System.IO.Stream" | "System.IO.MemoryStream" | "System.IO.FileStream")
            }
            Value::Reader(_) => target == "System.IO.BinaryReader",
            Value::Assembly | Value::Loaded(_) => {
                matches!(target.as_str(), "System.Reflection.Assembly" | "System.Reflection.RuntimeAssembly")
            }
            Value::Library(_) => {
                matches!(
                    target.as_str(),
                    "System.Reflection.MethodInfo" | "System.Reflection.MethodBase" | "System.Reflection.MemberInfo"
                )
            }
            Value::List(_) => {
                target.starts_with("System.Collections.Generic.List<")
                    || target.starts_with("System.Collections.Generic.IList<")
            }
            Value::Dictionary(_) => target.starts_with("System.Collections.Generic.Dictionary<"),
            Value::Crypto(index) => {
                let ty = self.crypto_type(*index)?;
                ty == target
                    || matches!(
                        (ty, target.as_str()),
                        (_, "System.IDisposable")
                            | ("System.Security.Cryptography.CryptoStream", "System.IO.Stream")
                            | (
                                "System.Security.Cryptography.AesCryptoServiceProvider",
                                "System.Security.Cryptography.SymmetricAlgorithm"
                                    | "System.Security.Cryptography.Aes"
                                    | "System.Security.Cryptography.ICryptoTransform"
                            )
                            | (
                                "System.Security.Cryptography.SHA1CryptoServiceProvider",
                                "System.Security.Cryptography.HashAlgorithm" | "System.Security.Cryptography.SHA1"
                            )
                            | (
                                "System.Security.Cryptography.RSACryptoServiceProvider",
                                "System.Security.Cryptography.RSA" | "System.Security.Cryptography.AsymmetricAlgorithm"
                            )
                    )
            }
            Value::Delegate(..) | Value::Native(_) => {
                matches!(target.as_str(), "System.Delegate" | "System.MulticastDelegate") || self.delegate_type(&target)
            }
            Value::Boxed(_, ty) => {
                *ty == target || matches!(target.as_str(), "System.ValueType" | "System.Enum" | "System.IConvertible")
            }
            // A library value is never an instance of one of the assembly's own classes.
            _ if assembly.types.iter().any(|ty| assembly.def_name(ty) == target) => false,
            _ => return None,
        })
    }
}
