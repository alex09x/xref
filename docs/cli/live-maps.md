# xref live maps

Show the memory map of a running Linux process and check it against the
binary passed with `-b`: the executable must be the one that is running
(compared by SHA-256), and xref computes the PIE slide that links runtime
addresses to static ones. Every other `live` command starts with the same
check. Linux x86-64 only.

## Usage

<!-- xref:usage live maps -->
```text
xref live maps [OPTIONS] --pid <PID>
```
<!-- /xref -->

## Arguments and options

<!-- xref:options live maps -->
**Options**

| Option | Description | Default |
| --- | --- | --- |
| `--pid <PID>` | Target process ID (must be non-zero). |  |
| `--arch <ARCH>` | The slice of a universal Mach-O to read: `x86_64`, `arm64` or `arm64e`. By default the host's architecture, else the only readable slice. On a thin input it must name its architecture. Environment: `XREF_ARCH`. |  |
| `--force-bin` | Continue even if `--bin` does not match `/proc/<pid>/exe`. |  |
| `--json` | Emit structured `schema_version: 1` JSON output. |  |
<!-- /xref -->

## Examples

The target is ripgrep 14.1.1 (`rg`, the official stripped release) running as
`yes "haystack line with a needle in it" | rg --line-buffered needle > /dev/null`:
a public binary kept busy by an endless input stream. PIDs and runtime
addresses belong to that run; ASLR changes them on every start.

### Map of a running ripgrep

<!-- xref:run max=20 -->
```console
$ xref -b rg live maps --pid 1707266
```

```text output
pid 1707266  starttime 1781848179  match verified_sha256  pie_slide +0x737db2e00000  alive true  changed false
0x555557ab3000..0x555557ab4000  ---p  off 0x00000000  skipped_non_writable        -       [heap]
0x555557ab4000..0x555557ab5000  rw-p  off 0x00000000  scannable_rwp               -       [heap]
0x737db2a00000..0x737db2e00000  rw-p  off 0x00000000  scannable_rwp               -       [anon]
0x737db2e00000..0x737db3386000  r-xp  off 0x00000000  skipped_non_writable        target  /srv/xref-docs/rg
0x737db3585000..0x737db364b000  rw-p  off 0x00585000  scannable_rwp               target  /srv/xref-docs/rg
0x737db364b000..0x737db3697000  rw-p  off 0x00000000  scannable_rwp               -       [anon]
0x737db36c4000..0x737db36c5000  ---p  off 0x00000000  skipped_non_writable        -       [anon]
0x737db36c5000..0x737db36c7000  rw-p  off 0x00000000  scannable_rwp               -       [anon]
0x737db36c7000..0x737db36c9000  rw-p  off 0x00000000  scannable_rwp               -       [anon]
0x7fffaab79000..0x7fffaab9a000  rw-p  off 0x00000000  scannable_rwp               -       [stack]
0x7fffaabc0000..0x7fffaabc4000  r--p  off 0x00000000  skipped_device_or_special   -       [vvar]
0x7fffaabc4000..0x7fffaabc6000  r-xp  off 0x00000000  skipped_device_or_special   -       [vdso]
0xffffffffff600000..0xffffffffff601000  --xp  off 0x00000000  skipped_device_or_special   -       [vsyscall]
13 regions (7 scannable_rwp)
```
<!-- /xref -->

## Reading the output

- The header: PID, its kernel start time (so a recycled PID is detected),
  `match verified_sha256` (the running executable is the file given with
  `-b`), the PIE slide, and whether the process is alive and unchanged.
- One line per mapping: range, permissions, file offset, its class for
  [`memscan`](live-memscan.md) (`scannable_rwp` is private writable memory,
  `skipped_*` everything else), `target` for mappings of the binary, and the
  path or kind (`[heap]`, `[stack]`, `[anon]`).

## Limits

- Reads `/proc/<pid>/maps` and `smaps`: same user as the target, or root.
- A binary that does not match the running executable is refused unless
  `--force-bin` is given.

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.13.0 (the remapped Linux x86-64 release build of 59d32fa, made with the flags of scripts/package-release.sh) on Linux x86-64, on `rg` = ripgrep 14.1.1 (official stripped release). Live examples ran against one ripgrep process filtering an endless input stream; commands shown with `sudo` ran as root. Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
