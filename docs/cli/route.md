# xref route

The chain of one enum variant by its wire name: the enums holding it with its index, the functions writing and reading the name, the jump tables over each enum and what the arm for the name calls.

A serde enum leaves its variant names in the binary twice: the `Serialize` impl (or a `Display` or `Debug` impl) writes one name per arm of a jump table, and the deserializer passes the `VARIANTS` array, the names in declaration order, to `unknown_variant`. `xref route` finds the functions that reference the exact text NAME and keeps those whose largest jump table writes it for one index (the reading [`xref variant --names-from`](variant.md) does), and the `VARIANTS` arrays that hold it. It groups these lists of names into enums. Then it reads every other function with a jump table, in parallel, and keeps the tables it can tie to one of the enums: by the tag the table is dispatched on, or by its number of arms when there is no tag to compare. For each such table it lists what the arm for NAME calls from code no other arm reaches, and the other copies of those functions ([`xref twins`](twins.md)). It replaces running `refs`, `variant`, `variant --names-from` and `calls` by hand.

## Usage

<!-- xref:usage route -->
```text
xref route [OPTIONS] <NAME>
```
<!-- /xref -->

## Arguments and options

<!-- xref:options route -->
**Arguments**

| Option | Description | Default |
| --- | --- | --- |
| `<NAME>` | Wire name of the variant (its serde name), matched exactly. |  |

**Options**

| Option | Description | Default |
| --- | --- | --- |
| `--top <TOP>` | Maximum number of dispatch tables listed per enum. | `10` |
| `--arch <ARCH>` | The slice of a universal Mach-O to read: `x86_64`, `arm64` or `arm64e`. By default the host's architecture, else the only readable slice. On a thin input it must name its architecture. Environment: `XREF_ARCH`. |  |
| `--depth <DEPTH>` | Calls from the arm listed below it: 1 lists the handlers, up to 4 their callees too. | `1` |
| `--json` | Emit the report as JSON (`schema_version` 1). |  |
<!-- /xref -->

## Examples

The first two examples were recorded on a public binary; see [Provenance](#provenance). xref 0.4.0 is not stripped, so every row can be checked against its symbols. The others run on `route.stripped`, the stripped build of the cargo project `tests/fixtures/route` (`cargo build --release` with `RUSTFLAGS=-Csymbol-mangling-version=v0`, then `objcopy --strip-all --keep-section=.eh_frame`). It has an externally tagged `enum Action` with 20 variants (`rename_all = "camelCase"`), a generic `dispatch<L: Ledger>` with one `#[inline(never)]` handler per variant, instantiated for the ledgers `Book` and `Tally`, and an `enum Admin` with 6 variants and its own dispatcher. `Charge { fee: u64, memo: String }` is the one variant that fills `Action`, so the compiler keeps the tag of `Action` in the niche of that `String`.

### One variant of a deserialized enum

`slice` is the last of the 14 operations of `xref::api::types::Query`, an internally tagged enum that xref 0.4.0 only deserializes ([`xref schema Query`](schema.md) prints its variants).

<!-- xref:run -->
```console
$ xref -b xref-0.4.0 route slice
```

```text output
enum {info|strings|refs|…}  14 variants  "slice" index 13
  array 0x688e70  position 13  passed by 0x1fc7e0
  table 0x24138 in 0x20b650  by arm count  medium (no tag load to compare: tied by the number of arms)  distinct_handlers 14
    handler 0x2630b0  copies 0x2606b0
  table 0x268f0 in 0x288680  by arm count  medium (no tag load to compare: tied by the number of arms)  distinct_handlers 14
    handler 0x2630b0  copies 0x2606b0
  table 0x26e24 in 0x2be2b0  by arm count  medium (no tag load to compare: tied by the number of arms)  distinct_handlers 11
    handler 0x2ced60
  table 0x2aa04 in 0x4a4d00  by arm count  low (only 2 of 14 variants have a handler of their own; a Drop, Clone or PartialEq has few)  distinct_handlers 2
    handler 0x2f91c0
    handler 0x3448a0  copies 0x346a00, 0x343e80, 0x3441e0, 0x344540, 0x344c00, 0x344f60, 0x3452c0, 0x345620, and 12 more
    handler 0x5b7080  copies 0x316420, 0x543990, 0x58fef0, 0x5b6e70, 0x5b98b0, 0x5b6ee0
  table 0x28c50 in 0x3848a0  by arm count  low (only 0 of 14 variants have a handler of their own; a Drop, Clone or PartialEq has few)  distinct_handlers 0
    handler 0x349940
1 enums; 5 tables listed, 0 not listed
```

```stderr
xref: load 4.8ms, total 356.4ms
```
<!-- /xref -->

No function writes the names of `Query`, so there is no tag to compare and its tables are tied to it by their 14 arms. By symbol, `0x1fc7e0` is the `visit_str` of the derived field visitor, `0x20b650` the derived deserializer of `Query`, `0x288680` is `main`, where the same match is inlined, and `0x2be2b0` is `Analysis::execute`, the `match` that runs a query; its arm for `slice` calls `Analysis::render`. The two `low` rows are `macho::linkage::legacy::collect` and `cond::cond_expr`, functions with a 14-arm table over something else. In `cond_expr` every arm calls the same function from its own code, so that function is a handler of each arm and a distinct handler of none.

### A name two enums hold

<!-- xref:run -->
```console
$ xref -b xref-0.4.0 route refs
```

```text output
enum {info|strings|refs|…}  13 variants  "refs" index 2
  writer 0x1eac50  table 0x239a0  arm 2  tag no tag load found
  writer 0x1f2840  table 0x239f4  arm 2  tag u64 [r14+0x0] = index + 0x8000000000000000, dataful index 12
  table 0x22b30 in 0x13c280  by niche tag  high  distinct_handlers 7
    handler 0x13c170
enum {info|strings|refs|…}  14 variants  "refs" index 2
  array 0x688e70  position 2  passed by 0x1fc7e0
  table 0x24138 in 0x20b650  by arm count  medium (no tag load to compare: tied by the number of arms)  distinct_handlers 14
    handler 0x259d30  copies 0x25b470, 0x25c040, 0x25fae0, 0x25cc10, 0x2618c0, 0x2606b0, 0x25aa90, 0x25d820, and 1 more
  table 0x268f0 in 0x288680  by arm count  medium (no tag load to compare: tied by the number of arms)  distinct_handlers 14
    handler 0x259d30  copies 0x25b470, 0x25c040, 0x25fae0, 0x25cc10, 0x2618c0, 0x2606b0, 0x25aa90, 0x25d820, and 1 more
  table 0x26e24 in 0x2be2b0  by arm count  medium (no tag load to compare: tied by the number of arms)  distinct_handlers 11
    handler 0xede20  copies 0xeeae0, 0xee230, 0xec740, 0xeda40, 0xed290, 0xec060, 0xeeec0, 0xec450, and 12 more
    handler 0x124a30  copies 0x124310
    handler 0x12cdc0  copies 0x5ab730, 0x5ab910
    handler 0x13c170
    handler 0x1c7090  copies 0x53dcd0, 0x5aae80, 0x316340, 0x316420, 0x316490, 0x316500, 0x316570, 0x316650, and 12 more
    handler 0x3023e0  copies 0x302b10, 0x303b90, 0x2ffde0, 0x301dc0, 0x304260, 0x301110, 0x5d9bc0, 0x300500, and 12 more
    handler 0x302740  copies 0x303ed0, 0x302e80, 0x304520, 0x2fe300, 0x2fea50, 0x300150, 0x301a60, 0x300780, and 12 more
    handler 0x30def0
  table 0x2aa04 in 0x4a4d00  by arm count  low (only 2 of 14 variants have a handler of their own; a Drop, Clone or PartialEq has few)  distinct_handlers 2
    handler 0x2f91c0
2 enums; 5 tables listed, 0 not listed; ambiguous
```

```stderr
xref: load 2.8ms, total 285.7ms
```
<!-- /xref -->

The first enum is `xref::api::types::Data`, the reply of an operation, which is only serialized. Its writers are `<Data as Serialize>::serialize` and the `Serialize` of `investigate::types::Step`, a struct that holds a `Data` and has that impl inlined. `0x13c280` is `drop_glue::<Data>` and `0x13c170` is `drop_glue::<ReferenceRow>`: the table reads the tag the way the writer does, so it is over `Data`, and the arm for `refs` drops what `Refs` holds. `high` rates how the table is tied to the enum. Drop glue over an enum whose variants hold different types has a call of its own in most arms, as a dispatcher has. The second enum is `Query`, with the tables of the first example; the arm of `Analysis::execute` for `refs` has its handler inlined, so the calls listed are what that handler calls.

### A generic dispatcher and its copy

```console
$ xref -b route.stripped route deposit
```

```text output
enum {deposit|withdraw|transfer|…}  20 variants  "deposit" index 0
  writer 0x26d40  table 0xbe10  arm 0  tag u64 [rsp+0x70] = index + 0x8000000000000000, dataful index 17
  array 0x72418  position 0  passed by 0x26840
  table 0xbc0c in 0x25310  by niche tag  high  distinct_handlers 20
    handler 0x24ad0  copies 0x24b40
    copy 0x25420  table 0xbc5c  handlers 0x24b40
1 enums; 1 tables listed, 0 not listed
```

`0x25310` is `dispatch::<Book>` and `0x24ad0` its `on_deposit::<Book>`. `dispatch::<Tally>` at `0x25420` is a copy of the same function, so its table goes under the row with what its arm calls, `on_deposit::<Tally>`. The derived deserializer of `Action` also has a 20-arm table, dispatched on the plain index the field visitor returns. That is another encoding than the niche tag of the writer, so the table is left out.

### The callees of a handler

```console
$ xref -b route.stripped route transfer --depth 2
```

```text output
enum {deposit|withdraw|transfer|…}  20 variants  "transfer" index 2
  writer 0x26d40  table 0xbe10  arm 2  tag u64 [rsp+0x70] = index + 0x8000000000000000, dataful index 17
  array 0x72418  position 2  passed by 0x26840
  table 0xbc0c in 0x25310  by niche tag  high  distinct_handlers 20
    handler 0x24d00  copies 0x24db0
      callee 0x26c70
    copy 0x25420  table 0xbc5c  handlers 0x24db0
1 enums; 1 tables listed, 0 not listed
```

`0x26c70` is `transfer_fee`, which both `on_transfer` instantiations call.

### A text that is no variant

```console
$ xref -b route.stripped route on_transfer
```

```text output
"on_transfer": no function writes it per index of a jump table and no VARIANTS array holds it, so it is not placed in an enum; the text has 2 code references
```

## Reading the output

- `enum` opens one block per enum holding NAME: a label made of its first three names (the Rust name of the enum is not in a stripped binary; `?` stands for an index no list names), the variant count and NAME's index.
- `writer`: a function whose largest jump table writes NAME, the table, the arm (index) writing it, and the tag the table is dispatched on: `u64 [rsp+0x70]` is the load, `= index + N` a niche bias, `dataful index N` the variant that holds the niche. `no tag load found` says the load was not traced.
- `array`: a `VARIANTS` array, NAME's position in it and the functions passing it to `unknown_variant`.
- `table T in F`: a jump table over the enum in the function F, what ties it to the enum (`by niche tag`, `by plain tag`, `by arm count`), the confidence with its reason, and `distinct_handlers`, the variants whose arm calls a function that the arm of no other variant reaches. A dispatcher has many; a `Clone` or `PartialEq` over the same enum has few.
- `handler`: a function the arm for NAME calls from code no other arm reaches (at most 8), with its `copies`, the answer of `twins` for it (at most 20). The line names eight copies and counts the rest; the JSON has each of them. When the handler is inlined into the arm, the functions listed are what it called.
- `callee`, with `--depth D`: the functions called below a handler, down to D calls from the arm, each with its copies. A callee with more than 16 callers (a shared helper) is left out, and at most 8 are listed per function.
- `copy F2  table T2  handlers …`: F2 is a copy of F with its own table over the enum, and these are the calls of its arm for NAME. Copies do not count toward `--top`.
- A table is listed only when the arm for NAME has a call of its own. Tables are ordered by confidence, then by what ties them (`niche tag` first), then by `distinct_handlers` (most first), then by address. At most `--top` are listed per enum, and a line says how many more were not.
- The functions that write NAME or pass the array are not read for dispatch tables.
- The last line counts enums, tables listed and not listed, and says `ambiguous` when NAME is in more than one enum.
- When no function writes NAME per index of a table and no `VARIANTS` array holds it, the command says so with the number of code references to the text, and reports no enum.

## Which lists are one enum

Two lists of names agree when NAME has the same index in both, the longer one names nothing in the arms it has past the end of the shorter (at most two), and they name the same variant at every index where both have a name. An arm of a writer may name nothing. One index in 16 may be named differently, because a `Display` can word a variant another way than the `Serialize` does.

The `VARIANTS` arrays are placed first, then the writers that name most indices. A list joins the one group whose names so far it agrees with, and adds its names to them. A list that agrees with no group starts one. So does a list that agrees with several: a writer that names nothing at the one index two enums differ in is reported as an enum of its own, and the two stay apart.

Groups up to two names apart are then joined when the longer one goes on with names of its own. A group of writers joins the one group whose arrays continue each of its lists, and a group of arrays joins the one group of writers that continues each of its lists. A `VARIANTS` array has no entry for a variant marked `skip_deserializing`, and a writer's table can leave its last variant to a compare before the jump. A group with two such candidates stays an enum of its own, and so do two groups that would join the same one.

An enum has as many variants as its lists name. The arms a table has past the last name fill it out and count for nothing: what such an arm calls is taken from no variant.

## Confidence

A table within two arms of the enum's variant count is tied to the enum in one of three ways.

| `tied_by` | When | Tier |
| --- | --- | --- |
| `niche tag` | The table and a writer of the enum read their tag the same way (`index = tag - bias`, with the same variant holding the payload), and that reading is the enum's own: it has a bias or a variant in the niche. | `high` |
| `plain tag` | Both tags are the plain index. Every enum without a niche reads the same. | `medium` |
| `arm count` | No tag load was found for the table, or for any writer, and the table has exactly as many arms as the enum has variants. | `medium` |

Whatever ties it, a table is `low` when fewer than half of the variants have a handler of their own. A table whose tag is read another way than the tag of every writer of the enum is left out, because one type has one encoding. The bias is compared in the bytes both loads have, so a one-byte load of the tag matches an eight-byte one.

## JSON

`--json` prints one object, `schema_version` 1. Addresses are hexadecimal strings.

| Field | Meaning |
| --- | --- |
| `schema_version` | `1` |
| `name` | NAME as given |
| `string_references` | code references to the text NAME, whatever reads it |
| `ambiguous` | `true` when NAME is in more than one enum |
| `note` | why no enum is reported, `null` when one is |
| `enums[]` | one object per enum, below |
| `enums[].label`, `variants`, `index` | first three names, variant count, NAME's index |
| `enums[].writers[]` | `function`, `table`, `arm` (index writing NAME), `tag` (in words, as in the text) |
| `enums[].arrays[]` | `address`, `position`, `functions` (passing the array) |
| `enums[].tables[]` | `function`, `table`, `tied_by` (`niche tag`, `plain tag` or `arm count`), `confidence`, `confidence_reason` (`null` when `high`), `distinct_handlers`, `handlers[]`, `copies[]` |
| `handlers[]` | `address`, `copies` (its twins, at most 20), `callees[]` |
| `callees[]` | `address`, `copies`, `callees[]` (the next level, empty at `--depth`) |
| `tables[].copies[]` | `function` (a copy of the row's function), `table`, `handlers` (addresses) |
| `enums[].tables_not_listed` | tables over the enum past `--top` |
| `tables_listed`, `tables_not_listed` | sums over the enums |

## Limits

- Nothing in a stripped binary names the enum a `match` is over. `by niche tag` says the table is over a type with that tag encoding and about as many variants; two enums that share both cannot be told apart. `by plain tag` and `by arm count` say less: a table over another enum with as many variants is listed too.
- `high` rates the tie to the enum. Drop glue over an enum whose variants hold different types is rated like a dispatcher, as in the second example, and so is any other `match` with a call of its own in most arms.
- Without a tag to compare, every table with as many arms as the enum is a candidate, and a function with several such tables has a row for each.
- A writer is found only when the largest jump table of its function loads NAME as a `(ptr, len)` literal in one arm. A `Serialize` inlined next to a larger table is not found: the fixture's `main` writes both enums, and only `Action` has a writer. A writer table that writes NAME in two arms counts the first.
- Any text that one arm of a table writes is read as a variant name. A field name, or the tag name of an internally tagged enum, gets an enum block of its own, mostly labelled `?`.
- The tag is traced through a subtracted bias, a default taken by a conditional move, and the niche above the sign bit of a `String` or `Vec` capacity. Any other decode gives `no tag load found`, and the table is then tied by arm count or left out.
- A `match` compiled to compares in place of a jump table is not found.
- A handler is a call from code that only the arm for NAME reaches. A call in code shared with another arm is not listed, and an inlined handler shows as its callees.
- `copies` is the answer of `twins` with its default threshold and its first 20 rows. Small handlers that differ in a constant only are paired with each other, and a copy of another shape may be missing. Read them as candidates. A dispatcher with more than 20 copies has the tables of the others as rows of their own.

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.14.13 (the remapped Linux x86-64 release build of 632445d1, made with the flags of scripts/package-release.sh) on Linux x86-64, on `xref-0.4.0` = the xref 0.4.0 Linux release binary (not stripped). Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
