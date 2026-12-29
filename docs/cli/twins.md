# xref twins

Other monomorphized copies of a function in the same binary, scored by shared locations, strings, control flow, instruction classes and callees.

A generic Rust function is compiled once per type it is used with. The copies come from the same source lines, so they share panic locations and referenced strings, and they keep the same control-flow shape and instruction sequence while field offsets, element sizes and some callees (other instantiations) differ. `xref twins` reads one signature per function of the binary (the same pass [`xref match`](match.md) uses), picks the functions that share a rare feature with the query (a panic location, a string, an immediate or a callee that at most 64 functions have, or an identical normalized body), and scores each of them. Callees that differ count as equal when they are twins of each other, judged one level down.

## Usage

<!-- xref:usage twins -->
```text
xref twins [OPTIONS] <ADDR>
```
<!-- /xref -->

## Arguments and options

<!-- xref:options twins -->
**Arguments**

| Option | Description | Default |
| --- | --- | --- |
| `<ADDR>` | Function address or symbol name. |  |

**Options**

| Option | Description | Default |
| --- | --- | --- |
| `--top <TOP>` | Maximum number of twins listed, and of related rows. | `20` |
| `--arch <ARCH>` | The slice of a universal Mach-O to read: `x86_64`, `arm64` or `arm64e`. By default the host's architecture, else the only readable slice. On a thin input it must name its architecture. Environment: `XREF_ARCH`. |  |
| `--min-score <MIN_SCORE>` | Minimum twin score (0 to 1). | `0.7` |
| `--json` | Emit the report as JSON. |  |
<!-- /xref -->

## Examples

The first example was recorded on a public binary; see [Provenance](#provenance). The others run on `twins.stripped`, the stripped build of `tests/fixtures/twins.rs` (`rustc -C opt-level=2`). Its `summarize<T>` has a loop, a bounds-checked index, a string and a call to the generic `mix<T>`, and is instantiated for `u32`, `u64` and a 24-byte struct. Its `measure<T>` is instantiated for two types whose inlined method gives the copies different shapes. Four unrelated functions of similar size stand next to them.

### The copies of a sort in a real binary

xref 0.4.0 is not stripped, so the answer can be checked against its symbols. `0x18eec0` is one of the 53 instantiations of `core::slice::sort::stable::quicksort::quicksort`.

<!-- xref:run max=40 -->
```console
$ xref -b xref-0.4.0 twins 0x18eec0 --top 3
```

```text output
query 0x18eec0..0x18f850  instructions 618  blocks 95  edges 141  locations 2  strings 1  immediates 7  callees 6
confidence high
  0x18f850..0x1901e0  score 1.000  high  call 0x175310~0x175930 (twin)  call 0x18eec0~0x18f850 (twin)
  0x1b6b60..0x1b74f0  score 1.000  high  call 0x175310~0x18a3b0 (twin)  call 0x18eec0~0x1b6b60 (twin)
  0x1b5630..0x1b5fdf  score 0.880  high  blocks -2  call 0x162cb0~0x166150 (twin)  call 0x175310~0x189730 (twin)  call 0x18eec0~0x1b5630 (twin)  imms -[0x48,0xa8,0x1ffffffffffffffe,0xaaaaaaaaaaaaaaab] +[0x58,0xe0,0x7fffffffffffffe,0xffffffffffffffc0]  disps -[0x28,0x48,0x58] +[0x20,0x50,0x60,0x70]
related:
  0x19f900..0x1a07ed  score 0.691  medium  blocks +96  call 0x162cb0~- (query only)  call 0x175310~- (query only)  call 0x18eec0~- (query only)  call -~0x164390 (candidate only)  call -~0x168fa0 (candidate only)  call -~0x17e7a0 (candidate only)  call -~0x19f900 (candidate only)  imms -[0x48,0xa8,0x1ffffffffffffffe,0xffffffffffffffe8] +[0x60,0x98,0xff,0x150]  disps -[0x48,0x58] +[0x20,0x50]  (every panic location of the query, another shape)
  0x1a07f0..0x1a16dd  score 0.691  medium  blocks +96  call 0x162cb0~- (query only)  call 0x175310~- (query only)  call 0x18eec0~- (query only)  call -~0x164390 (candidate only)  call -~0x168fa0 (candidate only)  call -~0x17f090 (candidate only)  call -~0x1a07f0 (candidate only)  imms -[0x48,0xa8,0x1ffffffffffffffe,0xffffffffffffffe8] +[0x60,0x98,0xff,0x150]  disps -[0x48,0x58] +[0x20,0x50]  (every panic location of the query, another shape)
  0x193850..0x19431d  score 0.682  medium  blocks +13  call 0x162cb0~- (query only)  call 0x175310~- (query only)  call 0x18eec0~- (query only)  call -~0x1630a0 (candidate only)  call -~0x167400 (candidate only)  call -~0x177a30 (candidate only)  call -~0x193850 (candidate only)  call -~0x5743f1 (candidate only)  imms -[0x48,0xa8,0xaaaaaaaaaaaaaaab,0xffffffffffffffd0] +[0x68,0x70,0xe0,0x188]  disps -[0x28,0x40] +[0x20,0x38,0x68]  (every panic location of the query, another shape)
3 twins; 3 related; 13 candidates rejected within 0.15 under the threshold 0.70; 83 candidates scored
```

```stderr
xref: load 2.7ms, total 26.1ms
```
<!-- /xref -->

With `--top 200` the command lists 38 twins and 14 related rows. By symbol, those 52 functions are the other 52 instantiations of the same function, and none of the 17 instantiations of the unstable `quicksort` is among them. The 14 related copies pass both panic locations of the query and differ from it in shape: the three above have 13 and 96 more blocks.

### The other two instantiations

```console
$ xref -b twins.stripped twins 0x14360
```

```text output
query 0x14360..0x14452  instructions 62  blocks 10  edges 12  locations 1  strings 1  immediates 5  callees 2
confidence high
  0x14460..0x1454f  score 0.994  high  call 0x14050~0x14070 (twin)
  0x14260..0x1435e  score 0.979  high  call 0x14050~0x14020 (twin)
2 twins; 0 related; 0 candidates rejected within 0.15 under the threshold 0.70; 21 candidates scored
```

Both copies call another instantiation of `mix`; the row shows the query's callee, the candidate's callee and their relation.

### A copy with another shape

```console
$ xref -b twins.stripped twins 0x14210
```

```text output
query 0x14210..0x1425f  instructions 20  blocks 5  edges 5  locations 1  strings 1  immediates 0  callees 1
confidence high
related:
  0x14090..0x14204  score 0.645  medium  blocks +22  imms -[] +[0xbadcafe,0x24924925,0x51ed2701]  disps -[] +[0x40]  (every panic location of the query, another shape)
0 twins; 1 related; 1 candidates rejected within 0.15 under the threshold 0.70; 20 candidates scored
```

`measure::<u16>` has 20 instructions. `measure::<Grid>` has 95, most of them the inlined `Grid::area`. The bodies do not match, but both pass the panic location of the bounds check in `measure`.

### A function with too little evidence

```console
$ xref -b twins.stripped twins 0x14de0
```

```text output
query 0x14de0..0x14de5  instructions 2  blocks 1  edges 0  locations 0  strings 0  immediates 0  callees 0
too little evidence: 2 instructions (fewer than 12)
```

## Reading the output

- The header gives the query range and its evidence: instructions, basic blocks, edges between them, panic locations, strings, non-trivial immediates and static callees.
- `confidence` is `high` when the query has a panic location or a string; `medium` when candidates could only be picked by immediates, callees or an identical body; `low` when no function shares a rare feature with it. The reason follows the tier when it is not `high`.
- One row per twin: range, score in 0..1, the row's own confidence, then what differs: `blocks +N` (block count of the candidate minus the query's), `call Q~C (relation)` for each callee only one side calls (`twin`, `query only` or `candidate only`), `imms -[...] +[...]` and `disps -[...] +[...]` for immediates and field displacements only the query (`-`) or only the candidate (`+`) has. The text shows the first four values of each side; `--json` has all of them.
- A row is `high` when it shares a panic location or a string with the query and scores at least 0.85, `medium` when it shares one but scores lower, `low` when the match rests on structure only.
- `related:` lists candidates under the threshold that pass every panic location of the query, when no more than 64 functions pass one of those locations. A copy of a generic function keeps the panic sites of its own lines whatever the types inline into it. So does a function the query's lines are inlined into, and a function that inlines the same helper: read the block difference and the callees to tell them apart. A related row is `medium`.
- The last line counts the twins, the related rows, the candidates rejected less than 0.15 under the threshold (how sharp the cut was, related rows included) and all candidates scored.
- A query under 12 instructions, or with one block and no locations, strings, immediates or callees, reports `too little evidence` and lists nothing. Such a function is not listed for another query either.
- `--top` caps the twins and the related rows separately: `--top 3` prints up to three of each.

## Score

The score is a weighted mean over the evidence kinds either function has; a kind neither has is left out.

| Kind | Weight | Similarity |
| --- | --- | --- |
| `locations` | 30 | shared over all panic locations (file and line) |
| `classes` | 25 | twice the instructions the two functions have in common over the instructions of both. In common are the longest common subsequence of instruction classes (mnemonic and whether an operand is memory; registers, sizes and displacements ignored) of the first 1024 instructions of each, and past those the instructions that pair up by class whatever their order |
| `strings` | 15 | shared over all referenced strings |
| `cfg` | 15 | mean of the min/max ratios of block, edge and back-edge counts |
| `callees` | 10 | callees that are equal or twins (score at least 0.75 without their own callees, paired so that as many as possible count) over the larger callee count |
| `immediates` | 5 | shared over all non-trivial immediates |

On the fixture the instantiations of `summarize` score 0.93 to 0.99 against each other and every other candidate 0.40 at most; the default threshold 0.7 lies between. The two copies of `measure` score 0.65 against each other.

## JSON

`--json` prints one object, `schema_version` 1. Addresses are hexadecimal strings.

| Field | Meaning |
| --- | --- |
| `schema_version` | `1` |
| `query` | `start`, `end`, `instructions`, `blocks`, `edges`, `locations`, `strings`, `immediates`, `callees` |
| `verdict` | `twins`, `no twins` or `too little evidence` |
| `confidence`, `confidence_reason` | tier of the answer and why it is not `high` (`null` when it is) |
| `min_score` | threshold used |
| `candidates_scored` | candidates sharing a rare feature with the query |
| `rejected_near_threshold`, `near_window` | candidates scoring less than `near_window` under `min_score` |
| `twins[]` | `start`, `end`, `score`, `confidence`, `confidence_reason`, `parts` (per-kind similarity, `null` when absent), `block_delta`, `callees[]` (`query`, `candidate`, `relation`, `score`), `immediates` and `displacements` (`query_only`, `candidate_only`), `match_score` (the cross-build `match` score of the same pair, for reference) |
| `related[]` | The same fields for the candidates under `min_score` that pass every panic location of the query; empty unless no more than 64 functions pass one of those locations; at most `--top` rows |

## Limits

- Only copies that share a rare feature with the query are scored. Copies with no panic location, string, distinctive immediate or rare callee in common are not found, unless their normalized body is identical to the query's. `confidence` describes the evidence the query has, not whether every copy was found.
- Inlined drop glue or a different inlining decision in one copy changes its instruction sequence and lowers its score. Under the threshold, such a copy is listed as related only when it passes every panic location of the query and no more than 64 functions pass one of them. A copy that lost one of those panic paths, or a query without panic locations, gets no related row.
- A related row is not proof of a copy. A function the query is inlined into passes the same panic locations, and so does a function that inlines the same helper.
- Callee twins are judged one level down only, without their own callees. Two tiny callees with the same instruction classes pair as twins even when a small constant in them differs; the callees' weight is 10, a tenth of the score when all six kinds are present.
- At most 16 differing callees per side are paired as twins; the rest are listed as `query only` or `candidate only`.
- The score is a heuristic, not a probability.

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.14.18 (the remapped Linux x86-64 release build of 0504225d, made with the flags of scripts/package-release.sh) on Linux x86-64, on `xref-0.4.0` = the xref 0.4.0 Linux release binary (not stripped). Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
