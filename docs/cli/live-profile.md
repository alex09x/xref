# xref live profile

Sample where a running process spends its CPU time and save a bounded
recording (`.xprof`) that the [`profile`](profile-report.md) commands read:
hot functions, blocks and instructions, with call chains unwound from
`.eh_frame` (`--callers dwarf`, the default). Recording can be limited to a
function (`--within`) or to windows opened by a uprobe trigger.

## Usage

<!-- xref:usage live profile -->
```text
xref live profile [OPTIONS]
```
<!-- /xref -->

## Arguments and options

<!-- xref:options live profile -->
**Options**

| Option | Description | Default |
| --- | --- | --- |
| `--pid <PID>` | Target process ID; with --comm or --argv-match it may be left out to wait for the first match. |  |
| `--arch <ARCH>` | The slice of a universal Mach-O to read: `x86_64`, `arm64` or `arm64e`. By default the host's architecture, else the only readable slice. On a thin input it must name its architecture. Environment: `XREF_ARCH`. |  |
| `--follow-children` | Also sample every process a sampled process forks (fork without exec), as it starts [alias: --follow-fork]. |  |
| `--comm <COMM>` | Also sample processes of the same executable with this name (`/proc/PID/comm`) as they start. |  |
| `--argv-match <ARGV_MATCH>` | Also sample processes of the same executable whose command line contains this text. |  |
| `--duration <DURATION>` | Capture duration, e.g. 10s or 200ms. | `10s` |
| `--duration-ms <DURATION_MS>` | Capture duration in milliseconds. |  |
| `--freq <FREQ>` | Requested samples per second per thread; defaults to 4000 [alias: --hz]. |  |
| `--period <PERIOD>` | Hardware events per sample instead of a frequency. |  |
| `--event <EVENTS>` | Hardware event that drives sampling; repeat it to sample up to four events in one session, each with its own sampler per thread (the first leads the report, the others add columns) [possible values: cycles, instructions, cache-misses, branch-misses]. | `cycles` |
| `--tid <TIDS>` | Sample only this thread ID (repeatable); all threads by default. |  |
| `--callers <CALLERS>` | How call chains are recorded: DWARF stack copies unwound with `.eh_frame`, LBR, frame pointers, or none [alias: --callgraph] [possible values: dwarf, lbr, fp, none]. | `dwarf` |
| `--within <WITHIN>` | Report only samples whose call chain includes this function or address (repeatable). |  |
| `--trigger-probe <TRIGGER_PROBE>` | Code address whose uprobe hits open recording windows; without it the whole duration is recorded. |  |
| `--window <WINDOW>` | Length of each trigger window, e.g. 200ms (the default). |  |
| `--window-ms <WINDOW_MS>` | Length of each trigger window in milliseconds. |  |
| `--max-windows <MAX_WINDOWS>` | Record up to this many separate post-trigger windows. |  |
| `--trigger-fetch <TRIGGER_FETCH>` | Named tracefs fetch, e.g. op=+40(%sp):u64, for trigger filtering. |  |
| `--trigger-filter <TRIGGER_FILTER>` | Numeric predicate over a named trigger fetch. |  |
| `--json` | Print the capture statistics and the report as JSON. |  |
| `--folded <FOLDED>` | Also write folded stacks (flame-graph input) to this new file. |  |
| `--out <OUT>` | Keep the `.xprof` recording at this new path; without it a temporary recording is deleted after the report. |  |
| `--max-samples <MAX_SAMPLES>` | Stop recording after this many samples. | `10000000` |
| `--stack-bytes <STACK_BYTES>` | User stack bytes copied with each sample for DWARF unwinding. | `2048` |
| `--include-kernel` | Include kernel-mode samples; requires suitable perf permissions. |  |
<!-- /xref -->

## Examples

The target is ripgrep 14.1.1 (`rg`) filtering an endless input stream, as on
[`live maps`](live-maps.md). PIDs and runtime addresses belong to that run.

### Record two seconds

<!-- xref:run max=20 -->
```console
$ xref -b rg live profile --pid 925412 --duration 2s --out rg.xprof
```

```text output
capture: 2001 ms, observer thread CPU: 13 ms (excludes target and interrupt-context overhead)
8004 samples, 0 lost, 0 dropped; partial=true
target mapping: /srv/xref-docs/rg
  32.15% self   32.15% total       2573 [kernel]:entry_SYSCALL_64
  19.48% self   27.49% total       1559 target:fn_430060
  12.53% self   12.57% total       1003 target:fn_10b0c0
  11.03% self   58.47% total        883 target:unknown
   3.86% self    7.73% total        309 target:fn_4302b0
   3.42% self    3.42% total        274 [kernel]:__fsnotify_parent
   3.35% self    3.35% total        268 [kernel]:vfs_write
   3.31% self    3.31% total        265 [kernel]:ksys_write
   3.19% self    3.19% total        255 target:fn_4752a0
   1.54% self    1.54% total        123 [kernel]:arch_exit_to_user_mode_prepare.isra.0
   1.36% self    1.36% total        109 [kernel]:syscall_return_via_sysret
   0.69% self    0.69% total         55 target:fn_42f380
   0.54% self    0.54% total         43 [kernel]:apparmor_file_permission
   0.39% self    0.39% total         31 [kernel]:syscall_exit_to_user_mode
   0.32% self    0.32% total         26 [kernel]:__fdget_pos
   0.29% self    0.29% total         23 target:fn_406150
   0.26% self    0.26% total         21 target:fn_4307b0
```
*Output cut here: lines 1–20 of 38 shown.*
<!-- /xref -->

The summary printed after the capture is the same report as
[`profile report`](profile-report.md). Samples are never attributed to the
target when they fall outside it. A shared library whose file on disk is
verified to be the one mapped in the process is symbolized as its own module;
a library that cannot be verified (changed or missing file) or has no
symbols, and kernel samples, stay `unknown` frames of their module, as
`[kernel]:unknown` does here.

### Several events in one session

`--event` repeated samples up to four events at once, each with its own sampler
per thread, so the samples of each event fall where that event happens. The
first event leads: the report ranks the rows by it (`profile report --sort`
names another) and prints one column per event, then the ratios two counted
events make (cache
and branch misses per thousand cycles, instructions per cycle). `event` lines
give each event's samples, its count estimated from the sample periods, and how
long it was counted: a hardware event that shared the PMU with others ran part
of the time it was enabled, and the line says so.

<!-- xref:run max=20 -->
```console
$ xref -b rg live profile --pid 925412 --duration 2s --event cycles --event cache-misses --event instructions
```

```text output
capture: 2000 ms, observer thread CPU: 25 ms (excludes target and interrupt-context overhead)
8008 samples, 0 lost, 0 dropped; partial=true
target mapping: /srv/xref-docs/rg
event cycles: 8008 samples, 6139993268 counted, enabled 2.003 s (leads)
event cache-misses: 737 samples, 12690 counted, enabled 2.003 s
event instructions: 8009 samples, 20717092689 counted, enabled 2.003 s
columns: self share of cycles, cache-misses, instructions, then ratios of the counted events; rows ranked by cycles
  32.55%   35.41%   43.45%      0.00 cache-miss/kcyc    4.50 IPC  [kernel]:entry_SYSCALL_64
  18.91%    5.43%    4.17%      0.00 cache-miss/kcyc    0.74 IPC  target:fn_430060
  11.60%    6.51%    4.26%      0.00 cache-miss/kcyc    1.24 IPC  target:fn_10b0c0
   8.44%    7.19%    8.95%      0.00 cache-miss/kcyc    3.58 IPC  target:unknown
   6.58%    0.00%    3.12%      0.00 cache-miss/kcyc    1.60 IPC  [kernel]:arch_exit_to_user_mode_prepare.isra.0
   6.22%    0.27%    8.57%      0.00 cache-miss/kcyc    4.65 IPC  [kernel]:__fsnotify_parent
   3.73%    8.28%    8.58%      0.01 cache-miss/kcyc    7.76 IPC  target:fn_4302b0
   3.70%    0.14%    5.11%      0.00 cache-miss/kcyc    4.65 IPC  [kernel]:vfs_write
   2.92%    8.82%    4.53%      0.01 cache-miss/kcyc    5.24 IPC  target:fn_4752a0
   0.97%    0.41%    1.07%      0.00 cache-miss/kcyc    3.69 IPC  [kernel]:__fdget_pos
   0.76%    0.14%    1.52%      0.00 cache-miss/kcyc    6.77 IPC  [kernel]:rw_verify_area
   0.74%    1.22%    2.04%      0.00 cache-miss/kcyc    9.32 IPC  target:fn_42f380
   0.41%    0.00%    0.84%      0.00 cache-miss/kcyc    6.87 IPC  [kernel]:security_file_permission
```
*Output cut here: lines 1–20 of 41 shown.*
<!-- /xref -->

The recording keeps every event; [`profile report`](profile-report.md) gives
the columns for functions, caller paths, source lines and call sites, and
[`profile diff`](profile-diff.md) compares each event both recordings sampled.

### Daemons and processes that come and go

`--follow-children` also samples every process that a sampled process forks
without exec, such as a daemon started by `fork`, `setsid` and a second
`fork`. xref learns of a fork from the parent's perf fork record and, as a
fallback, from `/proc`. It accepts a process whose parent, process group or
session belongs to the target's family, so a daemon whose parent already
exited is still found.

`--comm NAME` and `--argv-match TEXT` add processes whose name or command line
matches, as they start. A benchmark that starts a new process every round is
profiled with one command. Without `--pid`, xref waits for the first match.
Every added process must run the same executable file (same device and inode)
as the target; others are refused and counted. A process that execs another
program leaves the profile. Each process keeps its own address layout, so
separately started instances are attributed correctly.

```sh
# The session daemon, a grandchild of the command that starts it:
sudo xref -b tako-session live profile --pid "$(pgrep -n tako)" --follow-children --duration 12s
# Every instance a benchmark starts during the window:
sudo xref -b tako-session live profile --comm tako-session --duration 12s --out bench.xprof
```

A process is sampled from when xref attaches to it: xref drains fork records
every 2 ms and scans `/proc` every 25 ms, so the first milliseconds of a
short-lived process can be missed. These options cannot be combined with
`--tid` or a trigger.

### macOS (Apple Silicon)

On macOS, `live profile` runs the system's `/usr/bin/sample` on the process.
`sample` pauses each thread at the interval (`--freq`, 1000 per second by
default) and walks its frame pointers, which arm64 macOS keeps. xref reads
the call tree it writes and saves the same `.xprof`, so `profile report`,
`profile diff` and `--within` work as on Linux. `-b` must be the process's
executable; xref checks its `LC_UUID`. An arm64 Mach-O is read for its
symbols and function starts only. `profile annotate` and `--by
block|line|instruction` need x86-64 code and are refused for it. `profile
diff --other` pairs the functions of two arm64 builds by symbol names unique
in both builds.

```sh
xref -b ./tako-session live profile --pid "$(pgrep -n tako-session)" --duration 12s --out after.xprof
xref -b ./tako-session-before profile diff before.xprof after.xprof --other ./tako-session
```

System libraries live in the dyld shared cache rather than in files, so their
frames are attributed to the library (`/usr/lib/system/libsystem_platform.dylib`
for `memset`), not to a function. A process of another user, or one with the
hardened runtime, needs `sudo`. `sample` gives counts per frame, not per
instruction, and whole seconds of capture: `--duration` must be whole seconds,
and `--period`, `--event`, `--callers lbr|none`, `--tid`, `--max-samples`,
`--include-kernel`, `--follow-children`, `--comm`, `--argv-match` and triggers
are refused. Starting with v0.13.0 a universal binary is read too: xref reads
the slice of the host's architecture, and `--arch` picks another one when the
process runs a different slice (see [Mach-O inputs](../macho.md#universal-binaries)).

## Limits

- Needs perf access to the process: with `kernel.perf_event_paranoid` 1 (the
  setting of the recording host) a user may profile their own processes; kernel
  samples need `--include-kernel` and a setting that allows them.
- `--out` does not overwrite an existing file.
- Chains whose unwinding stops (missing CFI, code outside the binary) are
  counted in the `warning:` lines rather than guessed.

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.14.18 (the remapped Linux x86-64 release build of 0504225d, made with the flags of scripts/package-release.sh) on Linux x86-64, on `rg` = ripgrep 14.1.1 (official stripped release). Live examples ran against one ripgrep process filtering an endless input stream; commands shown with `sudo` ran as root. Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
