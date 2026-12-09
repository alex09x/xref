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
   0.14% function    0.01% profile        1 0x10b0c5  push r12
   0.14% function    0.01% profile        1 0x10b0c8  sub rsp, 0x70
   0.14% function    0.01% profile        1 0x10b0d7  mov rax, [rax+0xa8]
   0.14% function    0.01% profile        1 0x10b0de  test r8, r8
   0.14% function    0.01% profile        1 0x10b11c  dec r8d
   0.14% function    0.01% profile        1 0x10b11f  cmp r8d, 2
   0.56% function    0.05% profile        4 0x10b129  je short 0x10b13d
   0.70% function    0.06% profile        5 0x10b144  test byte ptr fs:[rax], 1
   0.56% function    0.05% profile        4 0x10b148  je 0x10b213
   0.28% function    0.03% profile        2 0x10b191  mov rax, [rsi+0x18]
   0.42% function    0.04% profile        3 0x10b1bb  mov rsi, [rsp+8]
   0.14% function    0.01% profile        1 0x10b1c0  mov rdi, [rsp+0x10]
   0.28% function    0.03% profile        2 0x10b1cf  cmp rsi, 2
   0.42% function    0.04% profile        3 0x10b1d3  je 0x10b29b
   0.28% function    0.03% profile        2 0x10b1dd  jmp short 0x10b1f5
   0.14% function    0.01% profile        1 0x10b1f5  mov rax, [rsp+0x38]
  92.74% function    8.47% profile      664 0x10b1fa  mov [rbx+0x10], rax
   0.14% function    0.01% profile        1 0x10b1fe  movups xmm0, [rsp+0x28]
   0.70% function    0.06% profile        5 0x10b203  movups [rbx], xmm0
   0.42% function    0.04% profile        3 0x10b206  add rsp, 0x70
```
*Output cut here: lines 1–20 of 23 shown.*

```stderr
xref: load 2.6ms, total 153.4ms
```
<!-- /xref -->

## Reading the output

- Each row: the share of the function's samples, the share of the whole
  profile, the sample count, the address and the instruction. Samples land on
  the instruction the CPU reported, which is often the one after a slow load
  (skid).

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.12.0 (the remapped Linux x86-64 release build of 4094867, made with the flags of scripts/package-release.sh) on Linux x86-64, on `rg` = ripgrep 14.1.1 (official stripped release). Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
