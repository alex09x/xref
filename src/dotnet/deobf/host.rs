/*
 * XRef — the process, file system and collections a protector's resolver asks about, modelled
 * inside the IL evaluator (#412)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A commercial protector's `AssemblyResolve` handler caches what it loaded in a `Hashtable` under
//! a lock, walks `AppDomain.GetAssemblies`, compares `Assembly.GetName()` and its version, picks
//! a resource by `RuntimeInformation.IsOSPlatform` and `IntPtr.Size`, and when `Assembly.Load`
//! is not an option writes the bytes under `Path.GetTempPath()` with a `FileStream` and calls
//! `Assembly.LoadFile`. The answers here describe the process such an app targets: a 64-bit
//! Windows one, with only the running assembly loaded, an empty temporary directory at `/tmp/`,
//! and no file or directory existing until the handler writes it. A file the handler writes keeps
//! its bytes by path, so that `LoadFile` of that path captures them as the loaded assembly. These
//! models are active only while a handler runs (`resolve`); `framework_call` holds the few
//! reflection calls a string decryptor makes as well.

use super::eval::Machine;
use super::fold::Const;
use super::resolve::Handled;
use super::runtime::{Array, Elem, Value};

/// The temporary directory `Path.GetTempPath` gives.
pub const TEMP: &str = "/tmp/";

const fn int(value: i32) -> Value {
    Value::Int(Const::I32(value))
}

fn truth(value: bool) -> Value {
    int(i32::from(value))
}

impl Machine<'_, '_> {
    /// The display name of the running assembly, as `Assembly.GetName()` gives it.
    fn own_display(&self) -> String {
        let assembly = self.analysis.assembly;
        let [major, minor, build, revision] = assembly.version;
        format!("{}, Version={major}.{minor}.{build}.{revision}, Culture=neutral, PublicKeyToken=null", assembly.name)
    }

    /// A call of a resolver this models, while a handler runs; `None` for one it does not.
    #[allow(clippy::too_many_lines)] // One arm per library member.
    pub(super) fn host_call(&mut self, name: &str, args: &[Value]) -> Option<Handled> {
        let value = match (name, args) {
            ("System.AppDomain::get_CurrentDomain", []) => Value::Domain,
            ("System.AppDomain::GetAssemblies", [Value::Domain]) => {
                // Only the running assembly is loaded.
                self.allocate(1)?;
                self.arrays.push(Array { kind: Elem::Ref, items: vec![Value::Assembly] });
                Value::Array(self.arrays.len() - 1)
            }
            // The `DirectoryInfo` `CreateDirectory` returns is not read.
            (
                "System.AppDomain::add_AssemblyResolve" | "System.AppDomain::remove_AssemblyResolve",
                [Value::Domain, _],
            )
            | ("System.IO.Directory::CreateDirectory", [_]) => Value::Null,
            ("System.Reflection.Assembly::GetName" | "System.Reflection.Assembly::get_FullName", [Value::Assembly]) => {
                Value::Str(self.own_display())
            }
            // The token of the running assembly's public key, from its display name; none when it
            // is not signed (#413: a protector checks it before it starts).
            ("System.Reflection.AssemblyName::GetPublicKeyToken", [Value::Str(full)]) => {
                let token = full.split(',').find_map(|part| part.trim().strip_prefix("PublicKeyToken="));
                let bytes: Vec<u8> = token
                    .filter(|token| token.len() == 16)
                    .map(|token| (0..8).filter_map(|i| u8::from_str_radix(&token[2 * i..2 * i + 2], 16).ok()).collect())
                    .unwrap_or_default();
                self.byte_array(&bytes)?
            }
            // A module token resolver starts from the assembly's modules: one, the running module.
            ("System.Reflection.Assembly::GetModules", [Value::Assembly, ..]) => {
                self.arrays.push(super::runtime::Array { kind: super::runtime::Elem::Ref, items: vec![Value::Module] });
                Value::Array(self.arrays.len() - 1)
            }
            ("System.Reflection.AssemblyName::get_Version", [Value::Str(full)]) => {
                let version = full.split(',').find_map(|part| part.trim().strip_prefix("Version="));
                version.map_or(Value::Null, |version| Value::Version(version.to_owned()))
            }
            ("System.Version::ToString" | "object::ToString", [Value::Version(text)]) => Value::Str(text.clone()),
            // `string.ToString()` through `callvirt object::ToString` is the string itself.
            ("object::ToString", [value @ Value::Str(_)]) => value.clone(),
            ("System.Reflection.Assembly::get_EntryPoint", [Value::Assembly]) => {
                let entry = self.analysis.assembly.cli.entry_point;
                if self.analysis.assembly.method(entry).is_some() { Value::Method(entry) } else { Value::Null }
            }
            (
                "System.Reflection.MethodInfo::op_Equality"
                | "System.Reflection.MethodBase::op_Equality"
                | "System.Reflection.Assembly::op_Equality",
                [left, right],
            ) => truth(left == right),
            (
                "System.Reflection.MethodInfo::op_Inequality"
                | "System.Reflection.MethodBase::op_Inequality"
                | "System.Reflection.Assembly::op_Inequality",
                [left, right],
            ) => truth(left != right),
            ("System.Reflection.Assembly::LoadFile" | "System.Reflection.Assembly::LoadFrom", [Value::Str(path)]) => {
                let stream = *self.resolving.as_ref()?.files.get(path)?;
                let bytes = self.streams.get(stream)?.bytes.clone();
                self.resolving.as_mut()?.loaded = Some(bytes);
                return Some(Handled::Loaded);
            }
            ("System.Runtime.InteropServices.RuntimeInformation::IsOSPlatform", [Value::Platform(platform)]) => {
                // Such apps target Windows.
                truth(platform == "WINDOWS")
            }
            ("System.Runtime.InteropServices.OSPlatform::Create", [Value::Str(platform)]) => {
                Value::Platform(platform.to_uppercase())
            }
            ("System.Runtime.InteropServices.OSPlatform::get_Windows", []) => Value::Platform("WINDOWS".to_owned()),
            ("System.Runtime.InteropServices.OSPlatform::get_OSX", []) => Value::Platform("OSX".to_owned()),
            ("System.Runtime.InteropServices.OSPlatform::get_Linux", []) => Value::Platform("LINUX".to_owned()),
            ("System.Runtime.InteropServices.OSPlatform::get_FreeBSD", []) => Value::Platform("FREEBSD".to_owned()),
            ("nint::get_Size" | "System.IntPtr::get_Size", []) => int(8),
            (
                "System.Threading.Monitor::Enter",
                [_, taken @ (Value::FieldAddr(..) | Value::StaticAddr(_) | Value::ElemAddr(..))],
            ) => {
                self.store_at(taken, int(1))?;
                Value::Null
            }
            ("System.IO.Path::GetTempPath", []) => Value::Str(TEMP.to_owned()),
            ("System.IO.Path::Combine", parts) if !parts.is_empty() => {
                let mut path = String::new();
                for part in parts {
                    let Value::Str(part) = part else { return None };
                    if part.starts_with('/') || path.is_empty() {
                        path.clone_from(part);
                    } else if path.ends_with('/') {
                        path.push_str(part);
                    } else {
                        path.push('/');
                        path.push_str(part);
                    }
                }
                self.allocate(path.len())?;
                Value::Str(path)
            }
            ("System.IO.Path::GetDirectoryName", [Value::Str(path)]) => {
                path.rsplit_once('/').map_or(Value::Null, |(folder, _)| Value::Str(folder.to_owned()))
            }
            ("System.IO.Path::GetFileName", [Value::Str(path)]) => {
                Value::Str(path.rsplit_once('/').map_or(path.as_str(), |(_, file)| file).to_owned())
            }
            ("System.IO.Directory::Exists", [_]) => truth(false),
            ("System.IO.FileStream::.ctor", [Value::Str(path), ..]) if path != super::crypto::LOCATION => {
                let stream = self.stream_over(Vec::new())?;
                if let (Value::Stream(index), Some(capture)) = (&stream, self.resolving.as_mut()) {
                    capture.files.insert(path.clone(), *index);
                }
                stream
            }
            _ if name.starts_with("System.Collections.Hashtable::") => self.hashtable_call(name, args)?,
            _ => return None,
        };
        Some(Handled::Value(value))
    }
}

/// The reflection a string decryptor reaches its own assembly through, wherever it runs.
pub(super) fn framework_call(name: &str, args: &[Value]) -> Option<Value> {
    Some(match (name, args) {
        ("System.Reflection.IntrospectionExtensions::GetTypeInfo", [ty @ (Value::Type(_) | Value::Named(_))]) => {
            ty.clone()
        }
        ("System.Reflection.TypeInfo::get_Assembly", [Value::Type(_)]) => Value::Assembly,
        ("System.Reflection.Module::get_ModuleHandle", [Value::Module]) => Value::Module,
        ("System.ModuleHandle::GetRuntimeTypeHandleFromMetadataToken", [_, token]) => {
            Value::Handle(u32::from_ne_bytes(i32::try_from(token.int()?.wide()).ok()?.to_ne_bytes()))
        }
        ("System.IDisposable::Dispose", [Value::Reader(_) | Value::Stream(_) | Value::Enumerator(_)]) => Value::Null,
        _ => return None,
    })
}
