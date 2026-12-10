# xref src

Source places in the function containing an address: the Rust panic locations it passes, or the DWARF line table of a binary without panic locations.

Extracts core::panic::Location structs from .rodata even after strip --strip-all, linking stripped functions back to exact file:line:col anchors. A C, C++ or Pascal binary that kept its DWARF lists the address and file:line:column of each line table row in the function instead (see [Names from DWARF](../dwarf-names.md)).

## Usage

<!-- xref:usage src -->
```text
xref src [OPTIONS] <ADDR>
```
<!-- /xref -->

## Arguments and options

<!-- xref:options src -->
**Arguments**

| Option | Description | Default |
| --- | --- | --- |
| `<ADDR>` | An address inside the function. |  |

**Options**

| Option | Description | Default |
| --- | --- | --- |
| `--arch <ARCH>` | The slice of a universal Mach-O to read: `x86_64`, `arm64` or `arm64e`. By default the host's architecture, else the only readable slice. On a thin input it must name its architecture. Environment: `XREF_ARCH`. |  |
<!-- /xref -->

## Examples

All examples were recorded on public binaries; see [Provenance](#provenance).

### Src 0xfbff0

Lists every panic Location struct passed inside stripped function 0xfbff0..0xfc159.

<!-- xref:run max=40 -->
```console
$ xref -b xref.stripped src 0xfbff0
```

```text output
function 0xfbff0..0xfc159
0xfc120  src/cfg.rs:75:25
0xfc132  src/cfg.rs:89:107
0xfc147  src/cfg.rs:95:29
3 locations
```

```stderr
xref: load 596.9µs, total 972.4µs
```
<!-- /xref -->

### Src

<!-- xref:run max=40 -->
```console
$ xref -b xref.stripped src 0xc7d60
```

```text output
function 0xc7d60..0xc7fbf
0xc7faa  src/loops.rs:45:36
1 locations
```

```stderr
xref: load 552.0µs, total 899.0µs
```
<!-- /xref -->

### Src

<!-- xref:run max=40 -->
```console
$ xref -b xref.stripped src 0x9a8a0
```

```text output
function 0x9a8a0..0x9a97a
0x9a947  src/cfg.rs:154:22
0x9a959  src/cfg.rs:75:25
0x9a96b  src/cfg.rs:154:57
3 locations
```

```stderr
xref: load 551.4µs, total 882.8µs
```
<!-- /xref -->

### Src

<!-- xref:run max=40 -->
```console
$ xref -b xref.stripped src 0xa2270
```

```text output
function 0xa2270..0xa2566
0xa2548  src/image.rs:184:58
1 locations
```

```stderr
xref: load 533.5µs, total 859.8µs
```
<!-- /xref -->

## Reading the output

- The first line is the function range; each following line is an instruction that passes a panic `Location` and the `file:line:column` it names. The last line counts them.

## Limits

- Only locations passed to panic paths are known; they point to where a bounds check or `unwrap` was written, which can be inlined code from another file.

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.13.4 (the remapped Linux x86-64 release build of 1f91429, made with the flags of scripts/package-release.sh) on Linux x86-64, on `xref.stripped` = a stripped xref build (the binary of the home-page examples). Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
