# xref schema

The shape serde gives the types of a stripped Rust binary: fields in declaration order, the ones a short input may leave out, the ones the serializer leaves out, enum variants with their indices and tagging, and the types each type goes on to read.

`#[derive(Deserialize)]` and `#[derive(Serialize)]` leave a lot behind. Every visitor carries a text such as `struct Slice with 6 elements`. A struct read by key usually keeps an array of its field names, a `missing field` message per required field, and a field identifier that matches a key against each name and gives the field's index. An enum has an array of its variant names and, when it is tagged inside the object, a text naming the enum. A serializer that writes keys writes them in declaration order and goes around the ones marked `skip_serializing_if`. `schema` reads all of that and prints one entry per type.

Use it when a program's wire format is all you have: to learn which fields a message has and in which order, which of them may be absent, what an enum variant is called on the wire and what it carries, and what changed between two builds.

## Usage

<!-- xref:usage schema -->
```text
xref schema [OPTIONS] [ROOT]
```
<!-- /xref -->

Without `ROOT` every type is listed. With one, the output is the tree under it: the root, then the types it goes on to read, each indented under the type that reads it.

`ROOT` is an address (`0x...`) of a visitor or of anything listed as evidence, or a name. A name is compared with the Rust type names and with the wire names of enum variants, and every match of either kind becomes a root. Field names are tried only when neither matched. The comparison is exact at first; when nothing matched at all, the same steps run again without case, `_` and `-`. A wire name of a variant leads to what the variant carries, so `schema slice` prints the struct behind `{"operation": "slice", ...}`.

## Arguments and options

<!-- xref:options schema -->
**Arguments**

| Option | Description | Default |
| --- | --- | --- |
| `[ROOT]` | A Rust type name, the wire name of a variant or a field, or an address (`0x...`) of a visitor or of its evidence; every type when omitted. |  |

**Options**

| Option | Description | Default |
| --- | --- | --- |
| `--diff <OTHER_BIN>` | Compare with the types of another build: `this` is the binary given with --bin, `other` is this one. |  |
| `--arch <ARCH>` | The slice of a universal Mach-O to read: `x86_64`, `arm64` or `arm64e`. By default the host's architecture, else the only readable slice. On a thin input it must name its architecture. Environment: `XREF_ARCH`. |  |
| `--json` | Emit the structured report as JSON. |  |
<!-- /xref -->

## Examples

All examples were recorded on public binaries; see [Provenance](#provenance). `xref-0.4.0` is an xref release, so every line can be checked against [its source](https://github.com/alex09x/xref/tree/v0.4.0/src).

### An enum by its Rust name

<!-- xref:run max=18 -->
```console
$ xref -b xref-0.4.0 schema Query
```

```text output
root: enum Query
enum Query  14 variants  internally tagged, tag = "operation"  (derived)
   0  info          struct  Query::Info
   1  strings       struct, 2 fields  Query::Strings
   2  refs          struct, 3 fields  Query::Refs
   3  function      struct, 1 field  Query::Function
   4  calls         struct, 2 fields  Query::Calls
   5  callers       struct, 2 fields  Query::Callers
   6  call_context  struct, 2 fields  Query::CallContext
   7  investigate   struct, 1 field  Query::Investigate
   8  field_origin  struct, 1 field  Query::FieldOrigin
   9  symbolize     struct, 1 field  Query::Symbolize
  10  asm           struct, 2 fields  Query::Asm
  11  c             struct, 5 fields  Query::C
  12  field         struct, 1 field  Query::Field
  13  slice         struct, 6 fields  Query::Slice
  evidence: tagging text 0x3af12, VARIANTS array 0x688e70, variant match 0x24138
  struct Arguments  1 field  (inferred)
```
*Output cut here: lines 1–18 of 325 shown.*

```stderr
xref: load 2.8ms, total 116.0ms
```
<!-- /xref -->

The request enum of `xref query` is tagged inside the object by the key `operation`. Each line is one variant: its index, its name on the wire, and what it carries. `Query::Slice` is the name of the variant's own visitor, printed further down as a type of its own.

### A variant by its wire name

<!-- xref:run max=20 -->
```console
$ xref -b xref-0.4.0 schema slice
```

```text output
root: variant "slice" of enum Query
struct variant Query::Slice  6 fields  (derived)
   0  address     string          sequence required  map required
   1  to          option<string>  sequence optional  map optional
   2  to_field    option<string>  sequence optional  map optional
   3  fields      bool            sequence optional  map optional
   4  keep_gotos  bool            sequence optional  map optional
   5  page        TextPage        sequence optional  map optional
  order: the FIELDS array
  evidence: expecting text 0x6894f0, visitor 0x2630b0, FIELDS array 0x689490
  struct TextPage  2 fields  (derived)
     0  offset  usize  sequence unknown   map optional
     1  limit   usize  sequence unknown   map optional
    order: the FIELDS array
    evidence: expecting text 0x4a356, visitor 0x20c290, FIELDS array 0x688b80
    note: no positional reader of it was found: what a short sequence may leave out is not known
2 types
```

```stderr
xref: load 2.8ms, total 112.0ms
```
<!-- /xref -->

`address` is the only field a `slice` request must have. The other five may be left out of an object (`map optional`) and of an array form (`sequence optional`). There is no serializer column: `Query` does not derive `Serialize`. `TextPage` is indented because the variant goes on to read it: it is the type of `page`.

### Fields the serializer leaves out

<!-- xref:run max=10 -->
```console
$ xref -b uv schema Requirement
```

```text output
root: struct Requirement
struct Requirement  4 fields  (inferred)
   0  name    string       sequence unknown   map required  always written by the serializer
   1  extras  seq<string>  sequence unknown   map optional  left out by the serializer under a condition
   2  groups  seq<string>  sequence unknown   map optional  left out by the serializer under a condition
   3  marker  string       sequence unknown   map optional  left out by the serializer under a condition
  order: the order a serializer writes the keys in
  evidence: expecting text 0x32c7c5, visitor 0x903970, visitor 0x18f1bc0, visitor 0x1ac0750, visitor 0x1ac07c0, serializer 0xa2fdf0
  note: the function the order is read from writes other keys too (46): it may write another type that has these keys
  note: whether the last field is left out by the serializer was read from what its branch tests
```
*Output cut here: lines 1–10 of 246 shown.*

```stderr
xref: load 12.7ms, total 886.3ms
```
<!-- /xref -->

`extras`, `groups` and `marker` are written only under a condition: the mark of `skip_serializing_if`, which [the uv source](https://github.com/astral-sh/uv/blob/0.13.7/crates/uv-distribution-types/src/requirement.rs) has on all three. The entry is `inferred` for the two reasons its notes give. `marker` is the last key, so no later key shows a way around it, and the answer comes from what the branch before it tests. And the order comes from the serializer, a function that writes other keys as well, because no positional reader of this struct was found. For the same reason nothing is said about a sequence.

A field that may be absent from the input is not always left out of the output. `Reply` in xref 0.4.0 has an `Option<String>` without the attribute:

<!-- xref:run -->
```console
$ xref -b xref-0.4.0 schema Reply
```

```text output
root: struct Reply
struct Reply  3 fields  (derived)
   0  ok      bool            sequence required  map required  always written by the serializer
   1  stdout  string          sequence required  map required  always written by the serializer
   2  error   option<string>  sequence required  map optional  always written by the serializer
  order: the order a serializer writes the keys in
  evidence: expecting text 0x689020, visitor 0x125390, serializer 0x350a80
1 type
```

```stderr
xref: load 2.9ms, total 108.3ms
```
<!-- /xref -->

`error` may be missing from an object that is read, and is written every time: as `null` in JSON when it is `None`.

### As JSON

<!-- xref:run max=44 -->
```console
$ xref -b xref-0.4.0 schema Seed --json
```

```json output
{
  "roots": [
    {
      "type": "Seed",
      "why": "enum Seed"
    }
  ],
  "schema_version": 1,
  "truncated": false,
  "types": [
    {
      "confidence": "derived",
      "depth": 0,
      "evidence": [
        {
          "address": "0x3b7b8",
          "what": "tagging text"
        },
        {
          "address": "0x688fd0",
          "what": "VARIANTS array"
        }
      ],
      "kind": "enum",
      "name": "Seed",
      "reaches": [
        "Seed::Function",
        "Seed::Text"
      ],
      "tagging": {
        "mode": "internal",
        "tag": "kind"
      },
      "variants": [
        {
          "ident": "Text",
          "index": 0,
          "name": "text",
          "payload": {
            "fields": 1,
            "kind": "struct"
          }
        },
        {
```
*Output cut here: lines 1–44 of 118 shown.*

```stderr
xref: load 3.0ms, total 113.5ms
```
<!-- /xref -->

### What a field holds

Starting with v0.14.4, each field shows the value its reader takes: the width of a number, whether a null is accepted, what is in a list, or the type of the list that is read there. This output is from the test fixture `tests/fixtures/serde_values`, whose `Sample` declares `count: u32`, `stamp: u64`, `flag: Option<bool>`, `label: String`, `pairs: Vec<(String, NonZeroU32)>` and `inner: Inner`:

```text
struct Sample  6 fields  (derived)
   0  count  u32                         sequence required  map required
   1  stamp  u64                         sequence required  map required
   2  flag   option<bool>                sequence required  map optional
   3  label  string                      sequence required  map required
   4  pairs  seq<(string, nonzero u32)>  sequence required  map required
   5  inner  Inner                       sequence required  map required
```

With `--json` the same is in `value`, and `read_by` lists the functions that read the field, one per input format the program knows:

```json
{ "name": "pairs", "value": { "kind": "seq", "of": [ { "kind": "tuple", "len": 2, "of": [ { "kind": "string" }, { "kind": "u32", "nonzero": true } ] } ] }, "read_by": ["0x23ff0"] }
```

No type is written down for a field. A derived visitor refuses a second copy of a key just before it reads the value, and that error names the field, so the code after the check is the read of that field. A visitor that reads by position reports the index of the element that is not there, and the element is read next to that check. The read itself passes a visitor to the error of a wrong input, and the visitor says what it expects: `u32`, `a sequence`, `a nonzero u32`. A type that is read by one copy of its visitor per format shows a part of the value in each, and the parts are put together. When they contradict each other, the value most copies read is shown, and `?` when no value has the most.

A text the program turns into something else itself (a hex number, a decimal) is a `string`, or the text of the program's own visitor when it has one. The rule is in the functions of `read_by`, or in the visitor when the list is absent.

### What a newtype variant carries

A variant written `Transfer(Transfer)` has no visitor of its own, so nothing in the binary ties its name to its payload type directly. The deserializer does: after it reads the variant's name it goes through a `match` with one arm per variant, in declaration order, and the arm of a newtype variant calls the deserializer of the payload. This output is from the repository's test fixture (`tests/fixtures/serde_schema`), whose source declares `Cancel(Cancel)`, `Transfer(Transfer)` and so on:

```text
enum Routed  7 variants  internally tagged, tag = "type"  (inferred)
   0  noop        unit or newtype
   1  cancel      newtype of Cancel
   2  transfer    newtype of Transfer
   3  grant       newtype of Grant
   4  plainData   newtype of Plain
   5  strictData  newtype of Strict
   6  stop        unit or newtype
  note: its list of variant names is the one its deserializer reads, of the 2 lists that long: as many names as the match in the deserializer has arms (7)
```

The enum is `inferred` because of the note. An enum with only unit and newtype variants is named in the binary by its tagging text alone, and its list of variant names stands apart from it. The two are joined when the match has as many arms as the list has names and the deserializer gets to the code that reads that list.

### Variants renamed to short keys

A compact wire format may rename every variant: `#[serde(rename = "b")] Freeze { .. }`. The list of names then looks like none of the Rust identifiers, so it does not join the enum by name. The match tells them apart: the arm that builds a struct or tuple variant calls that variant's visitor, and the visitor's text names the enum. When the arms of a list's match read the variants of one enum that has no list, one arm for each of them, the list is that enum's, and each key stands next to the variant its arm builds. The fixture's `Vote` renames nine variants to `a` .. `iii`:

```text
enum Vote  9 variants  externally tagged  (inferred)
   0  a    unit or newtype; its arm expects a sequence, a tuple of size 2, a string, u64
   1  b    struct, 2 fields  Vote::Freeze
   2  c    unit or newtype; its arm expects unit
   3  d    tuple, 2 elements  Vote::MoveStake
   4  e    struct, 1 field  Vote::SetFee
   5  f    unit or newtype; its arm expects a sequence, u32
   6  g    struct, 3 fields  Vote::Rotate
   7  hh   tuple, 2 elements  Vote::Retire
   8  iii  unit or newtype; its arm expects unit
  note: its list of variant names is the one whose match calls its variants' visitors: 5 of the list's 9 arms each read one of them
```

A unit or newtype variant has no visitor of its own, and its Rust name is not in serde's code: its row keeps the key, and the payload when the arm reads one. With `--diff`, a renamed variant shows its Rust name after the key: `[1] b (Freeze): struct, 2 fields`.

A payload of a std type (`Vec<(String, u64)>`, a map, a number) has no derive to name it, but serde's own visitor for it still shows. The code that reads the payload passes the visitor as `&dyn Expected` to the error of a wrong input, and the one method of that vtable writes what the visitor expects. The texts an arm reaches follow `its arm expects`, in the order its calls go. The fixture's `Deploy` declares `SetRates(Vec<(String, String)>)`, `SetCaps(Vec<(String, u64)>)`, `SetFlags(BTreeMap<String, bool>)` and the unit variant `Pause`:

```text
   0  setRates  unit or newtype; its arm expects a sequence, a tuple of size 2, a string
   1  setCaps   unit or newtype; its arm expects a sequence, a tuple of size 2, a string, u64
   2  setFlags  unit or newtype; its arm expects a map, a boolean
   3  pause     unit or newtype; its arm expects unit
```

serde_json reads the keys of a map without a visitor that checks them, so `setFlags` shows no `a string`. A visitor the program defines itself shows the same way when its text reads as such a phrase (`an integer or a string`).

The struct variants of `Deploy` have one and two fields. Their keys are written by the enum's one serializer, which writes every variant's keys, so the keys alone do not tell whose they are. The arm of the serializer's `match` that loads exactly a variant's keys, and no other names but the ones most arms load, writes that variant, and the column is read from that arm on.

### Two builds

`--diff OTHER_BIN` prints only what differs between the types of the two binaries. With a `ROOT` the comparison covers the tree under it. The fixture built without and with its `next` feature, which adds one field and one variant:

```text
enum External
  variant added (only in other): [6] resume: unit or newtype; its arm expects unit
struct Optionals
  field added (only in other): [6] extra: option<u32>, sequence optional, map optional, always written by the serializer
2 changes between this binary (35 types) and the other (35 types)
```

`this` is the binary given with `--bin` and `other` the one given with `--diff`. Types are paired by name. An enum without a Rust name is paired with the one that shares most of its variant names, when they share at least half of the names of the smaller of the two; below that the two are reported as one type removed and one added. An enum that has its Rust name in one build only is paired with the unnamed enum that has the same list of variants. A `ROOT` given as an address is looked up in `this`, and `other` is asked for the types of the same names. A comparison is never cut: it covers every type under the root. What a field holds, whether the serializer writes it, and what a variant's arm expects are compared only where both builds read them: read in one build only, they are no change, and neither is a value one build shows a smaller part of. Variants of one enum that differ only in their index, because variants before them were added or removed, are summarized as one `variants renumbered` row per enum, placed before the rest of that enum's variant rows; a variant that differs in anything else keeps its own `variant changed` row.

## Reading the output

- A heading is `KIND NAME  SIZE  (TIER)`. The kinds are `struct`, `tuple struct`, `newtype struct`, `struct variant`, `tuple variant` and `enum`. An enum's heading also carries its tagging: `externally tagged`, `internally tagged, tag = "type"`, `adjacently tagged` with its two keys, or `untagged`.
- `derived` means every part of the entry was read from what the derive left in the binary. `inferred` means at least one part was worked out some other way, and a `note:` line says which and how.
- A field line is `INDEX  NAME  VALUE  sequence P  map P  SERIALIZER`. The value is a number type, `bool`, `char`, `string` or `bytes`; `option<..>`, `seq<..>`, `map<K, V>`, `array<..; N>` or a tuple in parentheses; the name of a type of the list; or, in quotes, what a visitor of the program's own says it expects. `nonzero` stands before a number that may not be 0. `list<..>` is read in a loop, and no visitor says what kind of list it is. `?` is a part that was not seen. The index is the declaration position, which is also the position in an array form. `sequence` says whether an array may end before the field, `map` whether an object may leave the key out; each is `required`, `optional` or `unknown`. The last column is `always written by the serializer`, `left out by the serializer under a condition`, or empty: no serializer of the type was found, or the code does not tell for this field.
- A line starting with `?` is a name the type reads whose position is not known.
- `order:` says where the order came from: `the FIELDS array` (the derive's own list), `the text its derived Debug prints from` (starting with v0.14.4: rustc 1.101 and later keep the type's name and its field names in one text), `the index the field identifier gives each name`, `the order a serializer writes the keys in`, `presence only` (some names placed by their `missing field` checks), `positions only` (no names in the binary), or `unknown`. With the field identifier, a name it gives no index may still be placed by the one index left over or by its `missing field` check. With `--json` the values are `fields_array`, `debug_text`, `identifier`, `serializer`, `presence`, `positional` and `unknown`.
- A variant line is `INDEX  NAME  PAYLOAD`. The payload is `struct, N fields` or `tuple, N elements` followed by the variant's own type, `newtype of T` when the arm of the match reads `T`, and `unit or newtype` otherwise: a unit variant and a newtype of a plain value look the same. Then `; its arm expects` lists the texts of the visitors the arm reaches: `unit` for a unit variant, and for a payload the parts it is read as, outermost first.
- `enum {a|b|c|…}` is an enum whose Rust name is not in the binary. It is shown by its first variants.
- `evidence:` lists the addresses the entry was read from. Each can be given to `schema` as a root, and to [`asm`](asm.md), [`refs`](refs.md) or [`c`](c.md).
- In a tree every type appears once, at its least depth. At most 400 types under 16 roots are printed; the last line says when more were read. A diff has no such cap.
- In a diff, a change is `field added`, `field removed`, `field changed`, the same three for variants, `variants renumbered`, `kind changed`, `tagging changed`, `type added` or `type removed`. With `--json` the same names use `_`. A `variants_renumbered` change has `this` as `N variants, [i] first .. [j] last` and `other` as the same two variants with their indexes in the other build.
- The JSON form has `schema_version` (1), `roots`, `types` and `truncated`. Each type carries `kind`, `name`, `confidence`, `fields` or `variants`, `evidence`, `notes`, and its `depth` in the tree. A field carries `index`, `name`, `in_sequence`, `in_map`, `skipped_on_serialize` and `value` (each `null` when it is not known), and `read_by` when a function of its own reads the value. A value has a `kind` (`u32`, `string`, `option`, `seq`, `map`, `tuple`, `array`, `list`, `type`, `other`, ...) and, where they apply, `nonzero`, `len`, `name` (of a `type`), `text` (of an `other`) and `of`, the values inside in the order they are read. An `of` shorter than the kind asks for means the rest was not seen. A variant's `reads` lists the types its arm goes on to read, and its `expects` the visitors' texts, each with `text` and `depth` (the calls between the arm and the function that names the visitor).

## Limits

- Only what serde's derive macros write is recognized on the reading side. A hand-written `Deserialize` leaves none of these marks.
- A type is named by a text of its visitor. When the compiler dropped that text, the type is missing, and an enum may be shown without its Rust name.
- Field names are the wire names, after `rename` and `rename_all`. The Rust identifiers are not in the binary.
- A value is what the input must hold, not the Rust type. A newtype is the value inside it, a `PathBuf` is a `string`, and a set is a `seq`.
- `option` is shown when a format looks for a null before the value (JSON, MessagePack, serde's own buffer), or when a sequence must hold a field a map may leave out. TOML has no null: a type only it reads shows `map optional` and the value, with no `option`. The same line is shown for a `#[serde(default)]` that is no `Option`.
- serde_json reads the keys of a map without a visitor, so a map read from JSON alone is `map<? V>`.
- A field that holds an enum of plain names can be read without any mark of that enum. Its value is then `?`.
- When one function reads two types that have a field of the same name, the values found for that name may contradict each other, and `?` is shown.
- The tree lists the types a type goes on to read. When several variants are read by one function, the types that function reads are listed under each of them.
- `sequence` is `unknown` when no positional reader of the type was found, and `map` when the type is read by position only.
- A binary built by an older rustc (1.88 and earlier, for example) keeps each message template as an array of pieces and leaves serde's `missing field` and `unknown variant` reports out of line. The variant lists and the `FIELDS` arrays are still read; whether a key may be left out of a map is `unknown` for every field whose name the visitor does not hand to such a report. A smaller build that holds fewer serde types gives fewer types: `--diff` against it lists the others as removed.
- Nothing in the binary names the serializer of a type. It is taken to be the function that writes every field name of the type once as a key, in the order of the `FIELDS` array when there is one. A name that is compared with a key, reported in a `missing field` message or put into a JSON Schema is not counted as written. A hand-written function that writes the same keys is still shown as the serializer, and so is the serializer of another struct with the same field names.
- Without a `FIELDS` array or a derived `Debug` the field identifier is read: code that compares a key with one name, sets one small number, and goes where that number is read in full, returned, or stored and read back gives that name's index. Code that calls anything from its first compare on is taken for the field's own, so a long name compared by a call gets no index there. A reader that jumps from each compare straight to the field's code sets no such number (serde_json reading text does this). A name given two indices, or one another name has, is not placed by the identifier, and a note says so. When every other name has an index of its own, the one name left takes the one index left. A function that writes a name at another index than the identifier gives it is not taken for the serializer.
- When there is neither a `FIELDS` array, a derived `Debug`, nor a field identifier that gives every index, the order of the fields is the order that function writes them in. If it writes other keys too, the entry is `inferred` and a note says so: the writer of a larger struct that has these keys among its own looks the same. When no such function is found, the names the identifier gives keep their index, and presence places what it can of the rest.
- A type with two fields shows a serializer only when the function writes no other key, and a type with one field never shows one. A struct variant is the exception: one arm of the match in its enum's serializer that loads its keys and no other names, or the keys written after the variant's own name and before another variant's, are taken for its serializer. A serializer that loads its keys in some other way than a pointer with a length shows nothing. A positional serializer (bincode, a tuple) loads no names and is never found.
- A field is `left out by the serializer under a condition` when a branch on the data goes around its key and comes straight back. Any other way around, such as a serializer that writes one struct in several forms, leaves the column empty.
- Whether the last field of a struct is left out is told from what the branch before its key tests. Such an entry is `inferred`.
- A serializer that can write a struct as a map or as an array (MessagePack) tests that setting before every key. Those tests are told apart from tests of a field, and the column is empty for the last field of such a struct.
- A tuple struct whose visitor reads one element is shown as a `newtype struct`, also when its other elements are skipped on input.
- Two enums with the same list of variant names share the functions that read the list. The tree under one of them may then list types only the other reads.
- `newtype of T` needs a match compiled to a jump table, which takes about four variants, and a payload type that has a shape of its own. Two tables of one size that read different types in the same arms are taken for two enums, and neither is used.
- `its arm expects` lists texts, not types, and the shape of a payload is read from their order. A text counts when a vtable shaped as `[drop, size, align, method]` has a short method that writes it. Code that more than three in four arms reach belongs to the match and is left out, and so is whatever a function called from more than 24 places calls in turn. Variants that carry one type often share the code that reads it, and show the same texts.
- The two keys of an adjacently tagged enum are shown as `?` when they are passed in registers.
- x86-64 only.

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.14.19 (the remapped Linux x86-64 release build of be36cdaf, made with the flags of scripts/package-release.sh) on Linux x86-64, on `xref-0.4.0` = the xref 0.4.0 Linux release binary (not stripped); `uv` = uv 0.13.7 (official x86_64-unknown-linux-gnu release, built with cargo-auditable). Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
