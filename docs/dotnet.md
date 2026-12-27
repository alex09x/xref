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
| `func ADDR` | The method holding an address, its token, the IL offset and, with a PDB, the source line. Starting with v0.14.6, all the methods that share one body, here and in `c`, `asm`, `callers` and `dump`. |
| `classes [PATTERN]` | Each type with its kind (`class`, `static class`, `struct`, `interface`, `enum`, `delegate`), base type and token; `--fields`, `--methods` and `--properties` list its members with their types. Starting with v0.14.5, `--fields` prints the value of an enum member or a `const` field (`static Kind Trade = 12`), and `--exact` takes the pattern as the whole name, with or without the namespace. Starting with v0.14.6, the interfaces follow the base type (`Net  class : object, ISink`). |
| `refs TEXT` | The user strings (`#US`) holding the text, the `ldstr` instructions that load them, and the types, methods and fields whose names hold it. |
| `refs ADDR` | The instructions that use the method at an address, or the member a token names. |
| `callers SPEC` | The `call`, `callvirt`, `newobj`, `ldftn`, `ldvirtftn` and `jmp` instructions that use a method, given by address, token or name; a method of another assembly is found by its name (`System.Console::WriteLine`). Starting with v0.14.5, a method of a generic class is also found where the code calls it through an instance (`Box<int>::Restart`); `calls` and `refs` follow such a call or field access too. Starting with v0.14.6, the calls of the interface method it implements and of the base method it overrides follow under a line of their own; see [Calls through an interface or a base class](#calls-through-an-interface-or-a-base-class). |
| `calls ADDR` | The calls of a method in code order, with the address of each target the assembly defines. |
| `asm ADDR` | The IL of a method: its declaration, maximum stack and locals, each instruction with its operand resolved (a method, field, type, string, argument or local by name, a branch target), source lines from a PDB, and the try blocks with their handlers. |
| `c ADDR` | Pseudo-C#: the evaluation stack lifted into expressions and statements, locals typed from the locals signature, calls as `obj.Method(a)` or `Type.Method(a)`, property accessors and indexers as properties and `[]`, `try`, `catch`, `finally` and filter blocks around their code. Starting with v0.13.1 the code is structured: `if`/`else`, `while`, `do`/`while`, `for`, `foreach` over an array or an enumerator, `switch` for the IL `switch`, and `goto` only for what does not structure. Starting with v0.13.3, `c ADDR...` reads an obfuscated assembly's strings once for all the methods it is given, and `c --out DIR ADDR...` writes each method to `DIR/<start>.cs` in parallel. |
| `dump --out DIR` | Starting with v0.13.3, every method body as pseudo-C# to `DIR/<start>.cs`, in parallel, with a line per file: a sweep of the whole assembly in one command. Starting with v0.14.5, `--src TEXT` keeps the methods whose name (`Type::Method`) or source file, from a PDB, holds the text. |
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
    if (which != 0) {
        if (which != 1) {
            throw new ArgumentOutOfRangeException("which", "unknown shape");
        }
        shape = new Rect(size, (size * 2.0));
    } else {
        shape = new Circle(size);
    }
    try {
        try {
            return shape.ToString();
        } catch (System.FormatException ex) {
            return "format error";
        }
    } finally {
        Shape.Count = (Shape.Count - 1);
    }
}
```

Starting with v0.13.1 the IL is split into basic blocks at branch targets and
after every branch, `switch`, `leave`, `throw` and `ret`, and the blocks are
structured by the same code that structures the x86 and arm64 pseudo-C. A try
block and its handlers stay one statement, printed as before, and the code
inside each of them is structured on its own. Then the C# shapes are read back:

- a `while` whose index is set right before it and stepped at its end prints as
  `for (i = 0; i < n; i++)`;
- an index walking an array from 0 to its `Length`, read into a variable first
  thing in the loop, prints as `foreach (x in array)`;
- an enumerator taken with `GetEnumerator`, walked with `MoveNext` and
  `Current` in a try block whose `finally` only disposes it, prints as
  `foreach (x in source)`;
- `switch` prints its cases, with the case after the table as `default:`.

Starting with v0.14.5, a listing keeps the order the IL computes in. A value
loaded on the stack before a statement that changes what it was read from goes
into a temporary above that statement, so `bytes[count++] = value` and
`old = buffer; buffer = null; return old;` read as they run:

```text
byte[] Take()
{
    var t1 = this.buffer;
    this.buffer = null;
    return t1;
}
```

To keep temporaries rare, xref reads what the statement does: the fields a
called method of the assembly stores, the arrays it writes, and whether it may
reach unknown code (a virtual call, a delegate). A new object that no other code
knows yet does not count. The end of a `try` block is where its branches
join, so an `if`/`else` that ends the block keeps its `else`.

Starting with v0.14.6, a jump out of a `try`, `lock` or `foreach` goes where the
IL goes. A `return value;` in one is a store and a `leave` in IL, and prints as
the `return` it was. A `leave` to a place that no other branch reaches starts a
block there, so the loop or the statements behind a `foreach` are in the listing.
A retry loop around a `try` prints as `while (1)`, and a jump to the next round
as `continue;`:

```text
static bool Retry(int n)
{
    bool V_0;
    while (1) {
        try {
            if (n == 0) {
                return false;
            }
            Console.WriteLine((100 / (n - 3)));
            return true;
        } catch (System.DivideByZeroException ex) {
            n = (n - 1);
        }
    }
}
```

Starting with v0.14.8, a `call` that skips the method of its own type prints as
`base.Price(item)`, and a parameter with the name of a keyword as `@base`. A
`continue` in nested `try` blocks is `continue;`, a `switch` without a `default`
prints an empty one instead of a jump, and `(a ?? (a = b)).Add(x)` has its brackets. A
static field counts as a constant only when its static constructor sets it on
every way. In an obfuscated assembly a test of such a constant is left out with the
arm that never runs.

What is left as a `goto` has its label in the listing. xref checks that at the
end: a `goto` without one would say `is not in this listing`, and `dump` would
count such methods. IL that nothing reaches, which obfuscators put in front of a
method, adds nothing to the listing.

In the code of a generic method or type, the generic parameters have their names
(`new ExpressionFieldDefinition<TDocument>(field)`, v0.14.6), and a type nested in
a generic one keeps its own (`List<string>.Enumerator`).

A value still on the evaluation stack where two paths join (a `?:`, a `??`)
gets one temporary, `tN`, that each incoming path assigns; when that temporary is
used once right after an `if`/`else` that sets it, it prints as `(c ? a : b)`,
and a value replaced when it is null as `(a ?? b)` (v0.14.5).
The cached delegate the compiler makes for a lambda prints as
`cache ?? (cache = new Func<int, int>(...))`:

```text
static int Doubled(System.Collections.Generic.List<int> items)
{
    return Enumerable.Sum(Enumerable.Select<int, int>(items, <>c.<>9__11_0 ?? (<>c.<>9__11_0 = new Func<int, int>(<>c.<>9, &Xref.Fixture.Program.<>c::<Doubled>b__11_0))));
}
```

Starting with v0.13.3, constants read as their type. IL has no `bool` or enum
constants: `true` is `ldc.i4.1` and `ConsoleColor.Green` is `ldc.i4.s 10`. A
constant passed to a parameter, stored to a field or local, or returned, reads
as `true` or `false` when that type is `bool`, and as the enum member with that
value when it is an enum: one the assembly defines, read from its literal
fields, or a common one of the base class library (`ConsoleColor`,
`StringComparison`, `DayOfWeek`, `FileMode` and others). Starting with v0.14.5, a
constant compared with a value of an enum type, or combined with one by `&`,
`|` or `^`, reads as the member too (`if (kind == Kind.Depth)`), and so do the
cases of a `switch` on such a value. A value no member has
reads as a cast, `(Command)5`, and the bits of a flags enum are joined with
`|`. A parameter of a generic instance takes its type argument, so
`dictionary.Add(11, handler)` on a `Dictionary<Command, ...>` reads as
`dictionary.Add(Command.Start, handler)`. A static property of another assembly's type reads as one too, so
`Console.set_ForegroundColor(10)` prints as
`Console.ForegroundColor = ConsoleColor.Green;`.

Starting with v0.13.3 an iterator reads as `yield return`. The C# compiler turns
a method with `yield return` into a nested class `<Name>d__N` whose `MoveNext`
dispatches on `<>1__state`. `c` of that `MoveNext` drops the dispatch, prints
each `<>2__current = x; <>1__state = k; return true;` as `yield return x;`
followed by the code that state resumes at, and prints `return false` as
`yield break;` (the last one, at the end of the body, is left out).
`<>4__this` reads as `this`, a parameter's copy as the parameter and a hoisted
local `<i>5__2` as `i`. An iterator whose state machine has another shape, such
as the try/fault and the state -3 a `foreach` or `using` inside it adds, prints
as before.

An async method reads as `await` (#415). The C# compiler turns it into a nested
struct (a class in Debug builds) `<Name>d__N` with a `<>t__builder` field, and
the method itself only starts it. `c` of the method that starts it says which
`MoveNext` holds the body, in a header line such as
`async: the body is in Xref.Async.Worker.<Sequence>d__6::MoveNext at 0x402850`.
`c` of that `MoveNext` drops the copy of `<>1__state`, every branch on it and
every store to `<>1__state`; prints each awaiter round-trip
(`a = x.GetAwaiter()`, the `IsCompleted` test, the suspension through
`AwaitUnsafeOnCompleted`, the resume from `<>u__k` and `a.GetResult()`) as
`await x`; drops the outer `catch (Exception)` that hands the exception to
`SetException`, and prints `SetResult(v)` as `return v;`. Try/catch and
try/finally blocks of the source stay. `ConfigureAwait(false)` and a `ValueTask`
kept in a local before `GetAwaiter` read as `await x.ConfigureAwait(false)` and
`await x`; `Task`, `Task<T>`, `ValueTask<T>` and `async void` builders all read
the same way. Fields read as in an iterator. Starting with v0.14.6 the state
machines of async lambdas (`<<Run>b__0>d`) and async local functions
(`<<Run>g__Inner|0>d`) read back too. A state machine of another shape prints as
before with a header line `async: the state machine of NAME, not read back`.
Starting with v0.14.8, `while` loops around a `try` with an await in it, loops at the
start of a `try`, and a `try` with two awaits read back as they were written.

## Calls through an interface or a base class

A call names the interface method or the base method, not the one that runs.
Starting with v0.14.6, `callers` of a method lists those calls as well, under a
line that says which method they name:

```text
$ xref -b Members.dll callers Net::Send
0 callers
through Xref.Members.ISink::Send, which Xref.Members.Net::Send implements (a call may reach another implementation):
0x4020c7  in 0x4020c0 Xref.Members.Program::Run  callvirt Xref.Members.ISink::Send
0x4020d2  in 0x4020c0 Xref.Members.Program::Run  callvirt Xref.Members.ISink::Send
2 callers
```

The connection comes from the `InterfaceImpl` and `MethodImpl` tables and the base
types: an explicit implementation, a method with the name and parameters of the
interface method, also one inherited from a base class, and an `override`. It works
for interfaces and base types of other assemblies, such as
`System.IDisposable::Dispose`, when the assembly calls them. When a name stands for
more than 16 methods, the slots are left out.

The block also has the calls through proxy stubs that reach the interface or base
method, since a delegate made from a virtual method calls the object's own. A call
in generic code counts for a closed type when its type parameters can stand for the
arguments: `IStore<T>::Put` in `Fill<T>` may reach the `Put` of a class that
implements `IStore<int>`, while `IStore<string>::Put` does not. An `override` also
gets the interfaces that its base types implement with the overridden method, up to
a `new virtual` method, which starts a slot of its own. An override of `ToString`,
`Equals`, `GetHashCode` or `Finalize` is connected with `object` even when its base
type, such as `System.ValueType`, is in another assembly. When a method implements
an interface of another assembly that this one never calls, a line names it:
`ByLength implements System.Collections.Generic.IComparer<string> of mscorlib: calls
through it in other files are not listed`.

`callers` takes the names that `calls` and `callers` print: a type parameter of the
calling code stands for any type (`IComparer<T>::Compare`, `Report<string>::Print`),
and an instance of a generic method has its own (`P::Show<bool>`). `refs` with the
name of a field or method, alone or with its type (`cookies`, `Jar::cookies`), lists
its uses after the line that names it.

## Methods that share a body

A compiler may store equal bodies once: Mono's `csc` does so in a release build
without `-deterministic`. The methods then have one address. Starting with v0.14.6,
`c` prints each of them with its own declaration, `asm` names them above the IL,
`callers` and `refs` answer for all of them, and `dump` writes them to one file. A
`MethodDef` token instead of the address takes one: `c 0x06000002`.

## Single-file bundles

A .NET app published with `PublishSingleFile` keeps its assemblies inside the
apphost, after a bundle manifest the host finds by a 32-byte signature. The
apphost itself still reads as the native PE, ELF or Mach-O it is. `members`
lists the bundle: its version and ID, then each member's relative path, kind
(`assembly`, `native`, `deps-json`, `runtimeconfig-json`, `symbols` or
`unknown`), size, and `stored` or `deflate` with the compressed size:

```
xref -b app members
```

`-b APP!MEMBER` opens a member as the target (by its relative path or its file
name), inflating a compressed one in memory, so every .NET command works on it
as on a plain assembly: `xref -b app!App.dll sym Program::`. A bundle whose
header offset, member count or member ranges do not fit in the file is reported
as malformed and the command fails.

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

## Obfuscated assemblies

Starting with v0.13.1, xref undoes the simple forms of three transformations
.NET obfuscators use to hide meaning. It reads the whole assembly once and never
loads or runs it: a small IL evaluator inside xref does the little computing
needed.

- Constants. Pure integer arithmetic over literals (`((a - b) ^ c)`, shifts,
  `~`, negation and `conv.*`) folds to one literal in `c`, in the IL's 32-bit or
  64-bit width with its wrapping rules (a 64-bit literal prints as `5L`). A
  static field read folds too when the only store of that field anywhere in the
  assembly is a constant in its type's static constructor or the module
  initializer (the `<Module>` type's static constructor). In an assembly whose
  strings look encrypted, a static field its own type's static constructor
  computes (through locals or other arithmetic the fold does not follow) is
  read by evaluating that constructor once per type in the same bounded
  evaluator as the decryptors, so a string key such as `K ^ Holder.Field`
  folds and decrypts. A key read as `K ^ X.Instance.Field`, where only X's
  static constructor stores `Instance` and only it or the holder's
  constructors store `Field`, folds the same way: that constructor is
  evaluated once with objects of the assembly's own types, and the integer
  (or `bool`) the field of the object it left holds is the constant. When the
  constructor does not finish (a call the
  evaluator does not model, a loop past its step budget), the key stays as it
  is and `stats` names the field on its `deobfuscation: left:` line with the
  reason. Nothing runs outside xref.
- Proxy calls. A delegate field a static constructor assigns from `ldftn
  TARGET` (or `ldnull; ldftn TARGET; newobj`) stands for TARGET. A static stub
  whose body loads its arguments, loads such a field or not, calls `Invoke` or a
  method of the assembly, and returns, forwards to that method. `c` and `calls`
  of a method calling the stub show the target with a note, as in
  `Calc.Add(2, 3) /* via Stubs.P0 */`, and `callers TARGET` lists the calls
  through its stubs.
- Strings. A call of a static method that takes integers and returns a string,
  with constant arguments, is evaluated: arithmetic, locals, arguments, branches,
  arrays, static fields with constant or `RuntimeHelpers.InitializeArray`
  initializers, `string.Concat`, `new string(char[])`, character conversions and
  `Encoding.UTF8`, `Unicode` and `ASCII` `GetString`. The evaluation stops after
  a million steps or four million array elements and string characters, and at
  anything else, and then the call stays as it is. `c` prints the string in
  place of the call, `"connect failed" /* decrypted */`, and `refs TEXT` finds
  such calls by their decrypted text, marked `decrypted`.

Starting with v0.13.1, xref also follows obfuscators that build their delegate
map at run time from an encrypted manifest resource. There, the static
constructor of each type holding delegate fields passes the type's handle to
one initializer method. The initializer reads a manifest resource through
`typeof(X).Assembly.GetManifestResourceStream(name)` and a `BinaryReader`,
decrypts the bytes with a loop, reads them again through a `MemoryStream`, fills
a `Dictionary<int, int>` of field tokens to method tokens once, stores it into
a static field, and then creates each field's delegate with
`Delegate.CreateDelegate` or a `DynamicMethod`.

- The evaluator runs that initializer as a small interpreter, under the same
  allocation and call depth budgets and a larger step budget (400 million
  instructions, once per assembly): objects of the assembly's own
  types with their instance fields and methods, static fields, arrays,
  `Monitor.Enter` and `Exit` as no-ops, opaque handles for `Type`, the assembly
  and the module, the bytes of the named manifest resource, `MemoryStream` and
  `BinaryReader` over byte arrays, `Dictionary<int, int>`, and an integer taken
  through a `double` and back (`conv.r.un`, `conv.r8`, then `conv.u4`). It stops where
  the initializer stores the dictionary, so the reflection part never runs.
- Each entry whose key is a delegate field's token and whose value, without the
  two top bits that flag a virtual or instance call, is a method token makes
  that field stand for that method. The map is read once per assembly.
- A static stub whose last argument is the delegate it invokes
  (`ldarg d; ldarg a; ...; callvirt D::Invoke; ret`) reaches, at each call
  site, the method of the field loaded right before the call
  (`Stub(x, Holder.Field)`). `c`, `calls` and `callers` show that target with
  the same note as other stubs, `Work.Sum(x, 3) /* via Stubs.S0 */`, and the
  delegate argument is dropped.
- A field of a struct held in a static field reads as a constant when the
  static constructor of its type (or of `<Module>`) is the only code storing it
  and stores a constant (`ldsflda S; ldc K; stfld F`). So a key spelled
  `0x5A50 ^ Keys.Box.A` folds, and a decryptor reached through such a stub is
  evaluated with it: `"map loaded" /* decrypted */`.

Starting with v0.13.1, xref also runs the runtime that some commercial
obfuscators ship inside the assembly, when the simple forms above do not
decrypt the strings. In such an assembly the decryptor's first call runs the
obfuscator's own virtual machine over an encrypted resource, after an
integrity check of the file, and the keys its calls are spelled with
(`K ^ <Module>{GUID}.m_a.m_b`) are fields of an object a virtualized module
initializer builds. Nothing of the assembly is loaded or executed outside
xref: one evaluator, kept for the whole assembly, runs that code over xref's
own values.

- The pass runs once, when a command first needs a string or a key (`c`,
  `refs`, `stats`; not `sym` or `func`), and only when the assembly has
  `<Module>{GUID}` types with a static constructor or a decryptor call with
  constant arguments does not evaluate on its own. It runs those static constructors first; the integer
  fields of the objects their static fields hold become keys, so a call's
  arguments fold. Then it evaluates every decryptor call whose arguments fold,
  in the same evaluator, so the decrypted table is built once.
- The evaluator models what such a runtime uses: objects of the assembly's
  types with virtual dispatch, structs copied by value, explicit-layout unions
  kept as bytes, boxed numbers that keep their type, delegates, type
  initializers run on first use, `List<T>` and its enumerator, reflection over
  the assembly's own metadata (`Module.Resolve*`, `GetParameters`,
  `FieldInfo.SetValue`, `MethodBase.Invoke`, `Activator.CreateInstance`), the
  file itself through `Assembly.Location`, AES in CBC or ECB mode with PKCS #7
  padding, SHA-1, and `Math`, `BitConverter`, `Array`, `Buffer`, `Encoding`
  and string helpers. An RSA signature check passes: the file xref reads is the
  one the signature was made for.
- A run-time initializer has 400 million instructions, 64 million array
  elements and string characters and 32 nested calls; each decryptor call has
  the same step budget again. A call the models do not cover stops that
  evaluation, and the call stays as it is.
- `c` prints a decrypted call as its string, `"api/time" /* decrypted */`.

`stats` says when an assembly looks obfuscated and why, then counts the stubs,
decryptor calls and constant static fields it resolved. Starting with v0.13.3,
only a sign an obfuscator alone leaves makes it look obfuscated: proxy stubs
over delegate fields, delegate fields mapped from a resource, a `<Module>` type
with GUID-named fields, `<Module>{GUID}` types, or calls that decrypt to
strings. Clean code also has few user strings, many delegate types, and
methods that only pass their arguments to another (`static void Go() =>
Run();`). Those are listed as weaker signs, and on their own they rename
nothing and fold no call into its target. A method that takes integers and
returns a string is evaluated as a decryptor only in an assembly with such a
sign, or one whose user strings are few for its methods:

```
obfuscation: looks obfuscated: 4 proxy stubs over 3 delegate fields; 0 user strings for 33 methods; 3 calls decrypt to strings
deobfuscation: 4 proxy stubs resolved, 3 decryptor calls decrypted by 2 decryptors, 5 constant static fields, 8 generated names
```

On a clean assembly with only the weaker signs:

```
obfuscation: no sign only an obfuscator leaves; weaker signs: 5 delegate types defined; 3 methods that only pass their arguments to another
```

When a resource map or struct constants were found, one more line counts them,
and another counts the keys the run-time pass read:

```
deobfuscation: 5 delegate fields read from a resource map, 2 constant struct fields
deobfuscation: 100 keys read from objects a module initializer built
```

The last line says what is left, by reason, with up to 20 of the sites:
decryptor calls whose arguments do not fold or that the evaluator did not
finish, and stub calls whose delegate field is not bound. A method counts as a
decryptor here when at least 90% of its calls, and at least three, pass
constants; calls of an ordinary method that takes and returns the same kinds
are not counted.

```
deobfuscation: nothing left
```

### Generated names

Starting with v0.13.1, in an assembly that `stats` reports as obfuscated, xref
replaces the names an obfuscator gave to members with names generated from what
each member does. Starting with v0.13.3, a portable PDB made for the assembly,
found next to it, gives every member its own name back: the PDB was written
from the real names. A member counts as renamed when no other assembly can see it
(private, internal or private protected, or inside a type that is hidden itself)
and its name is not a special one: constructors, operators, compiler-generated
names with `<`, property and event accessors, virtual methods (an override or an
interface implementation keeps the name its declaration gives), external
methods and the entry point all keep theirs. The rules apply in this order:

- **Setter.** An instance method `void M(T value)` whose IL is only
  `this.F = value`, in a type whose getter `get_X` only returns `this.F`,
  becomes `set_X`.
- **Event accessors.** Two instance methods taking one delegate, one calling
  `Delegate.Combine` and the other `Delegate.Remove` over the same delegate
  field (directly or in the `Interlocked.CompareExchange` loop the C# compiler
  emits), become `add_E` and `remove_E`. `E` is the name of the `Event` row
  linked to the add method when that name is a plain identifier, else the
  property name of the field's generated name, else the field's own name when
  the field is visible, else `<Type>_e<N>`.
- **Field.** A field a getter `get_X` only returns becomes
  `<X>k__BackingField`; a field read by exactly one getter `get_X` that does
  more than return it becomes `_x` when the field has the type the property
  returns. A getter that only looks into the field, as `get_Count` does with a
  list, says nothing about what it holds, so such a field keeps the name from
  the metadata. Other fields keep their names. Starting with
  v0.14.5, fields that would share a name are numbered in token order
  (`_x1`, `_x2`), and so are methods.
- **Method.** Every other renamed method becomes `<Type>_m<N>`, with `N`
  counting those methods of the type in metadata order from 0.

Inside `c` and the other code listings the generated names print plainly
(`this.Price = count;` for a call of `set_Price`). Where a member is listed or
headed, the name is marked: `sym`, `func` and `classes` add
`generated (was NAME)`, and the header of `c` lists the generated names the
method uses. `sym` finds a member by either name.

```
$ xref -b Obfuscated.dll sym SteerHollowCompass
0x40207b  Xref.Obfuscated.Vault::set_Price  void set_Price(int value)  generated (was SteerHollowCompass)
1 symbols
$ xref -b Obfuscated.dll c 0x40210c
/*
 * Xref.Obfuscated.Vault::Total  0x40210c  token 0x0600000a
 *   generated names: set_Price (was SteerHollowCompass), add_Vault_e0 (was WatchQuietLantern), ...
 */
```

### Assemblies loaded from encrypted resources

Some protectors move an app's own libraries into encrypted manifest resources
of the main assembly. A handler on `AppDomain.AssemblyResolve` picks the
resource by a hashed name, decrypts and inflates it through stream wrappers
and calls `Assembly.Load(byte[])`. xref finds that handler (the method whose
delegate is passed to `add_AssemblyResolve`) and, for each assembly reference
that is not a framework assembly and has no file next to the main one, calls it
in the IL evaluator with a `ResolveEventArgs` named by the reference. Nothing
is loaded or run outside xref, and each run has the evaluator's step budget.
The evaluator models what such a handler uses: `AssemblyName`, SHA-1 and
`Convert.ToBase64String` for the name, `GetManifestResourceStream`,
`MemoryStream`, a `Stream` subclass of the assembly (its `Read` runs),
`CryptoStream` over AES, `DeflateStream` and `GZipStream`, `Stream.CopyTo`, and
the bytes reaching `Assembly.Load` or `File.WriteAllBytes`.

`stats` names the handler and lists the recovered assemblies with their
resource and size, and each reference it could not recover with the reason and
where the run stopped (method, IL offset, instruction and callee). Starting with
v0.14.5, the references of each recovered assembly are asked for as well: a
library that only another packed library uses is a member too (`Weights` below,
which `Routing` references):

```text
embedded assemblies 3 recovered through the AssemblyResolve handler Xref.Embedded.Loader::Resolve: Ledger (asm.Clm2hDPE+u17T1Q8Tu5NWFotW8w=, 5120 bytes), Routing (asm.iOakQ4nz3FY8WJWpv43ZjYbSXvY=, 5120 bytes), Weights (asm.PKpOCmejxrRLYYsmeuPXL3Z9G1c=, 4608 bytes)
embedded assembly Spare not recovered: no resource asm.2BMfZkztDElF8S4HWvGkqqJ+AZs= (the run stopped in Xref.Embedded.Loader::Resolve at IL_…: ret)
```

`members` lists the same as members of the file, and `-b FILE!NAME` opens one
as a target (the name with or without `.dll`), so every .NET command works on
it. `FILE!NAME` is read this way only when no file has that path. Starting with
v0.14.4 `members --out DIR` writes the recovered assemblies to files, and what a
recovery gave is kept on disk for the next command; see
[What is kept on disk](cli/members.md#what-is-kept-on-disk).

```text
$ xref -b Embedded.dll members
Ledger  resource asm.Clm2hDPE+u17T1Q8Tu5NWFotW8w=  5120 bytes  -b Embedded.dll!Ledger
Routing  resource asm.iOakQ4nz3FY8WJWpv43ZjYbSXvY=  5120 bytes  -b Embedded.dll!Routing
Spare  resource asm.2BMfZkztDElF8S4HWvGkqqJ+AZs=  not recovered: no resource asm.2BMfZkztDElF8S4HWvGkqqJ+AZs= (the run stopped in Xref.Embedded.Loader::Resolve at IL_0052: ret)
Weights  resource asm.PKpOCmejxrRLYYsmeuPXL3Z9G1c=  4608 bytes  -b Embedded.dll!Weights
4 members, 3 recovered
$ xref -b 'Embedded.dll!Ledger' sym Book::Post
```

A commercial protector's runtime does more around the same steps, and the
evaluator follows it. Its string decryptor `string Get(int)` reads, on first
use, an encrypted resource (found through `GetTypeInfo().Assembly` or
`ModuleHandle.GetRuntimeTypeHandleFromMetadataToken`) through a `BinaryReader`
into a static `byte[]`, decrypts it in code, and returns the UTF-16 string at
an offset (`BitConverter.ToInt32`, `Encoding.Unicode.GetString`), cached in a
`List<string>`. Its handler caches assemblies in a `Hashtable` under `lock`,
walks `AppDomain.GetAssemblies`, compares `Assembly.GetName()`, its version and
`Assembly.EntryPoint`, picks the resource by `RuntimeInformation.IsOSPlatform`
and `IntPtr.Size` with name parts from that decryptor plus
Base64(MD5(UTF-16 name)), and loads the bytes with `Assembly.Load` or, when
`CryptoConfig.AllowOnlyFipsAlgorithms` or a flag says so, writes them under
`Path.GetTempPath()` with a `FileStream` and calls `Assembly.LoadFile`. While a
handler runs, the evaluator answers as a 64-bit Windows process would: only the
running assembly is loaded, `IsOSPlatform` holds for Windows alone,
`IntPtr.Size` is 8, FIPS mode is off, the temporary directory is `/tmp/` and no
file or directory exists until the handler writes it; a file it writes keeps
its bytes, which `LoadFile` of that path returns as the loaded assembly. These
models apply only inside a handler run; the decryptor's calls are decrypted by
the run-time pass, so `c` prints the literals and `stats` counts them.

The resource the handler asks the running assembly for may not be in it at all,
but in a container: an assembly with no code, encrypted and Brotli-compressed
into one large resource of the main assembly. The CLR raises
`AppDomain.ResourceResolve` when `GetManifestResourceStream` misses, and a
handler an object registered at start-up (`new ResolveEventHandler(this,
Handler)` in its constructor) checks the name against its list, decrypts and
decompresses the container through `BrotliStream`, loads it with
`Assembly.Load(byte[])` (directly or through reflection, as
`typeof(Assembly).GetMethod("Load", ...).Invoke(null, ...)`) and returns it;
the CLR reads the resource from that
assembly. xref does the same: before the first handler run it makes one object
of the type whose instance constructor calls `add_ResourceResolve`, by running
that constructor, and on a miss calls the handler it registered with a
`ResolveEventArgs` named by the resource, under the same budget. The assembly
the handler returns is parsed and kept, and its own manifest resources answer
`GetManifestResourceStream` and `GetManifestResourceNames`, so the next miss
reads from it without decrypting it again. A resource the handler does not
serve is reported with the handler's name and where the run stopped:

```
Quill  resource lib.bKyeSONHY37+itUet4kd/g==  not recovered: no resource lib.bKyeSONHY37+itUet4kd/g==: the ResourceResolve handler Xref.Packed.Vault::Serve (it returned no container) did not serve it (the run stopped in Xref.Packed.Loader::Find at IL_0062: ret)
```

Inside a handler run, a library member the evaluator does not model returns its
default value (null, zero, false) and the run goes on, as a protector's runtime
asks the host many things that do not change what it decrypts. A handler that
decrypts with a cipher other than AES stops; its references are listed with the
reason and the call where the run stopped.

### Method bodies restored at run time

A protector that encrypts method bodies leaves a stub in the file for each: a
body of a few bytes that is `ret`, `ldnull; ret`, `ldc.i4.0; ret` or another
return of a default value. Its module initializer (the static constructor of
`<Module>`) decrypts the real bodies and writes each over its stub in the loaded
image, at `Marshal.GetHINSTANCE(typeof(X).Module)` plus the method's RVA,
through `Marshal.Copy`, `Marshal.WriteByte`/`WriteInt32` or pointer stores,
after a `VirtualProtect` P/Invoke.

When an assembly has stubs and its code asks for `GetHINSTANCE`, xref runs the
module initializer in its evaluator over a copy of the image (the sections at
their RVAs; `VirtualProtect` succeeds), copies the bytes it wrote back to their
file offsets and reads every method from the patched copy, so `c`, `asm`,
`calls` and `refs` see the real bodies. `stats` counts the stubs in the file and
those restored; a method still a stub is listed with the reason, and `c` prints
it as a one-line comment instead of code. Stubs with no such initializer are
reported when they are at least three and a quarter of the methods. Starting
with v0.14.4 the restored bodies are
[kept on disk](cli/members.md#what-is-kept-on-disk) and the initializer runs once
for a file.

A control-flow-flattened initializer (`int state = 1; loop: switch (state)`,
each case calling one initializer and computing the next state from opaque
predicates such as `Holder.Instance.Flag ? 4 : 2`) runs as the ordinary IL it
is. Reading a static field first runs its type's static constructor, as the
runtime does, so `Holder.Instance` is the object that constructor made and its
instance fields read as it set them. A library call the evaluator does not
model returns its default value (null, zero, false), and a P/Invoke of the
assembly succeeds (it returns 1, or a fake pointer for a pointer result), so a
protector's runtime that asks the host about debuggers, modules or the process
runs to its end. A pointer into a pinned byte array (`fixed (byte* p = a)`)
moves and reads and writes as the array's bytes. A run that still stops (an
unmodelled cipher, the step budget) leaves the stub lines saying where.

```
$ xref -b Bodies.dll stats
stub bodies: 7 of 15 methods
stub bodies restored: 6 written into the image by <Module>::.cctor, 1 left
stub body Xref.Bodies.Tariff::Spare (ldc.i4.0; ret): <Module>::.cctor returned without writing this body
```

Another protector leaves the stubs in the image and hooks the JIT instead. Its
initializer decrypts the real IL into memory it allocates through a delegate
over `VirtualAlloc` (`Marshal.GetDelegateForFunctionPointer` of a
`GetProcAddress` result), copies each body there with `Marshal.Copy` or a
`WriteProcessMemory` delegate, and fills a static `Hashtable` keyed by the
address (as a `long`) of each stub's IL code, whose values are objects with an
int field (the size) and a pointer field (the real IL); an entry may keep the
stub's address in a second pointer field, and the code is read from the one
that is not the key. Then it writes
`Marshal.GetFunctionPointerForDelegate` of its `compileMethod` hook over the
JIT's vtable slot, and the hook swaps `ILCode` and `ILCodeSize` from the table.
xref runs such an initializer too (its code asks for `GetHINSTANCE` or
`GetFunctionPointerForDelegate`). Unmanaged allocations (the `VirtualAlloc`
delegate, `Marshal.AllocHGlobal`) get regions far above the image, readable and
writable through `Marshal` and pointer stores. A delegate over a native pointer
behaves as the function its `Invoke` signature names (`VirtualAlloc`'s or
`WriteProcessMemory`'s). Module handles, procedure addresses, the JIT's
interface and a hook's function pointer are fake pointers, and reads and writes
through them (`ReadIntPtr`, `WriteIntPtr` on the vtable) do nothing but stay
consistent. After the initializer returns, each table entry whose key is the
address of a method's IL gives that method its code, whatever its placeholder
looks like (v0.14.6; before, only a placeholder that returns a default value was
replaced): the method keeps its header (the
locals and max stack belong to the real body) and `c`, `asm`, `calls`, `refs`
and the lifter read the swapped-in code. A stub with no entry keeps its reason.

```
$ xref -b JitBodies.dll stats
stub bodies: 7 of 17 methods
stub bodies restored: 6 through the JIT hook table <Module>::.cctor built, 1 left
JIT hook table: 6 entries, 0 at no method's code
stub body Xref.JitBodies.Ledger::Spare (ldc.i4.0; ret): <Module>::.cctor returned without writing this body
```

The placeholder of a `bool` method can be `return true;`, which is also what
ordinary code does. In an assembly with stubs left, `stats` counts such methods as
`maybe stub bodies`, and `c` says so in each.

## Limits

- Control flow that does not structure (a jump into a loop) stays as an
  `IL_xxxx:` label and `goto`. A short return the structurer copies into each
  branch is printed in each branch, as in the native pseudo-C.
- `for` and `foreach` are read back from the shapes the C# compiler emits; a
  loop written otherwise prints as `while` or `do`/`while`. `foreach` over a
  string, a span or a multi-dimensional array prints as the loop the compiler
  wrote for it.
- What a method of another assembly changes is judged by its name and parameters:
  a library call is taken to change its own objects and the arrays it is given,
  not the fields of the assembly. An address kept in a local (`ref` locals) is not
  followed.
- Mixed-mode (C++/CLI) assemblies are read for their IL only.
- Composite ReadyToRun images (several assemblies compiled into one file) and
  instantiations whose types come from another module name those types by module
  index.

## Fixture provenance

`tests/fixtures/dotnet/` holds `Shapes.dll` and its portable `Shapes.pdb`, built
from `Shapes.cs` by `build.sh` with the .NET 7 SDK, with source paths mapped to
`/src`. The tests read these files and never run them.

`Obfuscated.dll` is built from `Obfuscated.cs` by `build_obfuscated.sh` the same
way, without a PDB. Its source is written by hand the way an obfuscator emits
code: delegate fields and stubs in front of the real methods, a decryptor over
an XOR-ed byte array, and constants spelled as arithmetic over fields a static
constructor sets. Those classes are public, so their names stay; the class
`Vault` holds private members with dictionary-word names for the generated
names.

`Bodies.dll` is built from `Bodies.cs` by `build_bodies.sh`: compiled with a
placeholder resource, then post-processed in Python, which encrypts the real
bodies into the resource `bodies.bin` and replaces them with stubs.

`JitBodies.dll` is built from `JitBodies.cs` by `build_jit_bodies.sh` the same
way: the Python encrypts the real IL code of the protected methods with
AES-CBC (`openssl`) into the resource `code.bin`, keyed by each stub's IL RVA,
and replaces only the code with stubs, keeping each method's header.

`RuntimeMap.dll` is built from `RuntimeMap.cs` by `build_runtime_map.sh`, also
written by hand: an initializer that decrypts the embedded resource `map.bin`
into a token map and creates delegates with `Delegate.CreateDelegate` and with
`DynamicMethod`, stubs that take their delegate last, and string keys read from
a struct field. `map.bin` holds tokens of the assembly itself, so the script
compiles twice over the same source; between the two builds the helper
`RuntimeMapTokens.cs` reads the first dll with `System.Reflection.Metadata` and
writes the encrypted resource.

`RuntimeVm.dll` is built from `RuntimeVm.cs` by `build_runtime_vm.sh`, also
written by hand, as a small stand-in for a commercial obfuscator's runtime.
Python writes two resources in the clear: `vm.bin`, the bytecode that fills the
keys, and `strings.bin`, length-prefixed UTF-16 entries. openssl encrypts both
with AES-128-CBC under the fixed key and IV the source decrypts them with. The
key holder's static constructor hashes the assembly's own file with SHA-1, then
runs a small virtual machine over the decrypted bytecode: abstract instructions
in a `List`, boxed values on its stack, an explicit-layout union, and a store
through `Type.GetField` and `FieldInfo.SetValue`. After compiling with the .NET 7
SDK (7.0.317), the script renames the key holder type to `<Module>{GUID}` by
overwriting its name, of the same length, in the `#Strings` heap. Every step is
deterministic, and the tests read the file and never run it.

`Plain.dll` and its portable `Plain.pdb` are built from `Plain.cs` by
`build_plain.sh` with the .NET 7 SDK (7.0.317), source paths mapped to `/src`.
It is a clean assembly as the C# compiler emits it, with what clean code often
has and an obfuscator also leaves: methods that only pass their arguments to
another, five delegate types, and a lookup taking an integer and returning a
string, called with constants. It also sets a library property to an enum
member, a `bool` field, passes its own enum to a parameter and has an iterator.
`PlainMarked.dll` is the same file with one internal type renamed to
`<Module>{GUID}` in the `#Strings` heap, the way `build_runtime_vm.sh` does it;
its debug directory is unchanged, so `PlainMarked.pdb`, a copy of `Plain.pdb`,
is the PDB made for it. The tests read these files and never run them.

`Iterators.dll` is built from `Iterators.cs` by `build_iterators.sh` with the
.NET 7 SDK, with source paths mapped to `/src` and no PDB: one iterator per
shape the `yield return` rewrite reads, and one with a `foreach` it leaves as
it is.

`Async.dll` is built from `Async.cs` by `build_async.sh` the same way: one
async method per shape the `await` rewrite reads (one await, two in sequence, an
await in a loop, in try/catch, in try/finally, with `ConfigureAwait(false)`, a
`ValueTask<int>` method, an `async void` method, a string result) and a method
that is not async.

`Greeter` is built from `Greeter.cs` by `build_greeter.sh` with the .NET 7 SDK
(7.0.317): a framework-dependent single-file publish for osx-arm64, so a Mach-O
apphost whose bundle holds `Greeter.dll`, its deps json and its runtimeconfig
json stored as is. The bundle with deflated members is written by the test
`dotnet_bundle` itself, from `Plain.dll` and the native `pe/app.exe`.

`Embedded.dll` is built from `Embedded.cs` by `build_embedded.sh` with the .NET
7 SDK (7.0.317), source paths mapped to `/src` and no PDB. The script first
compiles four small libraries, Ledger, Weights, Routing and Spare, from
`EmbeddedLibraries.cs`. Python deflates the first three and encrypts them,
Ledger with the XOR mask of the app's `MaskStream`, Routing and Weights with
AES-128-CBC under the app's key and IV, each after a method byte, and names each
resource `asm.` plus the Base64 of the SHA-1 of its UTF-16 name. The app
references Ledger, Routing and Spare, and only Routing references Weights; Spare
is packed nowhere. Only `Embedded.dll` is committed, so the
libraries exist only inside its resources. The build is deterministic, and the
tests read the file and never run it.

`Order.dll` is built from `Order.cs` by `build_order.sh` with the .NET 7 SDK
(7.0.317), source paths mapped to `/src` and no PDB: branches that end a `try`
block, values read before the statement that changes them, a generic class
called through two instances, and enums and constants of each type. `Stack.dll`
is assembled from `Stack.il` by the `ilasm` of Mono 6.12, for the orders of
instructions the C# compiler never emits.

`Flow.dll`, `Members.dll`, `Generated.dll` and `Hooked.dll` are built from their
`.cs` files by `build_flow.sh` with the `csc` of Mono 6.12, and `Dead.dll` and
`Placeholders.dll` from `.il` files with its `ilasm`: the ways out of a `try`
block, methods called through an interface or a base class, methods that share a
body, generated names in a generic type, a table of method bodies as a JIT hook
keeps it, instructions that never run, and placeholder bodies without a table.
`Members.dll` is built without `-deterministic`, which is when equal bodies are
stored once.
