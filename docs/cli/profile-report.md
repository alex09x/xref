# xref profile report

Summarize a recorded profile (`.xprof`, from [`live profile`](live-profile.md)
or [`profile import`](profile-import.md)): the hottest functions, basic
blocks, source lines, caller paths or instructions, with self and total
shares.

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
| `--by <BY>` | What a row aggregates: function, basic block, source line, caller path, instruction, or thread (each thread with its hottest functions). Values: `function`; `block`; `line`; `caller-path`; `instruction`; `thread` (Each thread with its samples and the functions they were in). | `function` |
| `--json` | Print the report as JSON. |  |
| `--folded <FOLDED>` | Also write folded stacks (flame-graph input) to this file. |  |
| `--within <WITHIN>` | Keep samples whose call chain includes this function or address. |  |
| `--window <WINDOW>` | Select one captured trigger window (numbered from one). |  |
| `--merge-windows` | Report the union of all captured windows. |  |
| `--from <FROM>` | Keep the samples from this time on, in seconds from the first sample (12, 2.5 or 500ms). |  |
| `--to <TO>` | Keep the samples before this time, in seconds from the first sample. |  |
| `--time-from <TIME_FROM>` | Keep the samples from this time on the recording's clock, in seconds as `perf script` prints them. |  |
| `--time-to <TIME_TO>` | Keep the samples before this time on the recording's clock. |  |
| `--windows <WINDOWS>` | File of time windows on the recording's clock, one per line: FROM TO [LABEL]; one result per window. |  |
| `--log-pattern <LOG_PATTERN>` | Read the windows from the lines of the --windows file (a log) this pattern matches, as `slow step name={label} end={end} took_ms={duration_ms}`. |  |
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
7995 samples, 0 lost, 0 dropped; partial=true
target mapping: /srv/xref-docs/rg
  32.50% self   32.50% total       2598 [kernel]:entry_SYSCALL_64
  18.65% self   26.43% total       1491 target:fn_430060
  14.15% self   60.86% total       1131 target:unknown
  11.87% self   11.89% total        949 target:fn_10b0c0
   3.56% self    3.56% total        285 [kernel]:__fsnotify_parent
   3.51% self    3.51% total        281 [kernel]:ksys_write
   3.50% self    3.53% total        280 target:fn_4752a0
   3.29% self    7.60% total        263 target:fn_4302b0
warning: capture_coverage_is_incomplete
warning: cfi_unwind_stopped_outside_mapped_function
warning: cfi_unwind_stopped_return_address_unavailable
warning: unresolved_frames_preserved_by_module
```

```stderr
xref: load 2.5ms, total 121.4ms
```
<!-- /xref -->

### Hottest instructions

<!-- xref:run max=12 -->
```console
$ xref -b rg profile report rg.xprof --top 6 --by instruction
```

```text output
7995 samples, 0 lost, 0 dropped; partial=true
target mapping: /srv/xref-docs/rg
  18.65%       1491 0x43009e
  11.86%        948 0x10b1fa
   8.63%        690 0x469f32
   5.40%        432 0x467b7d
   3.39%        271 0x4752a1
   2.45%        196 0x4302c1
warning: capture_coverage_is_incomplete
warning: cfi_unwind_stopped_outside_mapped_function
warning: cfi_unwind_stopped_return_address_unavailable
warning: unresolved_frames_preserved_by_module
```

```stderr
xref: load 2.5ms, total 122.5ms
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
Recorded with xref 0.9.0 (the remapped release build of commit 3e573e1, made before the tag) on Linux x86-64, on `rg` = ripgrep 14.1.1 (official stripped release). Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
