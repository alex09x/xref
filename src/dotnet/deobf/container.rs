/*
 * XRef — manifest resources served from a container assembly through AppDomain.ResourceResolve,
 * modelled inside the IL evaluator (#412)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A protector may keep the resources an `AssemblyResolve` handler asks for in a container: an
//! assembly with no code, encrypted and Brotli-compressed into one large resource of the main
//! assembly. An object made at start-up registers a handler on `AppDomain.ResourceResolve`; when
//! `GetManifestResourceStream` on the running assembly misses, the CLR calls it with the resource's
//! name, and it decrypts and decompresses the container (`BrotliStream`), loads it with
//! `Assembly.Load(byte[])` and returns it; the CLR then reads the resource from that assembly.
//! Before a resolver run the evaluator makes one object of the type whose instance constructor
//! registers the handler (`register_resource_handler`); on a miss it calls the handler under the
//! same budget and keeps the assembly it loads (`serve`), so the next miss reads it again without
//! decrypting it.

use std::collections::HashMap;
use std::io::Read;

use super::eval::Machine;
use super::objects::{manifest_names, resource_in};
use super::runtime::{Array, Elem, Value};
use crate::dotnet::assembly::Assembly;
use crate::dotnet::il::Operand;

/// The most instructions a `ResourceResolve` handler may take to decrypt and decompress its
/// container: some billions, a few minutes at worst, once per run.
const CONTAINER_STEPS: u64 = 6_000_000_000;
/// The elements that handler may allocate: a container of tens of megabytes and its copies.
const CONTAINER_ALLOCATION: usize = 512 << 20;

/// An assembly a `ResourceResolve` handler loaded: its manifest resources, by name and in order.
pub struct Container {
    pub names: Vec<String>,
    pub resources: HashMap<String, Vec<u8>>,
}

impl Container {
    /// The container in the assembly bytes `data`, if they are one.
    fn open(data: &[u8]) -> Option<Self> {
        let assembly = Assembly::parse(data)?;
        let names = manifest_names(&assembly);
        let resources =
            names.iter().filter_map(|name| Some((name.clone(), resource_in(data, &assembly, name)?))).collect();
        Some(Self { names, resources })
    }
}

/// `data` decompressed as `BrotliStream` in `CompressionMode.Decompress` gives it, up to `limit`
/// bytes; `None` for data that is not Brotli or decompresses past the limit.
pub fn brotli(data: &[u8], limit: usize) -> Option<Vec<u8>> {
    let mut plain = Vec::new();
    let reader = brotli_decompressor::Decompressor::new(data, 4096);
    reader.take(u64::try_from(limit).ok()?.saturating_add(1)).read_to_end(&mut plain).ok()?;
    (plain.len() <= limit).then_some(plain)
}

/// The instance constructor that calls `add_ResourceResolve` and the method it registers (the one
/// whose `ldftn` precedes the call), as `MethodDef` tokens.
fn registration(machine: &Machine) -> Option<(u32, u32)> {
    let analysis = machine.analysis;
    let assembly = analysis.assembly;
    assembly.methods.iter().filter(|method| method.name == ".ctor").find_map(|method| {
        let code = analysis.code(crate::dotnet::tables::row_of(method.token));
        let at = code.iter().position(|instruction| match (instruction.name, &instruction.operand) {
            ("call" | "callvirt", Operand::Token(token)) => {
                assembly.method_name(*token).ends_with("System.AppDomain::add_ResourceResolve")
            }
            _ => false,
        })?;
        let handler =
            code[..at].iter().rev().find_map(|instruction| match (instruction.name, &instruction.operand) {
                ("ldftn" | "ldvirtftn", Operand::Token(token)) if assembly.method(*token).is_some() => Some(*token),
                _ => None,
            })?;
        Some((method.token, handler))
    })
}

impl Machine<'_, '_> {
    /// Make one object of the type whose instance constructor registers a `ResourceResolve`
    /// handler, by running that constructor; the handler it registers is kept.
    pub fn register_resource_handler(&mut self) {
        let Some((constructor, _)) = registration(self) else { return };
        let Some(owner) = self.analysis.assembly.method(constructor).map(|method| method.owner) else { return };
        self.steps = 0;
        self.initialize_type(owner);
        self.objects.push((owner, super::tokens::TokenMap::default()));
        let object = Value::Object(self.objects.len() - 1);
        // The registration is a call of the host, which is modelled while a handler runs.
        self.resolving = Some(super::resolve::Capture::default());
        let _ = self.invoke(constructor, vec![object]);
        self.resolving = None;
    }

    /// The name of the registered `ResourceResolve` handler, when there is one.
    pub(super) fn resource_handler_name(&self) -> Option<String> {
        match self.resource_handler.as_ref()? {
            Value::Delegate(_, method) | Value::Method(method) => Some(self.analysis.assembly.method_name(*method)),
            _ => None,
        }
    }

    /// The resource `name` the running assembly does not hold, as the CLR finds it: in a container
    /// already loaded, or in the one the `ResourceResolve` handler returns.
    pub(super) fn serve(&mut self, name: &str) -> Option<Vec<u8>> {
        if let Some(bytes) = self.containers.iter().find_map(|container| container.resources.get(name)) {
            return Some(bytes.clone());
        }
        // The handler's own misses raise no second event.
        if self.serving {
            return None;
        }
        let handler = self.resource_handler.clone()?;
        let handler_name = self.resource_handler_name();
        if let Some(capture) = self.resolving.as_mut() {
            capture.unserved = handler_name;
        }
        // Decrypting and decompressing a container of megabytes in IL takes far more steps than a
        // resolver run: its own budget, once (the container is kept).
        let (budget, before, allocation) = (self.budget, self.steps, self.extra_allocation);
        self.budget = self.steps.saturating_add(CONTAINER_STEPS);
        self.extra_allocation = allocation.max(CONTAINER_ALLOCATION);
        self.serving = true;
        let returned = self.call_delegate(&handler, vec![Value::Null, Value::Str(name.to_owned())]);
        self.serving = false;
        self.extra_allocation = allocation;
        let stop = returned.is_none().then(|| self.stopped_at());
        // The resolver run goes on with what it had left.
        self.budget = budget.saturating_add(self.steps - before);
        let Some(Value::Loaded(index)) = returned else {
            if let Some(capture) = self.resolving.as_mut() {
                let what =
                    stop.map_or_else(|| "it returned no container".to_owned(), |stop| format!("it stopped at {stop}"));
                capture.unserved = capture.unserved.take().map(|handler| format!("{handler} ({what})"));
            }
            return None;
        };
        let bytes = self.containers.get(index)?.resources.get(name)?.clone();
        if let Some(capture) = self.resolving.as_mut() {
            capture.unserved = None;
        }
        Some(bytes)
    }

    /// A call on a container or one a `ResourceResolve` handler makes; `None` for one this does
    /// not model.
    pub(super) fn container_call(&mut self, name: &str, args: &[Value]) -> Option<Value> {
        Some(match (name, args) {
            ("System.AppDomain::add_ResourceResolve", [Value::Domain, handler]) => {
                self.resource_handler = Some(handler.clone());
                Value::Null
            }
            ("System.AppDomain::remove_ResourceResolve", [Value::Domain, _]) => Value::Null,
            ("System.Reflection.Assembly::Load", [bytes @ Value::Array(_), ..]) if self.serving => {
                let bytes = self.bytes_of(bytes, None)?;
                let container = Container::open(&bytes)?;
                self.allocate(bytes.len())?;
                self.containers.push(container);
                Value::Loaded(self.containers.len() - 1)
            }
            (
                "System.Reflection.Assembly::GetManifestResourceNames",
                [owner @ (Value::Assembly | Value::Loaded(_))],
            ) => {
                let names = match owner {
                    Value::Loaded(index) => self.containers.get(*index)?.names.clone(),
                    _ => manifest_names(self.analysis.assembly),
                };
                self.allocate(names.len())?;
                let items = names.into_iter().map(Value::Str).collect();
                self.arrays.push(Array { kind: Elem::Ref, items });
                Value::Array(self.arrays.len() - 1)
            }
            ("System.Reflection.Assembly::GetManifestResourceStream", [Value::Loaded(index), Value::Str(resource)]) => {
                let bytes = self.containers.get(*index)?.resources.get(resource).cloned();
                if let Some(capture) = self.resolving.as_mut() {
                    capture.resource = Some((resource.clone(), bytes.is_some()));
                }
                match bytes {
                    Some(bytes) => self.stream_over(bytes)?,
                    None => Value::Null,
                }
            }
            ("System.IO.Compression.BrotliStream::.ctor", [inner, mode, ..])
                if mode.int().is_some_and(|mode| mode.wide() == 0) =>
            {
                let data = self.drain(inner)?;
                let plain = brotli(&data, super::eval::INITIALIZER_ALLOCATION)?;
                self.stream_over(plain)?
            }
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::brotli;

    #[test]
    fn brotli_decompresses_what_brotli_stream_wrote_within_its_limit() {
        // "abcabcabcabc" as .NET 7's BrotliStream compresses it at CompressionLevel.Optimal.
        let data = [0x1b, 0x0b, 0x00, 0x00, 0x24, 0xc3, 0xc4, 0xc6, 0xe2, 0x93, 0x20, 0x34];
        assert_eq!(brotli(&data, 16).as_deref(), Some(&b"abcabcabcabc"[..]));
        assert_eq!(brotli(&data, 4), None);
        assert_eq!(brotli(b"not brotli at all", 64), None);
    }
}
