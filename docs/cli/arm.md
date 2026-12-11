# xref arm

Jump-table indices whose arm holds each address (closest preceding arm of every table, best first).

Resolves relative jump tables into variant arm ranges, string literals per arm, reverse instruction-to-arm ownership, and constant error returns.

## Usage

<!-- xref:usage arm -->
```text
xref arm [OPTIONS] <ADDRS>...
```
<!-- /xref -->

## Arguments and options

<!-- xref:options arm -->
**Arguments**

| Option | Description | Default |
| --- | --- | --- |
| `<ADDRS>...` | Code addresses to place in jump-table arms. |  |

**Options**

| Option | Description | Default |
| --- | --- | --- |
| `--arch <ARCH>` | The slice of a universal Mach-O to read: `x86_64`, `arm64` or `arm64e`. By default the host's architecture, else the only readable slice. On a thin input it must name its architecture. Environment: `XREF_ARCH`. |  |
<!-- /xref -->

## Examples

All examples were recorded on public binaries; see [Provenance](#provenance).

### Arm 0xcf3db

Reverse lookup: which jump-table dispatch and variant index owns instruction 0xcf3db.

<!-- xref:run max=40 -->
```console
$ xref -b xref.stripped arm 0xcf3db
```

```text output
0xcf3db  in 0xc7fc0  variant 2 (0x2)  table 0xc06c (dispatch 0xcdc32)  arm 0xce1f1 +0x11ea
0xcf3db  in 0xc7fc0  variant 2 (0x2)  table 0xc044 (dispatch 0xcdd50)  arm 0xcdf32 +0x14a9
0xcf3db  in 0xc7fc0  variant 4 (0x4)  table 0xc058 (dispatch 0xcdcb8)  arm 0xcdde0 +0x15fb
0xcf3db  in 0xc7fc0  variant 0 (0x0), 3 (0x3)  table 0xc080 (dispatch 0xcbee4)  arm 0xcc060 +0x337b
0xcf3db  in 0xc7fc0  variant 3 (0x3)  table 0xc030 (dispatch 0xc807a)  arm 0xc80f0 +0x72eb
```

```stderr
xref: load 607.6µs, total 965.5µs
```
<!-- /xref -->

## Reading the output

- One line per jump table whose arm contains the address: the address, its function, the enum variant indices that dispatch to that arm, the table address, the dispatching instruction and the arm start with the distance from it (`+0x11ea`).
- Tables are listed best match first: the arm that starts closest before the address.

## Limits

- The arm is the nearest preceding table target; an address deep inside shared code can belong to several arms, and all of them are listed.

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.14.0 (the remapped Linux x86-64 release build of 4a299b2, made with the flags of scripts/package-release.sh) on Linux x86-64, on `xref.stripped` = a stripped xref build (the binary of the home-page examples). Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
