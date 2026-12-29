# xref calls

Calls and tail jumps of the function containing an address, in code order.

Inspects incoming call sites, outgoing direct/PLT calls, and register/stack argument values reaching every call to a target function.

Starting with v0.14.6, a conditional jump to another function (`jb other`) is a call too, as a tail call under a condition: `calls`, [`tree`](tree.md), [`path`](path.md) and [`args`](args.md) follow it, and [`c`](c.md) prints `return other();` in its branch.

## Usage

<!-- xref:usage calls -->
```text
xref calls [OPTIONS] <ADDR>
```
<!-- /xref -->

## Arguments and options

<!-- xref:options calls -->
**Arguments**

| Option | Description | Default |
| --- | --- | --- |
| `<ADDR>` | An address inside the function. |  |

**Options**

| Option | Description | Default |
| --- | --- | --- |
| `--order` | The calls in program order inside the loops and conditions holding them (a skeleton of the pseudo-C keeping only calls and the blocks around them). |  |
| `--arch <ARCH>` | The slice of a universal Mach-O to read: `x86_64`, `arm64` or `arm64e`. By default the host's architecture, else the only readable slice. On a thin input it must name its architecture. Environment: `XREF_ARCH`. |  |
<!-- /xref -->

## Examples

All examples were recorded on public binaries; see [Provenance](#provenance).

### Calls 0xa2270

All outgoing direct and PLT calls inside 0xa2270..0xa2566.

<!-- xref:run max=40 -->
```console
$ xref -b xref.stripped calls 0xa2270
```

```text output
function 0xa2270..0xa2566
0xa2406  call 0x126900
0xa2464  call 0x126900
0xa24a0  call 0x126470
0xa24ba  call memcpy via 0x1de5d8
0xa24f1  call 0x1267f0
0xa2500  call 0x126470
0xa2516  call memcpy via 0x1de5d8
0xa2554  call 0x15fe80
0xa2561  call 0x1267c5
9 calls
```

```stderr
xref: load 647.7µs, total 985.1µs
```
<!-- /xref -->

### Calls

<!-- xref:run max=40 -->
```console
$ xref -b xref.stripped calls 0xc7d60
```

```text output
function 0xc7d60..0xc7fbf
0xc7e0b  call 0x160550
0xc7e18  call 0x124d50
0xc7f66  call 0xa5e20
0xc7fba  call 0x160bb0
4 calls
```

```stderr
xref: load 628.4µs, total 930.3µs
```
<!-- /xref -->

### Calls

<!-- xref:run max=40 -->
```console
$ xref -b xref.stripped calls 0x9a8a0
```

```text output
function 0x9a8a0..0x9a97a
0x9a908  call 0xfb8e0
0x9a954  call 0x15ff61
0x9a966  call 0x15ff61
0x9a975  call 0x15ff61
4 calls
```

```stderr
xref: load 619.0µs, total 907.0µs
```
<!-- /xref -->

### Calls

<!-- xref:run max=40 -->
```console
$ xref -b xref.stripped calls 0xfbff0
```

```text output
function 0xfbff0..0xfc159
0xfc12a  call 0x15ff61
0xfc13f  call 0x15ff61
0xfc154  call 0x15ff61
3 calls
```

```stderr
xref: load 694.1µs, total 994.4µs
```
<!-- /xref -->

### A call through an arm64 stub

`same_import` of the same fixture, built for arm64 macOS, ends in a tail jump to its `__stubs` entry. The stub loads the slot that dyld binds to `getpid`, and the jump is named after it.

<!-- xref:run max=40 -->
```console
$ xref -b same.arm64.macho calls 0x1000008e8
```

```text output
function 0x1000008e8..0x1000008ec
0x1000008e8  jump 0x100001800 (getpid)
1 calls
```

```stderr
xref: load 101.5µs, total 112.1µs
```
<!-- /xref -->

### A call through the import table of a PE image

`app.exe` (`tests/fixtures/pe`, built for Windows x86-64) imports `scale_by` from `lib.dll`. `dispatch` calls a handler through a table of relocated pointers, then `scale_by` through its IAT slot, which the import directory names. See [PE32+ inputs](../pe.md).

<!-- xref:run max=40 -->
```console
$ xref -b app.exe calls 0x140001030
```

```text output
function 0x140001030..0x14000108b dispatch
0x14000105c  call indirect: call qword ptr [r8+rax*8]
0x140001084  jump scale_by via 0x1400020c8
2 calls
```

```stderr
xref: load 244.0µs, total 731.8µs
```
<!-- /xref -->

## Reading the output

- The first line is the function range; then every call and tail jump in code order: instruction address and target.
- Imports are named (`memcpy via 0x1de5d8`: through that GOT slot). `jmp` lines are tail calls.
- An indirect call through constant records (a trait object's vtable chosen by branch) ends with its possible targets: `-> {0x1150 (when eax == 0xa), 0x11a0} via 5 records +0x18`. [`table`](table.md) dumps the records.

### Calls in program order

`--order` answers "is `f` called before or after that loop, and under which
condition?" for a large function. It prints the function's pseudo-C (as
[`c`](c.md) does) reduced to its calls and the `if`/`while`/`for`/`switch`
blocks, labels and jumps around them; blocks without a call are dropped, and a
`goto` back to a label already passed is marked `/* loop back */`. A 1,700-line
function typically shrinks to a few hundred lines.

```sh
xref -b app calls --order 0x401230
```

A condition whose variable was loaded by a statement that was dropped names the
load next to the variable, so the guard reads on its own:

```c
  if ((v_96 /* = *(u8 *)(ptr_7 + 0x48) */ & 1) != 0) {
```

A variable computed from such a load (`v_97 = v_96 & 1`) shows the whole
expression. The last assignment before the condition, in text order, is the one
shown.

## Limits

- An indirect call is resolved only through constant records whose address is set in the same function (see [`table`](table.md)); a call through a register loaded any other way is listed with its operand only.

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.14.14 (the remapped Linux x86-64 release build of f2f8ebf9, made with the flags of scripts/package-release.sh) on Linux x86-64, on `xref.stripped` = a stripped xref build (the binary of the home-page examples); `same.arm64.macho` = tests/fixtures/arm64/same.arm64.macho, `same.rs` built for arm64 macOS; `app.exe` = tests/fixtures/pe/app.exe, `app.c` built for Windows x86-64 with clang 18 and lld-link. Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
