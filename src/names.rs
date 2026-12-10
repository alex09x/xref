/*
 * XRef — the names commands print for functions
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A function's name comes from `.symtab`, or from DWARF when the binary has no `.symtab` names
//! (`crate::debug_info`). Listings print it after the address; pseudo-C uses it as an identifier
//! when it can be one.

use crate::image::Image;

/// The longest name pseudo-C uses as an identifier; a longer one stays `fn_<addr>`.
const MAX_IDENT: usize = 48;
/// The longest qualified DWARF name pseudo-C uses (`TShape.Area`, `ns::Box::size`).
const MAX_QUALIFIED: usize = 96;

/// The symbol naming the function that starts at `start`: of several aliases, the first by name.
pub fn at(image: &Image, start: u64) -> Option<&str> {
    let index = image.symbols.partition_point(|(va, _)| *va < start);
    image.symbols.get(index).filter(|(va, _)| *va == start).map(|(_, name)| name.as_str())
}

/// A name as one output line shows it: demangled without the Rust hash, control characters
/// escaped (names come from the input file).
pub fn shown(name: &str) -> String {
    format!("{:#}", rustc_demangle::demangle(name)).escape_debug().to_string()
}

/// ` name` to follow the address of the function starting at `start`; empty without a name.
pub fn suffix(image: &Image, start: u64) -> String {
    at(image, start).map_or_else(String::new, |name| format!(" {}", shown(name)))
}

/// The function starting at `start` as pseudo-C names it, when its symbol makes an identifier.
pub fn c_ident_at(image: &Image, start: u64) -> Option<String> {
    let raw = at(image, start)?;
    // Names from .NET or IL2CPP metadata: `Namespace.Type::Method`, `List`1::.ctor`, `F<__Canon>`.
    if image.metadata.il2cpp.is_some() || image.metadata.dotnet.is_some() {
        return managed_ident(raw);
    }
    let qualified =
        image.metadata.debug_info.is_some() || image.metadata.rtti_names > 0 || image.metadata.rtl_names > 0;
    c_ident(raw, qualified)
}

/// A method name from managed metadata, when it reads as one name in pseudo-C: no spaces outside
/// a type argument list, no quotes, parentheses or statement punctuation.
fn managed_ident(raw: &str) -> Option<String> {
    let printable = raw.chars().all(|c| c.is_alphanumeric() || "_.:`<>,$[] ".contains(c));
    let spaces_in_arguments = raw.split('<').next().is_some_and(|head| !head.contains(' '));
    (raw.len() <= 2 * MAX_QUALIFIED && !raw.is_empty() && printable && spaces_in_arguments).then(|| raw.to_owned())
}

/// What pseudo-C calls the function at `addr`: its symbol as an identifier, else `fn_<addr>`.
pub fn c_name(image: &Image, addr: u64) -> String {
    c_ident_at(image, addr).unwrap_or_else(|| format!("fn_{addr:x}"))
}

/// `raw` as a pseudo-C identifier: a C name (version suffix `@...` dropped), or with `qualified`
/// (names from DWARF) identifiers joined by `.` or `::`. Mangled Rust names are not identifiers.
pub fn c_ident(raw: &str, qualified: bool) -> Option<String> {
    // `System.@AsClass` names an inferred Delphi helper: there the `@` is no version suffix.
    let base = if qualified && raw.contains(".@") { raw } else { raw.split('@').next().unwrap_or(raw) };
    if base.is_empty() || base.starts_with("_ZN") || base.starts_with("_R") {
        return None;
    }
    if !qualified {
        return (base.len() <= MAX_IDENT && word(base, false)).then(|| base.to_owned());
    }
    let mut parts = base.split("::").flat_map(|part| part.split('.'));
    (base.len() <= MAX_QUALIFIED && parts.all(|part| word(part, true))).then(|| base.to_owned())
}

/// An identifier: letters, digits and `_`, not starting with a digit. Free Pascal names its
/// program body `$main`, so a DWARF name may start with `$`; a Delphi System helper inferred from
/// its code reads `System.@AsClass`, the `@` marking the name as inferred.
fn word(part: &str, dollar: bool) -> bool {
    let body = if dollar { part.strip_prefix('$').or_else(|| part.strip_prefix('@')).unwrap_or(part) } else { part };
    body.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && body.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

#[cfg(test)]
mod tests {
    use super::c_ident;

    #[test]
    fn identifiers_accept_qualified_names_only_from_debug_info() {
        assert_eq!(c_ident("memcpy@GLIBC_2.14", false).as_deref(), Some("memcpy"));
        assert_eq!(c_ident("foo.part.0", false), None);
        assert_eq!(c_ident("_ZN4core3fmt5write17h0123456789abcdefE", false), None);
        assert_eq!(c_ident("TShape.Area", true).as_deref(), Some("TShape.Area"));
        assert_eq!(c_ident("ns::Box::size", true).as_deref(), Some("ns::Box::size"));
        assert_eq!(c_ident("$main", true).as_deref(), Some("$main"));
        assert_eq!(c_ident("$main", false), None);
        assert_eq!(c_ident("operator<", true), None);
        assert_eq!(c_ident("a..b", true), None);
        assert_eq!(c_ident(&"x".repeat(60), false), None);
        // An inferred Delphi helper keeps its `@`; a version suffix is still cut.
        assert_eq!(c_ident("System.@AsClass", true).as_deref(), Some("System.@AsClass"));
        assert_eq!(c_ident("memcpy@GLIBC_2.14", true).as_deref(), Some("memcpy"));
    }
}
