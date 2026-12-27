# xref dump

Parallel modular pseudo-C dump grouped by recovered Rust source paths (`<OUT>/crate/src/mod.c`).

On a .NET assembly it writes one `.cs` file per method, and starting with v0.14.5 `--src` filters them by the method's name or its source file from a PDB. Starting with v0.14.6, methods that share one body are together in one file.

Groups stripped functions by embedded Rust panic file paths and writes modular .c files in parallel. Stdout and generated file preview are shown separately below.

## Usage

<!-- xref:usage dump -->
```text
xref dump [OPTIONS] --out <OUT>
```
<!-- /xref -->

## Arguments and options

<!-- xref:options dump -->
**Options**

| Option | Description | Default |
| --- | --- | --- |
| `--out <OUT>` | Output directory for grouped `.c` module files. |  |
| `--arch <ARCH>` | The slice of a universal Mach-O to read: `x86_64`, `arm64` or `arm64e`. By default the host's architecture, else the only readable slice. On a thin input it must name its architecture. Environment: `XREF_ARCH`. |  |
| `--src <SRC>` | Optional substring filter on source path or symbol name (e.g. `src/loops.rs`). |  |
| `--fields` | Rewrite raw pointer offsets as inferred `->f_<off>` field hints. |  |
| `--goto` | Keep residual labels and gotos in every dumped function. |  |
<!-- /xref -->

## Examples

All examples were recorded on public binaries; see [Provenance](#provenance).

### Dump --out out-loops --src src/loops.rs

Exports the 4 functions attributed to src/loops.rs into out-loops/src/loops.c.

<!-- xref:run max=40 -->
```console
$ xref -b xref.stripped dump --out out-loops --src src/loops.rs
```

```text output
dumped 4 functions into 1 files (12590 bytes) in out-loops (10.9ms)
```

```stderr
xref: load 840.3µs, total 11.8ms
```
<!-- /xref -->

## Reading the output

- stdout is one summary line: how many functions went into how many files, the bytes written, the output directory and the time.
- The files are `<OUT>/<crate>/src/<module>.c`, one per recovered Rust source path; each holds the pseudo-C of the functions whose panic locations point to that file.

## Limits

- Functions are grouped by the source paths of their panic locations; functions without any panic location are not exported by `--src`.

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.14.8 (the remapped Linux x86-64 release build of 48979682, made with the flags of scripts/package-release.sh) on Linux x86-64, on `xref.stripped` = a stripped xref build (the binary of the home-page examples). Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
