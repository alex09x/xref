# xref profile diff

Compare two profiles by sample share: which functions got hotter or cooler.
Two recordings of the same binary are compared function by function; with
`--other NEW_BINARY` the second profile is of another build. Its functions are
then paired by the symbol names one function holds in each build, and the
hottest of the rest (up to 128) by their code with [`match`](match.md)
(heuristic, and marked as such). A time window of one recording can also be
compared with the rest of it.

## Usage

<!-- xref:usage profile diff -->
```text
xref profile diff [OPTIONS] <BEFORE> [AFTER]
```
<!-- /xref -->

## Arguments and options

<!-- xref:options profile diff -->
**Arguments**

| Option | Description | Default |
| --- | --- | --- |
| `<BEFORE>` | The earlier `.xprof` recording. |  |
| `[AFTER]` | The later `.xprof` recording; without it, time windows of BEFORE are compared with the rest of it. |  |

**Options**

| Option | Description | Default |
| --- | --- | --- |
| `--other <OTHER>` | Binary AFTER was recorded from, when it is another build: functions are then paired by the symbol names one function holds in each build, and the hottest left by their code (heuristic). |  |
| `--arch <ARCH>` | The slice of a universal Mach-O to read: `x86_64`, `arm64` or `arm64e`. By default the host's architecture, else the only readable slice. On a thin input it must name its architecture. Environment: `XREF_ARCH`. |  |
| `--top <TOP>` | Number of rows to print, at most 128. | `30` |
| `--json` | Print the comparison as JSON. |  |
| `--by <BY>` | What a row aggregates [possible values: function]. | `function` |
| `--min-delta <MIN_DELTA>` | Omit rows whose share changed by fewer percentage points than this. | `0` |
| `--exclude <PATTERN>` | Leave out the samples a frame of which matches, on both sides (repeatable). |  |
| `--from <FROM>` | Keep the samples from this time on, in seconds from the first sample (12, 2.5 or 500ms). |  |
| `--to <TO>` | Keep the samples before this time, in seconds from the first sample. |  |
| `--time-from <TIME_FROM>` | Keep the samples from this time on the recording's clock, in seconds as `perf script` prints them. |  |
| `--time-to <TIME_TO>` | Keep the samples before this time on the recording's clock. |  |
| `--windows <WINDOWS>` | File of time windows on the recording's clock, one per line: FROM TO [LABEL]; one result per window (in `profile report`, one for all with --merge-windows). |  |
| `--log-pattern <LOG_PATTERN>` | Read the windows from the lines of the --windows file (a log) this pattern matches, as `slow step name={label} end={end} took_ms={duration_ms}`; in `profile diff`, of the --windows-before and --windows-after logs too. |  |
| `--before-from <BEFORE_FROM>` | Compare with the samples of BEFORE from this time on its clock, instead of all of them (or the rest of the one recording). |  |
| `--before-to <BEFORE_TO>` | Compare with the samples of BEFORE before this time on its clock. |  |
| `--windows-before <WINDOWS_BEFORE>` | The windows of BEFORE, on its clock: a list (FROM TO LABEL) or its log read with --log-pattern. With --windows-after, the two recordings are compared over the windows whose labels both have (the same blocks of one workload), each side over its own. |  |
| `--windows-after <WINDOWS_AFTER>` | The windows of AFTER, on its clock, read like --windows-before. |  |
<!-- /xref -->

## Examples

### Two recordings of the same process

Two one-second [`live profile`](live-profile.md) recordings of the same
ripgrep process:

<!-- xref:run max=12 -->
```console
$ xref -b rg profile diff rg.xprof rg-2.xprof --top 6
```

```text output
sample-share delta (self samples); libraries and the kernel paired by name; cross-build target pairs are heuristic
 +51.59%  0.00% -> 51.59%   - -> [kernel]:unknown [only_after]
 -32.15%  32.15% -> 0.00%   [kernel]:entry_SYSCALL_64 -> - [only_before]
  -6.75%  6.75% -> 0.00%    [kernel]:arch_exit_to_user_mode_prepare.isra.0 -> - [only_before]
  -3.20%  3.20% -> 0.00%    [kernel]:__fsnotify_parent -> - [only_before]
  -2.87%  2.87% -> 0.00%    [kernel]:vfs_write -> - [only_before]
  -2.72%  2.72% -> 0.00%    [kernel]:apparmor_file_permission -> - [only_before]
```

```stderr
xref: load 2.5ms, total 136.1ms
```
<!-- /xref -->

### A window against the rest of the run

Given one recording and a time window of it, `profile diff` compares the
window with the samples outside it: what is hotter in a slow step than in
the rest of the run. The window is given as in
[`profile report`](profile-report.md): `--time-from` and `--time-to` on the
recording's clock, `--from` and `--to` in seconds from the first sample, or a
list of windows with `--windows` (and `--log-pattern`), each then compared
with the samples outside all of them.

```sh
xref -b ./app profile diff app.xprof --time-from 17643548.787814 --time-to 17643549.487814
```

The first lines say what each side read; the rows follow:

```text
after: time window: 17643548.787814 s to 17643549.487814 s on the recording clock, 24.304 s to 25.004 s of 25.004 s from the first sample; 185060 samples before it and 0 after left out, 0 lost in it
before: rest of the run: 25.004 s from the first sample outside 1 window; 5349 samples in them left out, 0 lost outside them
sample-share delta (self samples); libraries and the kernel paired by name; cross-build target pairs are heuristic
 +81.44%  16.90% -> 98.34%  target:slow_merge [same_image]
 -80.85%  80.85% -> 0.00%   target:steady_work [same_image]
  -0.50%  1.41% -> 0.92%    [kernel]:unknown [by_name]
```

`--before-from` and `--before-to` compare with another window of the run
instead of the rest. With two recordings, the window options select the
samples of AFTER, and `--before-from` and `--before-to` those of BEFORE.

### Two builds

`many` (`tests/fixtures/many_functions.c`) runs 96 functions in turn;
`many-slower` is the same source built with one of them doing more work. Every
function pairs by its symbol name, and the slower one rises:

<!-- xref:run max=8 -->
```console
$ xref -b many profile diff many.xprof many-slower.xprof --other many-slower --top 4
```

```text output
sample-share delta (self samples); libraries and the kernel paired by name; the two builds' functions are paired by unique symbol name
  +5.70%  0.55% -> 6.26%    target:work_17 [by_name]
  -0.51%  1.64% -> 1.13%    target:work_86 [by_name]
  -0.41%  1.35% -> 0.94%    target:work_51 [by_name]
  -0.39%  1.58% -> 1.19%    target:work_74 [by_name]
```

```stderr
xref: load 88.9µs, total 234.0ms
```
<!-- /xref -->

### The same blocks of two runs

Two runs of one workload recorded for the same time do not cover the same
work when one build is faster: it gets further into the input, and a diff by
time mixes that change of workload into the result. `blocks`
(`tests/fixtures/blocks.c`) logs a line per block, with its height and its
span on `CLOCK_MONOTONIC`; its first 40 blocks do `early_work` and the rest
`late_work`, and `blocks-faster` halves `common_work`. By time, `late_work`
grows against `early_work`, because the faster build got further into the
late blocks:

<!-- xref:run max=8 -->
```console
$ xref -b blocks profile diff blocks.xprof blocks-faster.xprof --other blocks-faster --top 4
```

```text output
sample-share delta (self samples); libraries and the kernel paired by name; the two builds' functions are paired by unique symbol name
 +17.60%  21.48% -> 39.08%  target:late_work [by_name]
 -16.60%  66.25% -> 49.66%  target:common_work [by_name]
  -0.91%  12.05% -> 11.14%  target:early_work [by_name]
  -0.05%  0.09% -> 0.04%    [kernel]:asm_sysvec_apic_timer_interrupt [by_name]
```

```stderr
xref: load 57.8µs, total 231.5ms
```
<!-- /xref -->

`--windows-before` and `--windows-after` take each run's own log (or list of
`FROM TO LABEL` windows), read with `--log-pattern`. The two are then compared
over the windows whose labels are inside both recordings, each side over its
own windows, so both cover the same blocks; the first lines say how many
matched and how much of each recording they cover. The pattern needs a
`{label}`, since a line number names nothing in the other log, and a block
that took no time (an empty window) is left out. `early_work` and
`late_work` now keep the same proportion to each other on both sides; their
shares rise only because `common_work`, the code that changed, takes less:

<!-- xref:run max=10 -->
```console
$ xref -b blocks profile diff blocks.xprof blocks-faster.xprof --other blocks-faster --windows-before blocks.log --windows-after blocks-faster.log --log-pattern 'block height={label} start_ns={start_ns} end_ns={end_ns}' --top 4
```

```text output
matched windows: 104 labels inside both recordings
before: 104 of 118 windows (108 inside the recording), 1.9 s of 2.0 s, 7629 of 7992 samples (95.5%)
after: 104 of 183 windows (164 inside the recording), 1.3 s of 2.0 s, 5066 of 8009 samples (63.3%)
sample-share delta (self samples); libraries and the kernel paired by name; the two builds' functions are paired by unique symbol name
 -16.54%  66.25% -> 49.70%  target:common_work [by_name]
 +10.50%  22.51% -> 33.00%  target:late_work [by_name]
  +6.10%  11.08% -> 17.17%  target:early_work [by_name]
  -0.03%  0.09% -> 0.06%    [kernel]:asm_sysvec_apic_timer_interrupt [by_name]
```

```stderr
xref: load 70.3µs, total 236.9ms
```
<!-- /xref -->

## Reading the output

- Each row: the change in sample share, the share before and after, the
  function (its name as [`profile report`](profile-report.md) prints it; both
  names when the two sides differ, `-` when one side has no counterpart), and
  how they were paired: `same_image`, `by_name` (a function of the binary
  whose symbol name one function holds in each build, or a library or kernel
  function of the same name in both), `same_module` (a library or kernel
  function of the same name in the same build of its module), `heuristic`
  (cross-build code match), `only_before` / `only_after` (a function with
  samples on one side only and no counterpart on the other), or `unmatched`
  (a function the code matcher was not asked about). An unnamed library
  function (`fn_ADDR`) is paired only within one build of the library.
- Starting with v0.13.0, a `heuristic` pair shows its code-match score
  (`[heuristic, score 1040]`; `--json`: `score`) and needs a score of at least
  100. A function removed in AFTER and an unrelated one added there often share
  a constant or two, which scores below that: the removed one is listed as
  `only_before` (its share before, 0% after) and the new one as `only_after`,
  not as a rename. The score adds the points of the evidence the two functions
  share (panic locations, strings, constants, field offsets, neighbours, see
  [`match`](match.md)); it has no upper bound and is not a probability.
  Pairing by symbol name is unchanged.
- Starting with v0.13.1, two functions whose symbols give them different names
  are never paired by their code, whatever the score: the name is the function's
  own, the last path segment outside generic arguments (`clone` in
  `<Table as Clone>::clone`, `remove_rows` in `<Table>::remove_rows`), without
  the suffix a compiler gives a local copy (`lookup.15569`, `lookup.llvm.4211`
  and `lookup.cold` are all `lookup`). Large
  functions share library code, constants and callees, and such a pair would
  read as a rename. A function moved to another module keeps its name and is
  still paired by code; stripped functions are paired by code as before.
- Library and kernel functions are included, so a change such as `memset`
  going from 65% to 0% after a buffer stops being zeroed shows up. Heap
  snapshots compare only the binary's functions, because the allocator in libc
  holds every byte.
- `-b` is the build of the BEFORE profile and `--other` the build of AFTER.
  When a recording does not match its build, the error names the profile and
  both image hashes, and says when the two builds are swapped.
- `--exclude PATTERN` leaves out, on both sides, the samples a frame of which
  matches (as in [`profile report`](profile-report.md)), so the shares
  compared are of what is left.
- Two recordings that each sampled several events (`live profile --event
  cycles --event cache-misses`) are compared once per event both sampled: an
  `event NAME:` section each, the leading event first (`--json`: an `events`
  object by name). Starting with v0.13.0 this holds over matched windows too
  (`--windows-before` and `--windows-after`): the matched-window summary, then
  one section per event over the same windows.
- Shares are normalized by each profile's sample count, so recordings of
  different lengths compare directly. Small deltas between two runs of the
  same workload, as here, are sampling noise.

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.14.2 (the remapped Linux x86-64 release build of c704494, made with the flags of scripts/package-release.sh) on Linux x86-64, on `rg` = ripgrep 14.1.1 (official stripped release); `many` = tests/fixtures/many_functions.c built with `cc -O2 -g`; `blocks` = tests/fixtures/blocks.c built with `cc -O2 -g`; `blocks-faster` = the same source built with `cc -O2 -g -DFASTER`; `many-slower` = the same source built with `cc -O2 -g -DSLOWER=17`. Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
