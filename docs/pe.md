# PE32+ input support

Available starting with v0.10.0. Earlier releases read ELF and Mach-O only.

Supported inputs: PE32+ x86-64 executables and DLLs. A PE image for any other
machine is rejected. Input binaries are read and never executed.

Starting with v0.13.0, a 32-bit PE32 i386 image is read for navigation:
functions, symbols, imports, strings and references, but not pseudo-C. See
[32-bit x86 input](i386.md).

## Addresses and functions

The JSON/MCP identity uses `format: "pe"`, architecture `x86_64` (`i386` for a
32-bit image and `cil` for a .NET assembly, see [MCP](mcp.md)) and
`rva_basis: "pe_image_base"`. Addresses are virtual addresses at the preferred
`ImageBase`; no relocation is applied.

Function ranges come from the exception directory (`.pdata`): each
`RUNTIME_FUNCTION` entry gives a start and an end, and its typed range has
`range_origin: "pdata"`. A function whose unwind information is chained over
several entries shows up as several ranges.

Leaf functions have no `.pdata` entry. xref starts one at the entry point, at
each export, at each relocated pointer into code, and at each direct call target
inside code it has already bounded; the leaves found this way are read for
their own calls, up to eight rounds. Only code inside functions is decoded,
because some compilers (Delphi among them) keep data in `.text`. A leaf ends at
the next function start, at most 64 KiB later; its typed range has
`range_origin: "function_starts"`, and the warning
`function_ends_at_next_function_start` says so.

## Imports, pointers and names

The import directory names each IAT slot after its function, or
`library#ordinal` for an import by ordinal. A `call [rip+slot]` through the
IAT is shown as a call to that import; [`calls`](cli/calls.md) has an example on the
fixture.

Base relocations of type `DIR64` say which data words hold pointers. An image
linked at a fixed base keeps no relocations (Delphi links this way); its data is
then scanned for the starts of functions, as the data of a position-dependent
ELF is, and `stats` says so.

Exported functions become symbols; the `c` header calls their names a
`PE export`. An export directory at an unaligned address, as `lld-link` writes
it, is read too. Neither a PDB nor the COFF symbol table is read, so other
functions keep synthetic `fn_<address>` names.

## Calling convention

Starting with v0.12.0, code in a PE32+ image is read with the Microsoft x64
calling convention: the first four integer arguments in `rcx`, `rdx`, `r8` and
`r9`, the rest on the stack past the 32-byte shadow area the caller reserves,
and `rbx`, `rbp`, `rdi`, `rsi` and `r12` to `r15` kept across a call. `c`,
`args`, `callargs`, `card` and the layout commands name parameters and stack
arguments by it: `dispatch(int which, int value)` in the fixture reads
`arg_0 (rcx)` and `arg_1 (rdx)`, and its caller passes `rdx=0x29`. ELF and
Mach-O code keeps the System V convention; one convention holds for a run,
chosen by the image given with `-b`.

Floating-point arguments are read from `xmm0` up as they are used, not by
their position among the integer ones, and `xmm6` to `xmm15` count as changed
by a call although the convention preserves them. Calls, references,
pointers, strings, imports and the assembly do not depend on the convention.

## Delphi and C++Builder images

Starting with v0.13.0, an image with a `.didata` section is read as built by
Delphi or C++Builder for Win64:

- [`classes`](cli/classes.md) lists its classes from their VMTs, whose
  entries sit at negative offsets from the class pointer, with the fields and
  methods their RTTI names. When the image has no symbols, the methods named
  there become function names (`TClass.Method`), and [`stats`](cli/stats.md)
  counts them.
- `c` reads a `UnicodeString` or `AnsiString` constant (a 12-byte header with
  a reference count of -1 and a 32-bit length before the text) as a literal,
  `u"limit"`, and [`refs`](cli/refs.md) finds such text in UTF-16.
- A prologue that allocates the frame before it sets the frame pointer
  (`push rbp; push rdi; sub rsp, 0x898; mov rbp, rsp`) has its `[rbp+N]`
  locals read as the `rsp`-based slots they are, so `c` names them as it names
  any other local.
- [`resources`](cli/resources.md) lists the resource directory, and names the
  form class of each `TPF0` form.

Starting with v0.13.1:

- The helpers of the System unit, which have neither a symbol nor a VMT
  entry, are named by what their code does, a shape that does not depend on
  the compiler version. `TObject.InheritsFrom` walks the parent chain
  (`[vmt-0x78]`) comparing with the class reference (its RTTI name is used
  when the image has one). `@IsClass` loads an object's VMT and calls the
  walk, and `@AsClass` calls `@IsClass` and, when it fails, the error
  procedure with `reInvalidCast` (10); a short function that only calls the
  walk is `@IsClass` when it is the one `@AsClass` calls. `@GetMem` and
  `@FreeMem` call the memory manager through two neighbouring slots of one
  record and raise `reOutOfMemory` (1) and `reInvalidPtr` (2), which tells
  them from `GetMemory`, `FreeMemory` and `@AllocMem`. `@UStrClr` clears a
  string variable and decrements the reference count at `[p-8]` before it
  calls `@FreeMem`; `@LStrClr` has the same code, so two such functions are
  both named `@StrClr`. `@UStrArrayClr` does so in a loop; `@UStrLAsg` and
  `@UStrAsg` take a reference to the source and drop the old value.
  `@DynArrayClear` decrements the count at `[p-0x10]`, `@IntfClear` clears
  the variable and calls `Release`, `@AfterConstruction` calls the VMT entry
  at `-0x50`, and `@ClassCreate` calls `NewInstance` (`-0x30`) and nothing
  else. A name is given only when exactly one function of the image has that
  shape. These names are inferred, not read from the image: they
  read `System.@AsClass` in `c`, the `@` marks them, the header of such a
  function says "Delphi System helper, inferred from its code", and
  [`stats`](cli/stats.md) counts them.
- The result of `@AsClass(obj, TClass)`, the code of `obj as TClass`, is an
  object of the class whose VMT the call passes, so `c` names its fields, as
  it does for Free Pascal's `fpc_do_as`. The class usually comes as a load
  of the VMT's self pointer, `*(u64 *)(VMT - 0xc8)`, which is read the same
  way.
- `c` reads an `f64` or `f32` loaded from a constant as its value (`30.0`).
  A constant is in a read-only section, or in `.text`, where Delphi keeps
  them, at an address no function covers. This holds in every x86-64 image;
  an integer load stays a load.
- `classes` counts the virtual methods of a class, the slots from VMT offset
  0 up to the first one that holds no code address or to the next class's
  VMT, and lists them with `--methods`. The published properties come from
  the class's type information, and `--properties` lists them.

Starting with v0.13.3:

- The error procedure is named too. `@AsClass` raises `reInvalidCast` through
  `System.ErrorAt(code, ReturnAddress)`. `@FreeMem` raises `reInvalidPtr`
  through the same routine, or through `System.Error(code)`, which calls it;
  each is named when the two helpers agree on it.
- A virtual slot that a run-time library class brings takes the name its
  declaration gives, in the class and in every override:
  `TThread.DoTerminate`, `TThread.TerminatedSet` and `TThread.Execute`
  (so a worker thread's override reads `TWorker.Execute`),
  `TEnumerator<T>.DoGetCurrent` and `DoMoveNext`, and
  `TEnumerable<T>.DoGetEnumerator` and `ToArray`. The names are given only
  when the class's own VMT holds the abstract error stub in exactly the
  slots the declaration makes abstract (`Execute`; both methods of
  `TEnumerator<T>`; `DoGetEnumerator`), so another version's layout keeps
  the slot numbers. The stub is then named `System.@AbstractError`. A method
  of the program itself that no RTTI names stays `fn_<address>`.
- `c` reads `pxor x, [mask]` with a sign mask, the integer form Delphi
  negates a double with, as `-x`, and finds the mask in the code after the
  function, where Delphi keeps it.

## Fixture provenance

`tests/fixtures/pe/` holds `app.exe` and `lib.dll`, built from `app.c` and
`lib.c` by `build.sh` with clang 18 and `lld-link`, without a Windows SDK or C
runtime. The program has a function with an unwind entry that calls a table of
leaf functions and an import from the DLL, plus an export and strings reached
through relocated pointers. The tests read these files and never run them.
