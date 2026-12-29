# xref run

Execute a function in an x86-64 interpreter and print what it returns or why it stopped.

The function runs over the binary's loadable segments: read-only data is read in place, writable data is copied for the run with relocated pointers applied and `.bss` zero-filled, and the function gets a private stack. General registers start at zero except those set with `--arg` and `rsp`, which points into the private stack and cannot be set; `--mem` writes input bytes before the run: pages outside the image become mapped, and bytes over the image's data, read-only data included, replace it in the case's own copy. Bytes over code, over an import's GOT slot or over the return address of the function run are refused as an input error: code runs as the binary has it, an import is answered with `--stub`, and the return address is pushed after the bytes are written. A direct call into the binary is executed; a call to an import stops the run unless `--stub` answers it or a native helper covers it. The interpreter executes the integer instruction set and the SSE/SSE2 scalar and packed floating-point set with results equal to the processor's bit for bit under the default MXCSR; the flags the manuals leave undefined are the one exception (see Limits). `--cases` runs many inputs of one function in one process. The result is `rax`, `rdx` and `xmm0`, the bytes the function wrote outside its stack, and the instruction count. An instruction the interpreter does not reproduce exactly is a stop with a reason, the instruction and the call stack, never a guessed value. A native helper gives the result and the memory effects of its C function, and nothing else it may do: it sets no `errno`.

## Usage

<!-- xref:usage run -->
```text
xref run [OPTIONS] <ADDR>
```
<!-- /xref -->

## Arguments and options

<!-- xref:options run -->
**Arguments**

| Option | Description | Default |
| --- | --- | --- |
| `<ADDR>` | The function: an address or a symbol name. |  |

**Options**

| Option | Description | Default |
| --- | --- | --- |
| `--arg <REG=VALUE>` | A register value `REG=VALUE`: `rdi=0x10`, `edi=-1` (zero-extended), `xmm0=1.5` (f64), `xmm0=f32:1.5` or `xmm0=bits:0x3ff8000000000000`. |  |
| `--arch <ARCH>` | The slice of a universal Mach-O to read: `x86_64`, `arm64` or `arm64e`. By default the host's architecture, else the only readable slice. On a thin input it must name its architecture. Environment: `XREF_ARCH`. |  |
| `--mem <ADDR=HEX>` | Bytes written at an address before the run (`0x500000000000=2a000000`); the pages appear on demand. |  |
| `--stub <ADDR=RET>` | A call to ADDR (a function, PLT stub or GOT slot address, or an import name) returns RET in rax instead (`xmm0:1.5` returns a float). |  |
| `--cases <FILE>` | Run one case per line of a JSON-lines file (`-` reads stdin): `{"args": [...], "mem": [...], "stubs": [...]}` on top of the flags above; prints one JSON line per case. |  |
| `--max-steps <MAX_STEPS>` | Step budget before the run stops with `step_limit`: an instruction is one step, a `rep` string instruction one per element (one when the count is 0); a repeat that would not fit in what is left stops before it starts. | `1000000` |
| `--json` | Print one JSON object (`schema_version` 1) for the single run; `--cases` prints JSON lines with or without it. |  |
<!-- /xref -->

Register values are decimal (a leading `-` gives the two's complement in the register's width) or `0x` hexadecimal. A 32-, 16- or 8-bit name (`edi`, `di`, `dil`) sets the whole register to the zero-extended value. `rsp` belongs to the emulated stack and cannot be set.

`ADDR` is the function's first instruction. An address inside a function of the unwind tables is refused: started there, the function would run without its prologue, so without its frame and its saved registers.

## Examples

### A table lookup in a release binary

`core::unicode::unicode_data::white_space::lookup` of the xref 0.4.0 release binary answers whether a character above ASCII is white space, from a 256-byte table in read-only data. U+2003 is EM SPACE.

<!-- xref:run -->
```console
$ xref -b xref-0.4.0 run core::unicode::unicode_data::white_space::lookup --arg edi=0x2003
```

```text output
returned after 13 instructions
rax   0x0000000000000001  1  signed 1
rdx   0x0000000000000000  0  signed 0
xmm0  f64 0.0  f32 0.0  bits 0x0
```

```stderr
xref: load 3.0ms, total 9.7ms
```
<!-- /xref -->

### Pointers, an import and a stub in a release binary

The function at `0x53b400` of the same binary is a `String::clone` that takes the destination, the source bytes and their length. It allocates with `malloc`, an import, so the run stops there:

<!-- xref:run -->
```console
$ xref -b xref-0.4.0 run 0x53b400 --arg rdi=0x500000000100 --arg rsi=0x500000000000 --arg rdx=5 --mem 0x500000000000=68656c6c6f --mem 0x500000000100=000000000000000000000000000000000000000000000000
```

```text output
stopped: unstubbed_call at 0x53b41c  call qword ptr [0x69e7c8]
  detail malloc
  target 0x69e7c8
  in 0x53b400  (entry)
after 13 instructions
```

```stderr
xref: load 2.9ms, total 4.4ms
```
<!-- /xref -->

With `malloc` stubbed to return a mapped address the function finishes: the native `memcpy` helper copies the five bytes, and the report lists the copy and the three words of the new `String` (capacity, pointer, length).

<!-- xref:run -->
```console
$ xref -b xref-0.4.0 run 0x53b400 --arg rdi=0x500000000100 --arg rsi=0x500000000000 --arg rdx=5 --mem 0x500000000000=68656c6c6f --mem 0x500000000100=000000000000000000000000000000000000000000000000 --stub malloc=0x500000000200 --mem 0x500000000200=0000000000
```

```text output
returned after 30 instructions
rax   0x0000500000000200  87960930222592  signed 87960930222592
rdx   0x0000000000000005  5  signed 5
xmm0  f64 0.0  f32 0.0  bits 0x0
write 0x500000000100  24 bytes  050000000000000000020000005000000500000000000000
write 0x500000000200  5 bytes  68656c6c6f
```

```stderr
xref: load 2.8ms, total 3.7ms
```
<!-- /xref -->

The examples below run the end-to-end test fixture `tests/fixtures/emu_run.rs`, built with `rustc --edition 2021 -C opt-level=2` of Rust 1.98.1. Another toolchain places the functions at other addresses and may compile them to other instructions: the returned values and the writes are the same, while the instruction counts and the registers a function does not return in (`rax` and `rdx` of `emu_store`, which returns nothing) can differ.

### A function that returns

```console
$ xref -b emu_run run emu_arith --arg rdi=150 --arg rsi=-3
```

```text output
returned after 23 instructions
rax   0xfffffffffffffe3d  18446744073709551165  signed -451
rdx   0x7fffffffffffffff  9223372036854775807  signed 9223372036854775807
xmm0  f64 0.0  f32 0.0  bits 0x0
```

### A pointer argument and the bytes written through it

```console
$ xref -b emu_run run emu_store --arg rdi=0x500000000000 --arg rsi=0x0123456789abcdef --mem 0x500000000000=00000000000000000000000000000000
```

```text output
returned after 24 instructions
rax   0x0000000000000020  32  signed 32
rdx   0x0000000000000000  0  signed 0
xmm0  f64 0.0  f32 0.0  bits 0x0
write 0x500000000000  16 bytes  0123456789abcdef2000000000000000
```

### An out-of-bounds index

```console
$ xref -b emu_run run emu_table --arg rdi=16
```

```text output
stopped: panic at 0x19a95  call qword ptr [0x5c650]
  detail tests/fixtures/emu_run.rs:44:5
  target 0x5592f
  in 0x19a70  (entry)
after 6 instructions
```

### A call to an import, then stubbed

```console
$ xref -b emu_run run emu_pid_mix --arg rdi=3
```

```text output
stopped: unstubbed_call at 0x19914  call qword ptr [0x5c628]
  detail getpid
  target 0x5c628
  in 0x19910  (entry)
after 3 instructions
```

```console
$ xref -b emu_run run emu_pid_mix --arg rdi=3 --stub getpid=1000 --json
```

```text output
{"entry":"0x19910","instructions":10,"rax":"0x445","rdx":"0x0","schema_version":1,"status":"returned","stop":null,"writes":[],"xmm0":{"bits":"0x0","f32":0.0,"f64":0.0}}
```

### Floating point and a libm import

`emu_round` calls `round` from libm, which the native helper answers; `emu_lerp` converts `u64` arguments to f64 and interpolates.

```console
$ xref -b emu_run run emu_round --arg xmm0=2.5
```

```text output
returned after 21 instructions
rax   0x4008000000000000  4613937818241073152  signed 4613937818241073152
rdx   0x0000000000000400  1024  signed 1024
xmm0  f64 3.0  f32 0.0  bits 0x4008000000000000
```

```console
$ xref -b emu_run run emu_lerp --arg rdi=10 --arg rsi=20 --arg xmm0=0.25
```

```text output
returned after 21 instructions
rax   0x0000000000000000  0  signed 0
rdx   0x0000000000000000  0  signed 0
xmm0  f64 12.5  f32 0.0  bits 0x4029000000000000
```

### Many cases in one run

`emu_round_mix` returns `round(x) as u64` mixed with `x as i64`; both casts saturate, and NaN gives 0.

```console
$ printf '%s\n' '{"args": {"xmm0": 0.5}}' '{"args": ["xmm0=NaN"]}' '{"args": {"xmm0": "-inf"}}' | xref -b emu_run run emu_round_mix --cases -
```

```text output
{"case":0,"entry":"0x19970","instructions":49,"rax":"0x1","rdx":"0x0","schema_version":1,"status":"returned","stop":null,"writes":[],"xmm0":{"bits":"0x3fe0000000000000","f32":0.0,"f64":0.5}}
{"case":1,"entry":"0x19970","instructions":41,"rax":"0x0","rdx":"0x8000000000000000","schema_version":1,"status":"returned","stop":null,"writes":[],"xmm0":{"bits":"0x7ff8000000000000","f32":0.0,"f64":"NaN"}}
{"case":2,"entry":"0x19970","instructions":41,"rax":"0x10000","rdx":"0x8000000000000000","schema_version":1,"status":"returned","stop":null,"writes":[],"xmm0":{"bits":"0xfff0000000000000","f32":0.0,"f64":"-inf"}}
```

## Cases files

Each non-empty line of a `--cases` file is one JSON object with any of `args`, `mem` and `stubs`. Each is a list of strings in the syntax of the matching flag (`["rdi=1", "xmm0=f32:2.5"]`) or an object (`{"rdi": 1, "xmm0": "NaN"}`, a value a string or a number; a `mem` value in an object is always a string of hex digits, and a key holds no `=`). The keys of an object have no order, so an object that names one destination twice is an error line: a key written twice, two names of one register (`rax` and `eax`), `mem` entries that share a byte, or two stubs that can answer one call (`16` and `0x10`, or an import's name and its PLT stub or GOT slot). In a list a later register value or memory entry replaces an earlier one, and the first stub that answers a call wins. The `--arg`, `--mem` and `--stub` flags are defaults every case starts from: a case's own register value, memory bytes or stub replaces them. The binary is mapped and decoded once; each case starts with fresh registers, a fresh stack and its own copy of writable data. The output is one JSON line per case in input order, the single-run object plus `case` (the 0-based index of the case among non-empty lines). A line that does not parse, including one that is not UTF-8, and a case whose `mem` bytes are refused print an error line such as `{"case":0,"error":"a case is a JSON object","schema_version":1,"status":"error"}`, and the remaining cases still run; the command then exits with an error. Each answer is written before the next line is read, so with `--cases -` a program can keep one `xref run` open and ask case by case.

## Native helpers

A call to one of these imports runs in place instead of stopping, chosen by the import's name: `round`, `roundf`, `floor`, `floorf`, `ceil`, `ceilf`, `trunc`, `truncf`, `fabs`, `fabsf`, `sqrt`, `sqrtf`, `fmod`, `fmodf` (reading `xmm0`, and `xmm1` for `fmod` and `fmodf`, returning in `xmm0`), and `memcpy`, `memmove`, `memset`, `memcmp`, `bcmp`, `strlen` (reading `rdi`, `rsi`, `rdx`, returning in `rax`). Results follow glibc on x86-64: a NaN argument comes back quieted with its payload (`fabs` and `fabsf` only clear the sign bit, so a signaling NaN stays signaling), `memcmp` returns the difference of the first differing bytes, of which glibc promises only the sign: some of its versions return -1 or 1. `memcpy` copies as `memmove` does when the buffers overlap. A helper call counts as one instruction. A helper sets no `errno`: `fmod` with a zero divisor returns NaN as glibc does, and `errno` keeps its value. A `--stub` for the same import takes precedence; every other import stops with `unstubbed_call`.

## Reading the output

Text output starts with `returned after N instructions` or `stopped: REASON at ADDRESS  INSTRUCTION`. A returned run prints `rax` and `rdx` (hexadecimal, unsigned and signed) and `xmm0` (its low 64 bits as an f64, its low 32 bits as an f32, and all 128 bits). A stopped run prints the stop's detail and target when it has them, then the call stack innermost first: each function entered and the call instruction that entered it. Both end with one `write` line per range of bytes written outside the emulated stack, adjacent and overlapping writes merged, holding the final bytes.

With `--json` the result is one object:

| Field | Meaning |
| --- | --- |
| `schema_version` | `1`. |
| `entry` | The function's address. |
| `status` | `returned` or `stopped`. |
| `instructions` | Instructions executed; each element of a `rep` string instruction counts as one, a native helper call as one. |
| `rax`, `rdx` | Hexadecimal strings, or `null` when stopped. |
| `xmm0` | `f64` and `f32` (a number, or `NaN`/`inf`/`-inf` as a string) and `bits` (hexadecimal, 128 bits), or `null` when stopped. |
| `writes` | `[{address, length, bytes}]`: merged ranges written outside the stack, `bytes` in hexadecimal. |
| `stop` | `null`, or `{reason, address, instruction, detail, target, frames}`; `instruction` is empty when there is no instruction to show, such as bytes that could not be read or decoded; `frames` are `{function, call_site}` innermost first, `call_site` `null` for the entry function. |

Stop reasons:

| Reason | When |
| --- | --- |
| `syscall` | `syscall`, `sysenter` or an `int` instruction. |
| `unstubbed_call` | A call to an import through a PLT stub or a GOT slot that neither a `--stub` nor a native helper answers; `detail` names the import and `target` is the PLT stub or GOT slot address a `--stub` can name. A tail jump to an import is the same. A call that a `panic` stop describes (see below) is reported as `panic` instead. |
| `unsupported_instruction` | An instruction the interpreter does not execute (x87, MMX, VEX/EVEX-encoded AVX, SSE instructions outside the list below, `fs`/`gs` accesses, 32-bit addressing, a misaligned 16-byte operand of an aligned form, a helper length over 256 MiB, a write to writable code or to a GOT slot, a read of a value the dynamic loader fills in); `detail` says which. |
| `unmapped_read`, `unmapped_write` | An access outside the image, the stack and the `--mem` pages; `target` is the address. |
| `write_to_readonly` | A write to a segment that is not writable, code included. |
| `panic` | `ud2`, or a call that passes a Rust panic `Location` and never returns: `ud2` follows the call, or the function called cannot come back (see Limits). `detail` is the location's `file:line:col`. A `--stub` on the function called and a native helper are asked first. |
| `step_limit` | `--max-steps` steps used, one per instruction and one per element of a `rep` string instruction (one when its count is 0); a `rep` count beyond the remaining steps stops before the instruction runs. |
| `divide_fault` | A zero divisor or a quotient that does not fit. |
| `indirect_target_unknown` | A jump, call or return to an address outside the bytes the image's executable segments store in the file. |

## Limits

- Integer instructions: moves, `lea`, arithmetic with carry, logic, shifts and rotates (with `shld`/`shrd`), multiplication and division, sign extensions, `cmovcc`/`setcc`/`jcc`, calls, returns, the stack, `xchg`, `xadd`, `cmpxchg`, `bswap`, bit tests and scans, `popcnt`/`lzcnt`/`tzcnt`, `movs`, `stos`, `lods`, `scas` and `cmps` with `rep`, `repe` and `repne`. One thread runs, so a `lock` prefix changes nothing, and `pause` and the fences do nothing.
- SSE instructions (legacy encoding, xmm registers): the moves `movsd`, `movss`, `movd`, `movq`, `movaps`, `movups`, `movapd`, `movupd`, `movdqa`, `movdqu`, `movlpd`, `movhpd`, `movlps`, `movhps`, `movlhps`, `movhlps`; `add`, `sub`, `mul`, `div`, `sqrt`, `min`, `max` in the `sd`, `ss`, `pd` and `ps` forms; `ucomisd`, `comisd`, `ucomiss`, `comiss`; `cmpsd`, `cmpss`, `cmppd`, `cmpps` (the low three bits of the predicate, as the processor reads them); `cvtsi2sd`, `cvtsi2ss`, `cvttsd2si`, `cvtsd2si`, `cvttss2si`, `cvtss2si`, `cvtss2sd`, `cvtsd2ss`, `cvtdq2pd`, `cvtdq2ps`, `cvttpd2dq`, `cvttps2dq`, `cvtps2pd`, `cvtpd2ps`; `andpd`, `andnpd`, `orpd`, `xorpd`, `andps`, `andnps`, `orps`, `xorps`, `pand`, `pandn`, `por`, `pxor`; `unpcklpd`, `unpckhpd`, `unpcklps`, `unpckhps`, `punpckldq`, `punpckhdq`, `punpcklqdq`, `punpckhqdq`, `shufpd`, `shufps`, `pshufd`; `paddq`, `psubq`, `paddd`, `psubd`; `psrlq`, `psllq`, `psrld`, `pslld`; `haddpd`; `movmskpd`, `movmskps`, `pmovmskb`; `pcmpeqb`, `pcmpeqd`; `roundsd`, `roundss`. Every other instruction is a stop.
- Floating point follows the default MXCSR: round to nearest even, no flush to zero, exceptions masked. A NaN operand gives the first NaN operand quieted, an invalid operation the negative default NaN (`0xfff8000000000000`), `min`/`max` the second operand when either is NaN or both are zero, a float-to-integer conversion of NaN or an out-of-range value the integer indefinite value (only the sign bit set), as the processor does. Writes to MXCSR and reads of the exception flags are not emulated (`ldmxcsr` and `stmxcsr` are stops).
- Flags are exact where the manuals define them. Where they call a flag undefined, AF is cleared after logic and shift instructions, and multiplication, division and bit scans leave the undefined flags unchanged; compiled code does not read them.
- An import's GOT slot holds a placeholder address, so reading the slot gives no usable pointer, and a call through it is answered as a call through the PLT stub: by a `--stub`, a native helper or the `unstubbed_call` stop. A symbol the binary defines itself but reaches through a GOT slot counts as an import too, since the loader may bind it to another library's definition. Thread-local storage (`fs`/`gs`) is a stop.
- A dynamic relocation that makes the loader write a symbol's address (a GOT or PLT slot, a 64-bit pointer with no offset) gives an import slot. Anything else the loader writes from a symbol is unknown to the interpreter: a variable of a shared library that an executable linked without PIE uses (`stdout`, `environ`), which the loader copies into the executable's data (`R_X86_64_COPY`), or a value it computes, such as a symbol's address plus an offset or a thread-local offset. The file holds none of these bytes. A read of one stops with `unsupported_instruction` naming the symbol, unless the case gave its bytes with `--mem` or the function wrote them first.
- A binary with a segment where the interpreter keeps its stack (`0x7fefff800000` to `0x7ff000000000`), or over the address a case returns to (`0xffffe00000000000`) or the addresses it gives the imports (16 bytes each from `0xfffff00000000000`), is refused.
- Code that rewrites itself or a GOT slot is not modelled: a write to a writable executable segment or to an import's GOT slot stops with `unsupported_instruction`, and `detail` names which.
- A panic call is recognised by the `Location` one of the six argument registers holds and by never returning. A compiler that leaves the `ud2` out after such a call gives the second sign only through the unwind tables, which say where the function called ends: it cannot come back when it has no `ret` and no jump out of itself, calls or traps somewhere, and ends in a call, a jump or a trap. Without the tables (a static Go binary has none) such a call is executed, and the run stops further in. The same tables are what refuses a start address inside a function.
- The rule reads the registers, not the function's signature. A call to another function that never returns, made while an argument register still holds a `Location`, is reported as `panic` with that location.
- Operand-size-prefixed `push`, `pop` and `leave`, and EIP-relative addressing, stop with `unsupported_instruction` before changing any register or memory. So does a jump, call or return with an operand-size prefix that no `REX.W` overrides: Intel processors give it a 64-bit operand and AMD processors a 16-bit one.
- An access whose bytes run past the end of the 64-bit address space stops with `unmapped_read` or `unmapped_write` at its first address; a `--mem` range that would do so is an input error.
- A binary with a relocated pointer more than 64 MiB into the zero-filled tail of a segment is refused: the copy of the segment would be allocated that far.
- Code is fetched from the bytes an executable segment stores in the file. A jump into the zero-filled rest of such a segment stops with `indirect_target_unknown`.
- A `--stub` on an address answers every call to it and every `jmp` to it, read as a tail call. A loop that jumps back to that address inside the function therefore returns the stub's value to the caller of the function that jumped: a stub set on the entry of the function that runs, to cut its recursion off, also ends a loop back to its entry.
- Registers other than those set by `--arg` start at zero, the stack starts zeroed, and the direction flag starts clear.

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.14.14 (the remapped Linux x86-64 release build of f2f8ebf9, made with the flags of scripts/package-release.sh) on Linux x86-64, on `xref-0.4.0` = the xref 0.4.0 Linux release binary (not stripped). Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
