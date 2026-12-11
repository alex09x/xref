/*
 * XRef — Free Pascal symbol names read as the routine and class names they encode
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Free Pascal writes a routine's symbol as its unit or program, its class chain and its name,
//! upper-cased, with the parameter and result types after `$`:
//! `P$STOCK_$$_REPORT`, `P$STOCK$_$TITEMS_$__$$_ITEMBYNAME$UNICODESTRING$$TITEM`,
//! `SYSTEM_$$_FPC_TRUELY_UNICODESTR_UNIQUE$POINTER$$POINTER`. Unit variables read the same way
//! after a `U_$` prefix (`U_$P$STOCK_$$_VERBOSE`).

/// The name a Free Pascal symbol encodes: `CLASS.NAME` for a method (nested classes joined by
/// `.`), `NAME` for a routine or variable; `None` for a symbol in another form.
pub fn demangle(raw: &str) -> Option<String> {
    let at = raw.find("_$$_")?;
    let (scope, rest) = (&raw[..at], &raw[at + 4..]);
    let name = rest.split('$').next().filter(|name| identifier(name))?;
    // `P$STOCK$_$TITEMS_$_` ends a class chain with `_$_`; each class follows a `$_$`.
    let classes: Vec<&str> =
        scope.strip_suffix("_$_").map(|chain| chain.split("$_$").skip(1).collect()).unwrap_or_default();
    if !classes.iter().all(|class| identifier(class)) {
        return None;
    }
    Some(classes.into_iter().chain([name]).collect::<Vec<_>>().join("."))
}

/// Replaces every Free Pascal symbol in `symbols` by the name it encodes; returns how many.
pub fn readable(symbols: &mut [(u64, String)]) -> usize {
    let mut count = 0;
    for (_, name) in symbols.iter_mut() {
        if let Some(readable) = demangle(name) {
            *name = readable;
            count += 1;
        }
    }
    count
}

fn identifier(text: &str) -> bool {
    text.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

#[cfg(test)]
mod tests {
    use super::demangle;

    #[test]
    fn routines_methods_and_variables_read_as_their_names() {
        assert_eq!(demangle("P$STOCK_$$_REPORT").as_deref(), Some("REPORT"));
        assert_eq!(demangle("P$STOCK_$$_SETPRICE$UNICODESTRING$INT64").as_deref(), Some("SETPRICE"));
        assert_eq!(
            demangle("P$STOCK$_$TITEMS_$__$$_ITEMBYNAME$UNICODESTRING$$TITEM").as_deref(),
            Some("TITEMS.ITEMBYNAME")
        );
        assert_eq!(
            demangle("SYSTEM_$$_FPC_TRUELY_UNICODESTR_UNIQUE$POINTER$$POINTER").as_deref(),
            Some("FPC_TRUELY_UNICODESTR_UNIQUE")
        );
        assert_eq!(demangle("U_$P$STOCK_$$_VERBOSE").as_deref(), Some("VERBOSE"));
    }

    #[test]
    fn other_symbols_are_left_alone() {
        assert_eq!(demangle("fpc_unicodestr_unique"), None);
        assert_eq!(demangle("main"), None);
        assert_eq!(demangle("P$STOCK_$$_$NOTHING"), None);
    }
}
