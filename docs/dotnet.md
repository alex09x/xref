# .NET assemblies

Available starting with v0.13.0. Earlier releases opened a .NET assembly as a
PE image and found no functions in it.

A .NET assembly (a PE32 or PE32+ image whose data directory 14 points at a CLI
header) keeps its code as IL with ECMA-335 metadata. xref reads the metadata and
the IL and never runs the assembly. Unity games built with the Mono backend ship
their code the same way (`*_Data/Managed/*.dll`).

## What is read

- The CLI header: the runtime version, the flags (`ILONLY`, `32BITREQUIRED`,
  `32BITPREFERRED`, `STRONGNAMESIGNED`), the entry point and the ReadyToRun
  header.
- The metadata root (`BSJB`) with the `#~` tables and the `#Strings`, `#US`,
  `#Blob` and `#GUID` heaps: types, methods, fields, properties, parameters,
  member and type references, generic parameters and instantiations, nested
  types, and the assembly and its references.
- Method bodies: tiny and fat headers, the locals signature and the exception
  clauses.
- A portable PDB (`Name.pdb` next to `Name.dll`, starting with `BSJB`): source
  documents, the line of each IL offset and local variable names. It is used only
  when its id matches the assembly's CodeView entry.

Each method body becomes a function at the address of its header (the image base
plus its RVA), named `Namespace.Type::Method`. A type reads as C# names it:
`int`, `string`, `List<int>`, `T[]`, `ref T`.

## Commands

| Command | On an assembly |
| --- | --- |
| `stats` | Format, runtime version, flags, assembly name and version, counts of types, methods, fields, member references and user strings, the referenced assemblies, the entry point, ReadyToRun and portable PDB status. |
| `sym PATTERN` | Each method whose `Type::Method` holds the pattern: address, name and C# declaration. |
| `func ADDR` | The method holding an address, its token, the IL offset and, with a PDB, the source line. |
| `classes [PATTERN]` | Each type with its kind (`class`, `static class`, `struct`, `interface`, `enum`, `delegate`), base type and token; `--fields`, `--methods` and `--properties` list its members with their types. |
| `refs TEXT` | The user strings (`#US`) holding the text, the `ldstr` instructions that load them, and the types, methods and fields whose names hold it. |
| `refs ADDR` | The instructions that use the method at an address, or the member a token names. |
| `callers SPEC` | The `call`, `callvirt`, `newobj`, `ldftn`, `ldvirtftn` and `jmp` instructions that use a method, given by address, token or name; a method of another assembly is found by its name (`System.Console::WriteLine`). |
| `calls ADDR` | The calls of a method in code order, with the address of each target the assembly defines. |
| `asm ADDR` | The IL of a method: its declaration, maximum stack and locals, each instruction with its operand resolved (a method, field, type, string, argument or local by name, a branch target), source lines from a PDB, and the try blocks with their handlers. |
| `c ADDR` | Pseudo-C#: the evaluation stack lifted into expressions and statements, locals typed from the locals signature, calls as `obj.Method(a)` or `Type.Method(a)`, property accessors and indexers as properties and `[]`, `try`, `catch`, `finally` and filter blocks around their code, and other control flow as labels and `goto`. |
| `resources` | The managed resources held in the file, with their sizes. |
| `data` | Reads the image's bytes at an address, as on any other image. |

The commands that read native code (`card`, `args`, `layout` and the rest) say
that the assembly holds IL.

On the fixture, `c` of `Describe` reads:

```text
static string Describe(int which, double size)
{
    Xref.Fixture.Shape shape;
    string V_1;
    if (which == 0) goto IL_0009;
    if (which == 1) goto IL_0012;
    goto IL_0026;
IL_0009:
    shape = new Circle(size);
    goto IL_0036;
...
    } finally {
        Shape.Count = (Shape.Count - 1);
    }
IL_0056:
    return V_1;
}
```

## ReadyToRun

A ReadyToRun image carries native code beside the IL. xref reads its `RTR`
header, the runtime functions and the method entry points, including the generic
instantiations compiled into it (shared ones use `__Canon`). `stats` counts
them and `sym` gives each method's native address.

For x86-64 code the image also reads as a native PE image: every runtime
function is a function, named after the method or instantiation it was compiled
from, and the native commands (`c`, `asm`, `calls`, `card` and the rest) read it
at its addresses, while an address inside an IL body still goes to the IL. Code
compiled for Linux or macOS is read with the System V calling convention; the
machine field of such an image is the x86-64 one keyed with the target OS. The
native code of an arm64 ReadyToRun image is named in `sym` and `func`, but not
decoded.

## Limits

- Control flow in pseudo-C# stays as labels and `goto`; `if`, loops and `switch`
  are not rebuilt from it.
- Mixed-mode (C++/CLI) assemblies are read for their IL only.
- Composite ReadyToRun images (several assemblies compiled into one file) and
  instantiations whose types come from another module name those types by module
  index.

## Fixture provenance

`tests/fixtures/dotnet/` holds `Shapes.dll` and its portable `Shapes.pdb`, built
from `Shapes.cs` by `build.sh` with the .NET 7 SDK, with source paths mapped to
`/src`. The tests read these files and never run them.
