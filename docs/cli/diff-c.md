# xref diff-c

Normalized cross-build pseudo-C diff between counterpart functions in two binaries.

Matches stripped functions between two builds (68aa57b vs v0.0.2 / e6037d0) by structural invariants and diffs normalized pseudo-C without address noise.

## Usage

<!-- xref:usage diff-c -->
```text
xref diff-c [OPTIONS] <ADDRS>...
```
<!-- /xref -->

## Arguments and options

<!-- xref:options diff-c -->
**Arguments**

| Option | Description | Default |
| --- | --- | --- |
| `<ADDRS>...` | Functions in this binary to compare (addresses or symbol names). |  |

**Options**

| Option | Description | Default |
| --- | --- | --- |
| `--other <OTHER>` | The other binary build to compare against; without it, `diff-c A B` compares two functions of this binary and keeps callee names. |  |
| `--arch <ARCH>` | The slice of a universal Mach-O to read: `x86_64`, `arm64` or `arm64e`. By default the host's architecture, else the only readable slice. On a thin input it must name its architecture. Environment: `XREF_ARCH`. |  |
| `--target <TARGET>` | Explicit counterpart address/symbol in `--other` (auto-matched when omitted). |  |
| `--fields` | Rewrite raw pointer offsets as inferred `->f_<off>` field hints before diffing. |  |
<!-- /xref -->

## Examples

All examples were recorded on public binaries; see [Provenance](#provenance).

### Diff-c ... 0xc7d60 (identical)

Confirms zero logic change in 0xc7d60 vs 0xcf8d0 across builds (116 normalized lines identical).

<!-- xref:run max=40 -->
```console
$ xref -b xref.stripped diff-c --other xref-v0.0.2.stripped 0xc7d60
```

```text output
  warning: scores, ratios and pseudo-C similarities are heuristics, not calibrated probabilities or semantic equivalence proof
  warning: candidate list capped at 128 of 292; omitted plausible candidates keep ambiguity
  warning: pseudo-C ordering is heuristic inference; structural scores remain explicit
=== diff 0xc7d60..0xc7fbf (current) vs 0xcf8d0..0xcfb2f (other, score 1261: locs:80 strs:0 imms:11 disps:0 nbrs:145 size:0x25f callees:4 same-code:+1000; pseudo-C similarity 1.000 (heuristic)) ===
  identical normalized pseudo-C (116 lines)
```

```stderr
xref: load 680.9µs, total 31.1ms
```
<!-- /xref -->

### Diff-c ... 0xd57c0 (changed)

Compact cross-build diff between 0xd57c0 (68aa57b) and 0xd5530 (v0.0.2).

<!-- xref:run max=40 -->
```console
$ xref -b xref.stripped diff-c --other xref-v0.0.2.stripped 0xd57c0
```

```text output
  warning: scores, ratios and pseudo-C similarities are heuristics, not calibrated probabilities or semantic equivalence proof
  warning: candidate list capped at 128 of 397; omitted plausible candidates keep ambiguity
  warning: pseudo-C ordering is heuristic inference; structural scores remain explicit
=== diff 0xd57c0..0xd6301 (current) vs 0xd5530..0xd6071 (other, score 1384: locs:240 strs:0 imms:4 disps:10 nbrs:105 size:0xb41 callees:8 same-code:+1000) ===
  ...
      }
      const void *@var_56 = (@slot_10 + @var_42);
-     usize @var_57 = 0xc2bc;
+     usize @var_57 = 0xc518;
      @var_29 = @slot_9;
      switch (*(u64 *)(@var_56)) {
  ...
```

```stderr
xref: load 657.4µs, total 70.5ms
```
<!-- /xref -->

## Reading the output

- The `warning:` lines state that scores and similarities are heuristics.
- The `=== diff` header names both functions, the structural score from [`match`](match.md) and the pseudo-C similarity.
- Then either `identical normalized pseudo-C (N lines)` or a line diff: `-` lines only in the current build, `+` lines only in the other, `...` marks unchanged lines left out. Addresses, labels and skip flags are normalized away before comparing.

### Two functions of one binary

Without `--other`, `diff-c A B` compares two functions of the same binary, for example two
twins that differ in one callee. Callee names are kept (`fn_401a00` vs `fn_402b00`), since
in one binary a different callee is a real difference rather than a moved address; locals,
slots and labels are still normalized.

```sh
xref -b app diff-c 0x401150 0x401620
```

## Limits

- Equal normalized pseudo-C is strong evidence of unchanged logic, not a proof; constants folded differently by the compiler show up as differences.
- The counterpart is chosen by `match`; check its score margin when several candidates are close.

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.14.18 (the remapped Linux x86-64 release build of 0504225d, made with the flags of scripts/package-release.sh) on Linux x86-64, on `xref.stripped` = a stripped xref build (the binary of the home-page examples); `xref-v0.0.2.stripped` = stripped xref 0.0.2. Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
