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
   0.12% function    0.01% profile        1 0x10b0d7  mov rax, [rax+0xa8]
   0.36% function    0.04% profile        3 0x10b0fc  jne short 0x10b13d
   0.36% function    0.04% profile        3 0x10b144  test byte ptr fs:[rax], 1
   0.12% function    0.01% profile        1 0x10b15a  add rax, 8
   0.12% function    0.01% profile        1 0x10b161  mov r8, [rdx+0x28]
   0.12% function    0.01% profile        1 0x10b188  mov byte ptr [rsp+0x18], 0
   0.12% function    0.01% profile        1 0x10b191  mov rax, [rsi+0x18]
   0.12% function    0.01% profile        1 0x10b199  dec rsi
   0.24% function    0.02% profile        2 0x10b1bb  mov rsi, [rsp+8]
   0.24% function    0.02% profile        2 0x10b1cf  cmp rsi, 2
   0.36% function    0.04% profile        3 0x10b1d3  je 0x10b29b
   0.36% function    0.04% profile        3 0x10b1dd  jmp short 0x10b1f5
   0.12% function    0.01% profile        1 0x10b1f5  mov rax, [rsp+0x38]
  94.90% function    9.77% profile      782 0x10b1fa  mov [rbx+0x10], rax
   0.12% function    0.01% profile        1 0x10b1fe  movups xmm0, [rsp+0x28]
   0.36% function    0.04% profile        3 0x10b203  movups [rbx], xmm0
   0.49% function    0.05% profile        4 0x10b206  add rsp, 0x70
   0.61% function    0.06% profile        5 0x10b20a  pop rbx
   0.49% function    0.05% profile        4 0x10b20f  pop r15
   0.24% function    0.02% profile        2 0x10b212  ret
```

```stderr
xref: load 3.0ms, total 169.9ms
```
<!-- /xref -->

## Reading the output

- Each row: the share of the function's samples, the share of the whole
  profile, the sample count, the address and the instruction. Samples land on
  the instruction the CPU reported, which is often the one after a slow load
  (skid).

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.14.9 (the remapped Linux x86-64 release build of 16f415b9, made with the flags of scripts/package-release.sh) on Linux x86-64, on `rg` = ripgrep 14.1.1 (official stripped release). Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
