/*
 * XRef Code — Program slice tests
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use super::{slice_fn, slice_fn_with_mode, slice_rendered_c};
use crate::image::{Image, Segment};

fn rendered(source: &str, target: &str) -> Result<String, Box<dyn std::error::Error>> {
    let mut out = Vec::new();
    slice_rendered_c(&(0x1000..0x1100), target, &[target.to_owned()], source, &mut out)?;
    Ok(String::from_utf8(out)?)
}

#[test]
fn forward_goto_guards_and_empty_sinks_survive_without_tail_calls() -> Result<(), Box<dyn std::error::Error>> {
    for guards in [
        "  if (arg_0 != 417) goto L_exit;\n",
        "  if (arg_0 != 417) {\n    goto L_exit;\n  }\n",
        "  if (arg_0 == 417) {\n    before();\n  } else {\n    goto L_exit;\n  }\n",
    ] {
        let source = format!("void demo(u64 arg_0) {{\n{guards}  target();\n  ignored();\nL_exit:\n}}\n");
        let slice = rendered(&source, "target()")?;
        assert!(slice.contains("417") && slice.contains("goto L_exit;") && slice.contains("L_exit: ;"), "{slice}");
        assert!(!slice.contains("ignored()"), "{slice}");
        assert_eq!(slice.matches('{').count(), slice.matches('}').count(), "{slice}");
    }
    let direct = rendered(
        "void demo(void) {\n  goto L_exit; /* @xref_slice_target */\nL_unused:\n  ignored();\nL_exit:\n}\n",
        "selected",
    )?;
    assert!(direct.contains("goto L_exit;") && direct.contains("L_exit: ;"), "{direct}");
    assert!(!direct.contains("L_unused:") && !direct.contains("ignored()"), "{direct}");
    Ok(())
}

#[test]
fn a_loop_keeps_the_lines_that_leave_it_or_go_on() -> Result<(), Box<dyn std::error::Error>> {
    let source = "void demo(u64 arg_0) {
  u64 v_1 = arg_0;
  u64 v_2 = 0;
  while (1) {
    switch (v_1) {
      case 1 (0x1):
        ignored();
        break;
    }
    do {
      if (v_1 == 3) break;
      v_1 = (v_1 + 1);
    } while (v_1 != 9);
    target(v_1);
    v_2 = next();
    if (v_2 == 7) {
      noted();
      break;
    }
    if (v_2 == 6) continue;
    if (v_2 == 5) break;
  }
}
";
    let slice = rendered(source, "target(")?;
    let whole = "      case 1 (0x1):\n        target(1);\n        break;\n      case 2 (0x2):";
    let switch = "void demo(u64 arg_0) {
  u64 v_1 = arg_0;
  while (v_1 != 0) {
    ignored();
    switch (v_1) {
      case 1 (0x1):
        target(1);
        break;
      case 2 (0x2):
        ignored();
        continue;
      default:
        ignored();
        break;
    }
    v_2 = next();
    v_1 = v_2;
  }
}
";
    let arms = rendered(switch, "target(")?;
    assert!(arms.contains(whole) && arms.contains("        continue;\n"), "{arms}");
    assert!(!arms.contains("ignored"), "{arms}");
    for kept in [
        "while (1) {",
        "      if (v_1 == 3) break;",
        "v_2 = next();",
        "if (v_2 == 7) {\n      break;",
        "    if (v_2 == 6) continue;",
        "    if (v_2 == 5) break;",
    ] {
        assert!(slice.contains(kept), "{kept}: {slice}");
    }
    assert!(!slice.contains("switch") && !slice.contains("ignored") && !slice.contains("noted"), "{slice}");
    Ok(())
}

/// #477: what a pass of a loop sets behind the target, the next pass reads.
#[test]
fn a_value_for_the_next_pass_of_a_loop_stays() -> Result<(), Box<dyn std::error::Error>> {
    let slice = rendered(
        "u64 demo(u32 arg_0) {
  u64 v_1; /* rax */
  u32 v_2 = arg_0;
  u32 v_3 = 0;
  while (v_2 != 0) {
    v_2 = next();
    v_3 = (v_3 + 1);
    v_1 = target(7);
    ignored(v_3);
  }
  return v_1;
}
",
        "target(",
    )?;
    let body = "  while (v_2 != 0) {\n    v_2 = next();\n    v_1 = target(7);\n  }\n}\n";
    assert!(slice.ends_with(body) && slice.contains("  u32 v_2 = arg_0;\n") && !slice.contains("v_3"), "{slice}");
    Ok(())
}

#[test]
fn a_variable_keeps_its_type_without_a_value_nobody_reads() -> Result<(), Box<dyn std::error::Error>> {
    let source = "void demo(u64 arg_0) {\n  u64 v_1; /* rax */\n  u32 v_2 = first();\n  v_1 = 3;\n  v_2 = second();\n  target(v_2);\n}\n";
    let slice = rendered(source, "target(")?;
    assert!(slice.contains("{\n  u32 v_2;\n  v_2 = second();\n  target(v_2);\n}\n"), "{slice}");
    Ok(())
}

/// A `return` ends the loop around the target. Its value is of no use to the target.
#[test]
fn a_return_stays_without_a_value_the_slice_does_not_explain() -> Result<(), Box<dyn std::error::Error>> {
    let source = "u64 demo(u64 arg_0) {
  u64 v_1 = 0;
  u64 v_2 = arg_0;
  while (1) {
    v_2 = step(v_2);
    v_1 = (v_1 + 1);
    if (v_2 == 3) return v_2;
    if (v_2 == 4) return 4;
    if (v_2 == 5) {
      return report(v_1, \"/* ; */\"); /* callers ignore rax */
    }
    target(v_2);
  }
}
";
    let slice = rendered(source, "target(")?;
    for kept in ["if (v_2 == 3) return v_2;", "return 4;", "      return /* ... */; /* callers ignore rax */"] {
        assert!(slice.contains(kept), "{kept}: {slice}");
    }
    assert!(!slice.contains("v_1"), "{slice}");
    let whole = rendered(source, "report(")?;
    assert!(whole.contains("return report(v_1,") && whole.contains("v_1 = (v_1 + 1);"), "{whole}");
    assert!(!whole.contains("target"), "{whole}");
    Ok(())
}

#[test]
fn every_condition_of_an_else_if_decides() -> Result<(), Box<dyn std::error::Error>> {
    let source = "void demo(u64 arg_0) {
  if (arg_0 == 1) {
    v_1 = 1;
  } else if (arg_0 == 2) {
    ignored();
  } else {
    target(3);
  }
  v_1 = 5;
  done(v_1);
}
";
    let slice = rendered(source, "target(")?;
    assert!(
        slice.contains("  if (arg_0 == 1) {\n  } else if (arg_0 == 2) {\n  } else {\n    target(3);\n  }\n"),
        "{slice}"
    );
    // The last copy is the target: what it reads stays, though it changes nothing.
    let copies = rendered("void demo(u64 arg_0) {\n  v_1 = arg_0;\n  v_2 = v_1;\n  v_1 = v_2;\n}\n", "v_1 = v_2;")?;
    assert!(copies.contains("  v_1 = arg_0;\n  v_2 = v_1;\n  v_1 = v_2;\n"), "{copies}");
    Ok(())
}

#[test]
fn a_register_that_comes_back_from_the_stack_brings_no_condition() -> Result<(), Box<dyn std::error::Error>> {
    let slice = rendered(
        "void demo(u64 arg_0) {
  u64 v_1 = arg_0;
  slot_8 = v_1;
  do {
    if (v_2 != 0) {
      v_2 = other(v_2);
      v_1 = slot_8;
    }
    target(v_1);
  } while (more() != 0);
}
",
        "target(",
    )?;
    assert!(!slice.contains("v_2") && !slice.contains("slot_8") && slice.contains("while (more() != 0);"), "{slice}");
    Ok(())
}

#[test]
fn a_call_gets_the_whole_object_and_a_return_ends_a_loop() -> Result<(), Box<dyn std::error::Error>> {
    let slice = rendered(
        "void demo(u64 arg_0) {
  slot_20 = 1;
  slot_28 = arg_0;
  slot_40 = 2;
  while (1) {
    target(&slot_20);
    if (step(&slot_28) == 0) {
      ignored();
      return;
    }
  }
}
",
        "target(",
    )?;
    for kept in ["slot_20 = 1;", "slot_28 = arg_0;", "if (step(&slot_28) == 0) {\n      return;\n    }"] {
        assert!(slice.contains(kept), "{kept}: {slice}");
    }
    // Nothing says where the objects of the two calls end: `&slot_28` can be a part of the first (#521).
    assert!(slice.contains("slot_40 = 2;") && !slice.contains("ignored"), "{slice}");
    assert!(!slice.contains("objects that its calls get"), "{slice}");
    // `fill` leaves something in the object that only `target` reads.
    let calls = "void demo(void) {\n  fill(&slot_20, 1);\n  slot_20 = 2;\n  other(&slot_40);\n  target(&slot_20);\n}\n";
    let slice = rendered(calls, "target(")?;
    assert!(slice.contains("fill(&slot_20, 1);") && !slice.contains("other("), "{slice}");
    assert!(slice.contains("&slot_20 up to slot_40"), "the next address ends an object: {slice}");
    Ok(())
}

#[test]
fn goto_text_in_literals_and_multiline_comments_is_not_control_flow() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"/* goto L_fake;
L_fake:
*/
const void *demo(void) {
  /* note
  if (arg_0) goto L_fake;
  */
  // goto L_fake;
  return "goto L_fake; with an escaped quote: \"";
L_fake:
  ignored();
}
"#;
    let slice = rendered(source, "escaped quote")?;
    assert!(slice.contains("return \"goto L_fake;"), "{slice}");
    assert!(!slice.contains("L_fake:") && !slice.contains("ignored()"), "{slice}");
    Ok(())
}

#[test]
fn empty_sink_terminator_precedes_trailing_comments() -> Result<(), Box<dyn std::error::Error>> {
    for label in [
        "L_exit: // sink",
        "/* note: */ L_exit: /* sink */",
        "L_exit /* marker */ : // sink",
        "/* 注: */ L_exit: // τέλος",
    ] {
        let source = format!("void demo(void) {{\n  goto L_exit; /* @xref_slice_target */\n{label}\n}}\n");
        let slice = rendered(&source, "selected")?;
        assert!(slice.contains(": ;"), "null statement must be outside comments:\n{slice}");
    }
    Ok(())
}

#[test]
fn default_switch_label_stays_with_its_selected_statement() -> Result<(), Box<dyn std::error::Error>> {
    let slice =
        rendered("void demo(u64 arg_0) {\n  switch (arg_0) {\n    default:\n      target();\n  }\n}\n", "target()")?;
    assert!(slice.contains("default:"), "switch default guard was lost:\n{slice}");
    Ok(())
}

#[test]
fn slices_reaching_defs_skip_flags_balanced_braces_and_exact_call_ip() {
    let mut data = vec![0u8; 0x100];
    let code: &[u8] = &[
        0x48, 0x89, 0xfb, 0x48, 0xc7, 0xc1, 0x2a, 0x00, 0x00, 0x00, 0x48, 0x89, 0x0e, 0x48, 0x85, 0xdb, 0x74, 0x06,
        0x48, 0x8d, 0x43, 0x05, 0xc3, 0x31, 0xc0, 0xc3,
    ];
    data[..code.len()].copy_from_slice(code);
    data[0x40..0x43].copy_from_slice(&[0x89, 0xf8, 0xc3]);
    let f2: &[u8] = &[
        0x53, 0x48, 0x89, 0xfb, 0x48, 0x85, 0xf6, 0x74, 0x0c, 0x48, 0x83, 0xfa, 0x09, 0x74, 0x1a, 0x48, 0x83, 0xc3,
        0x01, 0xeb, 0x09, 0x48, 0x81, 0xf9, 0xa1, 0x01, 0x00, 0x00, 0x75, 0x0b, 0x48, 0x89, 0xdf, 0xe8, 0xca, 0xff,
        0xff, 0xff, 0x48, 0x01, 0xc3, 0xbf, 0x63, 0x00, 0x00, 0x00, 0xe8, 0xbd, 0xff, 0xff, 0xff, 0x48, 0x85, 0xc0,
        0x74, 0x04, 0x48, 0x83, 0xc0, 0x01, 0x48, 0x01, 0xd8, 0x5b, 0xc3,
    ];
    data[0x50..0x50 + f2.len()].copy_from_slice(f2);
    let image = Image {
        data,
        segments: vec![Segment { va: 0x1000, offset: 0, size: 0x100 }],
        functions: vec![0x1000..0x1000 + code.len() as u64, 0x1040..0x1043, 0x1050..0x1050 + f2.len() as u64],
        pointers: Vec::new(),
        imports: Vec::new(),
        symbols: Vec::new(),
        metadata: crate::image_format::Metadata::default(),
    };
    let mut out = Vec::new();
    assert!(slice_fn(&image, "0x1000", "arg_0 + 5", false, &mut out).is_ok());
    let s = String::from_utf8_lossy(&out);
    assert!(s.contains("arg_0") && s.contains("if (") && !s.contains("42"), "{s}");
    assert!(slice_fn(&image, "0x1000", "nonexistent_token", false, &mut out).is_err());

    out.clear();
    assert!(slice_fn(&image, "0x1050", "0x1071", false, &mut out).is_ok());
    let s2 = String::from_utf8_lossy(&out);
    let opens = s2.chars().filter(|&c| c == '{').count();
    let closes = s2.chars().filter(|&c| c == '}').count();
    assert_eq!(opens, closes, "unbalanced braces:\n{s2}");
    assert!(s2.contains("u8 skip_1079 = 0;") && s2.contains("417") && !s2.contains("fn_1040(99)"), "{s2}");

    out.clear();
    assert!(slice_fn_with_mode(&image, "0x1050", "0x1071", false, true, &mut out).is_ok());
    let raw = String::from_utf8_lossy(&out);
    assert!(raw.contains("417") && raw.contains("goto L_1079;") && raw.contains("L_1079:"), "{raw}");
    assert!(!raw.contains("fn_1040(99)"), "{raw}");
    assert_eq!(raw.matches('{').count(), raw.matches('}').count(), "{raw}");

    out.clear();
    assert!(slice_fn(&image, "0x1050", "fn_1040(99)", false, &mut out).is_ok());
    let s3 = String::from_utf8_lossy(&out);
    assert_eq!(s3.chars().filter(|&c| c == '{').count(), s3.chars().filter(|&c| c == '}').count(), "{s3}");
}

#[test]
fn field_slice_target_parsing_and_display() -> Result<(), Box<dyn std::error::Error>> {
    use crate::slice_parse::FieldSliceTarget;
    use iced_x86::Register;

    let t = FieldSliceTarget::parse("+0x10 of rax@0x1000").ok_or("valid target")?;
    assert_eq!(t.offset, 16);
    assert_eq!(t.reg, Register::RAX);
    assert_eq!(t.va, 0x1000);
    assert_eq!(t.to_string(), "+0x10 of rax@0x1000");

    let t2 = FieldSliceTarget::parse("-0x8 of rbp@0x2000").ok_or("valid negative")?;
    assert_eq!(t2.offset, -8);
    assert_eq!(t2.reg, Register::RBP);
    assert_eq!(t2.va, 0x2000);
    assert_eq!(t2.to_string(), "-0x8 of rbp@0x2000");

    let t3 = FieldSliceTarget::parse("0x18 of rdi@1000").ok_or("valid positive")?;
    assert_eq!(t3.offset, 24);
    assert_eq!(t3.reg, Register::RDI);
    assert_eq!(t3.va, 0x1000);

    assert!(FieldSliceTarget::parse("fn_1040").is_none());
    assert!(FieldSliceTarget::parse("0x1000").is_none());
    assert!(FieldSliceTarget::parse("+0x10 of ").is_none());
    Ok(())
}

#[test]
fn slice_to_field_isolates_target_chain_and_marks_may_alias() -> Result<(), Box<dyn std::error::Error>> {
    let code: &[u8] = &[
        0x48, 0x89, 0xfb, // 0x1000: mov rbx, rdi
        0xc7, 0x47, 0x10, 0x2a, 0x00, 0x00, 0x00, // 0x1003: mov dword ptr [rdi+0x10], 42 (target field 0x10)
        0xc7, 0x47, 0x20, 0x63, 0x00, 0x00, 0x00, // 0x100a: mov dword ptr [rdi+0x20], 99 (other field 0x20)
        0xc7, 0x44, 0x24, 0x08, 0x4d, 0x00, 0x00,
        0x00, // 0x1011: mov dword ptr [rsp+8], 77 (unrelated stack local)
        0x48, 0x8d, 0x57, 0x08, // 0x1019: lea rdx, [rdi+8]
        0x8b, 0x42, 0x08, // 0x101d: mov eax, [rdx+8] (field 0x10 via lea)
        0x83, 0xc0, 0x05, // 0x1020: add eax, 5 (dep on eax)
        0x89, 0x43, 0x10, // 0x1023: mov [rbx+0x10], eax (field 0x10 via rbx)
        0x8b, 0x4f, 0x20, // 0x1026: mov ecx, [rdi+0x20] (other field 0x20)
        0x83, 0xc1, 0x0a, // 0x1029: add ecx, 10
        0x89, 0x4f, 0x20, // 0x102c: mov [rdi+0x20], ecx (other field 0x20)
        0xc7, 0x46, 0x10, 0x58, 0x00, 0x00, 0x00, // 0x102f: mov dword ptr [rsi+0x10], 88 (may-alias via rsi)
        0xc7, 0x46, 0x28, 0x31, 0x00, 0x00,
        0x00, // 0x1036: mov dword ptr [rsi+0x28], 49 (other pointer, other offset)
        0xc3, // 0x103d: ret
    ];
    let mut data = vec![0x90u8; 0x100];
    data[..code.len()].copy_from_slice(code);
    let image = Image {
        data,
        segments: vec![Segment { va: 0x1000, offset: 0, size: 0x100 }],
        functions: std::iter::once(0x1000..0x1000 + u64::try_from(code.len()).unwrap_or_default()).collect(),
        pointers: Vec::new(),
        imports: Vec::new(),
        symbols: Vec::new(),
        metadata: crate::image_format::Metadata::default(),
    };

    let mut out = Vec::new();
    slice_fn(&image, "0x1000", "+0x10 of rdi@0x1000", false, &mut out)?;
    let s = String::from_utf8(out)?;
    assert!(s.contains("42"), "target field write missing:\n{s}");
    assert!(s.contains("may-alias"), "may-alias marker missing:\n{s}");
    assert!(!s.contains("99"), "unrelated field +0x20 must be excluded:\n{s}");
    assert!(!s.contains("77"), "unrelated local stack write must be excluded:\n{s}");
    assert!(!s.contains("49"), "another pointer at a different offset cannot alias the field:\n{s}");

    let mut out_fields = Vec::new();
    slice_fn(&image, "0x1000", "+0x10 of rdi@0x1000", true, &mut out_fields)?;
    let sf = String::from_utf8(out_fields)?;
    assert!(sf.contains("f_10") || sf.contains("42"), "sugared field 0x10 missing:\n{sf}");
    assert!(!sf.contains("99"), "unrelated field 0x20 in sugared output:\n{sf}");

    let mut out_lea = Vec::new();
    slice_fn(&image, "0x1000", "+0x08 of rdx@0x1019", false, &mut out_lea)?;
    let sl = String::from_utf8(out_lea)?;
    assert!(sl.contains("42") && !sl.contains("99"), "lea-relative target slice mismatch:\n{sl}");

    Ok(())
}

#[test]
fn every_comment_line_above_a_kept_call_stays() -> Result<(), Box<dyn std::error::Error>> {
    let source = "void demo(void) {\n  slot_0 = 1;\n  slot_8 = 2;\n  /* fn_15bf60: calls fn_15bfdc */\n  /* &slot_0 passes the object stored above: slot_0 = 1, slot_8 = 2 */\n  target(&slot_0);\n}\n";
    let slice = rendered(source, "target(")?;
    assert!(slice.contains("/* fn_15bf60: calls fn_15bfdc */"), "{slice}");
    assert!(slice.contains("/* &slot_0 passes the object stored above"), "{slice}");
    Ok(())
}
