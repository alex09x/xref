# xref live probe

Count how often code runs in a live process, and who calls it: xref attaches
uprobes to static code addresses (translated through the verified PIE slide),
counts hits per probe, and with `--callers` recovers each caller's return
address from `.eh_frame` and checks that it follows a call instruction.

## Usage

<!-- xref:usage live probe -->
```text
xref live probe [OPTIONS] --pid <PID> <ADDR>...
```
<!-- /xref -->

## Arguments and options

<!-- xref:options live probe -->
**Arguments**

| Option | Description | Default |
| --- | --- | --- |
| `<ADDR>...` | Target static or runtime code addresses (`0x...` hex or decimal). |  |

**Options**

| Option | Description | Default |
| --- | --- | --- |
| `--pid <PID>` | Target process ID (must be non-zero). |  |
| `--arch <ARCH>` | The slice of a universal Mach-O to read: `x86_64`, `arm64` or `arm64e`. By default the host's architecture, else the only readable slice. On a thin input it must name its architecture. Environment: `XREF_ARCH`. |  |
| `--backend <BACKEND>` | Kernel tracing backend: `perf` (binary ring buffer) by default, `tracefs` when --fetch, --filter, --every, --first, --until-hits or --mark-file is given. Never silently falls back on EACCES. Values: `perf` (Primary native `perf_event_open` + `mmap` binary ring-buffer backend); `tracefs` (Explicit Linux `tracefs` (`uprobe_events` + isolated `instances/`) adapter). |  |
| `--count` | Explicitly request hit-count reporting (enabled by default). |  |
| `--callers` | Recover and verify caller return addresses using effective `.eh_frame` CFI. |  |
| `--regs` | Sample argument/return registers (`rdi..r9`, `rax`, `rsp`, `rbp`) on accepted hits. |  |
| `--duration-ms <DURATION_MS>` | Observation window duration in milliseconds (`0..=60000`, 0 runs until --until-hits, target exit, or SIGINT). | `1000` |
| `--heartbeat-ms <MS>` | Periodic progress heartbeat interval in milliseconds (`1..=60000`). |  |
| `--group-by <KEY>` | Group hits by key (`ret` for return site). |  |
| `--json-lines` | Print one JSON object per hit (va, tid, fetch, ret, mark) as it happens, on either backend and for any duration; the last line is the full report. |  |
| `--mark-file <PATH>` | File to tail for mark annotations. |  |
| `--mark-regex <REGEX>` | Regular expression to match lines in --mark-file. |  |
| `--max-events <MAX_EVENTS>` | Maximum accepted probe events before stopping (`1..=65536`). Defaults to 4096, or no limit with `--duration-ms 0`, so unbounded runs end on --until-hits, exit or SIGINT. |  |
| `--fetch <NAME=EXPR>` | Tracefs uprobe fetch argument (`NAME=+OFFSET(%reg):u64`); repeatable, tracefs backend only. Registers are whole 64-bit registers in tracefs names (`%di %si %dx %cx %r8 %r9 %ax %bx %bp %sp %r10..%r15`); `%rdi`-style names are accepted and written as `%di`. Sub-registers (`%eax`, `%r8d`) are rejected: use the full register with `:u32` (e.g. `len=+8(%di):u64`). |  |
| `--filter <PREDICATE>` | Tracefs numeric value predicate (`rdi == 0x...` or `NAME > N`); repeatable. |  |
| `--every <EVERY>` | Record every Nth matching tracefs event per probe (`1..=1000000`). | `1` |
| `--first <FIRST>` | Stop recording after the first N matching events per probe (`1..=65536`). |  |
| `--until-hits <UNTIL_HITS>` | Stop the session after this many accepted hits across probes (`1..=65536`). |  |
| `--force-bin` | Rejects unverified mismatches; accepted for CLI symmetry with `maps`/`resolve`. |  |
| `--json` | Emit structured `schema_version: 1` JSON output. |  |
<!-- /xref -->

## Examples

The target is ripgrep 14.1.1 (`rg`) filtering an endless input stream, as on
[`live maps`](live-maps.md). PIDs and runtime addresses belong to that run.

### Hit counts and callers of two hot functions

<!-- xref:run max=20 -->
```console
$ sudo xref -b rg live probe --pid 1793978 0x10b0c0 0x430060 --callers --duration-ms 500
```

```text output
pid 1793978  starttime 1934806976  match verified_sha256  pie_slide +0x761a54a00000  alive true  changed false
backend perf  pid_isolated_bp true  elapsed 32ms/500ms  stop max_events  seeded_tids 1  dyn_tids 0  excluded_tgid 0  lost 102524 (lower_bound)
probe static 0x10b0c0  runtime 0x761a54b0b0c0  file 0x10b0c0  insn push    cfi entry_rsp+8_ra-8    fn 0x10b0c0 (-)  hits 2125
  caller ra 0x761a54afc5ec (static 0xfc5ec)  fn 0xfc020  call_site 0xfc5e7  verified true  hits 2125  [unwind_evidence_only_tail_call_possible]
probe static 0x430060  runtime 0x761a54e30060  file 0x430060  insn push    cfi entry_rsp+8_ra-8    fn 0x430060 (-)  hits 1971
  caller ra 0x761a54b38f67 (static 0x138f67)  fn 0x138ef0  call_site 0x138f62  verified true  hits 1971  [unwind_evidence_only_tail_call_possible]
```

```stderr
xref: probe_ready {"backend":"perf","pid":1793978,"attached_tids":[1793978],"probes":["0x10b0c0","0x430060"]}
```
<!-- /xref -->

### Fetching a value at each hit

`--fetch`, `--filter`, `--every`, `--first`, `--until-hits` and `--mark-file`
run on the tracefs backend, which xref selects when `--backend` is omitted.
Fetch expressions read whole 64-bit registers, named the way tracefs names
them: `%di %si %dx %cx %r8 %r9 %ax %bx %bp %sp %r10`..`%r15`. `%rdi`-style
names are accepted and written to tracefs as `%di`; a sub-register such as
`%eax` or `%r8d` is rejected, so fetch the full register with `:u32`.

```sh
# The 8 bytes at rdi+8 and the value of rcx on every call, 64 hits at most:
sudo xref -b app live probe --pid 1234 0x10b0c0 --fetch 'len=+8(%di):u64' --fetch 'c=%cx:u64' --first 64
```

## Reading the output

- `probe_ready` on stderr: the probes are attached; what the target does after
  it is counted.
- The session line: backend, elapsed time against the window, why it stopped
  (`max_events` here: the 4096-event default was reached within milliseconds,
  because ripgrep calls these functions for every line), and `lost` events the
  ring buffer dropped (a lower bound).
- One block per probe: static and runtime address, the first instruction and
  its CFI state, the hit count, and with `--callers` each verified caller:
  return address, caller function, call site and its hits.
  `unwind_evidence_only_tail_call_possible` says the caller was found by
  unwinding, so a tail call in between cannot be ruled out.

## Limits

- Opening uprobes on another process needs privileged perf access (root, or
  capabilities and `kernel.perf_event_paranoid` settings that allow it).
- Busy functions reach `--max-events` quickly; raise it, or bound the run with
  `--until-hits`, or sample with `--every N` on the tracefs backend.

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.14.11 (the remapped Linux x86-64 release build of 989243cd, made with the flags of scripts/package-release.sh) on Linux x86-64, on `rg` = ripgrep 14.1.1 (official stripped release). Live examples ran against one ripgrep process filtering an endless input stream; commands shown with `sudo` ran as root. Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
