# xref sym

List function names containing a pattern: the `.symtab` symbols, or for a
binary that kept its DWARF but not its symbol table, the names of its
`DW_TAG_subprogram` entries (see [Names from DWARF](../dwarf-names.md)).
Stripped release binaries have neither (use [`refs`](refs.md),
[`where`](where.md) or [`find`](find.md) there).

## Usage

<!-- xref:usage sym -->
```text
xref sym <PATTERN>
```
<!-- /xref -->

## Arguments and options

<!-- xref:options sym -->
**Arguments**

| Option | Description | Default |
| --- | --- | --- |
| `<PATTERN>` | Substring of the raw (mangled) symbol name. |  |
<!-- /xref -->

## Examples

### Find a function by part of its name

The xref 0.4.0 release binary is not stripped, so its Rust symbols (mangled
`_RNv…` names) can be searched:

<!-- xref:run -->
```console
$ xref -b xref-0.4.0 sym field_by_keys
```

```text output
0x355940  _RNvNtCs1SrNGm53fEm_4xref12serde_fields13field_by_keys
1 symbols
```

```stderr
xref: load 4.0ms, total 4.1ms
```
<!-- /xref -->

Each line is the function start address and its raw linker name; the last line
counts the matches. Pass the address to [`c`](c.md), [`asm`](asm.md) or
[`card`](card.md).

### On a stripped binary

<!-- xref:run -->
```console
$ xref -b rg sym main
```

```text output
0 symbols
```

```stderr
xref: load 2.6ms, total 2.6ms
```
<!-- /xref -->

A stripped binary has no symbol table, so no function is found.

### Imports

The imports whose names match are listed after the symbols, each at its GOT
slot. Pass the name or the slot to [`callers`](callers.md), [`args`](args.md)
or [`path`](path.md):

<!-- xref:run -->
```console
$ xref -b callsite sym memcpy
```

```text output
0 symbols
0x3fc8  memcpy (import, GOT slot)
1 imports
```

```stderr
xref: load 72.8µs, total 90.4µs
```
<!-- /xref -->

## Limits

- Names are matched as raw bytes of the linker symbol (mangled for Rust and
  C++), not demangled.
- Only symbols that the image keeps are searched; stripped binaries return none.

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.12.0 (the remapped Linux x86-64 release build of 4094867, made with the flags of scripts/package-release.sh) on Linux x86-64, on `rg` = ripgrep 14.1.1 (official stripped release); `xref-0.4.0` = the xref 0.4.0 Linux release binary (not stripped); `callsite` = tests/fixtures/callsite.c built with `cc -O2 -g -U_FORTIFY_SOURCE -fno-builtin`. Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
