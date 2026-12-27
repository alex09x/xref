# ARM64 code analysis

Available starting with v0.9.0. Earlier versions read an arm64 Mach-O for
profiles only and rejected aarch64 ELF.

Supported inputs: little-endian aarch64 ELF executables and shared objects
with `.eh_frame`, and thin arm64 Mach-O executables, dylibs and bundles. Input
binaries are read and never executed. Big-endian, 32-bit ARM and
fat/universal inputs are rejected.

## Commands

On an arm64 image `func`, `sym`, `refs`, `callers`, `calls`, `asm`, `src`,
`where`, `files`, `stats`, `deps` and `data` answer as they do on x86-64.
Starting with v0.13.0 `c` and `args` answer too (see
[Pseudo-C](#pseudo-c)), and so do `path`, `tree`, `dump`, `diff-c` and
`callargs` (see [Call graph](#call-graph) and
[Pseudo-C of many functions](#pseudo-c-of-many-functions)), `card` and
`slice --to` (see [Cards and slices](#cards-and-slices)), and `match` and
`twins` (see [Matching](#matching)). The searches `imm`, `disp`, `const`,
`istr` (and `refs --inline`) and `table` answer as well (see
[Immediates, fields and constants](#immediates-fields-and-constants)).
`callers --with-observed`, `calls --order`, `c --out`, `--fields` and
`--only-paths-to`, `slice --to-field`, `--fields` and `--keep-gotos`,
`match --diff`, `path --with-observed`,
`tree --with-observed`, `dump --fields` and `--goto`, `diff-c --fields`,
`callargs --arg`, and `disp --who-serializes`, `--stack` and `--stride` are
not available. Every other command reads x86-64 code (layouts, field and
schema searches, the interpreter, `changes`, `live`) and stops with an error
that lists the commands above. A command that compares two binaries refuses an
arm64 second binary the same way, except `match`.

The structured API (`xref query`, `xref mcp`) answers `info`, `strings`,
`function`, `files`, `where`, `dependencies`, `data`, `refs`, `calls`,
`callers` and `asm`. Starting with v0.13.0 it answers `c` with the lifter's
text, `slice` with `to`, and `card` as well. Other operations, and `c` with
`only_paths_to`, `fields` or `keep_gotos`, return the error code
`unsupported_architecture`. `info` reports `architecture: "aarch64"`, and an
`asm` row has `size_bytes: 4`.

## Pseudo-C

Starting with v0.13.0 `c` lifts AArch64 code under the AAPCS64 convention:
`x0` to `x7` carry the arguments and `x0` the result, and `x19` to `x28` keep
their values across a call. A function's parameters are the argument registers
it reads before writing them (`arg_0`, `arg_1`); a call passes as many
arguments as its callee reads. For an import or a function pointer these are the argument
registers set for the call and all before the last of them, which still hold
parameters when nothing has written them (v0.14.8). Within a block a register keeps its value as an
expression, so an `adrp` and `add` pair reads as one address (or string
literal), a load feeds the expression using it, and a call's result is used
where it is read. Loads and stores read `*(T *)(address)`, with the type from
the instruction (`ldrb` is `u8`, `ldrsw` `i32`, a `d` register `f64`); a slot
of the stack frame reads as a local (`slot_18`). `ldp` and `stp` are two loads
or stores, and a pre- or post-indexed address updates its base. Compares feed
the conditions of `b.cond`, `csel`, `cset` and `cinc`, and a `ccmp` chain reads
as `a && b`. The blocks are structured into `if`, loops and `switch` as on
x86-64. Saving and restoring the frame (the callee-saved registers, `x29` and
`x30`, `sp` adjustments) and pointer authentication (`paciasp`, `autiasp`,
`retab`, `blraa`) are dropped. An instruction the lifter does not read
(vector operations, for one) stays as a comment with its text.

Starting with v0.14.10 a function that leaves its result in `d0` or `s0` returns `f64` or
`f32`, and a call passes the numbers in `d0` to `d7` that its callee reads. A call whose
result is read more than once is a statement with a variable, and a parameter keeps its name
when its register takes another value later. A sum of 64 bits has a cast where C would compute
it in 32: `(i64)(i32)arg_1 + (i32)arg_0`. The bits of a register read as C, too: `bfi` and
`ubfx` as masks and shifts, `extr` and `ror` as two shifts, `umulh` as the upper half of a
`u128`, `adc` as a sum with the carry `((u64)(a + b) < a)`, `clz` and `rbit` as `__clz` and
`__rbit` of `arm_acle.h`.

Starting with v0.13.1 the output names no registers. A value a register keeps
across statements is a variable declared at the top of the function, named as
the x86-64 pseudo-C names its own: `v_1`, or `ptr_1` for a value used as an
address. Its type comes from its uses: a `w` register is `u32` and an `x`
register `u64`, a register compared with a signed condition is `i32` or `i64`
(where a condition, a shift or a division needs the other sign, the value has a cast
since v0.14.8: `(i32)*(u32 *)arg_0 < 5`). A condition keeps the values that it compared
when they change before the branch (v0.14.9): `u32 lhs_2102b0 = *(u32 *)arg_0;`, and
`cond_210318` for the first half of a `ccmp`. Further,
a base of an address is `const void *`, a `d` register `f64`. A SIMD register that copies 16 bytes
in one place and has a number in another is two variables, a `u128` and a `f64` (v0.14.12). The parameters
are the argument registers `x0` to `x7` and `d0` to `d7` read before written on
some path from the entry; the header lists each with its register and type
(`params: arg_0 (x0): ptr, arg_1 (x1): u64`), the signature declares them
(`u32 same_index(const void *arg_0, u64 arg_1)`), the return line gives the
returned type (`return: u32 (w0)`), and `card` reports the same registers as
its inputs. `x8`, read before written, is where the caller wants a returned
object (the indirect result register): it is the parameter `sret (x8): ptr`,
and `card` lists the stores through it. Stack slots addressed from `sp` or `x29` are `slot_N` locals (`N`
the offset below the stack pointer at entry, in hex), declared with the width
they are loaded and stored with; their address is `&slot_N`. A slot holding a
pointer to its own buffer 16 bytes on, the small-string layout, is a structure:
`slot_3c8.ptr = &slot_3c8.buf;` rather than an address added to itself.

Starting with v0.13.1 C++ names (the Itanium ABI `_Z` mangling, `__Z` in
Mach-O) print demangled in `c` on every architecture, and in `calls`,
`callers` and the comments of `asm`. Pseudo-C calls them by the qualified name
without parameters (`std::vector<int, std::allocator<int> >::push_back`); a
listing adds the parameter list unless the line grows long, then `name()`.
Rust names keep their own demangling.

`args FUNCTION` lists each direct call of the function with the values of the
argument registers there (`x0=arg_0 ^ 3`).

On the fixture built from one Rust source for x86-64, aarch64 Linux and arm64
macOS, `c` gives the same bodies on the three builds: `same_caller_b` reads
`return same_target(arg_0 ^ 3) + 2;` on each (`_same_target` on macOS, which
puts `_` before C names).

## Cards and slices

Starting with v0.13.0 `card FUNCTION` reads the lifted function: its inputs
are the argument registers it reads first (`x0`, `x1`), its return register is
`x0` when it hands a value back, stores are grouped by the parameter they go
through (followed through `mov` and `add`), each direct call is listed with
the arguments the lifter gives it (`same_target(arg_0 ^ 3)`), and each return
with the constant it returns. A call to a panic or abort routine, or one that
nothing or a `brk` follows, is a panic. On the fixture the three builds list
the same callees and the same panics.

`slice FUNCTION --to TARGET` keeps the lifted statements that reach the lines
naming the target (a callee, a string, a field offset such as `+0x10`), with
the conditions guarding them, as on x86-64.

## Matching

Starting with v0.13.0 `match` and `twins` read arm64 signatures: the panic
locations and strings the `adrp` and `add` pairs name, `movz` immediates, load
and store offsets, callees and their neighbours. The code hash and the shape
abstract branch targets and addresses from the instruction words. Locations,
strings and callees do not depend on the architecture, so `match` pairs an
arm64 build with an x86-64 build of the same source: on the fixture
`same_index` and `same_checked` find their namesakes in either direction. A
Rust string literal has no terminator, so its text runs on into the next
literal; a function known only by such a string pairs only when the linkers
laid the literals out alike.

## Call graph

Starting with v0.13.0 `path FROM TO` and `tree ADDR` walk the call graph of an
arm64 image. Its edges are the calls and tail jumps `calls` lists: a direct
`bl` or `b` leaving the function, and a `blr` or `br` through a slot holding a
function pointer. An `adr`, or an `adrp` and `add` naming a function's start,
takes its address, and a `blr` through a register with no known slot is an
indirect call with no static target; `path` lists both when it finds no
chain. A call through an import stub is no edge, and `path` to an import name
is not available. `tree` prints the first source location a function's code
names. On the fixture `path` from the entry point to `same_target` gives the
same two chains on the three builds, and `tree` the same callees and callers.

`path --via-vtables` also follows a Rust `dyn` call on arm64: `ldr xN, [xM, #off]`
and then `blr xN`, with no other write to `xN` and no branch in between. Every
vtable method stored at `off` becomes a candidate callee, marked `?` as on
x86-64; a function pointer passed in a register stays unfollowed. On
`tests/fixtures/arm64/dyn.arm64.macho`, an optimized build of `dyn.rs`, the call
in `dyn_measure` reaches the `area` method of both `Shape` implementations.

## Pseudo-C of many functions

Starting with v0.13.0 `dump --out DIR` writes the pseudo-C `c` gives for every
function of an arm64 image, grouped by the source path its code names first,
as on x86-64.

`diff-c A B` diffs the pseudo-C of two functions of the binary. With
`--other`, the second binary must hold arm64 code too and the counterpart is
named with `--target`: counterparts are matched on x86-64 code only. A second
binary of another architecture is refused with an error saying diff-c
compares builds of one architecture.

`callargs N` lists the call sites passing the constant N, in the format it
has on x86-64, with the argument registers named `x0` to `x7`. The values are
those the lifter gives the argument registers at each `bl`, the values `args`
prints. The lifter also follows a constant through a stack slot, so arm64 can
name a call site that the x86-64 scanner of straight-line runs leaves out
(`black_box(1)` on the fixture); every call site x86-64 names, arm64 names
too.

## Immediates, fields and constants

Starting with v0.13.0 the searches for values in code read AArch64 code.

`imm VALUE` lists the instructions carrying the value. An A64 instruction holds
at most sixteen bits of it, so a wider constant is built in a register by
`movz` (or `movn`, or `mov` of a bitmask) and up to three `movk`. The sequence
is one value, as `movabs` is on x86-64: it is listed once, at the instruction
completing it, with the register's value after the text
(`movk x8, #0x1234, lsl #48  ; x8 = 0x123456789abcdef0`), and its halves are
not listed. `add`, `sub`, logical (`and`, `orr`, `eor`) and `fmov` immediates
are read too. `--cmp` keeps the comparisons: `cmp`, `cmn`, `tst` and `ccmp`
with an immediate, and `cmp` with a register holding a built value. `--store`
keeps the stores of a register holding the value (`mov w9, #0x2a` then
`str w9, [x0, #0x4c]` is a store of 0x2a, and `str wzr` one of zero). A
register keeps its value until another instruction writes it or a call may
change it, and every value is forgotten where a branch lands. `--in` works as
on x86-64.

`disp VALUE` lists the loads and stores whose immediate offset from a base
register is the value: `ldr` and `str` in every width, `ldur` and `stur`, the
pre-indexed forms, and `ldp` and `stp`, whose second register reads the field
after the first. An offset from `sp` or the frame pointer `x29` is a stack
slot and one completing an `adrp` page is a global, so neither is listed.
`--write` keeps the stores, `--lea` the `add xd, xn, #VALUE` taking the
field's address, and `--all` and `--in` work as on x86-64. `--who-serializes`,
`--stack` and `--stride` read x86-64 code only and stop with an error saying
so.

`const` finds a typed constant's copies in data and the code loading each, by
`adrp` and a load, an `adrp` and `add`, or a literal load, and lists the
immediates with the same bits, including a `movz`/`movk` sequence moved into a
floating-point register by `fmov` and an `fmov` immediate. `istr TEXT` finds
strings built from immediates: the `movz`/`movk` sequences whose values hold
the text, in memory order, close together in one function. `table ADDR` reads
relocated pointers from data and answers as on x86-64.

On the fixture built from one Rust source for x86-64, aarch64 Linux and arm64
macOS, these commands name the same functions on the three builds: the 64-bit
constant in `same_magic`, the `cmp` with 1000 in `same_limit`, the store of
0x2a and the fields at 0x48 and 0x4c in `same_fields`, the double 1.37 in
`same_scale` (from data on Linux, built by `movz` and `movk` on macOS), the
text built in `same_inline` and the two function pointers of the table that
`same_dispatch` reads.

## How addresses are found

An A64 instruction cannot hold a 64-bit address. A compiler puts a 4 KiB page
in a register with `adrp`, and the next `add`, load or store adds the low
twelve bits. xref follows registers through each function in address order and
reports the address at the instruction that completes it, as it reports a
RIP-relative operand on x86-64. `adr` and literal loads (`ldr x0, label`) name
their address directly.

A register written by any other instruction is forgotten. A call forgets `x0`
to `x18` and `x30`, the registers the callee may change. An instruction after
`b`, `br` or `ret` is reached by branches only: it starts with what every
forward branch to it carries, and with nothing known when no forward branch
reaches it (a loop entered at its end, a jump table). So every address xref
names is one the instruction reaches on some path. An address built another
way, such as `movz` and `movk` or a computed offset, is not found as an
address (`imm` lists a `movz`/`movk` value).

A register loaded by a 64-bit `ldr` from a completed address remembers that
slot. `blr x8` after `ldr x8, [x8, #:got_lo12:f]` is a call through the slot,
and `calls` and `callers` name what the slot holds: a relocated pointer or an
import.

## Function ranges and linkage

On aarch64 ELF, function ranges come from `.eh_frame`, and relocated pointers
from `R_AARCH64_RELATIVE` relocations and RELR. A call to a PLT entry is named
by the import whose slot the entry loads.

An arm64 Mach-O seldom carries DWARF unwind tables, so its functions are
bounded by `LC_FUNCTION_STARTS`: a function ends where the next one starts.
The warning `function_ends_at_next_function_start` says so, and typed ranges
carry `range_origin: "function_starts"`. A `__stubs` entry
(`adrp x16`, `ldr x16`, `br x16`) is resolved to the slot it loads, and a call
to it is named by that slot's import. Chained fixups are read in the
`DYLD_CHAINED_PTR_64` and `DYLD_CHAINED_PTR_64_OFFSET` formats; arm64e
authenticated pointers are reported as incomplete linkage metadata.

## Instruction text

`asm` prints instructions as yaxpeax-arm formats them, with PC-relative
operands as absolute addresses. The address an `add`, load or store completes
follows in parentheses, as in `add x8, x8, #0x500 (0x100001500)`. A word that
is no instruction prints as `.word`.

## Profiles

`live profile` on macOS, `profile report` and `profile diff` read an arm64
image for its functions. `profile annotate` and `--by block`, `line` or
`instruction` read x86-64 code.
