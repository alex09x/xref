# xref profile report

Summarize a recorded profile (`.xprof`, from [`live profile`](live-profile.md)
or [`profile import`](profile-import.md)): the hottest functions, basic
blocks, source lines, caller paths or instructions, with self and total
shares, or the call sites that send a hot function its work.

## Usage

<!-- xref:usage profile report -->
```text
xref profile report [OPTIONS] <PROFILE>
```
<!-- /xref -->

## Arguments and options

<!-- xref:options profile report -->
**Arguments**

| Option | Description | Default |
| --- | --- | --- |
| `<PROFILE>` | The `.xprof` recording. |  |

**Options**

| Option | Description | Default |
| --- | --- | --- |
| `--top <TOP>` | Number of rows to print. | `30` |
| `--arch <ARCH>` | The slice of a universal Mach-O to read: `x86_64`, `arm64` or `arm64e`. By default the host's architecture, else the only readable slice. On a thin input it must name its architecture. Environment: `XREF_ARCH`. |  |
| `--by <BY>` | What a row aggregates: function, basic block, source line, caller path, instruction, thread (each thread with its hottest functions), callsite (the calls into the `--of` functions), or caller (the frame that called the `--of` function). With `--of`, line, caller and caller-path read the samples through that function: its own lines, its callers, the chains above it. Values: `function`; `block`; `line`; `caller-path`; `instruction`; `thread` (Each thread with its samples and the functions they were in); `callsite` (The call instructions that entered the `--of` functions, with the inline chain and the constant arguments at each); `caller` (The frame that called the `--of` function, inline frames counted). | `function` |
| `--of <FUNCTION>` | The function `--by callsite`, `line`, `caller` and `caller-path` look at: a name, a glob (`'mem*'`, `'*memmove*'`) or a regex between slashes, of the binary or a library; repeatable. |  |
| `--exclude <PATTERN>` | Leave out the samples a frame of which (inline frames counted) matches: a name, a glob or a regex between slashes; repeatable. The report gives the share left out. |  |
| `--share <SHARE>` | What the shares are of: the samples left after `--exclude`, or every sample read. Values: `remaining` (The samples left after `--exclude`); `total` (Every sample read, the excluded ones too). | `remaining` |
| `--depth <DEPTH>` | With `--by caller-path --of FUNCTION`: how many frames above it each chain keeps. | `2` |
| `--json` | Print the report as JSON. |  |
| `--folded <FOLDED>` | Also write folded stacks (flame-graph input) to this file. |  |
| `--within <WITHIN>` | Keep samples whose call chain includes this function or address. |  |
| `--window <WINDOW>` | Select one captured trigger window (numbered from one). |  |
| `--merge-windows` | Report the union of all captured windows; with --windows, the windows of the file read as one report, every --by view included, after a line with what of the run they cover. |  |
| `--by-label` | With --windows and --merge-windows: one merged report per window label. |  |
| `--from <FROM>` | Keep the samples from this time on, in seconds from the first sample (12, 2.5 or 500ms). |  |
| `--to <TO>` | Keep the samples before this time, in seconds from the first sample. |  |
| `--time-from <TIME_FROM>` | Keep the samples from this time on the recording's clock, in seconds as `perf script` prints them. |  |
| `--time-to <TIME_TO>` | Keep the samples before this time on the recording's clock. |  |
| `--windows <WINDOWS>` | File of time windows on the recording's clock, one per line: FROM TO [LABEL]; one result per window (in `profile report`, one for all with --merge-windows). |  |
| `--log-pattern <LOG_PATTERN>` | Read the windows from the lines of the --windows file (a log) this pattern matches, as `slow step name={label} end={end} took_ms={duration_ms}`; in `profile diff`, of the --windows-before and --windows-after logs too. |  |
<!-- /xref -->

## Examples

The profile is ripgrep filtering an endless input stream, recorded with
[`live profile`](live-profile.md).

### Hottest functions

<!-- xref:run max=20 -->
```console
$ xref -b rg profile report rg.xprof --top 8
```

```text output
8000 samples, 0 lost, 0 dropped; partial=true
target mapping: /srv/xref-docs/rg
  23.79% self   23.79% total       1903 [kernel]:entry_SYSCALL_64
  20.14% self   28.54% total       1611 target:fn_430060
  11.41% self   11.88% total        913 target:fn_10b0c0
   5.84% self   47.96% total        467 target:unknown
   4.84% self    4.84% total        387 [kernel]:__fsnotify_parent
   4.83% self   36.01% total        386 target:fn_de140
   3.19% self    3.19% total        255 [kernel]:arch_exit_to_user_mode_prepare.isra.0
   2.81% self    2.81% total        225 target:fn_4752a0
warning: capture_coverage_is_incomplete
warning: cfi_unwind_stopped_cfa_register_unavailable
warning: cfi_unwind_stopped_outside_mapped_function
warning: cfi_unwind_stopped_return_address_unavailable
warning: unresolved_frames_preserved_by_module
```

```stderr
xref: load 2.7ms, total 166.8ms
```
<!-- /xref -->

### Hottest instructions

<!-- xref:run max=12 -->
```console
$ xref -b rg profile report rg.xprof --top 6 --by instruction
```

```text output
8000 samples, 0 lost, 0 dropped; partial=true
target mapping: /srv/xref-docs/rg
  19.95%       1596 0x43009e
  11.25%        900 0x10b1fa
   3.95%        316 0x469f32
   1.85%        148 0x4752a1
   1.65%        132 0x138ef1
   1.57%        126 0xe2eae
warning: capture_coverage_is_incomplete
warning: cfi_unwind_stopped_cfa_register_unavailable
warning: cfi_unwind_stopped_outside_mapped_function
warning: cfi_unwind_stopped_return_address_unavailable
```
*Output cut here: lines 1–12 of 13 shown.*

```stderr
xref: load 2.5ms, total 146.4ms
```
<!-- /xref -->

### A time window

A profile of a whole run mixes start-up, the steady state and teardown.
`--from` and `--to` keep the samples of one span, in seconds counted from
the first sample of the recording; every view (`--by`, `--within`,
`--folded`, `--json`) reads only those samples:

```sh
# Skip the first 5 seconds of loading and stop before teardown:
xref -b ./app profile report app.xprof --from 5 --to 25
```

The report says what it kept, after the first line:

```text
time window: 5.000 s to 25.000 s of 31.212 s from the first sample; 4987 samples before it and 6201 after left out, 0 lost in it
```

The `lost` count of the first line is that of the whole recording. A live
capture records its losses without a time, so they cannot be placed in the
window. A second `time window:` line then counts them, and the report is
marked partial.

A recording whose samples carry no timestamps (`perf script` text written
without the time field) is refused, and so is a span with no samples in
it. A recording made with a trigger keeps its own windows, selected with
`--window`.

### A window on the recording's clock

`--time-from` and `--time-to` take times on the recording's own clock: the
sample times `perf script` prints. A program that logs when its slow steps
end can then have one step of an hours-long run reported by the times it
printed. Record with `perf record -k mono` so that the sample times are
`CLOCK_MONOTONIC`, the clock that Rust's `Instant` and
`clock_gettime(CLOCK_MONOTONIC)` read. Without `-k`, perf stamps samples with
its own clock, which can drift away from `CLOCK_MONOTONIC` over a long run.

```sh
# A step that ended at 17643549.487814 s on CLOCK_MONOTONIC after 700 ms:
xref -b ./app profile report app.xprof --time-from 17643548.787814 --time-to 17643549.487814
```

The window line gives the span on both clocks:

```text
time window: 17643548.787814 s to 17643549.487814 s on the recording clock, 24.304 s to 25.004 s of 25.004 s from the first sample; 185060 samples before it and 0 after left out, 0 lost in it
```

### Many windows, or windows from a log

`--windows FILE` reads one window per line, `FROM TO [LABEL]`, in seconds on
the recording's clock, and prints a report for each. Blank lines and lines
starting with `#` are skipped. The recording is read once for all the
windows: on 3.4 million samples one window took 0.3 s, and fifty took 0.6 s.

```text
# FROM TO LABEL
17643548.787814 17643549.487814 round9
17643526.484050 17643526.784050 round0
```

With `--log-pattern`, the file is the program's log instead, and every line
the pattern matches gives a window. The pattern is the text of such a line
with fields in braces:

- `{start}`, `{end}` and `{duration}` are numbers, and two of them make the
  window. They are in seconds; `{end_ns}`, `{end_us}` or `{duration_ms}` give
  another unit.
- `{label}` is the word that names the window. Without it a window is named
  by its line number in the log.

The text around the fields is looked for in order, and whatever lies between
is skipped, so the pattern names only what it needs. This program logs the
wall clock, then `CLOCK_MONOTONIC` when a step ended, then the step:

```text
1796697625.003406 17643549.487814 slow step name=round9 took_ms=700
```

A pattern that starts with a space reads `{end}` after the first space, from
the second column:

```sh
xref -b ./app profile report app.xprof --windows app.log \
  --log-pattern ' {end} slow step name={label} took_ms={duration_ms}'
```

Each report starts with its place in the list:

```text
--- window 10 of 10 ---
5349 samples, 0 lost, 0 dropped; partial=true
time window round9: 17643548.787814 s to 17643549.487814 s on the recording clock, 24.304 s to 25.004 s of 25.004 s from the first sample; 185060 samples before it and 0 after left out, 0 lost in it
target mapping: [perf MMAP2 target mapping]
  98.34% self   98.34% total       5260 target:slow_merge
```

With `--json` the reports are the `windows` array of one object. `--folded`
writes the stacks of one span, so it takes `--time-from` and `--time-to`
rather than a list.

### All the windows as one report

Starting with v0.13.1, `--merge-windows` with `--windows` reads the windows as
one report: it keeps the samples inside any of them and leaves out the rest of
the run. A slow-block log of a long run lists thousands of windows (up to
1,048,576 are read), and this gives one profile of all those blocks. Every
`--by` view works as it does for one span, `--of` with `line`, `caller`,
`caller-path` and `callsite` included, and so does `--folded`. A line before
the rows says how many windows there were and what of the run they cover,
counting overlaps once:

```text
merged windows: 3 windows (3 inside the recording) covering 1.500 s of 5.900 s from the first sample (25.4%); 45 samples outside them left out, 0 lost in them
```

`--by-label` gives one merged report per label instead, in the order the
labels first come. A log whose lines name the phase of a block
(`{label}` in `--log-pattern`, say `begin` and `actions`) gives one report per
phase, each headed `--- label begin (1 of 2) ---`. With `--json` the reports
are the `labels` array, each with its `label`, `time_window` and `report`. A
log pattern without `{label}` names each window by its line, so `--by-label`
refuses it.

### The call sites of a hot memcpy

`--by callsite --of FUNCTION` takes the samples in that function (a name, or a
glob such as `'*memcpy*'`) and groups them by the call that entered it: the
caller's frame holds the return address, and the call is the instruction
before it. Each row gives the inline chain at the call, innermost first, from
the binary's DWARF, and the arguments the call is made with that hold a
constant. `callsite` (`tests/fixtures/callsite.c`) copies with `memcpy` from
two helpers inlined into one loop, 144 and 256 bytes:

<!-- xref:run max=20 -->
```console
$ xref -b callsite profile report callsite.xprof --by callsite --of '*memcpy*'
```

```text output
callsites of /usr/lib/x86_64-linux-gnu/libc.so.6:__memcpy_avx512_unaligned_erms: 4923 samples, 87.69% of 5614, from 2 call sites
  52.10%       2565 0x12ef in target:pump (rdx=144)
                   copy_header at /srv/xref-docs/callsite.c:16
                   pump at /srv/xref-docs/callsite.c:25
  47.90%       2358 0x1304 in target:pump (rdx=256)
                   copy_record at /srv/xref-docs/callsite.c:20
                   pump at /srv/xref-docs/callsite.c:26
```

```stderr
xref: load 77.8µs, total 168.1ms
```
<!-- /xref -->

The rows add up to the function's samples. `--within` keeps the samples whose
chain passes through a function, as for the other reports. A caller in a
library has no row detail, and a recording without DWARF call chains
(`--callers fp`) can name the caller's caller for a leaf that keeps no frame,
which a warning says.

### One function's lines, callers and the chains above it

`--of FUNCTION` (a name, a glob or a regex between slashes; a function of the
binary or of a library) reads only the samples whose chain passes through it,
inline frames counted from the binary's DWARF, and counts each at the
function's innermost frame. `focus` (`tests/fixtures/focus.c`) inlines two
lookups into `scan`, calls `memcmp` from two functions, and reaches
`hash_block` from two paths.

`--by line --of` gives the function's own source lines, each with the frame it
called there (here the helper inlined on that line), so a line that pays for a
generic container shows which one:

<!-- xref:run max=12 -->
```console
$ xref -b focus profile report focus.xprof --by line --of scan
```

```text output
3015 samples through the --of function (37.81% of 7974), by its lines (with the frame each called)
  75.49%       2276  /srv/xref-docs/focus.c:29  target:scan  -> target:lookup_large
  24.51%        739  /srv/xref-docs/focus.c:28  target:scan  -> target:lookup_small
```

```stderr
xref: load 656.9µs, total 203.1ms
```
<!-- /xref -->

`--by caller --of` gives the frame that called the function, a library
function too:

<!-- xref:run max=12 -->
```console
$ xref -b focus profile report focus.xprof --by caller --of '*memcmp*'
```

```text output
413 samples through the --of function (5.18% of 7974), by the frame that called it
  51.57%        213  /usr/lib/x86_64-linux-gnu/libc.so.6:__memcmp_evex_movbe <- target:compare_left
  48.43%        200  /usr/lib/x86_64-linux-gnu/libc.so.6:__memcmp_evex_movbe <- target:compare_right
```

```stderr
xref: load 73.7µs, total 152.9ms
```
<!-- /xref -->

### The chains above a function

`--by caller-path --of ... --depth N` gives the chains of up to N frames above
the function:

<!-- xref:run max=12 -->
```console
$ xref -b focus profile report focus.xprof --by caller-path --of hash_block --depth 2
```

```text output
3035 samples through the --of function (38.06% of 7974), by the frames above it
  50.31%       1527  target:hash_block <- target:path_two <- target:main
  49.69%       1508  target:hash_block <- target:path_one <- target:main
```

```stderr
xref: load 69.6µs, total 190.7ms
```
<!-- /xref -->

The rows add up to the samples through the function. `--within` takes the
same patterns: a name the binary does not define (`'*memcmp*'`, a library
function) keeps the samples through any frame that matches. A library function
matches by the label the report prints, by its name alone, with only its
library's file name (`libc.so.6:__memcpy_avx512_unaligned_erms`), or by the
plain function its glibc variant implements (`memcpy`).

### Leaving out a pass

`--exclude PATTERN` (repeatable) leaves out the samples a frame of which
matches, inline frames counted, and says how many: here a verification pass
the measured path does not run. Shares are of the samples left, or with
`--share total` of every sample read. `profile diff --exclude` and `--folded`
leave them out too.

<!-- xref:run max=12 -->
```console
$ xref -b focus profile report focus.xprof --exclude 'verify*' --top 4
```

```text output
6465 samples, 0 lost, 0 dropped; partial=true
excluded: 1509 samples (18.92% of 7974 read); shares are of 6465 samples
target mapping: /srv/xref-docs/focus
  46.85% self   46.95% total       3029 target:hash_block
  46.62% self   46.64% total       3014 target:scan
   6.39% self    6.39% total        413 /usr/lib/x86_64-linux-gnu/libc.so.6:__memcmp_evex_movbe
   0.03% self    0.03% total          2 [kernel]:read_tsc
warning: capture_coverage_is_incomplete
warning: cfi_unwind_stopped_return_address_unavailable
warning: module_file_snapshot_not_proof_of_live_memory_bytes
```

```stderr
xref: load 62.6µs, total 170.7ms
```
<!-- /xref -->

## Reading the output

- The first line: samples, lost and dropped samples, and `partial=true` when
  some call chains could not be unwound completely.
- Each row: self share (samples in the function itself), total share (samples
  with the function anywhere on the stack), self sample count, and the frame:
  `target:fn_ADDR` for code in the binary, `target:unknown` for samples in the
  binary outside any known function, `[kernel]` or a library for the rest.
- Library frames are named like the binary's (`libc.so.6:memset`), from the
  library's own `.symtab` and `.dynsym`. A stripped library is also named from
  its separate debug file (`/usr/lib/debug/.build-id/…`, `.gnu_debuglink`, or
  debuginfod when `DEBUGINFOD_URLS` is set and `debuginfod-find` is installed),
  which has the internal names such as `__memset_avx2_unaligned_erms`. Without
  one, an internal implementation that an exported IFUNC resolver selects is
  named after the IFUNC (`memset`). Kernel frames are named from
  `/proc/kallsyms` (readable as root), except code of loadable modules, whose
  addresses can be reused within a boot, and `[vdso]` frames from the vdso. Both
  get names only when the report runs in the boot the recording was made in,
  because kernel addresses change with every boot.
- A recording of several events (`live profile --event cycles --event
  cache-misses`) adds `event` lines with each event's samples, count and the
  time it was counted, and gives each function, caller path, line or call site
  one share per event, then the ratios two counted events make: cache and
  branch misses per thousand cycles, instructions per cycle. Rows rank by the
  largest share of any event. `--json` puts them in `events`, and each row of
  `functions` and `paths` also carries every event's counts in its own
  `events` (self and total samples and counted periods for a function) and
  their `ratios` (of self and of total counts for a function), so a script
  comparing two runs reads every event from one report.
- Starting with v0.13.0, the rows of `--by line`, `--by caller`, `--by
  caller-path` and `--by callsite` with `--of FUNCTION` carry the same block
  in `--json`: `event_counts` (each event's self and total samples, counted
  periods and shares, the leading event first) and `ratios`. Self counts the
  samples in the function's own code, total every sample through the row; a
  call site's function is the innermost frame, so both are the same. The cells
  of a call site's `events` now carry each event's counted `period`.
- `warning:` lines name the reasons a chain stopped; they are counted, not
  hidden.
- `note:` lines say when the report is likely to mislead, and what to do:
  - With frame-pointer callchains (`perf record -g`, `live profile --callers
    fp`), when 10% or more of the samples are in library functions. A
    library built without frame pointers (glibc's `memcmp`, `memcpy`) hides
    or misnames the direct caller of those functions, so check their callers
    with a `--call-graph dwarf` recording.
  - For a [`profile import`](profile-import.md) with a base taken from
    `--base`, `--maps` or `perf script` text, when fewer than half of the
    return addresses in the target's call chains follow a call instruction
    (with 50 or more checked). With a correct base every one does. A base
    that is off by even one page still names functions, just the wrong ones.
    The report is then marked partial.

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.13.0 (the remapped Linux x86-64 release build of 59d32fa, made with the flags of scripts/package-release.sh) on Linux x86-64, on `rg` = ripgrep 14.1.1 (official stripped release); `callsite` = tests/fixtures/callsite.c built with `cc -O2 -g -U_FORTIFY_SOURCE -fno-builtin`; `focus` = tests/fixtures/focus.c built with `cc -O2 -g -fno-builtin`. Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
