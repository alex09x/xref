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
    if let Some(text) = cpp(name, true) {
        return text.escape_debug().to_string();
    }
    format!("{:#}", rustc_demangle::demangle(name)).escape_debug().to_string()
}

/// An import's name as pseudo-C calls it: a C++ name demangled without parameters, else as is.
pub fn import_c(raw: &str) -> String {
    cpp(raw, false).unwrap_or_else(|| raw.to_owned())
}

/// The longest demangled C++ name shown with its parameter list; a longer one drops it.
const MAX_CPP_LINE: usize = 80;

/// The Itanium ABI symbol in `raw` (`_Z…`, Mach-O `__Z…`, a version suffix dropped), unless it
/// is a Rust legacy symbol (`…17h<16 hex digits>E`), which rustc-demangle reads.
fn itanium(raw: &str) -> Option<&str> {
    let base = raw.split('@').next().unwrap_or(raw);
    let symbol = base.strip_prefix('_').filter(|rest| rest.starts_with("_Z")).unwrap_or(base);
    if !symbol.starts_with("_Z") {
        return None;
    }
    let rust_hash = symbol.match_indices("17h").any(|(at, _)| {
        let hash = symbol.as_bytes().get(at + 3..at + 20);
        hash.is_some_and(|hash| hash[..16].iter().all(u8::is_ascii_hexdigit) && hash[16] == b'E')
    });
    (!rust_hash).then_some(symbol)
}

/// A C++ name demangled: with `params`, its parameter list when the line stays short (else
/// `name()`); without, the bare qualified name pseudo-C calls.
pub fn cpp(raw: &str, params: bool) -> Option<String> {
    let symbol = cpp_demangle::Symbol::new(itanium(raw)?).ok()?;
    let options = cpp_demangle::DemangleOptions::new().no_params().no_return_type();
    let bare = symbol.demangle_with_options(&options).ok()?;
    if !params {
        return Some(bare);
    }
    let full = symbol.demangle().ok()?;
    Some(if full.len() <= MAX_CPP_LINE { full } else { format!("{bare}()") })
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
    let qualified = image.metadata.debug_info.is_some()
        || image.metadata.rtti_names > 0
        || image.metadata.rtl_names > 0
        || image.metadata.fpc_symbols > 0;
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
    // A C++ name reads demangled, without its parameters (`std::vector<int>::push_back`).
    if let Some(name) = cpp(raw, false) {
        let printable = !name.chars().any(|c| c.is_control() || c == '"');
        return (name.len() <= 2 * MAX_QUALIFIED && printable).then_some(name);
    }
    // `System.@AsClass` names an inferred Delphi helper: there the `@` is no version suffix.
    let base = if qualified && raw.contains(".@") { raw } else { raw.split('@').next().unwrap_or(raw) };
    if base.is_empty() || base.starts_with("_ZN") || base.starts_with("_R") {
        return None;
    }
    if !qualified {
        return (base.len() <= MAX_IDENT && word(base, false)).then(|| base.to_owned());
    }
    let longest = if base.contains('<') { 2 * MAX_QUALIFIED } else { MAX_QUALIFIED };
    (base.len() <= longest && qualified_name(base)).then(|| base.to_owned())
}

/// Whether `name` is one DWARF gives a function: identifiers joined by `.` or `::`, each with
/// template or generic arguments or not, a destructor (`List<long>::~List`) or an operator
/// (`Counter::operator+=`) at the end (#467).
fn qualified_name(name: &str) -> bool {
    let mut rest = name;
    loop {
        if let Some(symbol) = rest.strip_prefix("operator").filter(|symbol| !symbol.starts_with(is_ident)) {
            let allowed = |c: char| is_ident(c) || " <>=!+-*/%^&|~,()[]:\"".contains(c);
            return !symbol.is_empty() && symbol.chars().all(allowed);
        }
        let end = rest.find(['<', '.', ':']).unwrap_or(rest.len());
        let part = &rest[..end];
        if !word(part.strip_prefix('~').unwrap_or(part), true) {
            return false;
        }
        rest = &rest[end..];
        if rest.starts_with('<') {
            let Some(after) = arguments(rest) else { return false };
            rest = after;
        }
        if rest.is_empty() {
            return true;
        }
        let Some(next) = rest.strip_prefix("::").or_else(|| rest.strip_prefix('.')) else { return false };
        rest = next;
    }
}

/// What follows the `<...>` at the start of `text`, when it holds types and constants only.
fn arguments(text: &str) -> Option<&str> {
    let mut depth = 0_usize;
    for (at, c) in text.char_indices() {
        match c {
            '<' => depth += 1,
            // `->` closes nothing.
            '>' if !text[..at].ends_with('-') => depth -= 1,
            c if is_ident(c) || " ,:.*&()[]$-+>'".contains(c) => {}
            _ => return None,
        }
        if depth == 0 {
            return Some(&text[at + 1..]);
        }
    }
    None
}

const fn is_ident(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// An identifier: letters, digits and `_`, not starting with a digit. Free Pascal names its
/// program body `$main` and an instance of a generic class `TLIST$1$CRC5A3C21F7`, so a DWARF name may
/// have `$` (#501); a Delphi System helper inferred from its code reads `System.@AsClass`, the `@`
/// marking the name as inferred.
fn word(part: &str, dollar: bool) -> bool {
    let body = if dollar { part.strip_prefix('$').or_else(|| part.strip_prefix('@')).unwrap_or(part) } else { part };
    body.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && body.chars().all(|c| is_ident(c) || (dollar && c == '$'))
}

#[cfg(test)]
mod tests {
    use super::{c_ident, cpp, shown};

    #[test]
    fn names_demangle_cpp_names_and_keep_rust_ones() {
        assert_eq!(shown("_ZN3foo3barEv"), "foo::bar()");
        assert_eq!(shown("__ZN3foo3barEi"), "foo::bar(int)");
        assert_eq!(
            shown("_ZNSt13basic_fstreamIcSt11char_traitsIcEEC1Ev"),
            "std::basic_fstream<char, std::char_traits<char> >::basic_fstream()"
        );
        assert_eq!(c_ident("_ZN3foo3barEv", false).as_deref(), Some("foo::bar"));
        assert_eq!(
            cpp("_ZNSt6vectorIiSaIiEE9push_backERKi@GLIBCXX_3.4", false).as_deref(),
            Some("std::vector<int, std::allocator<int> >::push_back")
        );
        assert_eq!(shown("_ZN4core3fmt5write17h0123456789abcdefE"), "core::fmt::write");
        assert_eq!(cpp("_ZN4core3fmt5write17h0123456789abcdefE", true), None);
        assert_eq!(shown("memcpy"), "memcpy");
        let long = "_ZN5outer5inner16long_method_nameERKNSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEES8_S8_";
        assert_eq!(shown(long), "outer::inner::long_method_name()");
    }

    #[test]
    fn identifiers_accept_qualified_names_only_from_debug_info() {
        assert_eq!(c_ident("memcpy@GLIBC_2.14", false).as_deref(), Some("memcpy"));
        assert_eq!(c_ident("foo.part.0", false), None);
        assert_eq!(c_ident("_ZN4core3fmt5write17h0123456789abcdefE", false), None);
        assert_eq!(c_ident("TShape.Area", true).as_deref(), Some("TShape.Area"));
        assert_eq!(c_ident("ns::Box::size", true).as_deref(), Some("ns::Box::size"));
        assert_eq!(c_ident("$main", true).as_deref(), Some("$main"));
        assert_eq!(c_ident("$main", false), None);
        // Template arguments, operators and destructors as DWARF writes them.
        for name in [
            "List<long>::add",
            "Counter::operator+=",
            "largest<long>",
            "List<long>::~List",
            "TList<System.LongInt>.Sort",
            "operator<",
            "ns::Map<ns::Key, List<int> >::operator[]",
            "Box::operator bool",
        ] {
            assert_eq!(c_ident(name, true).as_deref(), Some(name));
        }
        for name in ["List<long", "f<{closure#0}>", "a b", "operator", "f<int>x", "impl {run}"] {
            assert_eq!(c_ident(name, true), None, "{name}");
        }
        assert_eq!(c_ident("a..b", true), None);
        assert_eq!(c_ident(&"x".repeat(60), false), None);
        // An inferred Delphi helper keeps its `@`; a version suffix is still cut.
        assert_eq!(c_ident("System.@AsClass", true).as_deref(), Some("System.@AsClass"));
        assert_eq!(c_ident("memcpy@GLIBC_2.14", true).as_deref(), Some("memcpy"));
    }
}
