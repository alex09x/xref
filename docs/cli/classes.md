# xref classes

List the classes of a Free Pascal binary: every VMT whose class RTTI names
the same class, with its instance size, parent, unit, fields, published
properties and virtual methods.

A class's VMT holds its instance size, the parent's VMT, a pointer to the
class name, the field table and the class RTTI, then the virtual methods
from `+0x60`. The field table names the published fields, and, in a class
built by Free Pascal 3.3 with extended RTTI, every field with its offset and
type. The RTTI lists the published properties; a property read or written
through a field gives that field a name too. The layouts of Free Pascal 3.2
and 3.3 are both read.

Starting with v0.13.0, the classes of a Delphi or C++Builder Win64 image are
read too. Its VMT keeps the same entries at negative offsets from the class
pointer (the self pointer at `-0xc8`, the class name at `-0x88`, the instance
size at `-0x80`, the parent at `-0x78`), the field table names every field
the extended RTTI covers, and the method table names the published and the
extended-RTTI methods. Starting with v0.13.1, a Delphi class also lists its
virtual methods, the slots from VMT offset 0 (`+0x0`) up to the first slot
that holds no code address or to the next class's VMT, and its published
properties, which its type information (`tkClass`) lists after the unit
name; a property read or written through a field names that field. The
`@AsClass` helper, named from its code (see
[Delphi and C++Builder images](../pe.md#delphi-and-cbuilder-images)), types
its result by the class it casts to, as `fpc_do_as` does. Other binaries have no classes to list. Starting with v0.13.0, on a .NET assembly `classes` lists its types from the metadata; see [.NET assemblies](../dotnet.md). On a Unity IL2CPP game it lists the types of `global-metadata.dat` with their field offsets; see [Unity IL2CPP games](../il2cpp.md).

Starting with v0.14.5, the records of a Free Pascal 3.3 binary whose extended
RTTI names their fields are listed after the classes, each with its size, its
fields when asked, and the global variables of that type. A global's type is not
in the RTTI: xref finds the globals through the calls that pass a writable
address together with the RTTI of a record, which is how a unit initializes and
finalizes a record with strings or arrays in it. [`c`](c.md) then reads the
fields of such a global by name (`TConfig_202530.Server.Port`, called after its
type and address unless the debug information names it).

Starting with v0.14.6, an instance of a generic class (`TList<System.LongInt>`) is a
class like any other, each published field has the class its class table gives it,
and a class with extended RTTI lists such a field once.

The same classes name things in other commands. In [`c`](c.md), a method
named `TClass.Method` (from DWARF, see [Names from DWARF](../dwarf-names.md))
reads `arg_0` as the object, and the header says so. A field the RTTI names
reads `arg_0->Name`. When the field's type is a class, the fields of the
object it holds are named the same way (`arg_0->Market->Price`). A field
that holds a record reads through it by the names the record's extended RTTI
gives (`arg_0->Content.Price`, nested records too), and `f_<offset>` where the
record names no field; `--fields` gives such a field's record type and size.
A typed-pointer field (`Order: ^TOrder`) reads the record it points to
(`arg_0->Order->Price`). The address of a field, in its own parentheses, as
an argument (a `var` parameter) or as an assigned value, reads
`&arg_0->Content`, and a temporary holding the address of a record reads that
record's fields (`ptr_1->Found`). The result of `x as TClass` (`fpc_do_as`) is
an object of that class, in any function. A temporary takes the value of the
assignment that reaches each line: the last one in the same or an enclosing
block, not one a loop around the line overwrites, so a register reused for
several values reads each by its own type; where the reaching value depends
on a path (a flag set in one branch and tested later), it stays unnamed. A VMT
address reads as its class. A call through a VMT slot, in `c`,
[`calls`](calls.md) and [`asm`](asm.md), says which methods that slot holds
in the classes that have it. Starting with v0.14.5, `c` names only the method of
the object's own class when that class is known, and the classes inheriting from
it that override the method. Starting with v0.14.6, an object that a constructor
makes (`TCircle.Create`, `fn_412aa0(TCircle, 1)` in a listing without names) is of
the class the constructor is given, so its fields read by name and a virtual call on
it has one target. Starting with v0.14.9, a call that does not pass the object that has
the table is not virtual and gets no such note: a program can call the functions of a
library out of a record of pointers. When the code around the call does not show the
object, the note says `if virtual, slot 13`. A field is named only by an access of its size: a store of eight
bytes over three small fields reads `*(u64 *)(&ptr_1->Side) = 0`.

A binary with neither `.symtab` nor DWARF names still gets some from the
RTTI: a published method is `TClass.Method`, and a virtual method a class
brings or overrides is `TClass.Destroy` (the slots every class has from
`TObject`) or `TClass.virtual13` past them. An address in the slots of
unrelated classes, such as the stub of an abstract method, gets no name from
them. A Delphi image without symbols names its functions from the method
tables of its classes (`TClass.Method`). [`stats`](stats.md) says how many
names came from the RTTI. An address that holds a type's RTTI, of a kind code
passes to the runtime (a string, record, dynamic array, class or interface),
reads `TypeInfo(TBytes)` in `c`. The resources (`fpc.resources`, or a PE
image's resource directory) are listed by [`resources`](resources.md).

## Usage

<!-- xref:usage classes -->
```text
xref classes [OPTIONS] [PATTERN]
```
<!-- /xref -->

## Arguments and options

<!-- xref:options classes -->
**Arguments**

| Option | Description | Default |
| --- | --- | --- |
| `[PATTERN]` | Substring of the class name; all classes when omitted. |  |

**Options**

| Option | Description | Default |
| --- | --- | --- |
| `--exact` | Take the pattern as the whole name: `TItem` lists `TItem` alone. A .NET type answers to its full name and to its name without the namespace. |  |
| `--arch <ARCH>` | The slice of a universal Mach-O to read: `x86_64`, `arm64` or `arm64e`. By default the host's architecture, else the only readable slice. On a thin input it must name its architecture. Environment: `XREF_ARCH`. |  |
| `--properties` | List each class's published properties and the fields they read and write. |  |
| `--methods` | List each class's virtual methods by VMT slot. |  |
| `--fields` | List the fields its RTTI names: published fields, and every field with extended RTTI; of a .NET type each field, with the value of a constant. |  |
<!-- /xref -->

## Examples

### Classes and their published properties

<!-- xref:run -->
```console
$ xref -b shapes.x86_64.elf classes Shape --properties
```

```text output
0x426560  TShape  size 0x18  parent TObject  unit shapes  2 properties  14 virtual methods
  Scale  read field 0x8  write field 0x8
  Limit  read field 0x10  write field 0x10
1 class
```

```stderr
xref: load 669.4µs, total 844.9µs
```
<!-- /xref -->

`TShape` publishes `Scale` and `Limit`, both read and written through fields:
`FScale` at `+0x8` and `FLimit` at `+0x10`.

### Fields in pseudo-C

`TShape.Signed` returns `-Value * FScale` when `Value > FLimit`, else
`Abs(Value) * FScale`:

<!-- xref:run -->
```console
$ xref -b shapes.x86_64.elf c 0x4010a0
```

```c output
/*
 * TShape.Signed — 0x4010a0..0x4010df (63 bytes, 1 direct caller; DWARF debug info)
 *   self: arg_0, a TShape; fields named by its RTTI
 *   source: shapes.pas:40:1
 *   params:
 *     arg_0 (rdi): const void * — reads +0x8 (8B), +0x10 (4B)
 *     arg_f0 (xmm0): f64 — scalar SSE argument read before written
 *   return: f64 in xmm0 (scalar SSE result on every return path; rax unread)
 */
f64 TShape.Signed(const void *arg_0, f64 arg_f0) {
  f64 zmm1;

  f64 fp_4010a3 = (f64)(i32)(arg_0->Limit);
  if (arg_f0 > fp_4010a3) {
    f64 fp_4010b0 = -0.0;
    zmm1 = ((-arg_f0) * arg_0->Scale);
    f64 fp_4010da = zmm1;
    return fp_4010da;
  }
  zmm1 = (fabs(arg_f0) * arg_0->Scale);
  f64 fp_4010da = zmm1;
  return fp_4010da;
}
```

```stderr
xref: load 516.2µs, total 1.7ms
```
<!-- /xref -->

The object is `arg_0`, and its fields read as the properties that use them.

### A record and the global of its type

`records.x86_64.elf` holds the RTTI Free Pascal 3.3 writes for two records and
one global `TConfig`. `--exact` keeps other names that contain `TConfig` out:

<!-- xref:run -->
```console
$ xref -b records.x86_64.elf classes TConfig --exact --fields
```

```text output
0x2002a0  TConfig  record  size 0x20  3 fields  global at 0x202530
  +0x0  Enabled  Boolean
  +0x8  Server  TServer (record, 0x10 bytes, 2 named)
  +0x18  Limit  LongInt
0 classes, 1 record
```

```stderr
xref: load 291.0µs, total 416.3µs
```
<!-- /xref -->

### The fields of a global record in pseudo-C

A function that reads the global names its fields:

<!-- xref:run -->
```console
$ xref -b records.x86_64.elf c 0x2014d0
```

```c output
/*
 * check — 0x2014d0..0x2014f5 (37 bytes, 1 direct caller; ELF symbol)
 *   return: void (rax proven unread at 1 direct call site)
 */
void check(void) {
  if (TConfig_202530.Enabled != 0) {
    TConfig_202530.Limit = TConfig_202530.Server.Port;
    connect(&TConfig_202530.Server);
  }
  return; /* callers ignore rax */
}
```

```stderr
xref: load 265.0µs, total 772.4µs
```
<!-- /xref -->

When nothing passes the global to the runtime, `c --type 0x202530=TConfig` says
what stands at the address.

### Virtual methods by slot

<!-- xref:run -->
```console
$ xref -b shapes.x86_64.elf classes TCircle --methods
```

```text output
0x426648  TCircle  size 0x20  parent TShape  unit shapes  1 property  14 virtual methods
  slot 0 +0x60  0x412bd0  (Destroy)
  slot 1 +0x68  0x412d70  (NewInstance)
  slot 2 +0x70  0x412e30  (FreeInstance)
  slot 3 +0x78  0x413070  (SafeCallException)
  slot 4 +0x80  0x418190  (DefaultHandler)
  slot 5 +0x88  0x418190  (AfterConstruction)
  slot 6 +0x90  0x418190  (BeforeDestruction)
  slot 7 +0x98  0x418190  (DefaultHandlerStr)
  slot 8 +0xa0  0x413120  (Dispatch)
  slot 9 +0xa8  0x413230  (DispatchStr)
  slot 10 +0xb0  0x413b50  (Equals)
  slot 11 +0xb8  0x413b60  (GetHashCode)
  slot 12 +0xc0  0x413b70  (ToString)
  slot 13 +0xc8  0x4010e0 TCircle.Area
1 class
```

```stderr
xref: load 560.3µs, total 728.1µs
```
<!-- /xref -->

Slots 0 to 12 are the virtual methods every class has from `TObject`; slot
13 is `Area`, which `TCircle` overrides.

### A virtual call

`Total` sums `Shapes[I].Area` over an array of `TShape`:

<!-- xref:run -->
```console
$ xref -b shapes.x86_64.elf calls 0x401120
```

```text output
function 0x401120..0x401198 Total
0x40116d  call indirect: call qword ptr [rax+0xc8] -> virtual slot 13 (+0xc8): TShape.Area, TCircle.Area, 0x413ee0
1 calls
```

```stderr
xref: load 560.5µs, total 1.2ms
```
<!-- /xref -->

The object's class is not known at the call, so every method in slot 13 is
a candidate, the runtime's own included.

## Limits

- Classes are found in data by the shape of a VMT and checked against the
  class RTTI: a class without RTTI is not listed.
- Without extended RTTI, only the published fields and the fields published
  properties read or write through a field are named; the others keep their
  offsets. A field of an object whose class is not known (a parameter other
  than `arg_0`, a temporary assigned objects of several classes) keeps its
  offset too.
- A method's object is read from its name, so a method without a name from
  DWARF or `.symtab` gets no field names. A class method (`class function`)
  gets its class in `arg_0`, not an object, and its name does not say so: its
  reads of `arg_0` may be named as fields.
- Records come from Free Pascal's extended RTTI only: Free Pascal 3.2 writes none,
  and the records of a Delphi image are not listed.
- Delphi binaries are read only as Win64 images with a `.didata` section.
  The `TObject` methods a Delphi VMT keeps at negative offsets are not listed
  as slots.

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.14.10 (the remapped Linux x86-64 release build of b867e118, made with the flags of scripts/package-release.sh) on Linux x86-64, on `shapes.x86_64.elf` = tests/fixtures/pascal/shapes.x86_64.elf, `shapes.pas` built with Free Pascal 3.2.2 and copied without `.symtab`; `records.x86_64.elf` = tests/fixtures/pascal/records.x86_64.elf, `records.s` assembled with clang and linked with lld. Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
