/*
 * XRef — end-to-end tests of names and source lines from DWARF for a C binary without .symtab (#274)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use object::{Object, ObjectSymbol};
use std::{
    collections::BTreeMap,
    error::Error,
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Result<Self, Box<dyn Error>> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let seq = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("xref-dwarf-{}-{nonce}-{seq}", std::process::id()));
        fs::create_dir_all(&path)?;
        // Compiled in its directory by a relative name, so the line table names `debug_names.c`.
        fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/debug_names.c"),
            path.join("debug_names.c"),
        )?;
        let compile = Command::new("cc")
            .current_dir(&path)
            .args(["-O1", "-g", "-fno-inline", "debug_names.c", "-o", "names"])
            .output()?;
        assert!(compile.status.success(), "{}", String::from_utf8_lossy(&compile.stderr));
        // No .symtab, the DWARF kept: the names are in `.debug_info` only.
        let strip = Command::new("objcopy")
            .args(["--strip-all", "--keep-section=.debug_*"])
            .arg(path.join("names"))
            .arg(path.join("names.nosym"))
            .output()?;
        assert!(strip.status.success(), "{}", String::from_utf8_lossy(&strip.stderr));
        // The same with `SHF_COMPRESSED` debug sections, as `ld --compress-debug-sections` writes.
        let compress = Command::new("objcopy")
            .arg("--compress-debug-sections=zlib")
            .arg(path.join("names.nosym"))
            .arg(path.join("names.zlib"))
            .output()?;
        assert!(compress.status.success(), "{}", String::from_utf8_lossy(&compress.stderr));
        Ok(Self(path))
    }

    fn symbols(&self) -> Result<BTreeMap<String, u64>, Box<dyn Error>> {
        let data = fs::read(self.0.join("names"))?;
        let file = object::File::parse(&*data)?;
        Ok(file.symbols().filter_map(|s| Some((s.name().ok()?.to_owned(), s.address()))).collect())
    }

    fn run(&self, binary: &str, args: &[&str]) -> Result<String, Box<dyn Error>> {
        let output = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(self.0.join(binary)).args(args).output()?;
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        Ok(String::from_utf8(output.stdout)?)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn dwarf_names_functions_and_places_code_without_symtab() -> Result<(), Box<dyn Error>> {
    let fixture = Fixture::new()?;
    let symbols = fixture.symbols()?;
    let (main, area, scale) = (symbols["main"], symbols["circle_area"], symbols["signed_scale"]);
    let hex = |addr: u64| format!("{addr:#x}");

    let stats = fixture.run("names.nosym", &["stats"])?;
    assert!(stats.contains("names from DWARF (no .symtab)") && stats.contains("(c "), "{stats}");
    assert!(stats.contains("line table rows"), "{stats}");
    // With .symtab the names are its own, and the DWARF is not read for them.
    let with_symtab = fixture.run("names", &["stats"])?;
    assert!(!with_symtab.contains("names from DWARF"), "{with_symtab}");

    let func = fixture.run("names.nosym", &["func", &hex(scale)])?;
    assert!(func.contains("  signed_scale  debug_names.c:"), "{func}");
    assert_eq!(fixture.run("names.zlib", &["func", &hex(scale)])?, func);
    let sym = fixture.run("names.nosym", &["sym", "scale"])?;
    assert!(sym.contains(&format!("{}  signed_scale", hex(scale))), "{sym}");

    let calls = fixture.run("names.nosym", &["calls", &hex(main)])?;
    assert!(
        calls.starts_with(&format!("function {}..", hex(main))) && calls.lines().next().unwrap().ends_with(" main")
    );
    assert!(calls.contains(&format!("{} circle_area", hex(area))), "{calls}");
    assert!(calls.contains(&format!("{} signed_scale", hex(scale))), "{calls}");

    let c = fixture.run("names.nosym", &["c", &hex(main)])?;
    assert!(c.contains("main — ") && c.contains("DWARF debug info"), "{c}");
    assert!(c.contains(" *   source: debug_names.c:"), "{c}");
    assert!(c.contains("circle_area(") && c.contains("signed_scale("), "{c}");

    let callers = fixture.run("names.nosym", &["callers", &hex(area)])?;
    assert!(callers.contains(&format!("in {} main", hex(main))), "{callers}");
    let tree = fixture.run("names.nosym", &["tree", &hex(main)])?;
    assert!(tree.contains(" circle_area  at ") && tree.contains("debug_names.c:"), "{tree}");
    let path = fixture.run("names.nosym", &["path", &hex(main), &hex(scale)])?;
    assert!(path.contains(&format!("{} main -> {} signed_scale", hex(main), hex(scale))), "{path}");

    let src = fixture.run("names.nosym", &["src", &hex(scale)])?;
    assert!(src.lines().any(|line| line.contains("debug_names.c:2")), "{src}");
    let places = fixture.run("names.nosym", &["where", "debug_names.c"])?;
    assert!(places.contains(" signed_scale  debug_names.c:") && places.contains(" main  "), "{places}");
    let files = fixture.run("names.nosym", &["files"])?;
    assert!(files.contains("  debug_names.c\n"), "{files}");

    let info = fixture.run("names.nosym", &["query", r#"{"operation":"info"}"#])?;
    let info: serde_json::Value = serde_json::from_str(&info)?;
    let triage = &info["data"]["triage"];
    assert_eq!(triage["stripped"], false, "{triage}");
    assert_eq!(triage["language"], "c", "{triage}");
    assert_eq!(triage["debug_info"]["function_names"], "dwarf", "{triage}");
    assert!(triage["debug_info"]["functions"].as_u64().unwrap() >= 3, "{triage}");
    Ok(())
}
