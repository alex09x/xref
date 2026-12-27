/*
 * XRef — tests of Free Pascal classes (#276)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use std::collections::HashMap;

use super::typed::Value;
use super::{Class, Classes, Field, Property, method_class, typed};

type Properties<'a> = &'a [(&'a str, Option<u64>, Option<u64>)];

fn class(
    vmt: u64,
    name: &str,
    parent: Option<u64>,
    properties: Properties<'_>,
    fields: &[(&str, u64, Option<u64>)],
) -> Class {
    Class {
        vmt,
        name: name.to_owned(),
        instance_size: 0x40,
        parent,
        unit: None,
        type_info: vmt + 0x1000,
        properties: properties
            .iter()
            .map(|&(name, read, write)| Property { name: name.to_owned(), read, write, type_info: None })
            .collect(),
        fields: fields
            .iter()
            .map(|&(name, offset, class)| Field { name: name.to_owned(), offset, type_info: None, class })
            .collect(),
        methods: Vec::new(),
        published: Vec::new(),
    }
}

fn classes(list: Vec<Class>) -> Classes {
    let by_name = list.iter().map(|class| (class.name.clone(), class.vmt)).collect();
    let by_type: HashMap<u64, u64> = list.iter().map(|class| (class.type_info, class.vmt)).collect();
    Classes { all: list.into_iter().map(|class| (class.vmt, class)).collect(), by_name, by_type, ..Classes::default() }
}

#[test]
fn fields_come_from_the_class_and_its_ancestors() {
    let classes = classes(vec![
        class(0x100, "TShape", None, &[("Scale", Some(8), Some(8)), ("Limit", Some(0x10), None)], &[]),
        class(0x200, "TCircle", Some(0x100), &[("Radius", Some(0x18), Some(0x18)), ("Size", None, Some(0x10))], &[]),
    ]);
    let names: Vec<_> = classes.fields(0x200).into_iter().map(|(offset, member)| (offset, member.name)).collect();
    // The class's own property wins at a field an ancestor's also uses.
    assert_eq!(names, [(8, "Scale"), (0x10, "Size"), (0x18, "Radius")]);
    assert_eq!(classes.lineage(0x200).map(|class| class.name.as_str()).collect::<Vec<_>>(), ["TCircle", "TShape"]);
    assert_eq!(method_class(&classes, "TCircle.Area").map(|class| class.vmt), Some(0x200));
    // A routine nested in a method gets the method's frame, not the object.
    assert!(method_class(&classes, "TCircle.Area.Inner").is_none());
    assert!(method_class(&classes, "Total").is_none());
}

#[test]
fn field_names_follow_class_fields_and_temporaries() {
    let classes = classes(vec![
        class(0x100, "TMarket", None, &[], &[("FPrice", 0x10, None)]),
        // A field the RTTI names wins over a property using the same field.
        class(
            0x200,
            "TBot",
            None,
            &[("Market", Some(0x18), None)],
            &[("FMarket", 0x18, Some(0x100)), ("FStep", 0x20, None)],
        ),
    ]);
    let text = "\
  f64 a = *(f64 *)(*(u64 *)(arg_0 + 0x18) + 16) * *(f64 *)(arg_0 + 32);
  void *v_3 = *(u64 *)(arg_0 + 24);
  f64 b = *(f64 *)(v_3 + 0x10);
  v_4 = *(u64 *)(arg_0 + 24);
  v_4 = arg_1;
  f64 c = *(f64 *)(v_4 + 0x10);
";
    assert_eq!(
        typed::name_fields(text, &classes, Some(0x200)),
        "\
  f64 a = arg_0->FMarket->FPrice * arg_0->FStep;
  void *v_3 = arg_0->FMarket;
  f64 b = v_3->FPrice;
  v_4 = arg_0->FMarket;
  v_4 = arg_1;
  f64 c = *(f64 *)(v_4 + 0x10);
"
    );
}

#[test]
fn a_field_table_names_published_and_extended_fields() {
    use crate::image::{Image, Segment};
    let base = 0x1000_u64;
    let mut data = vec![0_u8; 0x200];
    let put = |data: &mut Vec<u8>, at: u64, bytes: &[u8]| {
        let at = usize::try_from(at - base).unwrap_or_default();
        data[at..at + bytes.len()].copy_from_slice(bytes);
    };
    // Names as short strings.
    put(&mut data, 0x1100, b"\x05FName");
    put(&mut data, 0x1110, b"\x07FMarket");
    put(&mut data, 0x1120, b"\x05FStep");
    // `ClassTab`: one class, through the variable at 0x1180 holding its VMT 0x1300.
    put(&mut data, 0x1170, &1_u16.to_le_bytes());
    put(&mut data, 0x1172, &0x1180_u64.to_le_bytes());
    put(&mut data, 0x1180, &0x1300_u64.to_le_bytes());
    // The table: one published field (offset 8, the first class, `FName`), then two extended entries.
    let table = 0x1000_u64;
    put(&mut data, table, &1_u16.to_le_bytes());
    put(&mut data, table + 2, &0x1170_u64.to_le_bytes());
    put(&mut data, table + 10, &8_u64.to_le_bytes());
    put(&mut data, table + 18, &1_u16.to_le_bytes());
    put(&mut data, table + 20, b"\x05FName");
    let extended = table + 26;
    put(&mut data, extended, &2_u16.to_le_bytes());
    for (index, (offset, name)) in [(0x18_u64, 0x1110_u64), (0x20, 0x1120)].into_iter().enumerate() {
        let entry = extended + 2 + index as u64 * 33;
        put(&mut data, entry, &offset.to_le_bytes());
        put(&mut data, entry + 17, &name.to_le_bytes());
    }
    let image = Image { data, segments: vec![Segment { va: base, offset: 0, size: 0x200 }], ..Image::default() };
    let fields = super::rtti::field_table(&image, table, 0x40);
    let read: Vec<_> = fields.iter().map(|field| (field.name.as_str(), field.offset, field.class)).collect();
    assert_eq!(read, [("FName", 8, Some(0x1300)), ("FMarket", 0x18, None), ("FStep", 0x20, None)]);
    // An offset past the instance: not an extended table, the published field stays.
    assert_eq!(super::rtti::field_table(&image, table, 0x10).len(), 1);
}

#[test]
fn a_method_table_names_published_methods() {
    use crate::image::{Image, Segment};
    let mut data = vec![0_u8; 0x80];
    // Two entries: `Click` and `Paint`, each a name pointer and code in 0x2000..0x3000.
    data[..4].copy_from_slice(&2_u32.to_le_bytes());
    for (index, (name, code)) in [(0x1040_u64, 0x2000_u64), (0x1050, 0x2100)].into_iter().enumerate() {
        let at = 4 + index * 16;
        data[at..at + 8].copy_from_slice(&name.to_le_bytes());
        data[at + 8..at + 16].copy_from_slice(&code.to_le_bytes());
    }
    data[0x40..0x46].copy_from_slice(b"\x05Click");
    data[0x50..0x56].copy_from_slice(b"\x05Paint");
    let image = Image { data, segments: vec![Segment { va: 0x1000, offset: 0, size: 0x80 }], ..Image::default() };
    let code = vec![0x2000..0x3000, 0x4000..0x4010];
    let methods = super::rtti::method_table(&image, 0x1000, &code);
    assert_eq!(methods, [("Click".to_owned(), 0x2000), ("Paint".to_owned(), 0x2100)]);
    // Code outside every code range: not a table.
    let elsewhere = vec![0x5000..0x6000, 0x7000..0x7010];
    assert_eq!(super::rtti::method_table(&image, 0x1000, &elsewhere), Vec::new());
}

#[test]
fn record_fields_and_as_casts_read_by_name() {
    use super::rtti::Record;
    let field = |name: &str, offset: u64, type_info: Option<u64>, class: Option<u64>| Field {
        name: name.to_owned(),
        offset,
        type_info,
        class,
    };
    let mut bot = class(0x200, "TBot", None, &[], &[("FStep", 0x58, None)]);
    bot.fields.push(field("Content", 0x28, Some(0x5000), None));
    let mut classes = classes(vec![class(0x100, "TMarket", None, &[], &[("FPrice", 0x10, None)]), bot]);
    // TContent (0x30 bytes): Market, a TMarket; Found; Inner, a TInner record (0x10 bytes) with Count.
    classes.records.insert(
        0x5000,
        Record {
            name: "TContent".to_owned(),
            init: 0,
            size: 0x30,
            fields: vec![
                field("Market", 0, Some(0x1100), Some(0x100)),
                field("Found", 8, None, None),
                field("Inner", 0x10, Some(0x6000), None),
            ],
        },
    );
    classes.records.insert(
        0x6000,
        Record { name: "TInner".to_owned(), init: 0, size: 0x10, fields: vec![field("Count", 8, None, None)] },
    );
    let text = "\
  void *ptr_1 = $fpc_do_as(0x100, arg_1);
  f64 a = *(f64 *)(ptr_1 + 0x10);
  u8 b = *(u8 *)(arg_0 + 0x30);
  u64 c = *(u64 *)(arg_0 + 0x40);
  u64 d = *(u64 *)(arg_0 + 0x50);
  f64 e = *(f64 *)(*(u64 *)(arg_0 + 0x28) + 0x10);
  u64 f = *(u64 *)(arg_0 + 0x58) + *(u64 *)(arg_0 + 0x60);
";
    assert_eq!(
        typed::name_fields(text, &classes, Some(0x200)),
        "\
  void *ptr_1 = $fpc_do_as(0x100, arg_1);
  f64 a = ptr_1->FPrice;
  u8 b = arg_0->Content.Found;
  u64 c = arg_0->Content.Inner.Count;
  u64 d = arg_0->Content.f_28;
  f64 e = arg_0->Content.Market->FPrice;
  u64 f = arg_0->FStep + *(u64 *)(arg_0 + 0x60);
"
    );
    // Outside a method only the cast is known.
    let cast = "  void *v_1 = fpc_do_as(0x100, arg_0);\n  f64 a = *(f64 *)(v_1 + 16);\n";
    assert_eq!(
        typed::name_fields(cast, &classes, None),
        "  void *v_1 = fpc_do_as(0x100, arg_0);\n  f64 a = v_1->FPrice;\n"
    );
    // Delphi passes the object first and the class second.
    let delphi = "  void *v_2 = System.@AsClass(arg_0, 0x100);\n  f64 a = *(f64 *)(v_2 + 16);\n";
    assert_eq!(
        typed::name_fields(delphi, &classes, None),
        "  void *v_2 = System.@AsClass(arg_0, 0x100);\n  f64 a = v_2->FPrice;\n"
    );
    // ... usually as a load of the VMT's self pointer, 0xc8 below it.
    let through_self = "  void *v_3 = System.@AsClass(arg_0, *(u64 *)0x38);\n  f64 a = *(f64 *)(v_3 + 16);\n";
    assert_eq!(
        typed::name_fields(through_self, &classes, None),
        "  void *v_3 = System.@AsClass(arg_0, *(u64 *)0x38);\n  f64 a = v_3->FPrice;\n"
    );
}

#[test]
fn a_record_rtti_gives_its_size_and_fields() {
    use crate::image::{Image, Segment};
    let base = 0x1000_u64;
    let mut data = vec![0_u8; 0x300];
    let put = |data: &mut Vec<u8>, at: u64, bytes: &[u8]| {
        let at = usize::try_from(at - base).unwrap_or_default();
        data[at..at + bytes.len()].copy_from_slice(bytes);
    };
    // FPC 3.3: kind, name, an attribute table, `RecInitInfo` (a tkRecord of the same name at
    // 0x1100), `RecSize`, one managed field, then two extended entries.
    put(&mut data, 0x1000, b"\x0d\x08TContent");
    put(&mut data, 0x1100, b"\x0d\x08TContent");
    put(&mut data, 0x1140, b"\x06Market");
    put(&mut data, 0x1150, b"\x05Found");
    put(&mut data, 0x1012, &0x1100_u64.to_le_bytes());
    put(&mut data, 0x101a, &0x30_u32.to_le_bytes());
    put(&mut data, 0x101e, &1_u32.to_le_bytes());
    put(&mut data, 0x1032, &2_u16.to_le_bytes());
    for (index, (offset, name)) in [(0_u64, 0x1140_u64), (8, 0x1150)].into_iter().enumerate() {
        let entry = 0x1034 + index as u64 * 33;
        put(&mut data, entry, &offset.to_le_bytes());
        put(&mut data, entry + 17, &name.to_le_bytes());
    }
    // FPC 3.2: no attribute table and no extended entries.
    put(&mut data, 0x1200, b"\x0d\x08TContent");
    put(&mut data, 0x120a, &0x1100_u64.to_le_bytes());
    put(&mut data, 0x1212, &0x10_u32.to_le_bytes());
    let image = Image { data, segments: vec![Segment { va: base, offset: 0, size: 0x300 }], ..Image::default() };
    let read = |at: u64| {
        super::rtti::record(&image, at).map(|record| {
            let fields: Vec<_> = record.fields.iter().map(|field| (field.name.clone(), field.offset)).collect();
            (record.name, record.size, fields)
        })
    };
    let named = vec![("Market".to_owned(), 0), ("Found".to_owned(), 8)];
    assert_eq!(read(0x1000), Some(("TContent".to_owned(), 0x30, named)));
    assert_eq!(read(0x1200), Some(("TContent".to_owned(), 0x10, Vec::new())));
    // Not a record: the kind byte of the name.
    assert!(super::rtti::record(&image, 0x1140).is_none());
}

/// #328 and #329: the address of a field (`&arg_0->Content`, a var parameter), reads through a
/// temporary holding a record's address, a typed-pointer field, and a temporary that holds several
/// values in turn, typed by the assignment that reaches each line.
#[test]
fn addresses_pointers_and_temporaries_reused_for_several_values() {
    use super::rtti::Record;
    let field = |name: &str, offset: u64, type_info: Option<u64>, class: Option<u64>| Field {
        name: name.to_owned(),
        offset,
        type_info,
        class,
    };
    let mut bot = class(0x200, "TBot", None, &[], &[("SellPrice", 0x58, None)]);
    bot.fields.push(field("Content", 0x28, Some(0x5000), None));
    // `Order: ^TOrder`: its RTTI at 0x7000 points to TOrder's at 0x8000.
    bot.fields.push(field("Order", 0x60, Some(0x7000), None));
    let mut classes = classes(vec![bot]);
    classes.records.insert(
        0x5000,
        Record { name: "TContent".to_owned(), init: 0, size: 0x30, fields: vec![field("Found", 8, None, None)] },
    );
    classes.records.insert(
        0x8000,
        Record {
            name: "TOrder".to_owned(),
            init: 0,
            size: 0x90,
            fields: vec![field("Price", 0x50, None, None), field("Closed", 0x81, None, None)],
        },
    );
    classes.pointers.insert(0x7000, 0x8000);
    let text = "\
  void *ptr_1 = (arg_0 + 0x28);
  if (*(u8 *)(ptr_1 + 8) == 0) {
    ptr_1 = *(u64 *)(arg_0 + 0x60);
    f64 a = *(f64 *)(ptr_1 + 0x50) + *(f64 *)(arg_0->Order + 0x50);
  }
  Grow(v_3, arg_0 + 0x58);
  ptr_1 = arg_1;
  u8 b = *(u8 *)(ptr_1 + 8);
  ptr_2 = (arg_0 + 0x28);
  while (x) {
    u8 c = *(u8 *)(ptr_2 + 8);
    ptr_2 = arg_1;
  }
  void *ptr_3 = (arg_0 + 0x28);
  if (x) {
    ptr_3 = 0;
  } else {
    u8 d = *(u8 *)(ptr_3 + 8);
  }
  u8 e = *(u8 *)(ptr_3 + 8);
";
    assert_eq!(
        typed::name_fields(text, &classes, Some(0x200)),
        "\
  void *ptr_1 = &arg_0->Content;
  if (ptr_1->Found == 0) {
    ptr_1 = arg_0->Order;
    f64 a = ptr_1->Price + arg_0->Order->Price;
  }
  Grow(v_3, &arg_0->SellPrice);
  ptr_1 = arg_1;
  u8 b = *(u8 *)(ptr_1 + 8);
  ptr_2 = &arg_0->Content;
  while (x) {
    u8 c = *(u8 *)(ptr_2 + 8);
    ptr_2 = arg_1;
  }
  void *ptr_3 = &arg_0->Content;
  if (x) {
    ptr_3 = 0;
  } else {
    u8 d = ptr_3->Found;
  }
  u8 e = *(u8 *)(ptr_3 + 8);
"
    );
}

#[test]
fn a_typed_pointer_rtti_names_its_target() {
    use crate::image::{Image, Segment};
    let base = 0x1000_u64;
    let mut data = vec![0_u8; 0x100];
    let put = |data: &mut Vec<u8>, at: u64, bytes: &[u8]| {
        let at = usize::try_from(at - base).unwrap_or_default();
        data[at..at + bytes.len()].copy_from_slice(bytes);
    };
    // The target: a record's RTTI at 0x1000. `POrder` at 0x1040: tkPointer (29), its name, an
    // attribute table, then `RefType`, the variable at 0x1080 holding the target's address.
    put(&mut data, 0x1000, b"\x0d\x06TOrder");
    put(&mut data, 0x1040, b"\x1d\x06POrder");
    put(&mut data, 0x1050, &0x1080_u64.to_le_bytes());
    put(&mut data, 0x1080, &0x1000_u64.to_le_bytes());
    let image = Image { data, segments: vec![Segment { va: base, offset: 0, size: 0x100 }], ..Image::default() };
    assert_eq!(super::rtti::pointer_target(&image, 0x1040), Some(0x1000));
    assert_eq!(super::rtti::pointer_target(&image, 0x1000), None);
}

/// #342: a dynamic array's RTTI reads as `TypeInfo(TBytes)` in the pseudo-C, a VMT as its class,
/// and an address that is neither stays a number.
#[test]
fn rtti_addresses_read_as_type_info() {
    use crate::image::{Image, Segment};
    let mut data = vec![0_u8; 0x40];
    data[..8].copy_from_slice(b"\x15\x06TBytes");
    data[0x10..0x18].copy_from_slice(b"\x01\x06TBytes");
    let mut image = Image { data, segments: vec![Segment { va: 0x1000, offset: 0, size: 0x40 }], ..Image::default() };
    image.metadata.pascal = crate::image_format::Pascal::Fpc;
    assert_eq!(super::rtti::type_info_name(&image, 0x1000).as_deref(), Some("TBytes"));
    // An integer's RTTI is not what code passes to the runtime; unaligned is no RTTI.
    assert_eq!(super::rtti::type_info_name(&image, 0x1010), None);
    assert_eq!(super::rtti::type_info_name(&image, 0x1001), None);
}

/// A call through the VMT of an object whose class is known names that class's method and those of
/// the classes inheriting from it; the object is followed through temporaries.
#[test]
fn a_virtual_call_on_an_object_of_a_known_class_names_its_method() {
    use super::slot_note;
    use super::typed::name_typed;
    use crate::image::Image;
    let with = |mut class: Class, methods: &[u64]| {
        class.methods = methods.to_vec();
        class
    };
    let classes = classes(vec![
        with(class(0x100, "TShape", None, &[], &[]), &[0x10, 0x20]),
        with(class(0x200, "TCircle", Some(0x100), &[], &[("Owner", 8, Some(0x300))]), &[0x10, 0x21]),
        with(class(0x280, "TRing", Some(0x200), &[], &[]), &[0x10, 0x22]),
        with(class(0x300, "TForm", None, &[], &[]), &[0x30, 0x31]),
    ]);
    let symbols = [
        (0x20, "TShape.Area"),
        (0x21, "TCircle.Area"),
        (0x22, "TRing.Area"),
        (0x30, "TForm.Show"),
        (0x31, "TForm.Hide"),
    ];
    let image = Image { symbols: symbols.map(|(at, name)| (at, name.to_owned())).to_vec(), ..Image::default() };
    let note = |object| slot_note(&image, &classes, 0x68, object).map(|note| note.text).unwrap_or_default();
    assert_eq!(note(None), "virtual slot 1 (+0x68, NewInstance): TShape.Area, TCircle.Area, TRing.Area, TForm.Hide");
    assert_eq!(
        note(Some(Value::Object(0x200))),
        "virtual slot 1 (+0x68, NewInstance) of TCircle: TCircle.Area, overridden by TRing.Area"
    );
    // What a constructor has just made is a TCircle and no TRing.
    assert_eq!(note(Some(Value::Made(0x200))), "virtual slot 1 (+0x68, NewInstance) of TCircle: TCircle.Area");
    assert_eq!(note(Some(Value::Object(0x300))), "virtual slot 1 (+0x68, NewInstance) of TForm: TForm.Hide");
    let listing = "  slot_8 = arg_0;\n  void *ptr_7 = slot_8;\n  *(u64 *)(*(u64 *)(ptr_7) + 104)(ptr_7);\n  \
                   *(u64 *)(*(u64 *)(arg_0->Owner) + 104)(arg_0->Owner);\n  *(u64 *)(*(u64 *)(v_1) + 104)(v_1);";
    let calls = super::constructors::Calls::default();
    let text = name_typed(listing, &classes, Some(0x200), &calls, &HashMap::new(), &|offset, object, _| {
        let class = object.and_then(|object| classes.at(object.class()?));
        let text = format!("{offset} of {}", class.map_or("?", |class| class.name.as_str()));
        Some(super::SlotNote { text, most_args: None, floats: None })
    });
    let notes: Vec<&str> = text.lines().filter_map(|line| line.split_once("/* ").map(|(_, note)| note)).collect();
    assert_eq!(notes, ["104 of TCircle */", "104 of TForm */", "104 of ? */"], "{text}");
}
