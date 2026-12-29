# xref path

Shortest call chains from function FROM to function TO over direct calls, tail jumps and pointer slots.

Finds shortest call chains between two functions and prints indented caller/callee trees annotated with panic source locations.

## Usage

<!-- xref:usage path -->
```text
xref path [OPTIONS] <FROM> [TO]
```
<!-- /xref -->

## Arguments and options

<!-- xref:options path -->
**Arguments**

| Option | Description | Default |
| --- | --- | --- |
| `<FROM>` | Function where chains start (address or symbol name). |  |
| `[TO]` | Function where chains end (address or symbol name), or an import (`memcpy`, its GOT slot or PLT stub), reached by the calls through its slot or stubs. |  |

**Options**

| Option | Description | Default |
| --- | --- | --- |
| `--to-any <TO_ANY>...` | Instead of TO: which of these functions or code addresses (comma-separated or repeated; an address inside a function stands for it) are reachable within --depth, each with its shortest chain. |  |
| `--arch <ARCH>` | The slice of a universal Mach-O to read: `x86_64`, `arm64` or `arm64e`. By default the host's architecture, else the only readable slice. On a thin input it must name its architecture. Environment: `XREF_ARCH`. |  |
| `--depth <DEPTH>` | Maximum call-chain depth (hops). | `8` |
| `--with-observed <WITH_OBSERVED>` | Explicit observed-edge store tied to this binary; sample counts are not call counts. |  |
| `--via-vtables` | Also follow `dyn` calls (`call [reg+off]`; on arm64 `ldr xN, [xM, #off]` then `blr xN`) to every vtable method stored at that offset: candidate edges, marked `?`. |  |
<!-- /xref -->

## Examples

All examples were recorded on public binaries; see [Provenance](#provenance).

### Path 0xc7fc0 0x160bb0

Shortest call chains from 0xc7fc0 to 0x160bb0 with exact call-site addresses.

<!-- xref:run max=40 -->
```console
$ xref -b xref.stripped path 0xc7fc0 0x160bb0
```

```text output
0xc7fc0 -> 0x160bb0  (via 0xcf3cc)
0xc7fc0 -> 0xc7d60 -> 0x160bb0  (via 0xc8157, 0xc7fba)
0xc7fc0 -> 0xb43a0 -> 0x160bb0  (via 0xcea2e, 0xbafa7)
0xc7fc0 -> 0xc7d60 -> 0x124d50 -> 0x160bb0  (via 0xc8157, 0xc7e18, 0x124e0c)
0xc7fc0 -> 0x123950 -> 0x124d50 -> 0x160bb0  (via 0xcd2ae, 0x123b30, 0x124e0c)
0xc7fc0 -> 0xb43a0 -> 0xd5120 -> 0x160bb0  (via 0xcea2e, 0xb51e7, 0xd52b4)
0xc7fc0 -> 0xb43a0 -> 0xb3f00 -> 0x160bb0  (via 0xcea2e, 0xb7d23, 0xb41f6)
0xc7fc0 -> 0xb43a0 -> 0xc7d60 -> 0x160bb0  (via 0xcea2e, 0xba676, 0xc7fba)
8 paths
```

```stderr
xref: load 783.8µs, total 3.5ms
```
<!-- /xref -->

### --to-any

Which of several functions, or code addresses inside them (here two users of a constant found with `xref const`), one function reaches within `--depth`.

<!-- xref:run max=40 -->
```console
$ xref -b rg path 0x1918d0 --to-any 0x1949ee,0x196325 --depth 3
```

```text output
0x1949ee (in 0x193790)  1 hops  0x1918d0 -> 0x193790  (via 0x1919a6)
0x196325 (in 0x1957c0)  1 hops  0x1918d0 -> 0x1957c0  (via 0x1925dd)
2 of 2 reached from 0x1918d0 within 3
```

```stderr
xref: load 2.7ms, total 10.0ms
```
<!-- /xref -->

### To an import

TO can be an import (`memcpy`, by name, GOT slot or PLT stub): the chains end
at it through each function that calls it, through its PLT stub or, in Rust
and `-fno-plt` code, through its GOT slot.

<!-- xref:run max=12 -->
```console
$ xref -b callsite path main memcpy
```

```text output
0x1100 main -> 0x12a0 pump -> 0x3fc8 memcpy (import)  (via 0x113c, 0x12ef)
1 paths
```

```stderr
xref: load 77.9µs, total 549.6µs
```
<!-- /xref -->

## Reading the output

- One line per call chain from FROM to TO, shortest first, with the call sites that make each hop (`via …`). The last line counts the paths.
- With `0 paths`, the next lines say how many functions are reachable from FROM within
  `--depth` - 1 hops and how many indirect calls in them have no static target (`call [rax+0x20]`
  through a dyn-trait vtable, a closure or a function pointer), nearest first with their hop. Any
  of them can lead to TO, so `0 paths` then means "no chain xref can see", not "unreachable".
- After that, the other side: how many functions reach TO within `--depth` hops, and which of
  them can be entered indirectly at all, because their address is taken (held in a pointer slot
  or vtable record that code reads as data or that is never named directly, or loaded by code with
  `lea`). Slots that code only calls through are already followed as edges and are not listed.
  With no such entry, no chain of that depth exists; otherwise each entry names the slot or the
  code that takes its address, and `xref callers ENTRY` shows who.
- With `--to-any`, one line per target that FROM reaches within `--depth`, nearest first: the
  target (and its function, for an address inside one), the hop count and the shortest chain with
  its call sites. Targets not reached, or not inside any function, follow; the last line counts them.

### Through dyn calls

`--via-vtables` also follows the `dyn` calls the `0 paths` report lists. A Rust vtable is
`[drop_in_place, size, align, method...]` in relocated data, and a call through it is
`call qword ptr [reg+off]`. Without knowing the concrete type, every method stored at `off` of
some vtable is a candidate callee of that call. Such hops are marked `?`, and a line says how many
vtable methods and dyn call sites were taken into account:

<!-- xref:run max=20 -->
```console
$ xref -b rg path 0x1c1a60 0x1299e0 --depth 2 --via-vtables
```

```text output
0x1c1a60 -> 0x1299e0  (via 0x1c1b7b?)
0x1c1a60 -> 0x1299e0  (via 0x1c1e6d?)
2 paths
via vtables: 1459 vtable methods at 17 slot offsets, 411 dyn call sites `call [reg+off]` as candidate edges
? = a call through a vtable slot (`call [reg+off]`): the next function is one of the methods stored at that offset of some vtable, not proven to be the one called
```

```stderr
xref: load 2.5ms, total 13.5ms
```
<!-- /xref -->

A `?` hop is possible, not proven: any implementor of the trait could be behind the call. Use
it to find where to look, then confirm the type that reaches the call (`c`, `origin`).

### Through dyn calls on arm64

On arm64 the same call is `ldr xN, [xM, #off]` followed by `blr xN`. xref looks back up to
eight instructions from the `blr` for that load, in the same straight run of code: a branch, a
base of `sp` or any other write to `xN` in between leaves the call unfollowed, as does a function
pointer passed in a register. `dyn_measure` in the arm64 fixture calls `area` through a
`&dyn Shape` with two implementations:

<!-- xref:run -->
```console
$ xref -b dyn.arm64.macho path _dyn_measure _triangle_mark --depth 3 --via-vtables
```

```text output
0x10000040c _dyn_measure -> 0x1000003cc <dyn::Triangle as dyn::Shape>::area -> 0x100000574 _triangle_mark  (via 0x100000418?, 0x1000003e0)
1 paths
via vtables: 4 vtable methods at 2 slot offsets, 2 dyn call sites `ldr xN, [xM, #off]; blr xN` as candidate edges
? = a call through a vtable slot (`ldr xN, [xM, #off]; blr xN`): the next function is one of the methods stored at that offset of some vtable, not proven to be the one called
```

```stderr
xref: load 111.0µs, total 260.7µs
```
<!-- /xref -->

## Limits

- Chains use direct calls, tail jumps and pointer slots xref can see, including a register
  loaded from a slot and called later (`mov r12, [slot]` ... `call r12`, with no write to the
  register in between, in code order). Calls through run-time pointers can hide a path; the
  `0 paths` report lists them.
- `--depth` bounds the chain length.

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.14.17 (the remapped Linux x86-64 release build of af2a81d3, made with the flags of scripts/package-release.sh) on Linux x86-64, on `rg` = ripgrep 14.1.1 (official stripped release); `xref.stripped` = a stripped xref build (the binary of the home-page examples); `dyn.arm64.macho` = tests/fixtures/arm64/dyn.arm64.macho, `dyn.rs` built optimized for arm64 macOS; `callsite` = tests/fixtures/callsite.c built with `cc -O2 -g -U_FORTIFY_SOURCE -fno-builtin`. Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
