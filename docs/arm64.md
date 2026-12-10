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
[Pseudo-C](#pseudo-c)). `refs --inline`, `callers --with-observed`,
`calls --order` and `c --out`, `--fields` and `--only-paths-to` are not
available. Every other command reads x86-64 code (slices, layouts, field and
schema searches, the interpreter, `changes`, `live`) and stops with an error
that lists the commands above. A command that compares two binaries refuses an
arm64 second binary the same way.

The structured API (`xref query`, `xref mcp`) answers `info`, `strings`,
`function`, `files`, `where`, `dependencies`, `data`, `refs`, `calls`,
`callers` and `asm`. Other operations return the error code
`unsupported_architecture`. `info` reports `architecture: "aarch64"`, and an
`asm` row has `size_bytes: 4`.

## Pseudo-C

Starting with v0.13.0 `c` lifts AArch64 code under the AAPCS64 convention:
`x0` to `x7` carry the arguments and `x0` the result, and `x19` to `x28` keep
their values across a call. A function's parameters are the argument registers
it reads before writing them (`arg_0`, `arg_1`); a call passes as many
arguments as its callee reads (an import's, as many argument registers as were
set before the call). Within a block a register keeps its value as an
expression, so an `adrp` and `add` pair reads as one address (or string
literal), a load feeds the expression using it, and a call's result is used
where it is read. Loads and stores read `*(T *)(address)`, with the type from
the instruction (`ldrb` is `u8`, `ldrsw` `i32`, a `d` register `f64`); a slot
of the stack frame reads as a local (`local_18`). `ldp` and `stp` are two loads
or stores, and a pre- or post-indexed address updates its base. Compares feed
the conditions of `b.cond`, `csel`, `cset` and `cinc`, and a `ccmp` chain reads
as `a && b`. The blocks are structured into `if`, loops and `switch` as on
x86-64. Saving and restoring the frame (the callee-saved registers, `x29` and
`x30`, `sp` adjustments) and pointer authentication (`paciasp`, `autiasp`,
`retab`, `blraa`) are dropped. An instruction the lifter does not read
(vector operations, for one) stays as a comment with its text.

`args FUNCTION` lists each direct call of the function with the values of the
argument registers there (`x0=arg_0 ^ 3`).

On the fixture built from one Rust source for x86-64, aarch64 Linux and arm64
macOS, `c` gives the same bodies on the three builds: `same_caller_b` reads
`return same_target(arg_0 ^ 3) + 2;` on each (`_same_target` on macOS, which
puts `_` before C names).

The structured API's `c` operation still reads x86-64 code only.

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
way, such as `movz` and `movk` or a computed offset, is not found.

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
