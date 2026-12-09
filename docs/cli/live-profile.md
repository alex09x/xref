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
$ xref -b rg live profile --pid 3603845 --duration 2s --out rg.xprof
```

```text output
capture: 2000 ms, observer thread CPU: 19 ms (excludes target and interrupt-context overhead)
7920 samples, 0 lost, 0 dropped; partial=true
target mapping: /srv/xref-docs/rg
  20.04% self   29.62% total       1587 target:fn_430060
  13.62% self   13.62% total       1079 [kernel]:entry_SYSCALL_64
  10.21% self   12.63% total        809 target:fn_10b0c0
  10.20% self   45.01% total        808 target:fn_de140
   4.41% self   34.80% total        349 target:fn_138ef0
   4.05% self    4.05% total        321 target:fn_4307b0
   3.35% self   48.37% total        265 target:fn_fb4b0
   3.02% self   33.50% total        239 target:unknown
   2.89% self    2.89% total        229 [kernel]:__fdget_pos
   2.61% self    2.61% total        207 [kernel]:__fsnotify_parent
   2.55% self    2.55% total        202 target:fn_4752a0
   2.12% self    5.54% total        168 target:fn_4302b0
   1.99% self   65.32% total        158 target:fn_fc020
   1.98% self    1.98% total        157 [kernel]:do_syscall_64
   1.86% self    1.86% total        147 target:fn_408bf0
   1.82% self    1.82% total        144 [kernel]:vfs_write
   1.40% self    1.40% total        111 [kernel]:apparmor_file_permission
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
first event leads: the report ranks by the largest share of any event and
prints one column per event, then the ratios two counted events make (cache
and branch misses per thousand cycles, instructions per cycle). `event` lines
give each event's samples, its count estimated from the sample periods, and how
long it was counted: a hardware event that shared the PMU with others ran part
of the time it was enabled, and the line says so.

<!-- xref:run max=20 -->
```console
$ xref -b rg live profile --pid 3603845 --duration 2s --event cycles --event cache-misses --event instructions
```

```text output
capture: 2001 ms, observer thread CPU: 32 ms (excludes target and interrupt-context overhead)
7917 samples, 0 lost, 0 dropped; partial=true
target mapping: /srv/xref-docs/rg
event cycles: 7917 samples, 5788793980 counted, enabled 1.969 s (leads)
event cache-misses: 1095 samples, 195840 counted, enabled 1.969 s
event instructions: 7755 samples, 14521395391 counted, enabled 1.969 s
columns: self share of cycles, cache-misses, instructions, then ratios of the counted events
  15.88%   11.23%   22.31%      0.02 cache-miss/kcyc    3.73 IPC  [kernel]:entry_SYSCALL_64
  19.72%    6.58%    4.87%      0.01 cache-miss/kcyc    0.61 IPC  target:fn_430060
   9.02%   10.68%   10.95%      0.05 cache-miss/kcyc    2.84 IPC  target:fn_de140
  10.52%    9.04%    6.62%      0.03 cache-miss/kcyc    1.55 IPC  target:fn_10b0c0
   0.10%    6.94%    0.00%      1.94 cache-miss/kcyc    0.00 IPC  [kernel]:asm_sysvec_irq_work
   1.33%    5.30%    2.39%      0.18 cache-miss/kcyc    4.41 IPC  target:fn_fc020
   3.36%    1.92%    5.22%      0.02 cache-miss/kcyc    3.71 IPC  target:fn_4307b0
   2.64%    2.28%    5.04%      0.02 cache-miss/kcyc    4.96 IPC  target:fn_4302b0
   4.03%    3.65%    4.94%      0.04 cache-miss/kcyc    3.21 IPC  target:unknown
   0.62%    4.93%    0.83%      0.23 cache-miss/kcyc    3.40 IPC  target:fn_406150
   3.64%    4.11%    4.78%      0.04 cache-miss/kcyc    3.07 IPC  target:fn_fb4b0
   4.21%    1.46%    3.73%      0.01 cache-miss/kcyc    2.08 IPC  target:fn_138ef0
   2.37%    1.64%    3.79%      0.01 cache-miss/kcyc    4.12 IPC  target:fn_4752a0
```
*Output cut here: lines 1–20 of 42 shown.*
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
are refused. A universal binary is refused
too; give the slice the process runs (`lipo -thin arm64 APP -output
APP.arm64`).

## Limits

- Needs perf access to the process: with `kernel.perf_event_paranoid` 1 (the
  setting of the recording host) a user may profile their own processes; kernel
  samples need `--include-kernel` and a setting that allows them.
- `--out` does not overwrite an existing file.
- Chains whose unwinding stops (missing CFI, code outside the binary) are
  counted in the `warning:` lines rather than guessed.

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.9.0 (a release-profile build of the profile-events branch at b4c8278) on Linux x86-64, on `rg` = ripgrep 14.1.1 (official stripped release). Live examples ran against one ripgrep process filtering an endless input stream; commands shown with `sudo` ran as root. Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
