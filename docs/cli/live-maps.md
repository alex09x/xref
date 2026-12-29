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
$ xref -b rg live maps --pid 3636881
```

```text output
pid 3636881  starttime 1949156365  match verified_sha256  pie_slide +0x7b7405400000  alive true  changed false
0x55557d573000..0x55557d574000  ---p  off 0x00000000  skipped_non_writable        -       [heap]
0x55557d574000..0x55557d575000  rw-p  off 0x00000000  scannable_rwp               -       [heap]
0x7b7405000000..0x7b7405400000  rw-p  off 0x00000000  scannable_rwp               -       [anon]
0x7b7405400000..0x7b7405986000  r-xp  off 0x00000000  skipped_non_writable        target  /srv/xref-docs/rg
0x7b7405b85000..0x7b7405c4b000  rw-p  off 0x00585000  scannable_rwp               target  /srv/xref-docs/rg
0x7b7405c4b000..0x7b7405c97000  rw-p  off 0x00000000  scannable_rwp               -       [anon]
0x7b7405ca9000..0x7b7405caa000  ---p  off 0x00000000  skipped_non_writable        -       [anon]
0x7b7405caa000..0x7b7405cac000  rw-p  off 0x00000000  scannable_rwp               -       [anon]
0x7b7405cac000..0x7b7405cae000  rw-p  off 0x00000000  scannable_rwp               -       [anon]
0x7ffeff448000..0x7ffeff469000  rw-p  off 0x00000000  scannable_rwp               -       [stack]
0x7ffeff47f000..0x7ffeff483000  r--p  off 0x00000000  skipped_device_or_special   -       [vvar]
0x7ffeff483000..0x7ffeff485000  r-xp  off 0x00000000  skipped_device_or_special   -       [vdso]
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
Recorded with xref 0.14.16 (the remapped Linux x86-64 release build of 6bf8f31f, made with the flags of scripts/package-release.sh) on Linux x86-64, on `rg` = ripgrep 14.1.1 (official stripped release). Live examples ran against one ripgrep process filtering an endless input stream; commands shown with `sudo` ran as root. Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
