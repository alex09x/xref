# xref profile annotate

Show where inside one function the samples fell: its disassembly (or
pseudo-C with `--c`) with each line's share of the function and of the whole
profile.

## Usage

<!-- xref:usage profile annotate -->
```text
xref profile annotate [OPTIONS] <PROFILE> <FUNCTION>
```
<!-- /xref -->

## Arguments and options

<!-- xref:options profile annotate -->
**Arguments**

| Option | Description | Default |
| --- | --- | --- |
| `<PROFILE>` | The `.xprof` recording. |  |
| `<FUNCTION>` | Function address or symbol name. |  |

**Options**

| Option | Description | Default |
| --- | --- | --- |
| `--c` | Annotate pseudo-C lines instead of assembly. |  |
| `--json` | Print the annotation as JSON. |  |
| `--min-samples <MIN_SAMPLES>` | Omit rows with fewer samples than this threshold. | `0` |
| `--percent <PERCENT>` | Which shares to print: of the function, of the whole profile, or both [possible values: both, function, profile]. | `both` |
<!-- /xref -->

## Examples

The profile is ripgrep filtering an endless input stream, recorded with
[`live profile`](live-profile.md).

### Hot instructions of one function

Only rows with at least one sample:

<!-- xref:run max=20 -->
```console
$ xref -b rg profile annotate rg.xprof 0x10b0c0 --min-samples 1
```

```text output
   0.13% function    0.01% profile        1 0x10b0c0  push rbp
   0.13% function    0.01% profile        1 0x10b0c1  push r15
   0.13% function    0.01% profile        1 0x10b0c3  push r14
   0.13% function    0.01% profile        1 0x10b0c5  push r12
   0.13% function    0.01% profile        1 0x10b0cc  mov rbx, rdi
   0.50% function    0.05% profile        4 0x10b0d3  mov rax, [rsi+0x20]
   0.25% function    0.03% profile        2 0x10b0de  test r8, r8
   0.38% function    0.04% profile        3 0x10b0fc  jne short 0x10b13d
   0.25% function    0.03% profile        2 0x10b129  je short 0x10b13d
   0.25% function    0.03% profile        2 0x10b144  test byte ptr fs:[rax], 1
   0.25% function    0.03% profile        2 0x10b148  je 0x10b213
   0.25% function    0.03% profile        2 0x10b161  mov r8, [rdx+0x28]
   0.25% function    0.03% profile        2 0x10b191  mov rax, [rsi+0x18]
   0.50% function    0.05% profile        4 0x10b199  dec rsi
   0.25% function    0.03% profile        2 0x10b1bb  mov rsi, [rsp+8]
   0.13% function    0.01% profile        1 0x10b1cf  cmp rsi, 2
   1.13% function    0.11% profile        9 0x10b1d3  je 0x10b29b
   0.50% function    0.05% profile        4 0x10b1dd  jmp short 0x10b1f5
   0.25% function    0.03% profile        2 0x10b1f5  mov rax, [rsp+0x38]
  91.84% function    9.27% profile      732 0x10b1fa  mov [rbx+0x10], rax
```
*Output cut here: lines 1–20 of 26 shown.*

```stderr
xref: load 2.7ms, total 168.9ms
```
<!-- /xref -->

## Reading the output

- Each row: the share of the function's samples, the share of the whole
  profile, the sample count, the address and the instruction. Samples land on
  the instruction the CPU reported, which is often the one after a slow load
  (skid).

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.10.0 (the remapped release build of commit e9ffb48, made before the tag) on Linux x86-64, on `rg` = ripgrep 14.1.1 (official stripped release). Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
