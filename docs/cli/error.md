# xref error

Enum variant whose `Display`/`match` arm names a text: the jump-table index of the referencing arm.

Resolves relative jump tables into variant arm ranges, string literals per arm, reverse instruction-to-arm ownership, and constant error returns.

## Usage

<!-- xref:usage error -->
```text
xref error [OPTIONS] <TEXT>
```
<!-- /xref -->

## Arguments and options

<!-- xref:options error -->
**Arguments**

| Option | Description | Default |
| --- | --- | --- |
| `<TEXT>` | Text (or part of it) the variant's message contains. |  |

**Options**

| Option | Description | Default |
| --- | --- | --- |
| `--back <BACK>` | Also accept references this many bytes before the text (rustc format pieces start with a length byte). | `1` |
| `--arch <ARCH>` | The slice of a universal Mach-O to read: `x86_64`, `arm64` or `arm64e`. By default the host's architecture, else the only readable slice. On a thin input it must name its architecture. Environment: `XREF_ARCH`. |  |
<!-- /xref -->

## Examples

All examples were recorded on public binaries; see [Provenance](#provenance).

### Error 13

Finds return/assign sites setting a specific constant code and their enclosing jump-table variants.

<!-- xref:run max=40 -->
```console
$ xref -b xref.stripped error 13
```

```text output
0xf02b8  in 0xd7740  variant 2 (0x2), 5 (0x5)  table 0xc338 (dispatch 0xe11de, 6 arms)  arm 0xe1278
0xf03c6  in 0xd7740  variant 2 (0x2), 5 (0x5)  table 0xc338 (dispatch 0xe11de, 6 arms)  arm 0xe1278
0xfb89a  in 0xfb890  no jump table  lea rcx, [0x1dad30]
3 references
```

```stderr
xref: load 718.6µs, total 24.9ms
```
<!-- /xref -->

## Reading the output

- One line per code reference to the text: where it is used, the function, the enum variant indices whose jump-table arm leads there, the table (with its dispatch instruction and arm count) and the arm.
- The last line counts the references.

## Limits

- Only `Display`/`match` code compiled to jump tables is resolved; a variant mapped through `if` chains or a lookup table gives no variant index.
- The arm formats the message; the code that decides to return the error is elsewhere. [`xref origin`](origin.md) lists the stores of the variant's tag and the conditions guarding them.

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.14.19 (the remapped Linux x86-64 release build of be36cdaf, made with the flags of scripts/package-release.sh) on Linux x86-64, on `xref.stripped` = a stripped xref build (the binary of the home-page examples). Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
