# xref callers

Direct calls and jumps to an address, and code taking its address or loading a slot holding it.

Inspects incoming call sites, outgoing direct/PLT calls, and register/stack argument values reaching every call to a target function.

Starting with v0.14.6, `callers` of a .NET method also lists the calls of the interface method it implements and of the base method it overrides; see [.NET assemblies](../dotnet.md#calls-through-an-interface-or-a-base-class).

## Usage

<!-- xref:usage callers -->
```text
xref callers [OPTIONS] <ADDR>
```
<!-- /xref -->

## Arguments and options

<!-- xref:options callers -->
**Arguments**

| Option | Description | Default |
| --- | --- | --- |
| `<ADDR>` | Address or function name whose callers and references to list, or an import by its name (`memcpy`), GOT slot or PLT stub: the calls through its stubs and its slot. |  |

**Options**

| Option | Description | Default |
| --- | --- | --- |
| `--with-observed <WITH_OBSERVED>` | Explicit observed-edge store tied to this binary; sample counts are not call counts. |  |
| `--arch <ARCH>` | The slice of a universal Mach-O to read: `x86_64`, `arm64` or `arm64e`. By default the host's architecture, else the only readable slice. On a thin input it must name its architecture. Environment: `XREF_ARCH`. |  |
<!-- /xref -->

## Examples

All examples were recorded on public binaries; see [Provenance](#provenance).

### Callers 0xc7d60

All 6 call sites invoking 0xc7d60 across the stripped binary.

<!-- xref:run max=40 -->
```console
$ xref -b xref.stripped callers 0xc7d60
```

```text output
branches
0xb3955  in 0xb38a0  call 0xc7d60
0xba676  in 0xb43a0  call 0xc7d60
0xbae1a  in 0xb43a0  call 0xc7d60
0xc8157  in 0xc7fc0  call 0xc7d60
0xc9928  in 0xc7fc0  call 0xc7d60
0xd58e2  in 0xd57c0  call 0xc7d60
6 hits
address taken
0 hits
```

```stderr
xref: load 683.2µs, total 2.3ms
```
<!-- /xref -->

### Callers

<!-- xref:run max=40 -->
```console
$ xref -b xref.stripped callers 0x9a8a0
```

```text output
branches
0xb9b64  in 0xb43a0  call 0x9a8a0
1 hits
address taken
0 hits
```

```stderr
xref: load 590.1µs, total 2.5ms
```
<!-- /xref -->

### Callers

<!-- xref:run max=40 -->
```console
$ xref -b xref.stripped callers 0xfbff0
```

```text output
branches
0xb6ef4  in 0xb43a0  call 0xfbff0
0xb6f8e  in 0xb43a0  call 0xfbff0
2 hits
address taken
0 hits
```

```stderr
xref: load 651.4µs, total 2.4ms
```
<!-- /xref -->

### Callers

<!-- xref:run max=40 -->
```console
$ xref -b xref.stripped callers 0xa2270
```

```text output
branches
0x909e6  in 0x8ff70  call 0xa2270
0xbf061  in 0xbeed0  call 0xa2270
0xc063a  in 0xbff20  call 0xa2270
0xc0723  in 0xbff20  call 0xa2270
0xe84f2  in 0xd7740  call 0xa2270
0xe85b1  in 0xd7740  call 0xa2270
0xe91c6  in 0xd7740  call 0xa2270
0xecca0  in 0xd7740  call 0xa2270
8 hits
address taken
0 hits
```

```stderr
xref: load 668.8µs, total 2.5ms
```
<!-- /xref -->

### Callers in an aarch64 build

`same_caller_a` of the fixture `tests/fixtures/arm64/same.rs`, built for aarch64 Linux: one `bl`, and the slot of a function table that holds its address, with the code that loads that slot.

<!-- xref:run max=40 -->
```console
$ xref -b same.aarch64.elf callers 0x10a18
```

```text output
branches
0x108e8  in 0x108b8 same::same_all  bl 0x10a18
1 hits
slot 0x21900 -> 0x10a18
address taken
0x10a8c  in 0x10a7c same_dispatch  adr x8, 0x21900
1 hits
```

```stderr
xref: load 115.2µs, total 650.8µs
```
<!-- /xref -->

### The calls of an import

`callers` also takes a function name, and an import's name (`memcpy`): it then
lists the branches to the import's PLT stubs and the calls through its GOT
slot, which Rust and `-fno-plt` code make instead of calling the PLT. The
address of the GOT slot or of a PLT stub names the import too.

<!-- xref:run max=12 -->
```console
$ xref -b callsite callers memcpy
```

```text output
import memcpy: PLT 0x10e0; GOT slot 0x3fc8
branches
0x12ef  in 0x12a0 pump  call 0x10e0
0x1304  in 0x12a0 pump  call 0x10e0
2 hits
through the GOT slot
0 hits
```

```stderr
xref: load 79.7µs, total 942.4µs
```
<!-- /xref -->

### A .NET method called through its interface

`Net.Send` in `Members.dll` (`tests/fixtures/dotnet/Members.cs`) implements
`ISink.Send`, and the program calls it only through the interface:

<!-- xref:run max=20 -->
```console
$ xref -b Members.dll callers Net::Send
```

```text output
0 callers
through Xref.Members.ISink::Send, which Xref.Members.Net::Send implements (a call may reach another implementation):
0x4020c7  in 0x4020c0 Xref.Members.Program::Run  callvirt Xref.Members.ISink::Send
0x4020d2  in 0x4020c0 Xref.Members.Program::Run  callvirt Xref.Members.ISink::Send
2 callers
```

```stderr
xref: load 409.6µs, total 811.7µs
```
<!-- /xref -->

## Reading the output

- `branches`: direct `call`/`jmp` instructions to the address (`bl`/`b` on arm64), each with the containing function.
- `address taken`: code that loads the address itself (`lea`; `adr`, or `adrp` with the `add` that completes it, on arm64), for example to pass a callback.
- `pointer slots`: data slots holding the address (vtables, function tables) and the code that loads those slots.
- Each section ends with its hit count.

## Limits

- Starting with v0.14.5, code linked at a fixed address that passes a function as an immediate (`mov rdi, 0x401000`) is listed under `address taken`, and the thunks through which a Free Pascal interface calls a method (`sub rdi, 0x38; jmp TEvent.WaitFor`) are functions of their own, named `thunk_38_TEvent.WaitFor`: `callers` of the method lists them, and `refs` of a thunk finds the interface table that holds it.
- A call through a pointer computed at run time is found only when the pointer comes from a slot or `lea` xref can see; dynamically built pointers are not.
- For callers across builds use [`match`](match.md); for whole chains use [`path`](path.md) and [`tree`](tree.md).

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.14.13 (the remapped Linux x86-64 release build of 632445d1, made with the flags of scripts/package-release.sh) on Linux x86-64, on `xref.stripped` = a stripped xref build (the binary of the home-page examples); `same.aarch64.elf` = tests/fixtures/arm64/same.aarch64.elf, `same.rs` built for aarch64 Linux; `callsite` = tests/fixtures/callsite.c built with `cc -O2 -g -U_FORTIFY_SOURCE -fno-builtin`; `Members.dll` = tests/fixtures/dotnet/Members.dll, `Members.cs` built with the csc of Mono 6.12. Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
