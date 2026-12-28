# xref live stat

Count events of a running process exactly, without sampling: instructions,
cycles, cache and branch misses, page faults. xref opens one perf counter per
thread and event, as `perf stat` does, and prints the totals per thread. Use it
where a total matters more than where it is spent, such as an A/B gate that
compares two builds on the instructions of one thread; [`live
profile`](live-profile.md) shows where the cycles go.

With `--pid`, every thread the process has when counting starts is counted
together with the threads it creates afterwards (as `perf stat -p`). With
`--tid`, only the given threads are counted, and a thread they create is not
(as `perf stat -t TID --no-inherit`): a main thread can be counted without its
worker pool. The target is never stopped; the counters cost it nothing while
they count.

## Usage

<!-- xref:usage live stat -->
```text
xref live stat [OPTIONS]
```
<!-- /xref -->

## Arguments and options

<!-- xref:options live stat -->
**Options**

| Option | Description | Default |
| --- | --- | --- |
| `--pid <PID>` | Target process: every thread it has when counting starts, each with the threads it creates afterwards (as `perf stat -p`). |  |
| `--arch <ARCH>` | The slice of a universal Mach-O to read: `x86_64`, `arm64` or `arm64e`. By default the host's architecture, else the only readable slice. On a thin input it must name its architecture. Environment: `XREF_ARCH`. |  |
| `--tid <TID>` | Count only this thread, without the threads it creates (repeatable; as `perf stat -t TID --no-inherit`). |  |
| `-e`, `--events <EVENTS>` | Events, comma-separated: instructions, cycles, cache-references, cache-misses, branches, branch-misses, page-faults, minor-faults, major-faults, task-clock, context-switches, cpu-migrations. | `instructions,cycles` |
| `--duration <DURATION>` | How long to count, e.g. 20m or 500ms; without it, until the process (or every --tid thread) exits or Ctrl-C. |  |
| `--kernel` | Count in the kernel too (needs `perf_event_paranoid` <= 1 or `CAP_PERFMON`); by default only user space is counted, as `perf stat -e instructions:u`. |  |
| `--json` | Print the totals as JSON, with the enabled and running time of each counter; `xref stat diff` reads it. |  |
| `--out <OUT>` | Also write the JSON to this new file. |  |
<!-- /xref -->

## Examples

```text
# A/B gate: instructions of the main thread over a 20-minute run, three runs per build
xref live stat --tid 4242 -e instructions,cycles,cache-misses --duration 20m --json --out a1.json
xref stat diff a1.json a2.json a3.json -- b1.json b2.json b3.json
```

### Totals of a busy process

The ripgrep process of the other examples filters an endless stream of lines:

<!-- xref:run max=20 -->
```console
$ xref live stat --pid 1564787 --duration 2s -e instructions,cycles,branch-misses,page-faults
```

```text output
live stat: pid 1564787 (rg), 1 thread at start, each with the threads it creates, user space
2.000 s, stop duration
     tid  comm                 instructions           cycles    branch-misses      page-faults
 1564787  rg                 20,768,014,639    6,176,142,138       27,521,475                0
instructions per cycle: 3.363
threads created after start: 0, counted in the line of the thread that created them
```

```stderr
xref: counting 1 thread of pid 1564787: instructions,cycles,branch-misses,page-faults
```
<!-- /xref -->

### The JSON of a run

`--json` gives each counter with the time it was enabled and the time it ran on
the PMU; [`stat diff`](stat-diff.md) reads it:

<!-- xref:run max=20 -->
```console
$ xref live stat --pid 1564787 --duration 500ms -e instructions --json
```

```json output
{"schema_version":1,"tool":"xref","tool_version":"0.14.13","operation":"live_stat","pid":1564787,"comm":"rg","scope":"process","inherit":true,"kernel":false,"events":["instructions"],"elapsed_ns":500057168,"stop_reason":"duration","threads":[{"tid":1564787,"comm":"rg","exited":false,"counts":[{"event":"instructions","value":5197001615,"time_enabled_ns":500065035,"time_running_ns":500065035}]}],"total":[{"event":"instructions","value":5197001615,"time_enabled_ns":500065035,"time_running_ns":500065035}],"threads_created_after_attach":0,"multiplexed":false,"warnings":[]}
```

```stderr
xref: counting 1 thread of pid 1564787: instructions
```
<!-- /xref -->

## Reading the output

- One line per thread counted, then `total`. A thread that ended before the
  count did is marked `(exited)` and keeps what it counted while it ran.
- `threads created after start` (with `--pid`) are the threads xref saw appear
  while counting, looking every 10 ms; each is counted in the line of the
  thread that created it, so the total includes them even when one lived too
  briefly to be seen.
- Only user space is counted unless `--kernel` is given, as
  `perf stat -e instructions:u`. `context-switches` and `cpu-migrations`
  happen in the kernel and need `--kernel`.
- A counter that shared the PMU with others ran only part of the time it was
  enabled. Its value is then scaled by the enabled over the running time,
  marked `*`, and a line says how long it ran; the JSON keeps the raw value,
  both times and the estimate, and sets `multiplexed`. The times of the
  total are the sums of its threads'.
- Counting stops after `--duration`, when the process exits (`--pid`), when
  every `--tid` thread exits, or at Ctrl-C; `stop` says which.

## Limits

- Linux x86-64. Counting user space of your own process needs
  `perf_event_paranoid` at 2 or below, `--kernel` at 1 or below, and another
  user's process `CAP_PERFMON`. A virtual machine that hides the PMU has no
  hardware counters; the software events (`page-faults`, `task-clock`) still
  count.
- With `--pid`, a thread created after counting started has no line of its
  own; with `--tid`, threads it creates are not counted at all.
- Counting starts when each counter is enabled, a few microseconds apart
  between threads. A thread created while the counters are being opened
  (a few milliseconds) may be missed, as with `perf stat -p`.

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.14.13 (the remapped Linux x86-64 release build of 632445d1, made with the flags of scripts/package-release.sh) on Linux x86-64. Live examples ran against one ripgrep process filtering an endless input stream; commands shown with `sudo` ran as root. Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
