# xref tree

Indented caller or callee tree of a function, with ranges and first panic locations.

Finds shortest call chains between two functions and prints indented caller/callee trees annotated with panic source locations.

## Usage

<!-- xref:usage tree -->
```text
xref tree [OPTIONS] <ADDR>
```
<!-- /xref -->

## Arguments and options

<!-- xref:options tree -->
**Arguments**

| Option | Description | Default |
| --- | --- | --- |
| `<ADDR>` | Root function (address or symbol name). |  |

**Options**

| Option | Description | Default |
| --- | --- | --- |
| `--callers` | Show callers instead of callees. |  |
| `--arch <ARCH>` | The slice of a universal Mach-O to read: `x86_64`, `arm64` or `arm64e`. By default the host's architecture, else the only readable slice. On a thin input it must name its architecture. Environment: `XREF_ARCH`. |  |
| `--callees` | Show callees (default). |  |
| `--depth <DEPTH>` | Maximum tree depth. | `3` |
| `--with-observed <WITH_OBSERVED>` | Explicit observed-edge store tied to this binary; sample counts are not call counts. |  |
<!-- /xref -->

## Examples

All examples were recorded on public binaries; see [Provenance](#provenance).

### Tree 0xd0aa0 --callers --depth 2

2-hop upward caller tree from 0xd0aa0 across loops.rs -> unrotate.rs -> cfg.rs.

<!-- xref:run max=40 -->
```console
$ xref -b xref.stripped tree 0xd0aa0 --callers --depth 2
```

```text output
0xd0aa0..0xd0d73  src/loops.rs:33:18
  0xc7fc0..0xd0a9d  at 0xcbe5e x2  src/unrotate.rs:133:22
    0xb43a0..0xbb5da  at 0xb6793  src/cfg.rs:169:44
```

```stderr
xref: load 720.9µs, total 3.5ms
```
<!-- /xref -->

### Tree 0x9ef60 --callees --depth 2

2-hop downward callee tree rooted at 0x9ef60.

<!-- xref:run max=40 -->
```console
$ xref -b xref.stripped tree 0x9ef60 --callees --depth 2
```

```text output
0x9ef60..0x9f518  src/image.rs:46:20
  0x131ec0..0x131f23  at 0x9f17c
    0x129030..0x12916c  at 0x131ef5
    0x1267c5..0x1267d8  at 0x131f1e
  0x86340..0x863bd  at 0x9f300
    0xa6aa0..0xa6bfc  at 0x86388
    0x1267c5..0x1267d8  at 0x863a9 x2
  0x15fe80..0x15ff45  at 0x9f366
    0x15e180..0x15e1ab  at 0x15fec2 x3
  0x6d5e0..0x6d735  at 0x9f50e
    0x85920..0x8633f  at 0x6d730
```

```stderr
xref: load 620.3µs, total 3.3ms
```
<!-- /xref -->

## Reading the output

- The root line is the function and its first panic location; each indented line is a caller (with `--callers`) or callee, the call site (`at …`, `x2` when there are several) and its first panic location.
- `--depth` sets how many levels are expanded.

## Limits

- Only direct calls, tail jumps and visible pointer slots are followed.

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.14.12 (the remapped Linux x86-64 release build of b339f844, made with the flags of scripts/package-release.sh) on Linux x86-64, on `xref.stripped` = a stripped xref build (the binary of the home-page examples). Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
