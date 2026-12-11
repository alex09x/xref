# xref stats

Functions, code size, data pointers, imports and panic locations; for a binary without `.symtab`, the names and line table its DWARF gives (see [Names from DWARF](../dwarf-names.md)).

Summarizes .eh_frame function boundaries, code bytes, relocated pointers, imports, symbol count, and Rust panic locations without writing an index.

## Usage

<!-- xref:usage stats -->
```text
xref stats [OPTIONS]
```
<!-- /xref -->

## Arguments and options

<!-- xref:options stats -->
**Options**

| Option | Description | Default |
| --- | --- | --- |
| `--arch <ARCH>` | The slice of a universal Mach-O to read: `x86_64`, `arm64` or `arm64e`. By default the host's architecture, else the only readable slice. On a thin input it must name its architecture. Environment: `XREF_ARCH`. |  |
<!-- /xref -->

## Examples

All examples were recorded on public binaries; see [Provenance](#provenance).

### Stats

Instant overview of stripped xref.stripped (0 symbols, 1,974 .eh_frame functions, 588 panic locations).

<!-- xref:run max=40 -->
```console
$ xref -b xref.stripped stats
```

```text output
functions 1974  code 0x177f94 bytes
largest 0xd7740..0xf13ff (0x19cbf bytes)
pointers 1510  imports 80  symbols 0
panic locations 588  source files 143
build-id b92225b515180d48e13b5c4fb66fc1249934e354
toolchain GCC: (Ubuntu 13.3.0-6ubuntu2~24.04.1) 13.3.0 | rustc version 1.99.1 (58cf8f9c3 2026-10-13) | Linker: LLD 23.1.1 (/checkout/src/llvm-project/llvm 1b9c0d5ff9bbe7634aead059efe6b11a7eeba145)
```

```stderr
xref: load 640.1µs, total 2.5ms
```
<!-- /xref -->

### Method bodies restored from a JIT hook

`JitBodies.dll` (`tests/fixtures/dotnet/JitBodies.cs`) keeps seven method
bodies as stubs. Its module initializer decrypts the real IL into unmanaged
memory, records each body in a table under its stub's address and hooks the
JIT's `compileMethod`. Starting with v0.14.0, xref runs that initializer in
its IL evaluator, reads the table and gives six of the methods their code; the
seventh has no entry:

<!-- xref:run max=40 -->
```console
$ xref -b JitBodies.dll stats
```

```text output
```

```stderr
```
<!-- /xref -->

## Reading the output

- `functions` and `code`: number of functions from `.eh_frame` and the bytes of code they cover.
- `largest`: the biggest function range.
- `pointers`, `imports`, `symbols`: data slots holding code addresses, imported functions, and symbol-table entries (0 when stripped).
- `panic locations`, `source files`: Rust panic `Location` descriptors found and the distinct files they name.

## Limits

- Counts describe what xref can see statically; functions without unwind information are covered by span fallback and may be split or merged.

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.13.5 (the remapped Linux x86-64 release build of 2624f01, made with the flags of scripts/package-release.sh) on Linux x86-64, on `xref.stripped` = a stripped xref build (the binary of the home-page examples). Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
