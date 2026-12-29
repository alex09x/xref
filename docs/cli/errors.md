# xref errors

Every variant of the enum whose `Display` arm names a text: index, message template and placeholder count.

TARGET is a text (or part of one) that one variant's message contains, or a `0x` address inside the `Display` function. The text is found the way [`xref error`](error.md) finds it, including a later piece of a rustc format template, and the jump table of the arm that references it is read arm by arm. Each row shows the variant index, the message template with `{}` where arguments go, and the number of placeholders. When the compiler turned plain-string arms into a data table of pointer/length pairs indexed by the discriminant instead of a jump table, that table is read and the header says so. `--diff OTHER_BIN` finds the same enum in another binary, pairs the rows by template text and reports which index ranges stayed, which moved, and which templates exist on one side only.

## Usage

<!-- xref:usage errors -->
```text
xref errors [OPTIONS] <TARGET>
```
<!-- /xref -->

## Arguments and options

<!-- xref:options errors -->
**Arguments**

| Option | Description | Default |
| --- | --- | --- |
| `<TARGET>` | Text (or part of it) one variant's message contains, or a `0x` address inside the `Display` function. |  |

**Options**

| Option | Description | Default |
| --- | --- | --- |
| `--table <TABLE>` | The jump table (or data table) to read, when the text is referenced from several. |  |
| `--arch <ARCH>` | The slice of a universal Mach-O to read: `x86_64`, `arm64` or `arm64e`. By default the host's architecture, else the only readable slice. On a thin input it must name its architecture. Environment: `XREF_ARCH`. |  |
| `--back <BACK>` | Also accept references this many bytes before the text (rustc format pieces start with a length byte). | `1` |
| `--diff <OTHER_BIN>` | Find the same enum in another binary and compare the two variant lists by template. |  |
| `--json` | Emit the result as JSON (`schema_version` 1). |  |
<!-- /xref -->

## Examples

The first example was recorded on a public binary; see [Provenance](#provenance). The others were recorded on the end-to-end fixture `tests/fixtures/errors_table.rs`, built with `rustc -C opt-level=2 -C strip=symbols` as `this`, and with `--cfg inserted` (four more variants after index 19) as `other`.

### The syntax errors of a regular expression

ripgrep 14.1.1 carries `regex-syntax` 0.8.4, whose `ast::ErrorKind` has 34 variants. One of its messages finds the enum. Three tables reference that text, so `--table` names the one with 34 arms; the candidates are listed as in [the example below](#a-text-referenced-from-several-tables).

<!-- xref:run max=40 -->
```console
$ xref -b rg errors "unclosed character class" --table 0x5134d8
```

```text output
function 0x3c3870..0x3c3cd0  table 0x5134d8  jump table  34 variants  confidence medium (2 of 34 arms name no text)
0 (0x0)  (no text)
1 (0x1)  "invalid escape sequence found in character class"  0 placeholders
2 (0x2)  "invalid character class range, the start must be <= the end"  0 placeholders
3 (0x3)  "invalid range boundary, must be a literal"  0 placeholders
4 (0x4)  "unclosed character class"  0 placeholders
5 (0x5)  "decimal literal empty"  0 placeholders
6 (0x6)  "decimal literal invalid"  0 placeholders
7 (0x7)  "hexadecimal literal empty"  0 placeholders
8 (0x8)  "hexadecimal literal is not a Unicode scalar value"  0 placeholders
9 (0x9)  "invalid hexadecimal digit"  0 placeholders
10 (0xa)  "incomplete escape sequence, reached end of pattern prematurely"  0 placeholders
11 (0xb)  "unrecognized escape sequence"  0 placeholders
12 (0xc)  "dangling flag negation operator"  0 placeholders
13 (0xd)  "duplicate flag"  0 placeholders
14 (0xe)  "flag negation operator repeated"  0 placeholders
15 (0xf)  "expected flag but got end of regex"  0 placeholders
16 (0x10)  "unrecognized flag"  0 placeholders
17 (0x11)  "duplicate capture group name"  0 placeholders
18 (0x12)  "empty capture group name"  0 placeholders
19 (0x13)  "invalid capture group character"  0 placeholders
20 (0x14)  "unclosed capture group name"  0 placeholders
21 (0x15)  "unclosed group"  0 placeholders
22 (0x16)  "unopened group"  0 placeholders
23 (0x17)  (no text)
24 (0x18)  "invalid repetition count range, the start must be <= the end"  0 placeholders
25 (0x19)  "repetition quantifier expects a valid decimal"  0 placeholders
26 (0x1a)  "unclosed counted repetition"  0 placeholders
27 (0x1b)  "repetition operator missing expression"  0 placeholders
28 (0x1c)  "special word boundary assertion is either unclosed or contains an invalid character"  0 placeholders
29 (0x1d)  "unrecognized special word boundary assertion, valid choices are: start, end, start-half or end-half"  0 placeholders
30 (0x1e)  "found either the beginning of a special word boundary or a bounded repetition on a \\b with an opening brace, but no closing brace"  0 placeholders
31 (0x1f)  "invalid Unicode character class"  0 placeholders
32 (0x20)  "backreferences are not supported"  0 placeholders
33 (0x21)  "look-around, including look-ahead and look-behind, is not supported"  0 placeholders
```

```stderr
xref: load 2.7ms, total 25.2ms
```
<!-- /xref -->

The rows are the variants in the order of [the `Display` impl in the source](https://github.com/rust-lang/regex/blob/regex-syntax-0.8.4/regex-syntax/src/ast/mod.rs). Rows 0 and 23 are `CaptureLimitExceeded` and `NestLimitExceeded`, the two messages that take an argument. This ripgrep was built by a rustc that passes such a message as an array of string pieces, which `errors` does not read (see [Limits](#limits)).

### All variants

```console
$ xref -b this errors "the queue is full"
```

```text output
function 0x14140..0x14bdb  table 0x4910  jump table  50 variants  confidence high
note: 1 trailing table entries enter shared code by fall-through and are not counted as variants
0 (0x0)  "connection refused by peer"  0 placeholders
1 (0x1)  "bad port {}"  1 placeholders
2 (0x2)  "configuration file is empty"  0 placeholders
3 (0x3)  "expected {} bytes, got {}"  2 placeholders
4 (0x4)  "permission denied for the store"  0 placeholders
5 (0x5)  "unknown user id {}"  1 placeholders
6 (0x6)  "the queue is full"  0 placeholders
7 (0x7)  "range {}..{} is empty"  2 placeholders
8 (0x8)  "the journal is corrupt"  0 placeholders
9 (0x9)  "retry limit {} reached"  1 placeholders
...
```

### A text referenced from several tables

```console
$ xref -b this errors is
```

```text output
xref: "is" is referenced from 2 tables; pass --table with one of:
  table 0x4910 in 0x14140..0x14bdb (50 variants)
  table 0x8b08 in 0x4698a..0x46e99 (23 variants)
```

### Comparing two builds

```console
$ xref -b this errors "the queue is full" --diff other
```

```text output
this   function 0x14140..0x14bdb  table 0x4910  jump table  50 variants  confidence high
other  function 0x14590..0x14fae  table 0x49d8  jump table  54 variants  confidence high
note (this): 1 trailing table entries enter shared code by fall-through and are not counted as variants
unchanged:
  0..=19
shifted:
  20..=49 -> +4  (other 24..=53)
only in this: none
only in other:
  20 (0x14)  "the ledger is sealed"  0 placeholders
  21 (0x15)  "the mirror is stale"  0 placeholders
  22 (0x16)  "the certificate expired"  0 placeholders
  23 (0x17)  "the tenant is suspended"  0 placeholders
changed: none
```

## Reading the output

- The header gives the function range, the table address, the form that was read (`jump table`, or `data table (pointer/length pairs indexed by the discriminant)`), the variant count and the confidence tier.
- Confidence is `high` when every row has a text, `medium` when at most half of the arms name no text, and `low` otherwise; the reason follows the tier when it is not `high`.
- A row is `INDEX (HEX)  "TEMPLATE"  N placeholders`. Literal braces in a message are written `{{` and `}}`, as in a format string. An arm that names no text prints `(no text)`.
- A `note:` line says what was left out, such as table entries past the end of the table that point into shared code.
- With `--diff`, the two sides are labelled `this` (the `-b` binary) and `other` (OTHER_BIN). `unchanged` lists index ranges paired at the same index; `shifted` lists `A..=B -> +K`, ranges of this side found K indices later (or earlier, `-K`) on the other side; `only in this` and `only in other` list templates without a partner; `changed` lists two rows at the same relative position whose texts differ. Rows without text are not compared and are counted in a note.
- The other binary is searched for the TARGET text (when TARGET is a text) and for the longest literal piece of up to eight of this enum's templates, longest templates first. Of the tables found, the one sharing the most templates with this enum is compared. When two tables share as many, they are listed with their addresses and nothing is compared; when no table shares a template, the command says so.

## JSON

`--json` prints one object with `schema_version: 1`. Addresses are numbers.

Without `--diff`:

| Field | Meaning |
| --- | --- |
| `function_start`, `function_end` | Range of the function holding the table |
| `table` | Address of the jump table or of the pointer table |
| `form` | `jump_table` or `data_table` |
| `variants` | Number of rows |
| `confidence` | `high`, `medium` or `low` |
| `confidence_reason` | Why the tier is not `high`, else `null` |
| `notes` | What was left out, as text |
| `rows` | `{index, template, placeholders}` per variant; `template` is `null` for an arm with no text |

With `--diff`:

| Field | Meaning |
| --- | --- |
| `this`, `other` | The header fields above for each side, without `rows` |
| `unchanged`, `shifted` | `{this_start, this_end, other_start, other_end, delta}` per range |
| `only_this`, `only_other` | Rows (`{index, template, placeholders}`) without a partner |
| `changed` | `{this, other}` row pairs at the same relative position whose texts differ |
| `ambiguous_gaps` | Number of gaps between paired rows where both sides have unpaired rows with text, but not as many: their rows are in `only_this` and `only_other`. A gap with such rows on one side only is an insertion or a removal and is not counted. Present only when above zero |
| `untexted_this`, `untexted_other` | Rows without text left out of the comparison |

## Limits

- Only a `Display` (or other `match`) compiled to a relative jump table, or to a pointer/length data table, is read; an enum dispatched through `if` chains gives no listing.
- A table without a range check is read until its entries leave the function; trailing entries that point into shared code entered by fall-through are dropped and reported in a note. An entry that happens to point at another block start would be listed as an extra variant.
- A table whose length comes from a range check keeps every entry, including one whose arm is also reached by fall-through.
- A row's text is the first byte template its arm loads, else the first `(ptr, len)` literal a call or a tail jump through a pointer takes, looked for only in the straight-line block from the arm start to its first jump or return. An arm that formats through a helper, jumps before loading its message, or loads it some other way, prints `(no text)`.
- A message holding a control character other than a newline or a tab is not read, so its arm prints `(no text)`.
- A message with arguments is read from the byte template of current rustc. Older compilers pass an array of string pieces: such an arm prints `(no text)`.
- A message that is one placeholder and no text (`"{}"`) is not read: the two bytes of its template cannot be told from other data.
- A data table ends at its first zero length entry, so an empty message and the variants after it are not listed.
- In a diff, when both sides have unpaired rows between two paired rows, but not as many, none of them is paired as changed; a note gives how many such gaps there are. Rows on one side only are an insertion or a removal.
- `--diff` picks the other build's table by the templates it shares with this enum. That does not prove the two tables are one enum: when the enum is gone from the other build, a table of another enum that shares a message with it is compared.
- Placeholders are written `{}` whatever their format spec (`{:>8.2}` included).
- A niche-encoded enum numbers its jump table by the encoded tag; the indices are the table's, not necessarily the declaration order.

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.14.16 (the remapped Linux x86-64 release build of 6bf8f31f, made with the flags of scripts/package-release.sh) on Linux x86-64, on `rg` = ripgrep 14.1.1 (official stripped release). Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
