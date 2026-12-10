# xref live alloc

Count a running process's allocations by call site: uprobes on the
allocator's `malloc`, `calloc`, `realloc` and `free` report, for every call
stack and every function, how many allocations it made, how many bytes, and
how many bytes are still allocated at the end. The stacks are unwound from
`.eh_frame` while the capture runs, so a long capture of a busy allocator
stays small. Recordings weighted by bytes are read by
[`profile report`](profile-report.md) and compared by
[`profile diff`](profile-diff.md).

[`live heap`](live-heap.md) needs no uprobes and keeps the process at full
speed, but it sees only memory the allocator maps from the kernel.
`live alloc` sees every call, so it answers questions like "does this
allocate per row?" or "does the idle daemon allocate at all?".

## Usage

<!-- xref:usage live alloc -->
```text
xref live alloc [OPTIONS] --pid <PID>
```
<!-- /xref -->

## Arguments and options

<!-- xref:options live alloc -->
**Options**

| Option | Description | Default |
| --- | --- | --- |
| `--pid <PID>` | Target process ID. |  |
| `--arch <ARCH>` | The slice of a universal Mach-O to read: `x86_64`, `arm64` or `arm64e`. By default the host's architecture, else the only readable slice. On a thin input it must name its architecture. Environment: `XREF_ARCH`. |  |
| `--duration <DURATION>` | How long to observe, e.g. 10s or 500ms; also ends at process exit or Ctrl-C. | `10s` |
| `--stack-bytes <STACK_BYTES>` | User stack bytes copied at each allocation for DWARF unwinding. | `4096` |
| `--allocator <ALLOCATOR>` | The allocator to trace: `auto` (the default: mimalloc or jemalloc linked into the program, then the `__rust_*` shims of a `#[global_allocator]` that does not end in libc, then an exported `malloc` in the executable, other libraries or libc), `libc`, `rust`, `mimalloc`, `jemalloc`, or the path of a mapped file that exports `malloc` and `free`. |  |
| `--out <OUT>` | Directory (new) for `alloc.xprof` (bytes allocated by stack) and `live.xprof` (bytes still allocated at the end), for `xref profile report` and `xref profile diff`. |  |
| `--top <TOP>` | Rows in each table of the report. | `20` |
| `--json` | Print the capture and the report as JSON. |  |
<!-- /xref -->

## Examples

```sh
# Who allocates, and what stays allocated, over ten seconds:
sudo xref -b daemon live alloc --pid 1234 --duration 10s
# Before and after a change: compare bytes allocated by function.
sudo xref -b daemon live alloc --pid 1234 --duration 10s --out before
sudo xref -b daemon live alloc --pid 1234 --duration 10s --out after
xref -b daemon profile diff before/alloc.xprof after/alloc.xprof
```

A program that, every millisecond, allocates and frees ten 64-byte rows,
keeps one 16-byte block and grows a buffer with `realloc`:

```text
live alloc: 2069 ms, allocator /usr/lib/x86_64-linux-gnu/libc.so.6 (1 threads, 0 unattached, 0 lost and 0 undecoded records, stop duration)
entry points (libc): malloc, calloc, realloc, free
allocations: 21467 (10375.5/s), 211.1 MiB; frees: 17890 (0 of blocks from before), reallocs: 1788
live at the end: 29.0 KiB in 1790 blocks allocated while observed
functions by allocations (callees included):
     allocs       bytes        live  function
      17890     1.1 MiB         0 B  target:alloc_row
       1789    28.0 KiB    28.0 KiB  target:keep_style
       1788   210.0 MiB     1.0 KiB  target:grow_buffer
```

### Rust programs and linked allocators

A Rust program allocates through the `__rust_alloc` shims, which call its
`#[global_allocator]`. With the default system allocator, or one built on
it, every Rust allocation ends in the C library's `malloc`, which is traced as
for a C program. An allocator linked into the program exports no `malloc`:
`--allocator auto` (the default) finds mimalloc (`mi_malloc_aligned`,
`mi_realloc_aligned`, `mi_free` and the rest) or jemalloc built with a prefix
(`_rjem_mallocx`, `_rjem_sdallocx`, as `tikv-jemallocator` links it) by the
program's symbols and traces those entry points instead. The `entry points`
line names what was traced.

`--allocator rust` traces the `__rust_*` shims themselves (the new size of
`__rust_realloc` is its fourth argument). rustc inlines them into the code of
the crate that defines the `#[global_allocator]`, so the allocations made there
are not seen, and the report says so; `auto` uses the shims only for an
allocator that ends neither in the C library nor in mimalloc or jemalloc.

## Reading the output

- `allocs` and `bytes` count the blocks allocated while xref observed, by
  `malloc`, `calloc` and `realloc`. A `realloc` that moves a block counts as
  one allocation of the new size. `live` is what those blocks still hold at
  the end.
- Only the outermost allocator call of a thread counts, so glibc's `realloc`,
  which calls `malloc` and `free` inside, is not counted twice.
- `frees` counts `free` calls; those of blocks allocated before xref attached
  (`of blocks from before`) are part of it, with an unknown size. A block
  moved by `realloc` is not a `free`.
- The function table lists functions of the program and of its libraries,
  the allocator's own file left out, by the allocations under them.
- `profile report` prints `alloc.xprof` as bytes allocated and `live.xprof` as
  bytes still allocated; `profile diff` compares two recordings of the same
  kind.
- The allocator is the first mapped file that exports `malloc` and `free`,
  searched in this order: the executable, other libraries (an interposed
  jemalloc or mimalloc), then the C library. Other files exporting them are
  listed as a warning; `--allocator PATH` picks one when the process calls
  another (for example a plugin loaded with its own allocator).

## Limits

- Needs root (uprobes). Every allocator call stops the thread twice (entry
  and return) and copies `--stack-bytes` of stack, so a program that
  allocates millions of times a second slows down while it is observed.
- An allocator linked into the program is found by its symbols, so a
  stripped program keeps only the C library's `malloc` to trace.
- Calls made faster than the kernel's perf sample rate
  (`perf_event_max_sample_rate`) are throttled, and a burst that fills a
  probe's ring is dropped; the report warns when the kernel reports either,
  but a burst at the very end of the capture can be lost without a record.
- Libraries loaded during the capture are not unwound.
- Threads are found by scanning `/proc` every 25 ms: a thread that starts
  and ends between two scans is not observed.
