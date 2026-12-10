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
| `--arch <ARCH>` | The slice of a universal Mach-O to read: `x86_64`, `arm64` or `arm64e`. By default the host's architecture, else the only readable slice. On a thin input it must name its architecture. Environment: `XREF_ARCH`. |  |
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
   0.13% function    0.01% profile        1 0x10b11f  cmp r8d, 2
   0.13% function    0.01% profile        1 0x10b161  mov r8, [rdx+0x28]
   0.13% function    0.01% profile        1 0x10b1bb  mov rsi, [rsp+8]
   0.25% function    0.03% profile        2 0x10b1cf  cmp rsi, 2
   0.13% function    0.01% profile        1 0x10b1d3  je 0x10b29b
   0.13% function    0.01% profile        1 0x10b1dd  jmp short 0x10b1f5
  95.87% function   10.70% profile      766 0x10b1fa  mov [rbx+0x10], rax
   0.38% function    0.04% profile        3 0x10b203  movups [rbx], xmm0
   1.63% function    0.18% profile       13 0x10b206  add rsp, 0x70
   0.38% function    0.04% profile        3 0x10b20a  pop rbx
   0.63% function    0.07% profile        5 0x10b20f  pop r15
   0.25% function    0.03% profile        2 0x10b212  ret
```

```stderr
xref: load 2.8ms, total 154.8ms
```
<!-- /xref -->

## Reading the output

- Each row: the share of the function's samples, the share of the whole
  profile, the sample count, the address and the instruction. Samples land on
  the instruction the CPU reported, which is often the one after a slow load
  (skid).

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.13.2 (the remapped Linux x86-64 release build of 012be87, made with the flags of scripts/package-release.sh) on Linux x86-64, on `rg` = ripgrep 14.1.1 (official stripped release). Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
