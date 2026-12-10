# xref resources

List the resources a Free Pascal binary keeps in its `fpc.resources` section,
or a PE image in its resource directory (`.rsrc`): each one's address, type,
name, size and what its bytes start with.

Free Pascal stores the resources of an ELF as a tree: types, then names, then
languages, each language entry pointing at the bytes. A PE image keeps the same
three levels in its resource directory, and starting with v0.13.0 `resources`
reads it, so the forms of a Delphi or FireMonkey program (`RCDATA` entries named
after the form class) are listed as well. Numbered types carry
their Windows names (`10 (RCDATA)`, `24 (MANIFEST)`). The start of the bytes
says what a resource is: a form saved by Lazarus or Delphi (`TPF0`, with its
class name), a PNG, JPEG, GIF or bitmap image, XML, a zip or gzip archive,
text, or else its first bytes in hex. The bytes themselves can be read with
[`data`](data.md) at the address shown.

## Usage

<!-- xref:usage resources -->
```text
xref resources [OPTIONS] [PATTERN]
```
<!-- /xref -->

## Arguments and options

<!-- xref:options resources -->
**Arguments**

| Option | Description | Default |
| --- | --- | --- |
| `[PATTERN]` | Substring of the resource name; all resources when omitted. |  |

**Options**

| Option | Description | Default |
| --- | --- | --- |
| `--arch <ARCH>` | The slice of a universal Mach-O to read: `x86_64`, `arm64` or `arm64e`. By default the host's architecture, else the only readable slice. On a thin input it must name its architecture. Environment: `XREF_ARCH`. |  |
<!-- /xref -->

## Output

One line per resource, then a total. The line below shows the format; its
values are made up, since the repository has no Free Pascal fixture with
resources:

```text
0x2d9d4a8  type 10 (RCDATA)  TMAINFORM  18342 bytes  form (TPF0) TMainForm
1 resources, 18342 bytes
```

A binary without the section says so. See [`classes`](classes.md) for the
classes of a Free Pascal binary.

## Limits

- Only the `fpc.resources` layout of ELF binaries is read; a Windows binary
  keeps its resources in a PE `.rsrc` section, which is not read.
- What a resource is comes from its first bytes only; a form's properties
  are not decoded.
