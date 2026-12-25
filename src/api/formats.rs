/*
 * XRef — which structured queries answer on arm64, 32-bit x86 and .NET code
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The shared operations interpret x86-64 code. On other code an operation answers only where the
//! command line has the same command for it; any other gives `unsupported_architecture` and names
//! the operations that do answer, never x86-64 read out of bytes that are something else.

use super::{Analysis, ApiError, types::Query};
use crate::dotnet::assembly::Assembly;
use crate::dotnet::r2r::Machine;
use crate::image::Image;

/// The operations that answer on 32-bit x86 code and on the IL of a .NET assembly, as the error
/// names them.
const I386: &str = "info, strings, function, refs, calls, callers, asm, c, dependencies and data";
const IL: &str = "info, strings, function, data and c";

/// The architecture an image's identity names: what its code is.
pub(super) fn architecture(image: &Image) -> &'static str {
    match crate::dotnet::assembly(image) {
        Some(assembly) if !native(assembly) => "cil",
        _ if image.metadata.arm64 => "aarch64",
        _ if image.metadata.i386 => "i386",
        _ => "x86_64",
    }
}

/// Whether the assembly also holds x86-64 code (`ReadyToRun`), which reads at its own addresses.
fn native(assembly: &Assembly) -> bool {
    assembly.r2r.as_ref().is_some_and(|r2r| r2r.machine == Machine::X64)
}

/// The code address a query asks about, when it takes one.
const fn address(query: &Query) -> Option<&String> {
    match query {
        Query::Refs { address, .. }
        | Query::Function { address }
        | Query::Calls { address, .. }
        | Query::Callers { address, .. }
        | Query::CallContext { address, .. }
        | Query::Asm { address, .. }
        | Query::C { address, .. }
        | Query::Slice { address, .. }
        | Query::Card { address }
        | Query::Layout { address, .. } => Some(address),
        _ => None,
    }
}

impl Analysis {
    /// The .NET assembly whose IL holds `address`; for an address that does not read, the one
    /// whose code is IL alone.
    pub(super) fn il_at(&self, address: Option<&str>) -> Option<&Assembly> {
        let assembly = crate::dotnet::assembly(&self.image)?;
        let inside = address
            .and_then(|address| Self::address(address).ok())
            .is_some_and(|address| assembly.method_at(address).is_some());
        (inside || !native(assembly)).then_some(assembly)
    }

    /// The error of an operation that does not read this image's code; `None` for one that answers.
    pub(super) fn unsupported(&self, query: &Query) -> Option<ApiError> {
        let error = |message: String| Some(ApiError::new("unsupported_architecture", message));
        if self.il_at(address(query).map(String::as_str)).is_some() {
            let answers = matches!(
                query,
                Query::Info { .. }
                    | Query::Strings { .. }
                    | Query::Function { .. }
                    | Query::Data { .. }
                    | Query::C { only_paths_to: None, fields: false, keep_gotos: false, .. }
            );
            return if answers {
                None
            } else {
                error(format!(
                    "this operation reads native code, and a .NET assembly holds IL: {IL} answer on it; the \
                     command line also has classes, sym, refs, callers, calls and asm"
                ))
            };
        }
        if self.image.metadata.i386 {
            let answers = matches!(
                query,
                Query::Info { .. }
                    | Query::Strings { .. }
                    | Query::Function { .. }
                    | Query::Refs { .. }
                    | Query::Calls { .. }
                    | Query::Callers { .. }
                    | Query::Asm { .. }
                    | Query::C { .. }
                    | Query::Dependencies { .. }
                    | Query::Data { .. }
            );
            return if answers {
                None
            } else {
                error(format!("this operation reads x86-64 code; on a 32-bit x86 image {I386} answer"))
            };
        }
        if self.image.metadata.arm64 && !Self::reads_arm64(query) {
            return error(crate::arm64::unsupported());
        }
        None
    }
}
