# xref live memscan

Search a running process for a known value: xref scans its private writable
memory (`rw-p`: heap, anonymous mappings, writable data) for consecutive
little-endian `u64` values and prints the words around each hit. Use it to
locate a structure you know a field of, then resolve the pointers next to it
with [`resolve`](live-resolve.md).

When you know only roughly what a field holds (a price, a count, a timestamp
of today), `--range LO HI` finds every aligned word whose value is in
`[LO, HI)` instead of one exact value; `--width 4` reads 4-byte words. Each hit
then also prints the value it found.

## Usage

<!-- xref:usage live memscan -->
```text
xref live memscan [OPTIONS] --pid <PID> [VALUES]...
```
<!-- /xref -->

## Arguments and options

<!-- xref:options live memscan -->
**Arguments**

| Option | Description | Default |
| --- | --- | --- |
| `[VALUES]...` | Consecutive `u64` values (`0x...` hex or decimal) encoded as little-endian bytes. |  |

**Options**

| Option | Description | Default |
| --- | --- | --- |
| `--pid <PID>` | Target process ID (must be non-zero). |  |
| `--align <ALIGN>` | Required byte alignment for matches (`1`, `2`, `4`, or `8`). | `8` |
| `--arch <ARCH>` | The slice of a universal Mach-O to read: `x86_64`, `arm64` or `arm64e`. By default the host's architecture, else the only readable slice. On a thin input it must name its architecture. Environment: `XREF_ARCH`. |  |
| `--before-words <BEFORE_WORDS>` | Number of 8-byte words to read before each match (`0..=16`). | `2` |
| `--after-words <AFTER_WORDS>` | Number of 8-byte words to read after each match (`0..=16`). | `6` |
| `--max-hits <MAX_HITS>` | Maximum number of hits before stopping (`1..=1024`). | `32` |
| `--max-bytes <MAX_BYTES>` | Maximum scannable region bytes read before stopping. | `268435456` |
| `--timeout-ms <TIMEOUT_MS>` | Cooperative inter-chunk elapsed-time budget in milliseconds. | `5000` |
| `--force-bin` | Continue even if `--bin` does not match `/proc/<pid>/exe`. |  |
| `--json` | Emit structured `schema_version: 1` JSON output. |  |
| `--range <LO> <HI>` | Match every aligned word whose value is in `[LO, HI)` instead of a sequence of VALUES (for a counter whose current value is unknown); each hit prints the value found. |  |
| `--width <WIDTH>` | Word width in bytes for `--range` (`4` or `8`). | `8` |
<!-- /xref -->

## Examples

The target is ripgrep 14.1.1 (`rg`) filtering an endless input stream, as on
[`live maps`](live-maps.md). PIDs and runtime addresses belong to that run.

### A text in the input buffer

The eight bytes `haystack` read as a little-endian `u64` are
`0x6b63617473796168`:

<!-- xref:run max=24 -->
```console
$ sudo xref -b rg live memscan --pid 1564787 0x6b63617473796168 --max-hits 2
```

```text output
pid 1564787  starttime 1944425078  match verified_sha256  pie_slide +0x747b7b800000  alive true  changed false
needle 0x686179737461636b  align 8  elapsed 0ms  regions 2/8  bytes 0x81000  unreadable 0  stop max_hits  hits 2
hit 0x747b7b45f000  [anon@0x747b7b400000]+0x5f000
   -0x10  0x0000747b7b45eff0  0x0000000000000000  scalar
    -0x8  0x0000747b7b45eff8  0x0000000000000000  scalar
     0x0* 0x0000747b7b45f000  0x6b63617473796168  scalar
    +0x8  0x0000747b7b45f008  0x697720656e696c20  scalar
   +0x10  0x0000747b7b45f010  0x65656e2061206874  scalar
   +0x18  0x0000747b7b45f018  0x69206e6920656c64  scalar
   +0x20  0x0000747b7b45f020  0x6174737961680a74  scalar
   +0x28  0x0000747b7b45f028  0x20656e696c206b63  scalar
   +0x30  0x0000747b7b45f030  0x6e20612068746977  scalar
hit 0x747b7b45f088  [anon@0x747b7b400000]+0x5f088
   -0x10  0x0000747b7b45f078  0x6c6465656e206120  scalar
    -0x8  0x0000747b7b45f080  0x0a7469206e692065  scalar
     0x0* 0x0000747b7b45f088  0x6b63617473796168  scalar
    +0x8  0x0000747b7b45f090  0x697720656e696c20  scalar
   +0x10  0x0000747b7b45f098  0x65656e2061206874  scalar
   +0x18  0x0000747b7b45f0a0  0x69206e6920656c64  scalar
   +0x20  0x0000747b7b45f0a8  0x6174737961680a74  scalar
   +0x28  0x0000747b7b45f0b0  0x20656e696c206b63  scalar
   +0x30  0x0000747b7b45f0b8  0x6e20612068746977  scalar
```
<!-- /xref -->

### Words in a value range

```sh
# Every 8-byte-aligned u64 between 1_000_000 and 2_000_000:
sudo xref -b app live memscan --pid 1234 --range 1000000 2000000 --max-hits 64
# 4-byte counters between 100 and 200, on 4-byte alignment:
sudo xref -b app live memscan --pid 1234 --range 100 200 --width 4 --align 4
```

The summary line names the range (`range [0xf4240, 0x1e8480) width 8`) in
place of the needle, and each `hit` line ends with `value 0x...`. A range
matches far more words than an exact value, so narrow it, or raise
`--max-hits` and read the JSON (`range`, and `value` per hit).

## Reading the output

- The second line is the scan summary: the needle as stored in memory, the
  alignment, how many regions and bytes were read, and why the scan stopped
  (`max_hits`, `max_bytes`, the time budget, or the end of memory).
- Each `hit` gives the runtime address and the region it is in; the rows under
  it are the words before and after (`*` marks the hit), each with its address,
  value and a classification: `scalar`, or a pointer into the binary, heap or
  stack.

## Limits

- Reading another process's memory needs ptrace access: same user with Yama
  `ptrace_scope` 0, the target's permission, or root. This recording used
  `sudo`.
- The scan is a snapshot; memory can change while it runs.

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.14.13 (the remapped Linux x86-64 release build of 632445d1, made with the flags of scripts/package-release.sh) on Linux x86-64, on `rg` = ripgrep 14.1.1 (official stripped release). Live examples ran against one ripgrep process filtering an endless input stream; commands shown with `sudo` ran as root. Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
