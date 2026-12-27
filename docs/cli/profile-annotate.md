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
   0.11% function    0.01% profile        1 0x10b144  test byte ptr fs:[rax], 1
   0.11% function    0.01% profile        1 0x10b148  je 0x10b213
   0.11% function    0.01% profile        1 0x10b191  mov rax, [rsi+0x18]
   0.11% function    0.01% profile        1 0x10b1b8  call qword ptr [rax+0x70]
   0.56% function    0.06% profile        5 0x10b1bb  mov rsi, [rsp+8]
   0.11% function    0.01% profile        1 0x10b1cf  cmp rsi, 2
   0.33% function    0.04% profile        3 0x10b1d3  je 0x10b29b
   0.56% function    0.06% profile        5 0x10b1dd  jmp short 0x10b1f5
  97.32% function   10.94% profile      872 0x10b1fa  mov [rbx+0x10], rax
   0.22% function    0.03% profile        2 0x10b206  add rsp, 0x70
   0.11% function    0.01% profile        1 0x10b20a  pop rbx
   0.33% function    0.04% profile        3 0x10b20f  pop r15
```

```stderr
xref: load 2.6ms, total 135.4ms
```
<!-- /xref -->

## Reading the output

- Each row: the share of the function's samples, the share of the whole
  profile, the sample count, the address and the instruction. Samples land on
  the instruction the CPU reported, which is often the one after a slow load
  (skid).

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.14.8 (the remapped Linux x86-64 release build of 48979682, made with the flags of scripts/package-release.sh) on Linux x86-64, on `rg` = ripgrep 14.1.1 (official stripped release). Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
