/*
 * XRef — method bodies that are stubs of bodies restored at run time (#413)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A protector that encrypts method bodies leaves a stub in the file for each: a body of a few
//! bytes that returns nothing, null or a default value. The real IL is written over the stub at
//! the method's RVA when the module initializer runs. `detect` finds the stubs; `BodyStubs` keeps
//! them with what restoring them reached, for `stats` and `c`.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::assembly::Assembly;
use super::tables::row_of;

/// The stubs of an assembly and what restoration did with them.
#[derive(Debug, Default)]
pub struct BodyStubs {
    /// How many stub bodies the file holds, and how many methods have a body.
    pub before: usize,
    pub methods: usize,
    /// The methods whose body is still a stub, by `MethodDef` row: its instructions and why it
    /// was not restored.
    pub left: BTreeMap<u32, (&'static str, String)>,
    /// The initializer that wrote bodies into the image, and how many stubs it replaced.
    pub restorer: Option<(String, usize)>,
    /// How many methods the table of the initializer's JIT hook gave their code.
    pub hooked: usize,
    /// How many entries that table has, and how many of them are at no method's code.
    pub entries: usize,
    pub unmatched: usize,
    /// The methods that only return `true`, in an assembly with stubs left: a stub of a `bool`
    /// method may look like this too (#461).
    pub only_true: BTreeSet<u32>,
}

impl BodyStubs {
    /// The stub of `MethodDef` row `row`, if its body is one: its instructions and the reason.
    pub fn of(&self, row: u32) -> Option<&(&'static str, String)> {
        self.left.get(&row)
    }
}

/// The instructions of a stub body `code`, if it is one. A protector pads stubs with leading
/// `nop`s (`nop; nop; ldnull; ret`) and returns a value type as `(T)null` (`ldnull; unbox.any T`).
pub fn shape(code: &[u8]) -> Option<&'static str> {
    let code = &code[code.iter().take_while(|&&byte| byte == 0x00).count()..];
    Some(match code {
        [0x2a] => "ret",
        [0x14, 0x2a] => "ldnull; ret",
        [0x14, 0xa5, _, _, _, _, 0x2a] => "ldnull; unbox.any; ret",
        [0x16, 0x2a] => "ldc.i4.0; ret",
        [0x16, 0x6a, 0x2a] => "ldc.i4.0; conv.i8; ret",
        [0x16, 0x6b, 0x2a] => "ldc.i4.0; conv.r4; ret",
        [0x16, 0x6c, 0x2a] => "ldc.i4.0; conv.r8; ret",
        [0x21, 0, 0, 0, 0, 0, 0, 0, 0, 0x2a] => "ldc.i8 0; ret",
        [0x22, 0, 0, 0, 0, 0x2a] => "ldc.r4 0; ret",
        [0x23, 0, 0, 0, 0, 0, 0, 0, 0, 0x2a] => "ldc.r8 0; ret",
        _ => return None,
    })
}

/// The methods of `assembly` (read from `data`) whose body is a stub, by `MethodDef` row.
pub fn detect(assembly: &Assembly, data: &[u8]) -> BTreeMap<u32, &'static str> {
    assembly
        .methods
        .iter()
        .filter_map(|method| {
            let (_, body) = method.body.as_ref()?;
            Some((row_of(method.token), shape(data.get(body.code.clone())?)?))
        })
        .collect()
}

/// The `bool` methods of `assembly` (read from `data`) that are only `return true;`, by row.
pub fn only_true(assembly: &Assembly, data: &[u8]) -> BTreeSet<u32> {
    let returns_true = |code: &[u8]| {
        let code = &code[code.iter().take_while(|&&byte| byte == 0x00).count()..];
        code == [0x17, 0x2a]
    };
    assembly
        .methods
        .iter()
        .filter(|method| {
            let code = method.body.as_ref().and_then(|(_, body)| data.get(body.code.clone()));
            code.is_some_and(returns_true) && assembly.method_sig(method.token).is_some_and(|sig| sig.ret == "bool")
        })
        .map(|method| row_of(method.token))
        .collect()
}

/// What the table of a JIT hook gave.
#[derive(Debug, Default)]
pub struct Swapped {
    /// The methods given their code, by row.
    pub rows: Vec<u32>,
    /// The entries at no method's code.
    pub unmatched: usize,
}

/// Give each method whose IL code is at an address of `hooked` the code the hook swaps in, whatever
/// its placeholder looks like (#461): the code goes after the end of `data` and the method's body
/// reads it from there, keeping its header (locals and max stack belong to the real body).
pub fn swap_in(data: &mut Vec<u8>, assembly: &mut Assembly, hooked: &[(u64, Vec<u8>)]) -> Swapped {
    // The methods whose IL code is at each address: several when they share a body.
    let mut at: HashMap<u64, Vec<usize>> = HashMap::new();
    for (index, method) in assembly.methods.iter().enumerate() {
        if let Some((va, body)) = &method.body {
            at.entry(va + body.header_size as u64).or_default().push(index);
        }
    }
    let mut swapped = Swapped::default();
    for (address, code) in hooked {
        let Some(methods) = at.get(address) else {
            swapped.unmatched += 1;
            continue;
        };
        let start = data.len().next_multiple_of(4);
        data.resize(start, 0);
        data.extend_from_slice(code);
        for &index in methods {
            let method = &mut assembly.methods[index];
            if let Some((_, body)) = method.body.as_mut() {
                body.code = start..data.len();
                swapped.rows.push(row_of(method.token));
            }
        }
    }
    swapped
}

/// Whether stubs found with no restorer are many enough to report: clean code has the odd empty
/// method, a protected assembly has them for a large share of its methods.
pub const fn significant(stubs: usize, methods: usize) -> bool {
    stubs >= 3 && stubs * 4 >= methods
}

/// Whether the code of `assembly` asks for the image base of its module, as an initializer that
/// writes bodies into the loaded image does, or makes a function pointer of a delegate, as one
/// that hooks the JIT does.
pub fn writes_image(assembly: &Assembly) -> bool {
    let t = &assembly.md.tables;
    (1..=t.rows[super::tables::MEMBER_REF]).any(|row| {
        matches!(
            assembly.md.heaps.string(t.get(super::tables::MEMBER_REF, row, 1)),
            "GetHINSTANCE" | "GetFunctionPointerForDelegate"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::{shape, significant};

    #[test]
    fn stub_shapes_are_returns_of_defaults() {
        assert_eq!(shape(&[0x2a]), Some("ret"));
        assert_eq!(shape(&[0x14, 0x2a]), Some("ldnull; ret"));
        assert_eq!(shape(&[0x16, 0x6a, 0x2a]), Some("ldc.i4.0; conv.i8; ret"));
        // Padded with nops, and a value type returned as `(T)null`.
        assert_eq!(shape(&[0x00, 0x00, 0x14, 0x2a]), Some("ldnull; ret"));
        assert_eq!(shape(&[0x00, 0x00, 0x00, 0x2a]), Some("ret"));
        assert_eq!(shape(&[0x00, 0x14, 0xa5, 0x01, 0x00, 0x00, 0x01, 0x2a]), Some("ldnull; unbox.any; ret"));
        // `return 1;` and `return arg;` are code.
        assert_eq!(shape(&[0x17, 0x2a]), None);
        assert_eq!(shape(&[0x02, 0x2a]), None);
        assert!(significant(3, 12) && !significant(2, 4) && !significant(3, 40));
    }
}
