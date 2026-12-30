# xref profile import

Convert a profile recorded by Linux `perf` (`perf.data` or `perf script`
text) into an `.xprof` recording that the [`profile`](profile-report.md)
commands read. `--pid` selects every thread of the process; `--tid` keeps
only some of them. The target's runtime mapping comes from the recording's own
`MMAP2` records, from a saved `/proc/<pid>/maps` (`--maps`), or from a base
address (`--base`).

## Usage

<!-- xref:usage profile import -->
```text
xref profile import [OPTIONS] --out <OUT> <INPUT>
```
<!-- /xref -->

## Arguments and options

<!-- xref:options profile import -->
**Arguments**

| Option | Description | Default |
| --- | --- | --- |
| `<INPUT>` | `perf.data` file or `perf script` text. |  |

**Options**

| Option | Description | Default |
| --- | --- | --- |
| `--out <OUT>` | Path of the new `.xprof` recording. |  |
| `--arch <ARCH>` | The slice of a universal Mach-O to read: `x86_64`, `arm64` or `arm64e`. By default the host's architecture, else the only readable slice. On a thin input it must name its architecture. Environment: `XREF_ARCH`. |  |
| `--base <BASE>` | Runtime address of the lowest image virtual address, when no maps are given. |  |
| `--maps <MAPS>` | Saved `/proc/PID/maps` of the recorded process. |  |
| `--target-path <TARGET_PATH>` | Executable path as it appears in the maps or perf MMAP records. |  |
| `--pid <PID>` | Process ID to select from the recording: every thread of it. |  |
| `--tid <TIDS>` | Keep only this thread of the process (repeatable); all threads by default. |  |
| `--time-from <TIME_FROM>` | Keep only the samples from this time on the recording's clock, in seconds as `perf script` prints them. |  |
| `--time-to <TIME_TO>` | Keep only the samples before this time on the recording's clock. |  |
| `--windows <WINDOWS>` | Keep only the samples within the time windows of this file, one per line: FROM TO [LABEL] on the recording's clock. |  |
| `--log-pattern <LOG_PATTERN>` | Read the windows from the lines of the --windows file (a log) this pattern matches, as with `profile report`. |  |
| `--margin <MARGIN>` | Widen each window by this much on both sides (seconds, as 2 or 500ms). |  |
| `--max-samples <MAX_SAMPLES>` | Refuse a recording with more samples to keep than this. | `10000000` |
<!-- /xref -->

## Examples

The ripgrep process from [`live profile`](live-profile.md), recorded with
`perf record -g -p PID -o rg.perf.data -- sleep 1`, with its map saved by
`cat /proc/PID/maps > rg.maps`:

<!-- xref:run -->
```console
$ xref -b rg profile import --out rg-perf.xprof --maps rg.maps --pid 4084848 rg.perf.data
```

```text output
profile imported to rg-perf.xprof
```

```stderr
xref: load 2.4ms, total 26.3ms
```
<!-- /xref -->

<!-- xref:run max=12 -->
```console
$ xref -b rg profile report rg-perf.xprof --top 6
```

```text output
3991 samples, 0 lost, 0 dropped; partial=true
target mapping: [caller-supplied target mapping]
  42.70% self   67.35% total       1704 [kernel]:unknown
  19.82% self   75.02% total        791 target:unknown
   6.01% self    6.21% total        240 target:fn_fc020
   4.51% self    8.09% total        180 target:fn_4302b0
   4.18% self    4.26% total        167 target:fn_fb4b0
   4.08% self    4.54% total        163 target:fn_de140
warning: import_target_mapping_is_synthetic_and_base_is_unverified
warning: perf_data_may_have_missing_identity_mapping_or_sample_metadata
warning: unresolved_frames_preserved_by_module
```

```stderr
xref: load 2.7ms, total 10.3ms
```
<!-- /xref -->

### A program started by `perf record`

`perf record -F 999 -g -o perf.data -- ./app ARGS` forks a `perf-exec`
process, samples it for a moment and then execs `./app` in it. xref finds the
exec of the target in the recording and leaves out what ran before it, so the
import needs only the PID:

```sh
xref -b ./app profile import --out app.xprof --pid PID perf.data
xref -b ./app profile report app.xprof --by thread   # each thread and its hottest functions
xref -b ./app profile import --out main.xprof --pid PID --tid PID perf.data   # the main thread alone
```

`perf script` text needs the mapping records too: write it with
`perf script --show-mmap-events` (any `-F` field set with `pid`, `tid`, `time`,
`ip` and `dso`), or pass `--base` or `--maps`. Without `--target-path` the
target is the mapped file with the name of `-b`.

### Only the slow spans of a long run

An import writes at most 10,000,000 samples, and `--max-samples` raises that
limit. A long run of a busy program can hold far more: one hour at 999 Hz on
16 busy threads is 57 million samples. Often only a few spans of such a run
matter, such as the steps the program logged as slow. `--time-from` and
`--time-to`, or `--windows` with or without `--log-pattern`, keep the samples
of every thread within those spans and leave the others out while reading, so
the limit counts only what is kept. They take the same times and files as
[`profile report`](profile-report.md#many-windows-or-windows-from-a-log).
`--margin` widens each window on both sides, so the import also keeps some of
the run around each slow step to compare it with:

```sh
xref -b ./app profile import --out slow.xprof --pid PID perf.data \
  --windows app.log --log-pattern ' {end} slow step name={label} took_ms={duration_ms}' --margin 1s
```

The last line of the import says how many samples it kept:

```text
profile imported to slow.xprof: kept 183046 samples within 10 time spans on the recording clock; left out 7363 outside them
```

Windows that overlap after the margin is added are joined into one span. The
recording notes the spans it kept, so its reports carry the warning
`import_kept_only_the_samples_within_time_spans`. When `profile diff` compares
a window with the rest of such a recording, its `before:` line says that the
rest is only what of the spans lies outside the windows. An Intel PT recording
is always imported whole.

## Limits

- A mapping from `--base` or `--maps` is supplied by the caller, so it is
  marked synthetic and its base unverified; a wrong maps file gives wrong
  attributions. `profile report` checks the base on the call chains: when
  fewer than half of the target's return addresses follow a call
  instruction, it prints a `note:` that the base is likely wrong.
- Call chains are taken as `perf` recorded them; xref does not unwind them
  again.
- An import keeps at most 10,000,000 samples, or as many as `--max-samples`
  gives. A larger import makes a larger `.xprof` file, and every report reads
  all of it.

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.14.19 (the remapped Linux x86-64 release build of be36cdaf, made with the flags of scripts/package-release.sh) on Linux x86-64, on `rg` = ripgrep 14.1.1 (official stripped release). Live examples ran against one ripgrep process filtering an endless input stream; commands shown with `sudo` ran as root. Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
