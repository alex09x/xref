# xref changes

What changed between two builds of one program, in one ranked report: serde shapes, error tables, constants, block and instruction counts, new and removed functions.

`changes` takes two binaries as paths, the old build first, and needs no `--bin`. It composes what other commands read.

The `serde` section is [`xref schema --diff`](schema.md) over every serde type of both builds.

The `errors` section is [`xref errors --diff`](errors.md) over every table of the old build with 8 or more rows naming a message template, at least half of its rows. Each is compared with the table of the new build that shares the most templates with it, as many as half of the old table's rows that name a message or more. Only pairs whose comparison is not empty are listed, a table with a shifted range first: the index of an error is often its code on the wire.

Then the functions of the two builds are paired in four passes, each function at most once:

1. Functions with the same code hash in both builds (the instruction stream with addresses abstracted, as [`xref match`](match.md) computes it) are unchanged. Several with one hash pair first by the locations and strings each refers to, then in address order.
2. The rest are paired through a panic location or a string they share. A location in the standard library, under the `/rustc/` path that release builds of Rust give it, proposes no candidates, and neither does a location or a string that more than 512 of the functions pass 1 left in a build have. Each candidate is scored as `match` scores it, and a mutual best match with a score of 50 or more that no other candidate ties is kept. An edit near the top of a file moves every panic location below it, so the locations of the old build are first moved to the lines they have in the new one. A function whose code is unchanged, and that no other function shares its code with, says where its lines went when the same instructions refer to them in both builds. A location between two such lines moved as far as they did. When the two moved by different amounts, an edit lies between them: the location is looked up at both distances and counts once in a score, at the line nearer to one the candidate has. A location in a file that no unchanged function refers to stays at its line. When unchanged functions place one line of the old build at two lines of the new one, that line is not known, nor is a line between it and the nearest seen line on either side: a location there is left out, and the function may then have no key at all.
3. A function whose code is the same in both builds with every instruction as long as before, and that no other function shares its code with, makes its calls at the same offsets. What the old build calls at one of them is what the new build calls at the same one. An offset where only one build has a call to a function of the image is skipped. The pair is kept when every such call site of the two functions names it: one site that names another function, paired or not, speaks against it. Such a pair is marked `[by call site]`.
4. Handlers of one family share their locations, strings and constants, and their scores tie. What calls them and what they call differs. Pass 2 scored the candidates of each function. Those that scored 50 or more, lie within 5% of the best score in that list and are still unpaired are compared by their calls. The best score is the one pass 2 gave, also when another function has taken that candidate since. The candidate with the most callers and callees this function has too, at least one, is its pair when no other candidate has as many and the choice is the same from both sides. A caller or a callee is the same function in both builds when it is in a pair. Pass 1 does not say for certain which copy of one code is which, so a copy is known by its code, paired or not, and all the copies count as one. Such a pair is marked `[by calls]`.

A paired function whose block or instruction count differs is in `control flow`. One with the same counts and another set of constants is in `constants`. One with neither difference is counted as paired with the same shape, and is also listed in `immediates` when any of its immediates differ: small ones (64 or less) and powers of two included, so a limit of 10 that becomes 20 has a row there. The immediate of an instruction that sets the stack pointer (`sub rsp, N`, `add rsp, N`, `lea rsp, [rsp+N]`, `and rsp, -16`) is a frame size and does not count, nor does an address in the image. A pair in `constants` or `control flow` is not repeated in `immediates`. What is left is new (in the new build only) or removed (in the old build only). Every section shows at most `--top` rows and the number of rows not shown, and says so when there was nothing to read.

## Usage

<!-- xref:usage changes -->
```text
xref changes [OPTIONS] <OLD> <NEW>
```
<!-- /xref -->

## Arguments and options

<!-- xref:options changes -->
**Arguments**

| Option | Description | Default |
| --- | --- | --- |
| `<OLD>` | The old build: what the report reads as before. |  |
| `<NEW>` | The new build: what the report reads as after. |  |

**Options**

| Option | Description | Default |
| --- | --- | --- |
| `--top <TOP>` | Rows shown in each section; the rest are counted. | `20` |
| `--arch <ARCH>` | The slice of a universal Mach-O to read: `x86_64`, `arm64` or `arm64e`. By default the host's architecture, else the only readable slice. On a thin input it must name its architecture. Environment: `XREF_ARCH`. |  |
| `--json` | Emit the report as JSON (`schema_version` 1). |  |
<!-- /xref -->

## Examples

### Two releases of one program

<!-- xref:run -->
```console
$ xref changes --top 3 xref-0.6.0 xref-0.7.0
```

```text output
old  xref-0.6.0  (6104 functions)
new  xref-0.7.0  (6465 functions)
functions: 5880 unchanged, 87 changed, 24 paired with the same shape, 474 new, 113 removed
note: pairings with a low score, marked [low score N]: 9
note: pairings by the call site of an unchanged caller, marked [by call site]: 24
note: pairings whose score tied, decided by their callers and callees and marked [by calls]: 3
note: serde rows read "this" as OLD and "other" as NEW
serde (4):
  struct Arguments: field removed (only in this): [0] request: sequence required, map required
  struct Arguments: field added (only in other): [0] ?: sequence required, map unknown
  struct LiveToolArguments: field removed (only in this): [0] request: sequence required, map required
  1 more not shown (--top)
errors: none
  note: in the tables compared, rows naming no message that could be read: 188 of OLD, 188 of NEW (they are not compared: a message listed as removed or new may be one the other build still has in such a row, and a change in such a row is not listed)
constants (14):
  old 0x5d1d20..0x5d3632  new 0x644280..0x645bd9  gone 80 (0x50), 584 (0x248)  new 600 (0x258)  at src/live/watch/perf_stream.rs:311
  old 0x107790..0x107b85  new 0x1155b0..0x1159a5  gone 6309900510019685914 (0x5791451523c78e1a), 14664730316120991531 (0xcb839686834b272b)  new 2378619908449709705 (0x21028e344ad12e89), 7606584876687398199 (0x699004a4d8cf9537)  at /build/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/lib/rustlib/src/rust/library/core/src/ops/function.rs:166
  old 0x107b90..0x107f85  new 0x1159b0..0x115da5  gone 4094081414212451723 (0x38d1195ad7a97d8b), 17326031708689217075 (0xf0726e0ab3933633)  new 1116053736723862120 (0xf7d04f5dfac5268), 17099790206429820942 (0xed4ea8981bf3f80e)  at /build/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/lib/rustlib/src/rust/library/core/src/ops/function.rs:166
  11 more not shown (--top)
immediates: none
control flow (73):
  old 0x3a4dc0..0x3a83e8  new 0x455da0..0x45cf7c  blocks 389 -> 1007 (+618)  instructions 2612 -> 5548 (+2936)  at src/profile/resolve.rs:98  constants gone 88 (0x58), 264 (0x108), 2232 (0x8b8) new 68 (0x44), 80 (0x50), 89 (0x59), 133 (0x85), 191 (0xbf), 192 (0xc0), and 28 more
  old 0x579e20..0x57d073  new 0x5dc1d0..0x5e1469  blocks 573 -> 846 (+273)  instructions 2496 -> 3920 (+1424)  at src/profile/diff.rs:136  constants gone 67 (0x43), 68 (0x44), 72 (0x48), 80 (0x50), 92 (0x5c), 872 (0x368), and 4 more new 74 (0x4a), 91 (0x5b), 93 (0x5d), 104 (0x68), 106 (0x6a), 112 (0x70), and 18 more
  old 0x58bf60..0x58fcd1  new 0x5f63e0..0x5fc082  blocks 547 -> 830 (+283)  instructions 2917 -> 4409 (+1492)  at src/profile/report.rs:279  constants gone 544 (0x220), 608 (0x260), 1544 (0x608), 18446744073709551528 (0xffffffffffffffa8) new 68 (0x44), 90 (0x5a), 98 (0x62), 99 (0x63), 108 (0x6c), 112 (0x70), and 19 more
  70 more not shown (--top)
new functions (189):
  0x65e880..0x6623ac  size 0x3b2c  strings 41  closest none  at src/profile/alloc/render.rs:221
  0x662cd0..0x663f88  size 0x12b8  strings 0  closest none  at src/profile/unwind.rs:196
  0x1ae6e0..0x1af7cb  size 0x10eb  strings 1  closest none  at src/profile/capture_stream.rs:251
  186 more not shown (--top)
  285 more without a panic location or a string, counted only
removed functions (9):
  0x194250..0x1952f8  size 0x10a8  strings 2  closest 101  at src/profile/capture_stream.rs:141
  0x574420..0x579e20  size 0x5a00  strings 64  closest 2073  at src/profile/mcp.rs:55
  0x668b20..0x668ce9  size 0x1c9  strings 2  closest none
  6 more not shown (--top)
  104 more without a panic location or a string, counted only
```
<!-- /xref -->

Release 0.7.0 added the allocation profile. The first new function is its report at `src/profile/alloc/render.rs`, and `closest none` says pass 2 scored it against no function the old build has left unpaired. Two functions of the old build at `src/profile/capture_stream.rs:141` have the same size, and both score 503 against one function of the new build. Pass 4 paired the first of them with it by the callers and callees they have in common: it is the seventh row of `control flow`, past `--top 3`. The second is the first removed function, and its `closest 101` is its best score against a function still unpaired. The second removed function, at `src/profile/mcp.rs:55`, scores 2073 against a function that is listed as new. That one scores higher against another function of the old build, which is paired with a third function, so the two stay apart with a high `closest` on both sides.

### Four known changes

This example was recorded on the end-to-end fixture `tests/fixtures/changes`, a cargo project built with `--release` as `old` and with `--features next` as `new`, both stripped with `objcopy --strip-all --keep-section=.eh_frame`. The `new` build differs by one new optional field in a serde struct, one new variant in the middle of a 14-variant error enum, a limit of 1000 that becomes 1500 in a comparison, and one new early return in another function.

```console
$ xref changes --top 1 old new
```

```text output
old  old  (680 functions)
new  new  (687 functions)
functions: 634 unchanged, 4 changed, 15 paired with the same shape, 34 new, 27 removed
note: pairings with a low score, marked [low score N]: 1
note: pairings by the call site of an unchanged caller, marked [by call site]: 13
note: serde rows read "this" as OLD and "other" as NEW
serde (1):
  struct Settings: field added (only in other): [3] retries: sequence optional, map optional, always written by the serializer
errors (2):
  note: in the tables compared, rows naming no message that could be read: 8 of OLD, 8 of NEW (they are not compared: a message listed as removed or new may be one the other build still has in such a row, and a change in such a row is not listed)
  old 0x216b0..0x21ffb  new 0x21c20..0x2259f  rows 6..=13 -> 7..=14 (+1)
  1 more not shown (--top)
constants (1):
  old 0x21640..0x216a4  new 0x21bb0..0x21c14  gone 1000 (0x3e8)  new 1500 (0x5dc)  at src/main.rs:92
immediates: none
control flow (3):
  old 0x22000..0x22121  new 0x225a0..0x226e1  blocks 10 -> 12 (+2)  instructions 72 -> 79 (+7)  at src/main.rs:104
  2 more not shown (--top)
new functions (2):
  0x29600..0x29711  size 0x111  strings 1  closest none  at <cargo registry>/itoa-1.0.18/src/lib.rs:331
  1 more not shown (--top)
  32 more without a panic location or a string, counted only
removed functions: none listed
  27 without a panic location or a string, counted only
```

The location of the new function is shortened here: the binary holds the full path of the crate source on the machine that built it. With the default `--top 20`, `errors` also lists `new message at 6: "store throttled for {} ms"`, and `control flow` also lists the serde_json deserializer of `Settings` and the `Display` function of the error enum, which both changed with the new field and the new variant.

### A build against itself

```console
$ xref changes old old
```

No section lists a row: each function with a code hash pairs with itself in the first pass, and the short stubs without one are mostly paired by the call sites of their callers. A stub without a hash, a panic location, a string or a call from an unchanged function is counted as new and removed, 26 on each side for this fixture, and the two sections print `none listed` above that count.

## Reading the output

- A section with nothing in it prints `none`. `none listed` is a section of functions that are only counted, and with `--top 0` a section that has rows prints its total and `N not shown (--top)`. A note of the section follows on its own line, after `none` as well.
- The header names both files with their function counts, then counts the unchanged functions (same code), the changed ones (in `constants` or `control flow`), the pairs whose code differs with the same block and instruction counts and constants, the new and the removed functions. The notes under it count all the pairings of each kind. The mark itself is on the rows a section shows.
- `serde` rows are the changes of `schema --diff`, each prefixed with the kind and name of the type; `this` is the old build and `other` the new one.
- `errors` rows give the old and new range of the `Display` function, then `rows A..=B -> C..=D (+K)` for a range that moved, `new message at I`, `removed message at I`, or `reworded at I -> J`. A table with a moved range comes first, then the table with more messages. The note of the section counts the tables that were not compared, and says what the comparison leaves open: in the tables listed, the gaps where a reworded message cannot be told from a removed and a new one, and in every table compared the rows whose message could not be read. A table with such rows and no difference in the others has no row in the section, and the note counts its unread rows all the same. A template longer than 120 characters is cut in the text; the JSON has all of it.
- `constants` rows give both ranges, the constants gone and the constants new (six of each in the text, the rest counted), and the source location of the old function: its first one in the program's own source, or else its first one that is not under `/rustc/`, or else its first one. A toolchain that keeps the real path of its library sources, as the builds of the example do, gives the standard library a path outside `/rustc/`, and the second rule then shows a location of the standard library.
- `immediates` comes after `constants` and its rows read the same way, `gone 10 (0xa)  new 20 (0x14)`, with every immediate that differs.
- `control flow` rows give both ranges, the block and instruction counts in both builds with their difference, the source location, and the changed constants when there are any.
- `new functions` and `removed functions` list the unpaired functions that have a panic location or a string, with their range, size, number of strings, `closest` and source location. `closest` is the best score pass 2 gave the function against a function the other build has left unpaired, or `none` when it scored against none of them. A location or a string that more than 512 of the functions pass 1 left share proposes no candidate, also when the later passes leave few of them, and neither does a location under `/rustc/`: a function whose only evidence is such a key reads `closest none`. Once another key proposes a candidate, the score counts every shared location and string, as `match` weighs them. A high `closest` says the other build has an unpaired function much like this one: two candidates that tie, or a candidate with a better match of its own. The functions with neither a location nor a string are counted on the last line.
- `[low score N]` marks a pairing by evidence whose score is under 100, or whose runner-up on either side is within 5% of it (the default `--ambiguity-ratio` of `match`). `[by call site]` and `[by calls]` mark the pairings of passes 3 and 4.
- Every row of `constants` and `control flow` has the addresses in both builds, to go on with [`xref diff-c`](diff-c.md).

## Order of the rows

In the four function sections a function with a panic location in the program's own source comes first. Cargo names the files of the workspace by a relative path, and the files of a dependency or of the standard library by an absolute one, so a location that is not an absolute path (`/…`, or `C:\…` and `\\…` from a build on Windows) is read as the program's own.

- `constants` and `immediates`: then the row with a constant that changed in the fewest functions of `constants` and `control flow`. A struct that grew moves one offset in every function that reads it, and a limit changes in one. Then the row with fewer changed constants.
- `control flow`: then the largest change of the instruction count, up or down, relative to the instruction count in the old build.
- `new functions` and `removed functions`: then the lowest `closest`, then the larger function.

## JSON

`--json` prints one object with `schema_version: 1`. Addresses are hex strings.

| Field | Meaning |
| --- | --- |
| `old`, `new` | `{path, functions}` of each build |
| `counts` | `{unchanged, changed, same_shape, new, removed, low_score, by_call_site, by_calls}` |
| `serde`, `errors`, `constants`, `immediates`, `control_flow`, `new_functions`, `removed_functions` | One section each: `{note, total, not_shown, rows}`; `note` is present when there was nothing to read, and in `errors` when some tables were not compared or repeat a listed one, or when the rows listed leave something open; `new_functions` and `removed_functions` also have `counted_only`, the functions without a panic location or a string |
| `serde.rows` | The changes of `schema --diff`: `{type, kind, change, this, other}`; `this` or `other` is absent where the change has no such side: an added field has no `this` |
| `errors.rows` | `{old_function, new_function, change, old_index, new_index, delta, old_template, new_template}`; `change` is `shifted`, `new`, `removed` or `reworded`; an index is a string, one index or an inclusive range: `"6"` or `"6..=13"`; absent fields do not apply |
| `constants.rows` | `{old, new, paired_by, score, low_score, location, constants_gone, constants_new}`; `old` and `new` are `{start, end}`; `paired_by` is `evidence`, `call site` or `calls`; `score` is the evidence score of the pair whatever paired it; `location` is absent for a function without a panic location |
| `immediates.rows` | The fields of `constants.rows`; `constants_gone` and `constants_new` list every immediate that differs, small ones and powers of two included; a pair here is still counted in `counts.same_shape` |
| `control_flow.rows` | The fields of `constants.rows` and `old_blocks`, `new_blocks`, `old_instructions`, `new_instructions`, `block_delta`, `instruction_delta` |
| `new_functions.rows`, `removed_functions.rows` | `{range, size, location, strings, closest_score}`; `closest_score` is 0 where the text says `closest none`; `location` is absent for a function without a panic location |

## Limits

- An unpaired function may be a changed one whose candidates tie and whose callers and callees do not tell them apart: copies of one generic function, or handlers of one family called from one place. It is then listed as removed in one build and new in the other, both with a high `closest`.
- A pair marked `[by call site]` says the two functions are called from the same place, and one marked `[by calls]` that they have callers and callees in common. A function replaced by another one at all its call sites reads as one changed function.
- Pass 2 moves a panic location above the first or below the last line that an unchanged function places by as much as that line moved. A second edit between the two is not seen, and the location is then compared at the wrong line.
- A panic location between two lines that moved by different amounts is looked up at both distances, so a function of the new build with a panic site at the wrong one of the two lines is a candidate as well, and scores as high for it as the right one. Other evidence usually separates the two. When it does not and the right function is gone, the pair is wrong.
- A function too short for a code hash (fewer than four instructions) and without a panic location, a string or a call from an unchanged function is never paired.
- Strings are compared by the first 64 bytes at their address, as `match` reads them, and string literals have no terminator. A short literal followed by other data in the new build is another string to the pairing.
- Constants are compared as sets of the non-trivial immediates of a function (above 64, not a power of two, not a small negative number, not an address in the image). A value inside a segment of the image is read as an address, unless a segment of the image starts below 0x1000. This reads the layout of the segments, not the type of the file. An ELF position-independent executable is linked at 0 and reaches its data relative to `rip`, so there every immediate of its code is a number, and so is every displacement the code hash reads: a function whose frame size or a field offset changed is not an unchanged one, and a later pass pairs it or lists it as removed and new. A Mach-O image has no segment there, so a number in the range of its segments, from 0x100000000 up in an executable, is read as an address. A constant that moved inside a function is not a change, and a constant that the compiler folded into another instruction sequence shows up as a control flow change instead.
- A pair whose code differs with the same block count, instruction count and set of constants is counted as paired with the same shape. A constant of 64 or less, or a power of two, is outside the set, so a change of one is such a pair, and `immediates` lists it. Immediates are compared as sets too: a value that moved inside the function, or one that now appears twice, is no change. A pair that differs only by another register, a branch to another block or its frame size has no row. A frame size is read from an instruction that sets the stack pointer; one kept in another register first is read as an immediate. A pair in `constants` or `control flow` names only its non-trivial constants, so a small immediate that changed with them is not named.
- Blocks are counted from the instruction stream: the entry, every branch target inside the function, and every instruction after a branch, a return or a trap. They are not the structured blocks of the pseudo-C.
- A change in a function inlined into several callers shows up in each of them.
- The `errors` section reads the tables where at least 8 rows, and at least half of the rows, name a message template. It pairs tables by shared templates, which does not prove that two tables are one enum: a table that holds part of the messages of another is compared too. When several tables of the new build share as many templates, they stand for one enum if each differs from the old table in the same way; otherwise the old table is counted in the note and not compared.
- The `serde` section pairs types by name, as `schema --diff` does; an enum without a Rust name is paired by its variant names.
- The own-source rule reads the path only. In a build that names its own files by absolute paths it places no row first, and a dependency named by a relative path counts as the program's own.

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.14.13 (the remapped Linux x86-64 release build of 632445d1, made with the flags of scripts/package-release.sh) on Linux x86-64, on `xref-0.6.0` = a release-profile build of xref 0.6.0 for x86_64-unknown-linux-gnu (not stripped); `xref-0.7.0` = a release-profile build of xref 0.7.0 for x86_64-unknown-linux-gnu (not stripped). Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
