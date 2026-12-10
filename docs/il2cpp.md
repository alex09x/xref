# Unity IL2CPP games

Available starting with v0.13.0.

A Unity game built with IL2CPP ships its C# compiled to native code in
`GameAssembly.dll` (Windows), `GameAssembly.dylib` (macOS) or `libil2cpp.so`
(Linux, Android), without symbols. The names of its types, methods and fields,
and its string literals, are in `global-metadata.dat`. When xref loads such a
binary it reads that file too and names the code from it. Neither file is run.

## Finding the metadata

xref looks for `global-metadata.dat` where Unity puts it, relative to the binary:

- `../Resources/Data/il2cpp_data/Metadata/` (a macOS app's
  `Contents/Frameworks/GameAssembly.dylib`);
- `<Game>_Data/il2cpp_data/Metadata/` and `Data/il2cpp_data/Metadata/` next to
  it (Windows and Linux);
- `../../assets/bin/Data/Managed/Metadata/` (an Android package's
  `lib/<abi>/libil2cpp.so`);
- the binary's own directory.

`XREF_IL2CPP_METADATA=/path/to/global-metadata.dat` names the file directly.
Metadata versions 24 (24.2 to 24.5, Unity 2019), 27, 29 and 31 are read.

## What it adds

- **Method names.** Each assembly's code-gen module in the binary (found by a
  pointer to the assembly's file name) lists the code of its methods by token.
  Each method's code is named `Namespace.Type::Method`.
- **Generic instances.** The metadata registration's generic method table and
  method specs, with the code registration's generic method pointers, name the
  code compiled for each instantiation: `UnityEngine.Events.UnityEvent<bool>::AddListener`.
- **Field layouts.** The metadata registration's field offsets give every
  instance field its offset, and the binary's type records give its type,
  whether it is static, and each type's parent. `classes --fields` lists them,
  and `c` names fields in a method of the type (`arg_0->toggle`), through
  inherited fields and fields that hold another class
  (`arg_0->toggle->m_IsOn`), the way it does for Free Pascal and Delphi classes.
- **String literals.** Code reads each literal through a data slot that holds
  an encoded literal index until the runtime fills it. `refs "text"` lists the
  slots whose literal holds the text and the code that loads them, and `c`
  prints such a load as the literal.

`stats` says where the metadata was found and how many methods, instances,
fields and literals it named or placed.

The names reach every command that names functions: `sym`, `func`, `calls`,
`callers`, `asm`, `c` and the rest. On x86-64 code, `c` reads a method with the
convention of its platform (System V for macOS, Linux and Android, Microsoft x64
for Windows); arm64 code is named for `sym`, `func`, `calls`, `callers` and
`asm`.

## Limits

- Code reaches metadata types, methods and fields through other slots the
  runtime fills (`TypeInfo`, `MethodInfo`); xref names only the literal ones.
- A field's type is named only when it is a class, struct, generic instance or
  primitive; nested generic arguments are not spelled out.
- Metadata versions before 24.2 and the 24.0 and 24.1 layouts are not read.
