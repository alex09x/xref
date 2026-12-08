# Names from DWARF

Added after v0.9.0; until the next release, build xref from `main`.

A binary can keep its DWARF debug information and lose its symbol table.
Free Pascal and the compilers built on it often ship programs this way:
`.debug_info` still has a `DW_TAG_subprogram` entry for every function and
`.debug_line` still maps code to source lines, but there is no `.symtab`.
xref then takes function names, function ranges and source lines from the
DWARF. Input binaries are read and never executed.

## What is read

When an ELF has no function symbols in `.symtab`, every `DW_TAG_subprogram`
with code names a function. The name is `DW_AT_name` inside the classes,
structures and namespaces around the entry: `TShape.Area` in Pascal, Modula
and Ada units, `ns::Box::size` in others. A definition without a name of its
own (`DW_AT_specification`, `DW_AT_abstract_origin`) takes the name of the
declaration it completes, and an entry with neither takes its linkage name.
A binary that has `.symtab` names keeps them, and its DWARF is not read for
names.

Function ranges come from `.eh_frame`, or from `.debug_frame` when there is
no `.eh_frame`. Free Pascal 3.2.2 writes only `.debug_frame`, and it pads
each entry so the start address sits on 8 bytes; xref reads such a table as
the compiler wrote it. A subprogram that no unwind entry covers is added as
a function.

Source places come from `.debug_line`, for a binary without Rust panic
locations (a Rust binary keeps naming its source through them). Debug
sections compressed with zlib or zstd (`SHF_COMPRESSED`) are expanded.

## Where the names appear

`func`, `sym`, `calls`, `asm`, `callers`, the hits of `refs`, `imm` and
`disp`, `tree`, `path` and `card` print a function's name after its address.
`func` and the `c` header add the source line of the address. In `c`, a
function and its direct callees are called by name when the name is made of
identifiers joined by `.` or `::` (`TShape.Signed(...)`), and the header says
the name came from `DWARF debug info`. `src`, `where` and `files` list
`.debug_line` rows, and `tree` places each function at its first line.

`stats` prints how many units and functions the DWARF named, their
languages (`DW_AT_language`) and the producer of the unit with the most
functions. In the structured API, `info.triage` reports `stripped: false`,
the language from the DWARF, and a `debug_info` object with
`function_names: "dwarf"`, `units`, `functions`, `languages` and `producer`.
A function range read from `.debug_frame` has
`range_origin: "debug_frame_fde"`, and one only a subprogram bounds has
`range_origin: "dwarf_subprogram"`.

## Example

`tests/fixtures/pascal/shapes.x86_64.elf` is `shapes.pas` in the same
directory, built with Free Pascal 3.2.2 (`-gw3`) by `build.sh` and copied
without `.symtab`. It has no `.eh_frame`.

```console
$ xref -b shapes.x86_64.elf stats
functions 1307  code 0x2093c bytes
largest 0x4049b0..0x405762 (0xdb2 bytes)
pointers 0  imports 0  symbols 5
panic locations 0  source files 0
names from DWARF (no .symtab): 1 unit, 5 functions (pascal 5)
producer Free Pascal 3.2.2+dfsg-32 2024/01/05
line table rows 30  source files 1
xref: load 1.5ms, total 1.9ms
```

The 1307 functions are the program's and those of the Free Pascal runtime
it links; only the program's five carry debug information.

```console
$ xref -b shapes.x86_64.elf sym T
0x401090  TShape.Area
0x4010a0  TShape.Signed
0x4010e0  TCircle.Area
0x401120  Total
4 symbols
xref: load 1.3ms, total 1.4ms

$ xref -b shapes.x86_64.elf func 0x4010a0 0x4010c8
0x4010a0  in 0x4010a0..0x4010df  size 0x3f  offset 0x0  TShape.Signed  shapes.pas:40:1
0x4010c8  in 0x4010a0..0x4010df  size 0x3f  offset 0x28  TShape.Signed  shapes.pas:44:26
xref: load 1.3ms, total 1.4ms

$ xref -b shapes.x86_64.elf src 0x4010a0
function 0x4010a0..0x4010df TShape.Signed
0x4010a0  shapes.pas:40:1
0x4010a3  shapes.pas:41:14
0x4010b0  shapes.pas:42:15
0x4010c8  shapes.pas:44:26
0x4010da  shapes.pas:45:1
5 locations
xref: load 1.3ms, total 1.8ms

$ xref -b shapes.x86_64.elf where shapes.pas --line 44
0x4010a0..0x4010df TShape.Signed  shapes.pas:44
1 line table row in 1 function
xref: load 1.2ms, total 1.2ms
```

The program body is `$main`, as Free Pascal names it. The runtime functions
it calls have ranges but no names:

```console
$ xref -b shapes.x86_64.elf tree 0x4011a0 --depth 1
0x4011a0..0x4012ed $main  shapes.pas:64:1
  0x4173e0..0x417441  at 0x4011aa
  0x412aa0..0x412bc1  at 0x4011c0 x2
  0x4230e0..0x4230ed  at 0x4011df x3
  0x41cd40..0x41cd72  at 0x401220 x2
  0x401120..0x401198 Total  at 0x40123c  shapes.pas:55:1
  0x41dc00..0x41dcc1  at 0x40125d x2
  0x417240..0x4172a0  at 0x401262 x4
  0x41cfe0..0x41d0ad  at 0x40126a x2
  0x4010a0..0x4010df TShape.Signed  at 0x401295  shapes.pas:40:1
  0x412c10..0x412c31  at 0x4012d0 x2
  0x417830..0x417845  at 0x4012dd
xref: load 1.2ms, total 2.5ms

$ xref -b shapes.x86_64.elf c 0x401120
/*
 * Total — 0x401120..0x401198 (120 bytes, 1 direct caller; DWARF debug info)
 *   source: shapes.pas:55:1
 *   params:
 *     arg_0 (rdi): const u64 * — dereferenced by load
 *     arg_1 (rsi): i32 — signed comparison/arithmetic
 *   return: f64 in xmm0 (scalar SSE result on every return path; rax unread)
 */
f64 Total(const u64 *arg_0, i32 arg_1) {
...
```

## Limits

- The DWARF is taken as written: a name or range the compiler got wrong is
  shown as it is.
- Names from DWARF are read only when `.symtab` has no function symbols;
  the two are not merged.
- The arm64 listings (`calls`, `asm`) do not print names yet; the hits of
  `callers` and `refs` do.
- A Mach-O keeps its DWARF in a separate dSYM bundle, which is not read.
- Pseudo-C of Free Pascal code still types a double field read as `u64` and
  leaves sign and abs masks as comments
  ([#275](https://github.com/alex09x/xref/issues/275)); classes, virtual
  calls through a VMT and published-property RTTI are not read yet
  ([#276](https://github.com/alex09x/xref/issues/276)).

Recorded with xref 0.9.0, a release-profile build of the change that added
names from DWARF (binary sha256 `57d41387…`), on Linux x86-64, from
`tests/fixtures/pascal`. Output is unchanged except that the body of the `c`
example is cut where marked.
