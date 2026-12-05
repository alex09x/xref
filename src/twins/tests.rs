/*
 * XRef — Unit tests of twins on a hand-assembled image
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use std::error::Error;

use super::{DEFAULT_MIN_SCORE, TwinsOptions, analyze, report};
use crate::image::{Image, Segment};
use crate::matching::build_sigs;

type R<T = ()> = Result<T, Box<dyn Error>>;

const BASE: u64 = 0x1000;
const TEXT: u64 = 0x1380;

/// `lea rsi, [rip+TEXT]` for an instruction at `at`.
fn lea_text(at: u64) -> R<Vec<u8>> {
    let rel = i32::try_from(i64::try_from(TEXT)? - i64::try_from(at + 7)?)?;
    let mut v = vec![0x48, 0x8d, 0x35];
    v.extend_from_slice(&rel.to_le_bytes());
    Ok(v)
}

/// A loop summing a field, then mixing in a constant; `load` reads the field (the displacement
/// and register differ between instantiations), `add`/`dec` use the same register.
fn looped(at: u64, load: [u8; 4], add: [u8; 3], dec: [u8; 3]) -> R<Vec<u8>> {
    let mut v = lea_text(at)?;
    v.extend_from_slice(&[0x31, 0xc0]);
    v.extend_from_slice(&load);
    v.extend_from_slice(&add);
    v.extend_from_slice(&dec);
    v.extend_from_slice(&[0x75, 0xf8]); // jne back to the add
    v.extend_from_slice(&[0x48, 0x69, 0xc0, 0x39, 0x30, 0x00, 0x00]); // imul rax, rax, 0x3039
    v.extend_from_slice(&[0x48, 0x31, 0xf0, 0x48, 0x83, 0xc0, 0x01, 0x48, 0xc1, 0xe0, 0x03]);
    v.extend_from_slice(&[0x48, 0x89, 0x47, 0x18, 0x48, 0x89, 0xc2, 0xc3]);
    Ok(v)
}

fn straight(at: u64) -> R<Vec<u8>> {
    let mut v = lea_text(at)?;
    v.extend_from_slice(&[
        0x48, 0x89, 0xf8, 0x48, 0xf7, 0xe7, 0x48, 0x0f, 0xaf, 0xc7, 0x48, 0xd1, 0xe8, 0x48, 0x21, 0xf8, 0x48, 0x09,
        0xf0, 0x48, 0xf7, 0xd0, 0x48, 0x87, 0xc2, 0x48, 0x85, 0xd2, 0x0f, 0x94, 0xc0, 0x0f, 0xb6, 0xc0, 0xc3,
    ]);
    Ok(v)
}

/// `straight` without the last `dropped` of its instructions before the `ret` (13 with all).
fn straight_short(at: u64, dropped: usize) -> R<Vec<u8>> {
    let mut v = straight(at)?;
    // The instructions before the `ret` are three bytes each from the end: movzx, sete, test, xchg.
    v.truncate(v.len() - 1 - 3 * dropped);
    v.push(0xc3);
    Ok(v)
}

fn image() -> R<Image> {
    image_of(vec![
        (BASE, looped(BASE, [0x48, 0x8b, 0x4f, 0x08], [0x48, 0x01, 0xc8], [0x48, 0xff, 0xc9])?),
        (0x1100, looped(0x1100, [0x48, 0x8b, 0x57, 0x10], [0x48, 0x01, 0xd0], [0x48, 0xff, 0xca])?),
        (0x1200, straight(0x1200)?),
        (0x1300, vec![0x48, 0x8d, 0x47, 0x01, 0xc3]),
    ])
}

/// An image of the given function bodies, with the shared text at `TEXT`.
fn image_of(bodies: Vec<(u64, Vec<u8>)>) -> R<Image> {
    let mut data = vec![0xccu8; 0x400];
    let mut functions = Vec::new();
    for (at, body) in bodies {
        let off = usize::try_from(at - BASE)?;
        data[off..off + body.len()].copy_from_slice(&body);
        functions.push(at..at + u64::try_from(body.len())?);
    }
    let text = b"twins shared message\0";
    let off = usize::try_from(TEXT - BASE)?;
    data[off..off + text.len()].copy_from_slice(text);
    Ok(Image {
        data,
        segments: vec![Segment { va: BASE, offset: 0, size: 0x400 }],
        functions,
        pointers: Vec::new(),
        imports: Vec::new(),
        symbols: Vec::new(),
        metadata: crate::image_format::Metadata::default(),
    })
}

const fn options() -> TwinsOptions {
    TwinsOptions { top: 10, min_score: DEFAULT_MIN_SCORE, json: false }
}

#[test]
fn twins_lists_the_renamed_copy_and_not_the_decoy_sharing_its_string() -> R {
    let img = image()?;
    let (sigs, graph) = build_sigs(&img);
    let r = analyze(&img, &sigs, &graph, BASE, &options())?;
    let starts: Vec<u64> = r.twins.iter().map(|t| t.start).collect();
    assert_eq!(starts, vec![0x1100], "{r:?}");
    assert_eq!(r.verdict, "twins");
    assert_eq!(r.twins[0].confidence, "high");
    assert_eq!(r.twins[0].displacements.query_only, Vec::<u64>::new(), "8 and 0x10 are below field range");
    assert_eq!(r.candidates_scored, 2, "the decoy shares the string, so it is scored and rejected");
    let back = analyze(&img, &sigs, &graph, 0x1100, &options())?;
    assert_eq!(back.twins.iter().map(|t| t.start).collect::<Vec<_>>(), vec![BASE]);
    let decoy = analyze(&img, &sigs, &graph, 0x1200, &options())?;
    assert!(decoy.twins.is_empty(), "{decoy:?}");
    assert_eq!(decoy.verdict, "no twins");
    Ok(())
}

#[test]
fn twins_refuses_a_tiny_function_and_prints_both_forms() -> R {
    let img = image()?;
    let (sigs, graph) = build_sigs(&img);
    let r = analyze(&img, &sigs, &graph, 0x1300, &options())?;
    assert_eq!(r.verdict, "too little evidence");
    assert!(r.twins.is_empty());
    let mut text = Vec::new();
    report::write_text(&r, &mut text)?;
    assert!(String::from_utf8(text)?.contains("too little evidence: 2 instructions"));

    let full = analyze(&img, &sigs, &graph, BASE, &options())?;
    let mut json = Vec::new();
    report::write_json(&full, &mut json)?;
    let v: serde_json::Value = serde_json::from_slice(&json)?;
    assert_eq!(v["schema_version"], 1);
    assert_eq!(v["twins"][0]["start"], "0x1100");
    let mut text = Vec::new();
    report::write_text(&full, &mut text)?;
    let text = String::from_utf8(text)?;
    assert!(text.contains("  0x1100..0x"), "{text}");
    assert!(text.contains("1 twins; "), "{text}");
    Ok(())
}

#[test]
fn twins_rejects_top_zero_and_min_score_outside_zero_to_one() {
    assert_eq!(super::parse_top("3"), Ok(3));
    assert!(super::parse_top("0").is_err_and(|e| e.contains("at least 1")));
    assert_eq!(super::parse_min_score("0.5"), Ok(0.5));
    assert_eq!(super::parse_min_score("1"), Ok(1.0));
    for bad in ["NaN", "1.5", "-0.1", "inf"] {
        assert!(super::parse_min_score(bad).is_err_and(|e| e.contains("range 0 to 1")), "{bad}");
    }
}

#[test]
fn twins_related_needs_every_panic_location_of_the_query() {
    let site = |file: &str, line| (file.to_owned(), line);
    let ours = [site("src/handle.rs", 40), site("src/handle.rs", 52)];
    let wider = [site("src/handle.rs", 52), site("src/inlined.rs", 7), site("src/handle.rs", 40)];
    assert!(super::holds_every(&ours, &wider), "a copy with more inlined into it");
    assert!(!super::holds_every(&ours, &wider[..2]), "one of the two lines is missing");
    assert!(!super::holds_every(&[], &wider), "a query without panic locations has no related rows");
}

#[test]
fn twins_a_function_too_small_to_ask_about_is_not_listed_either() -> R {
    // 12 and 11 instructions sharing a string and all but one instruction.
    let img = image_of(vec![(BASE, straight_short(BASE, 1)?), (0x1100, straight_short(0x1100, 2)?)])?;
    let (sigs, graph) = build_sigs(&img);
    let small = analyze(&img, &sigs, &graph, 0x1100, &options())?;
    assert_eq!(small.verdict, "too little evidence", "{small:?}");
    let large = analyze(&img, &sigs, &graph, BASE, &options())?;
    assert_eq!((large.verdict, large.twins.len(), large.candidates_scored), ("no twins", 0, 0), "{large:?}");
    // With one instruction more on each side the two list each other.
    let img = image_of(vec![(BASE, straight_short(BASE, 0)?), (0x1100, straight_short(0x1100, 1)?)])?;
    let (sigs, graph) = build_sigs(&img);
    for (query, other) in [(BASE, 0x1100), (0x1100, BASE)] {
        let r = analyze(&img, &sigs, &graph, query, &options())?;
        assert_eq!(r.twins.iter().map(|t| t.start).collect::<Vec<_>>(), vec![other], "{r:?}");
    }
    Ok(())
}

#[test]
fn twins_counts_a_callee_once_per_calling_function() {
    let one = (0..33).map(|i| (0x5000 + i, 0x5000));
    let sites: Vec<(u64, u64)> = one.chain((0..33).map(|i| (0x6000 + i, 0x6000))).collect();
    assert_eq!(super::distinct_callers(&sites), 2);
}

/// Two functions each calling 18 one-instruction stubs of their own, and the stubs.
fn many_callees() -> R<(Image, u64, u64)> {
    let (q, c, stubs) = (0x1000u64, 0x1100u64, 0x1200u64);
    let mut data = vec![0xccu8; 0x400];
    let mut functions = Vec::new();
    for (k, f) in [q, c].into_iter().enumerate() {
        let mut body = Vec::new();
        for i in 0..18u64 {
            let at = f + i * 5;
            let target = stubs + (u64::try_from(k)? * 18 + i) * 2;
            body.push(0xe8);
            body.extend_from_slice(&i32::try_from(i64::try_from(target)? - i64::try_from(at + 5)?)?.to_le_bytes());
        }
        body.push(0xc3);
        let off = usize::try_from(f - BASE)?;
        data[off..off + body.len()].copy_from_slice(&body);
        functions.push(f..f + u64::try_from(body.len())?);
    }
    for i in 0..36u64 {
        let at = stubs + i * 2;
        data[usize::try_from(at - BASE)?] = 0xc3;
        functions.push(at..at + 1);
    }
    let image = Image {
        data,
        segments: vec![Segment { va: BASE, offset: 0, size: 0x400 }],
        functions,
        pointers: Vec::new(),
        imports: Vec::new(),
        symbols: Vec::new(),
        metadata: crate::image_format::Metadata::default(),
    };
    Ok((image, q, c))
}

#[test]
fn twins_lists_differing_callees_past_the_pairing_cap() -> R {
    let (img, q, c) = many_callees()?;
    let (sigs, _) = build_sigs(&img);
    let by_start: std::collections::HashMap<u64, usize> =
        sigs.iter().enumerate().map(|(i, s)| (s.range.start, i)).collect();
    let (qs, cs) = (&sigs[by_start[&q]], &sigs[by_start[&c]]);
    assert_eq!((qs.callees.len(), cs.callees.len()), (18, 18));
    let look = super::score::Lookup::new(&img, &sigs, &by_start);
    let (share, diffs) = super::score::callees(qs, cs, &look);
    let count = |r: &str| diffs.iter().filter(|d| d.relation == r).count();
    assert_eq!((count("twin"), count("query only"), count("candidate only")), (16, 2, 2), "{diffs:?}");
    let (back, _) = super::score::callees(cs, qs, &look);
    assert_eq!(share, back, "the callee share does not depend on which function is the query");
    Ok(())
}
