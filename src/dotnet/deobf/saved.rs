/*
 * XRef — recovered method bodies and assemblies as the parts of a cache entry (#439)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! What `recovered_cache` keeps of a protected assembly: what its module initializer wrote
//! (`Restored`), and each assembly its `AssemblyResolve` handler loads (`Recovered`). A reference
//! with no assembly is kept apart for a run of every reference and for a run of that one alone:
//! the runs before it use up what the evaluator may allocate.

use super::bodies::Restored;
use super::embedded::Recovered;
use crate::recovered_cache::Kept;

/// The entry of the module initializer's run.
const BODIES: &str = "method bodies";

fn text(part: &[u8]) -> Option<String> {
    String::from_utf8(part.to_vec()).ok()
}

impl Restored {
    pub fn kept(kept: &Kept) -> Option<Self> {
        Self::from_parts(kept.get(BODIES)?)
    }

    pub fn keep(&self, kept: &Kept) {
        let addresses: Vec<[u8; 8]> = self.hooked.iter().map(|(address, _)| address.to_le_bytes()).collect();
        let mut parts: Vec<&[u8]> = vec![
            self.initializer.as_bytes(),
            self.stopped.as_bytes(),
            if self.finished { b"finished" } else { b"" },
            if self.data.is_some() { b"written" } else { b"" },
            self.data.as_deref().unwrap_or_default(),
        ];
        for (address, (_, code)) in addresses.iter().zip(&self.hooked) {
            parts.extend([&address[..], code]);
        }
        kept.put(BODIES, &parts);
    }

    fn from_parts(parts: Vec<Vec<u8>>) -> Option<Self> {
        let mut parts = parts.into_iter();
        let (initializer, stopped) = (text(&parts.next()?)?, text(&parts.next()?)?);
        let finished = !parts.next()?.is_empty();
        let written = !parts.next()?.is_empty();
        let data = parts.next().map(|data| written.then_some(data))?;
        let mut hooked = Vec::with_capacity(parts.len() / 2);
        while let Some(address) = parts.next() {
            hooked.push((u64::from_le_bytes(address.try_into().ok()?), parts.next()?));
        }
        Some(Self { initializer, finished, data, stopped, hooked })
    }
}

/// The entry of the reference `name`: its assembly, or why a run (of every reference, `all`, or of
/// this one) gave none.
fn entry(name: &str, assembly: bool, all: bool) -> String {
    let kind = match (assembly, all) {
        (true, _) => "assembly",
        (false, true) => "no assembly, of all",
        (false, false) => "no assembly, alone",
    };
    format!("{kind}: {}", name.to_ascii_lowercase())
}

impl Recovered {
    /// What is kept for the reference `name`: its assembly, or the reason there is none when `all`
    /// or only this one is asked for.
    pub fn kept(kept: &Kept, name: &str, all: bool) -> Option<Self> {
        [true, false].into_iter().find_map(|assembly| {
            let parts = kept.get(&entry(name, assembly, all))?;
            let [name, display, resource, content] = <[Vec<u8>; 4]>::try_from(parts).ok()?;
            let resource = Some(text(&resource)?).filter(|resource| !resource.is_empty());
            let bytes = if assembly { Ok(content) } else { Err(text(&content)?) };
            Some(Self { name: text(&name)?, display: text(&display)?, resource, bytes })
        })
    }

    pub fn keep(&self, kept: &Kept, all: bool) {
        let content = match &self.bytes {
            Ok(bytes) => bytes,
            Err(reason) => reason.as_bytes(),
        };
        let resource = self.resource.as_deref().unwrap_or_default();
        kept.put(
            &entry(&self.name, self.bytes.is_ok(), all),
            &[self.name.as_bytes(), self.display.as_bytes(), resource.as_bytes(), content],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::Restored;

    #[test]
    fn what_an_initializer_wrote_reads_back_from_its_parts() {
        let parts = |parts: &[&[u8]]| parts.iter().map(|part| part.to_vec()).collect::<Vec<_>>();
        let address = 0x0040_2050_u64.to_le_bytes();
        let read = Restored::from_parts(parts(&[
            b"<Module>::.cctor",
            b"IL_0004: ret",
            b"finished",
            b"",
            b"",
            &address,
            b"\x2a",
        ]));
        let read = read.map(|read| (read.initializer, read.stopped, read.finished, read.data, read.hooked));
        let hooked = vec![(0x0040_2050, vec![0x2a])];
        assert_eq!(read, Some(("<Module>::.cctor".to_owned(), "IL_0004: ret".to_owned(), true, None, hooked)));
        // An address without its code is a damaged entry.
        assert!(Restored::from_parts(parts(&[b"a", b"b", b"", b"written", b"MZ", &address])).is_none());
    }
}
