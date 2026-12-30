# xref c

Decompile functions to structured, typed pseudo-C. `c` lifts the machine code of
each function containing the given addresses: arguments, local variables, loops
and branches, calls with their constant arguments, and string literals.

Starting with v0.13.0, `c` on a .NET assembly prints pseudo-C# lifted from the IL; see [.NET assemblies](../dotnet.md). On arm64 code it lifts AArch64 under AAPCS64; see [ARM64 code analysis](../arm64.md#pseudo-c).

Use it to read what a function does after you found it with [`refs`](refs.md),
`callers` or [`field`](field.md). Alias: `decomp`.

## Usage

<!-- xref:usage c -->
```text
xref c [OPTIONS] <ADDRS>...
```
<!-- /xref -->

Each address may point anywhere inside a function; the whole function (its exact
`.eh_frame` range) is decompiled.

## Arguments and options

<!-- xref:options c -->
**Arguments**

| Option | Description | Default |
| --- | --- | --- |
| `<ADDRS>...` | Addresses inside the functions to decompile. |  |

**Options**

| Option | Description | Default |
| --- | --- | --- |
| `--from <FROM>` | First address to print. |  |
| `--arch <ARCH>` | The slice of a universal Mach-O to read: `x86_64`, `arm64` or `arm64e`. By default the host's architecture, else the only readable slice. On a thin input it must name its architecture. Environment: `XREF_ARCH`. |  |
| `--to <TO>` | End address (exclusive). |  |
| `--out <OUT>` | Write each decompiled function to `<OUT>/<start>.c` (`<start>.cs` for a .NET method) in parallel and print path, size and elapsed time. |  |
| `--fields` | Rewrite raw pointer offsets as inferred `->f_<off>` field hints using layout recovery. |  |
| `--goto` | Keep residual labels and gotos instead of introducing skip flags; retain structured loops and branches. |  |
| `--only-paths-to <ADDR>` | Emit only basic blocks that can reach this instruction address. |  |
| `--type <VAR=CLASS>` | Read a variable as an object of a class `classes` lists, its fields by name: `arg_1=TSettings`, `slot_80=TRequest`, `arg_0->Owner=TForm`; or an address as a record: `0x4302c0=TConfig`. Repeat for several. |  |
<!-- /xref -->

## Examples

The examples use the official ripgrep 14.1.1 release binary and its statistics
serializer at `0x1835f0` (see [`field`](field.md)).

### Decompile a function

<!-- xref:run max=80 -->
```console
$ xref -b rg c 0x1835f0
```

```c output
/*
 * fn_1835f0 — 0x1835f0..0x18374c (348 bytes, 1 direct caller; synthetic FDE entry)
 *   params:
 *     arg_0 (rdi): unk64 — 64-bit register (signedness unconstrained)
 *     arg_1 (rsi): void * — dereferenced by store
 *   return: unk64 in rax (consumed by 1/1 direct call site)
 */
unk64 fn_1835f0(unk64 arg_0, void *arg_1) {
  void *ptr_1 = arg_1; /* rsi */
  void *slot_0; /* [rsp+0x0], addr-taken */
  u32 slot_8; /* [rsp+0x8] */

  void *ptr_2 = *(u64 *)(ptr_1);
  *(u64 *)(ptr_1 + 24) = (*(u64 *)(ptr_1 + 24) + 1);
  *(u8 *)(ptr_1 + 32) = 0;
  usize v_3 = *(u64 *)(ptr_2 + 24);
  if (*(u64 *)(ptr_2 + 8) == v_3) {
    void *v_5 = ptr_1;
    /* fn_80aa0: calls fn_12a6d0, fn_99217 */
    fn_80aa0(ptr_2 + 8, v_3, 1, 1, 1);
    ptr_1 = v_5;
    v_3 = *(u64 *)(ptr_2 + 24);
  }
  ((u8 *)*(u64 *)(ptr_2 + 16))[v_3] = 123;
  *(u64 *)(ptr_2 + 24) = (v_3 + 1);
  *(u64 *)(ptr_2 + 32) = (*(u64 *)(ptr_2 + 32) + 1);
  slot_0 = ptr_1;
  slot_8 = 1;
  /* fn_15bf60: calls fn_46795d, fn_80aa0, fn_15f100 */
  /* &slot_0 passes the object stored above: slot_0 = ptr_1, slot_8 = 1 */
  unk64 v_4 = fn_15bf60(&slot_0, "elapsed", 7, arg_0 + 48);
  if (v_4 != 0) {
    return v_4;
  }
  /* fn_158e60: calls fn_46795d, fn_80aa0, fn_15f100 */
  v_4 = fn_158e60(&slot_0, "searches", 8, arg_0);
  if (v_4 != 0) {
    return v_4;
  }
  /* fn_158e60: calls fn_46795d, fn_80aa0, fn_15f100 */
  v_4 = fn_158e60(&slot_0, "searches_with_match", 19, arg_0 + 8);
  if (v_4 != 0) {
    return v_4;
  }
  /* fn_158e60: calls fn_46795d, fn_80aa0, fn_15f100 */
  v_4 = fn_158e60(&slot_0, "bytes_searched", 14, arg_0 + 16);
  if (v_4 != 0) {
    return v_4;
  }
  /* fn_158e60: calls fn_46795d, fn_80aa0, fn_15f100 */
  v_4 = fn_158e60(&slot_0, "bytes_printed", 13, arg_0 + 24);
  if (v_4 != 0) {
    return v_4;
  }
  /* fn_158e60: calls fn_46795d, fn_80aa0, fn_15f100 */
  v_4 = fn_158e60(&slot_0, "matched_lines", 13, arg_0 + 32);
  if (v_4 != 0) {
    return v_4;
  }
  /* fn_158e60: calls fn_46795d, fn_80aa0, fn_15f100 */
  v_4 = fn_158e60(&slot_0, "matches", 7, (arg_0 + 40));
  if (v_4 == 0) {
    /* fn_187760: writes arg_0 (+0x18); calls fn_46795d, fn_80aa0 */
    v_4 = fn_187760(slot_0, slot_8);
  }
  return v_4;
}
```

```stderr
xref: load 2.6ms, total 153.8ms
```
<!-- /xref -->

How to read it:

- The header comment gives the function range and size, how many direct callers
  it has, and the inferred signature: `arg_0 (rdi)`, `arg_1 (rsi)` with a type
  where the code constrains it (`void *` when it is dereferenced, `unk64` when
  nothing is known) and the return register.
- `ptr_*`, `v_*` are values held in registers; `slot_*` are stack slots
  (`addr-taken` when their address escapes, as `&slot_0` does here).
- A comment above each call names what the callee itself calls
  (`/* fn_158e60: calls fn_46795d, … */`), so you can tell helpers apart without
  opening them. Calls through a pointer slot are named by their target; jumps inside the callee
  are not calls and are left out.
- A callee that looks a value up and computes it only when missing
  (`map.entry(key).or_insert_with(..)`, `OnceCell::get_or_init`) is marked
  `get-or-compute via fn_401230 (inserted by fn_402a80)`: it tests a tag first, one side
  returns the stored value without calling anything, the other calls the compute function and
  passes its result straight to the insert. The compute function is otherwise visible only
  inside the callee.
- String arguments are shown as literals with their length:
  `fn_158e60(&slot_0, "searches", 8, arg_0)` is a call
  `(state, key, key_len, &value)`. The pairs `"searches"`/`arg_0`,
  `"searches_with_match"`/`arg_0 + 8`, … give the field layout directly.
- `((u8 *)…)[v_3] = 123;` writes `{` (123) into an output buffer: this is a JSON
  writer opening an object.

### Field hints

<!-- xref:run max=14 -->
```console
$ xref -b rg c 0x1835f0 --fields
```

```c output
/* field offsets: arg_0 [+0x8:addr, +0x10:addr, +0x18:addr, +0x20:addr, +0x28:addr]; arg_1 [+0x0:u64, +0x18:u64, +0x20:u8] */
/*
 * fn_1835f0 — 0x1835f0..0x18374c (348 bytes, 1 direct caller; synthetic FDE entry)
 *   params:
 *     arg_0 (rdi): unk64 — 64-bit register (signedness unconstrained)
 *     arg_1 (rsi): void * — dereferenced by store
 *   return: unk64 in rax (consumed by 1/1 direct call site)
 */
unk64 fn_1835f0(unk64 arg_0, void *arg_1) {
  void *ptr_1 = arg_1; /* rsi */
  void *slot_0; /* [rsp+0x0], addr-taken */
  u32 slot_8; /* [rsp+0x8] */

  void *ptr_2 = *(u64 *)(ptr_1);
```
*Output cut here: lines 1–14 of 68 shown.*

```stderr
xref: load 2.6ms, total 153.0ms
```
<!-- /xref -->

`--fields` adds a first line summarising the offsets each pointer argument is
accessed at (`arg_0 [+0x8:addr, …]; arg_1 [+0x0:u64, +0x18:u64, +0x20:u8]`) and
rewrites dereferences as `->f_<offset>` hints where layout recovery is
confident. `addr` means only the field's address is taken (passed on), never
loaded, so this function's body is unchanged apart from the summary; in
functions that load and store fields the body shows `ptr->f_10` instead of
`*(u64 *)(ptr + 16)`.

### State the class of a variable

In a Free Pascal or Delphi binary the fields of `self` read by name, because the method's class
is known. Another parameter that holds an object often has no type in the binary, and its fields
print as raw offsets. `--type` states the class by hand. `TItems.Add` in this fixture stores a name
into an object it has just created:

<!-- xref:run max=30 -->
```console
$ xref -b items.x86_64.elf c 0x401100 --type v_1=TItem
```

```c output
/*
 * TItems.Add — 0x401100..0x401183 (131 bytes, 2 direct callers; DWARF debug info)
 *   self: arg_0, a TItems; fields named by its RTTI
 *   v_1: a TItem, stated with --type
 *   source: items.pas:52:1
 *   params:
 *     arg_0 (rdi): const void * — reads +0x8 (8B)
 *     arg_1 (rsi): unk64 — 64-bit register (signedness unconstrained)
 *   return: void (rax proven unread across all 2 direct call sites)
 */
void TItems.Add(const void *arg_0, unk64 arg_1) {
  const void *slot_0; /* [rsp+0x0], addr-taken */

  /* fn_412bc0: calls fn_414100, fn_401f30, fn_414430 */
  unk64 v_1 = fn_412bc0(TItem, 1);
  /* fn_40d750: calls fn_401c30, fn_40d2b0 */
  fn_40d750(&v_1->Name, arg_1);
  const void *ptr_2 = arg_0->FList;
  if (ptr_2 != 0) {
    ptr_2 = (*(u64 *)(ptr_2 - 8) + 1);
  }
  slot_0 = (ptr_2 + 1);
  /* fn_411240: calls fn_4015d0, fn_417b50, fn_418690 */
  fn_411240(&arg_0->FList, 0x4268e8, 1, &slot_0);
  u64 *ptr_3 = arg_0->FList;
  unk64 ret_40116f = fn_4110f0(arg_0->FList);
  ((u64 *)ptr_3)[ret_40116f] = v_1;
  return; /* callers ignore rax */
}
```

```stderr
xref: load 564.6µs, total 13.3ms
```
<!-- /xref -->

Without the option the call reads `fn_40d750(v_1 + 8, arg_1)`. The variable may be a parameter, a
local, a stack slot or a member (`arg_0->Owner=TForm`), and the class any that
[`classes`](classes.md) lists, including those of a Unity IL2CPP game. The stated class
overrides what xref worked out itself, applies to this listing only and is not carried into the functions called.

When every offset read through a parameter is a field of one class, the header suggests that
class:

```text
 *   arg_1: fits TSettings (14 of 14 offsets named); --type arg_1=TSettings names them
```

Starting with v0.14.5, `--type` also takes a record that [`classes`](classes.md) lists: a variable
that holds the address of one (`--type arg_1=TServer`), or an address where one stands
(`--type 0x202530=TConfig`).

The hint needs at least three different offsets. If only heirs of one class share the fields, it
names their ancestor, and it stays silent when two unrelated classes fit.

### Part of a function

<!-- xref:run -->
```console
$ xref -b rg c 0x1835f0 --from 0x183644 --to 0x183690
```

```c output
/*
 * fn_1835f0 — 0x1835f0..0x18374c (348 bytes, 1 direct caller; synthetic FDE entry)
 *   params:
 *     arg_0 (rdi): unk64 — 64-bit register (signedness unconstrained)
 *     arg_1 (rsi): void * — dereferenced by store
 *   return: unk64 in rax (consumed by 1/1 direct call site)
 */
unk64 fn_1835f0(unk64 arg_0, void *arg_1) {
  /* ... slice from 0x183644 (function starts at 0x1835f0) ... */
  unk64 v_8; /* rcx */
  unk64 v_9; /* rsi */
  void *v_10; /* rdi */
  u32 v_11; /* rdx */
  void *slot_0; /* [rsp+0x0], addr-taken */

  /* fn_15bf60: calls fn_46795d, fn_80aa0, fn_15f100 */
  unk64 v_4 = fn_15bf60(v_10, v_9, v_11, v_8);
  if (v_4 != 0) goto L_183717; /* L_183717 is not in this listing */
  /* fn_158e60: calls fn_46795d, fn_80aa0, fn_15f100 */
  v_4 = fn_158e60(&slot_0, "searches", 8, arg_0);
  if (v_4 != 0) goto L_183717; /* L_183717 is not in this listing */
  /* fn_158e60: calls fn_46795d, fn_80aa0, fn_15f100 */
  v_4 = fn_158e60(&slot_0, "searches_with_match", 19, arg_0 + 8);
  /* ... truncated at 0x183690 (function ends at 0x18374c) ... */
}
```

```stderr
xref: load 2.7ms, total 155.4ms
```
<!-- /xref -->

`--from`/`--to` print only the statements for that address range, marked with
`slice from … / truncated at …` comments. Registers live at the start of the
range appear as fresh variables (`v_8`, `v_10`).

### Only the paths that reach an instruction

<!-- xref:run max=80 -->
```console
$ xref -b rg c 0x1835f0 --only-paths-to 0x183685
```

```c output
/*
 * fn_1835f0 — 0x1835f0..0x18374c (348 bytes, 1 direct caller; synthetic FDE entry)
 *   params:
 *     arg_0 (rdi): unk64 — 64-bit register (signedness unconstrained)
 *     arg_1 (rsi): void * — dereferenced by store
 *   return: unk64 in rax (consumed by 1/1 direct call site)
 */
unk64 fn_1835f0(unk64 arg_0, void *arg_1) {
  void *ptr_1 = arg_1; /* rsi */
  void *slot_0; /* [rsp+0x0], addr-taken */
  u32 slot_8; /* [rsp+0x8] */

  void *ptr_2 = *(u64 *)(ptr_1);
  *(u64 *)(ptr_1 + 24) = (*(u64 *)(ptr_1 + 24) + 1);
  *(u8 *)(ptr_1 + 32) = 0;
  usize v_3 = *(u64 *)(ptr_2 + 24);
  if (*(u64 *)(ptr_2 + 8) == v_3) {
    void *v_5 = ptr_1;
    /* fn_80aa0: calls fn_12a6d0, fn_99217 */
    fn_80aa0(ptr_2 + 8, v_3, 1, 1, 1);
    ptr_1 = v_5;
    v_3 = *(u64 *)(ptr_2 + 24);
  }
  ((u8 *)*(u64 *)(ptr_2 + 16))[v_3] = 123;
  *(u64 *)(ptr_2 + 24) = (v_3 + 1);
  *(u64 *)(ptr_2 + 32) = (*(u64 *)(ptr_2 + 32) + 1);
  slot_0 = ptr_1;
  slot_8 = 1;
  /* fn_15bf60: calls fn_46795d, fn_80aa0, fn_15f100 */
  /* &slot_0 passes the object stored above: slot_0 = ptr_1, slot_8 = 1 */
  unk64 v_4 = fn_15bf60(&slot_0, "elapsed", 7, arg_0 + 48);
  if (v_4 != 0) {
    /* ... */
  }
  /* fn_158e60: calls fn_46795d, fn_80aa0, fn_15f100 */
  v_4 = fn_158e60(&slot_0, "searches", 8, arg_0);
  if (v_4 != 0) {
    /* ... */
  }
  /* fn_158e60: calls fn_46795d, fn_80aa0, fn_15f100 */
  v_4 = fn_158e60(&slot_0, "searches_with_match", 19, arg_0 + 8); /* @xref_slice_target */
  /* ... */
}
```

```stderr
xref: load 2.5ms, total 154.4ms
```
<!-- /xref -->

`--only-paths-to ADDR` keeps only the basic blocks from which `ADDR` can be
reached, here the call that serializes `searches_with_match`. The target is
marked `/* @xref_slice_target */`, branches that cannot lead to it are reduced to
`/* ... */`, and everything after it is dropped, which makes long functions
readable when you care about one call.

### Several functions to files

<!-- xref:run -->
```console
$ xref -b rg c 0x1835f0 0x183750 --out out
```

```c output
out/0x1835f0.c  2210 bytes  111.3ms
out/0x183750.c  2058 bytes  97.8ms
```

```stderr
xref: load 2.7ms, total 115.7ms
```
<!-- /xref -->

With `--out DIR` each function goes to `DIR/<start>.c`, decompiled in parallel;
stdout lists the files, sizes and times. Without `--out`, several addresses are
printed one after another.

### Recognised library code

chrono's `NaiveDateTime::and_utc().timestamp_millis()` is usually inlined as a
dozen lines of date arithmetic: the year from the packed date (`date >> 13`),
leap-year divisions written as multiplications (`* 0x51eb851f`, `* 0x5b5`),
`days * 0x15180 + secs`, then `* 1000 + nanos * 0x431bde83 >> 50`. The result
line is followed by a comment naming what it is and its three inputs:

```c
i64 v_23 = ((v_21 * 1000) + v_22);
/* ms = timestamp_millis(date v_7, secs v_8, nanos v_9): chrono NaiveDateTime, (days * 86400 + secs) * 1000 + nanos / 1000000 */
```

`date` is the packed `year << 13 | ordinal << 4 | flags` word, `secs` the
seconds of the day and `nanos` the fraction, as read where the arithmetic
starts.

### A Windows x64 function

Code in a PE32+ image is read with the Microsoft x64 calling convention:
integer arguments in `rcx`, `rdx`, `r8` and `r9`, then the stack past a 32-byte
shadow area. `dispatch(int which, int value)` in `app.exe`
(`tests/fixtures/pe`) takes `ecx` and `edx`; see [PE32+ inputs](../pe.md).

<!-- xref:run max=20 -->
```console
$ xref -b app.exe c 0x140001030
```

```c output
/*
 * dispatch — 0x140001030..0x14000108b (91 bytes, 0 direct callers; PE export)
 *   params:
 *     arg_0 (rcx): i32 — signed comparison/arithmetic
 *     arg_1 (rdx): u32 — 32-bit register read
 *   return: unk64 in rax
 */
unk64 dispatch(i32 arg_0, u32 arg_1) {
  usize v_1 = arg_0;
  u64 v_2 = (v_1 * 0x55555556);
  u32 v_3 = (v_2 >> 63);
  u32 v_4 = ((v_2 >> 32) + v_3);
  usize v_5 = (u64)(i64)(i32)(u32)(v_1 - (v_4 * 3));
  u32 v_6 = ((u64 *)fn_140001000)[v_5](arg_1);
  *(u32 *)0x140003000 = *(i8 *)(((u64 *)0x140002000)[(v_6 >> 31)]);
  return scale_by(v_6, 3);
}
```

```stderr
xref: load 270.5µs, total 932.8µs
```
<!-- /xref -->

### A .NET method

In a .NET assembly `c` lifts a method's IL into pseudo-C#, and a portable PDB
next to the assembly gives its source line. `Describe(int which, double size)`
in `Shapes.dll` (`tests/fixtures/dotnet/Shapes.cs`) builds a shape, formats it
inside `try`, `catch` and `finally`, and throws for an unknown kind. Starting
with v0.13.1 its branches read as `if` and `else` instead of labels and
`goto`. See [.NET assemblies](../dotnet.md).

<!-- xref:run max=40 -->
```console
$ xref -b Shapes.dll c 0x40218c
```

```c output
/*
 * Xref.Fixture.Program::Describe  0x40218c  token 0x0600000e
 *   source: /src/Shapes.cs:86 (portable PDB)
 */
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

```stderr
xref: load 274.9µs, total 547.5µs
```
<!-- /xref -->

### A .NET iterator

The C# compiler turns a method with `yield return` into a class whose
`MoveNext` is a state machine. Starting with v0.13.3, `c` of that `MoveNext`
reads as the iterator again. `Bot.Evens(int limit)` in `Plain.dll`
(`tests/fixtures/dotnet/Plain.cs`) yields the even numbers below `limit`:

<!-- xref:run max=30 -->
```console
$ xref -b Plain.dll c 0x402254
```

```c output
/*
 * Xref.Plain.Bot.<Evens>d__4::MoveNext  0x402254  token 0x06000027
 *   source: /src/Plain.cs:80 (portable PDB)
 *   iterator: the state machine of Evens, read back as yield return
 */
virtual bool MoveNext()
{
    int V_1;
    i = 0;
    while (i < limit) {
        if (!(i % 2)) {
            yield return i;
        }
        V_1 = i;
        i = (V_1 + 1);
    }
}
```

```stderr
xref: load 240.7µs, total 500.3µs
```
<!-- /xref -->

### A .NET async method

An `async` method compiles to a state machine too: its `MoveNext` dispatches on
`<>1__state` and suspends at each `await` through the method builder. Starting
with v0.14.0, `c` of that `MoveNext` reads as the async method.
`Worker.Loop(int count)` in `Async.dll` (`tests/fixtures/dotnet/Async.cs`)
awaits once per iteration of a loop:

<!-- xref:run max=30 -->
```console
$ xref -b Async.dll c 0x40273c
```

```c output
/*
 * Xref.Async.Worker.<Loop>d__7::MoveNext  0x40273c  token 0x0600001c
 *   async: the state machine of Loop, read back with await
 */
virtual void MoveNext()
{
    int V_1;
    int V_2;
    int V_4;
    sum = 0;
    i = 0;
    while (i < count) {
        V_2 = await Worker.Fetch(i);
        sum = (sum + V_2);
        V_4 = i;
        i = (V_4 + 1);
    }
    V_1 = sum;
    return V_1;
}
```

```stderr
xref: load 296.4µs, total 599.5µs
```
<!-- /xref -->

### A retry loop around a .NET try block

A `return` in a `try` is a store and a `leave` in IL, and a loop around the block
jumps back from its handler. Starting with v0.14.6, both read as they were
written. `Jumps.Retry(int n)` in `Flow.dll` (`tests/fixtures/dotnet/Flow.cs`)
divides until it succeeds:

<!-- xref:run max=30 -->
```console
$ xref -b Flow.dll c 0x40266c
```

```c output
/*
 * Xref.Flow.Jumps::Retry  0x40266c  token 0x06000015
 */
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

```stderr
xref: load 266.3µs, total 511.7µs
```
<!-- /xref -->

### A condition on a bit test

Compilers test a value against a small set with `bt` and a mask. Starting with
v0.14.6, the condition reads as that test. `is_space` in
`tests/fixtures/native/code.c` compares its argument with a space, a tab and two
line ends:

<!-- xref:run max=30 -->
```console
$ xref -b code.x86_64.elf c 0x201630
```

```c output
/*
 * is_space — 0x201630..0x201657 (39 bytes, 0 direct callers; ELF symbol)
 *   params:
 *     arg_0 (rdi): u32 — 32-bit register read
 *   return: unk64 in rax
 */
unk64 is_space(u32 arg_0) {
  if (arg_0 <= 32) {
    u32 v_1 = 1;
    if (((0x100000600 >> (arg_0 & 63)) & 1) != 0) {
      return v_1;
    }
    return (u8)arg_0 == 13;
  }
  return (u8)arg_0 == 13;
}
```

```stderr
xref: load 106.7µs, total 916.3µs
```
<!-- /xref -->

### An AArch64 function

On an aarch64 ELF or arm64 Mach-O, `c` lifts the code under AAPCS64: `x0` to
`x7` carry the arguments and `x0` the result. `same_checked(x)` in
`tests/fixtures/arm64/same.rs` returns `x * 2` and panics when `x` is over
100. See [ARM64 code analysis](../arm64.md).

<!-- xref:run max=20 -->
```console
$ xref -b same.aarch64.elf c 0x10a4c
```

```c output
/*
 * same_checked — 0x10a4c..0x10a7c (48 bytes; arm64, AAPCS64)
 *   params: arg_0 (w0): u32
 *   return: u64 (x0)
 */
u64 same_checked(u32 arg_0) {
  if (arg_0 <= 0x64) {
    return arg_0 << 1;
  }
  fn_10ff0("value too largetests/fixtures/arm64/same.rs", 0x1f, 0x21910);
}
```

```stderr
xref: load 80.5µs, total 274.2µs
```
<!-- /xref -->

### A 32-bit x86 function

In a PE32 or ELF32 i386 image the arguments are on the stack, 4 bytes each.
`weigh(int mass, int scale)` in `tests/fixtures/i386/app.c` is `stdcall`: it
pops its two arguments with `ret 8`, and the header names the convention. See
[32-bit x86 input](../i386.md).

<!-- xref:run max=20 -->
```console
$ xref -b app.i386.elf c 0x4013e0
```

```c output
/*
 * weigh — 0x4013e0..0x4013f5 (21 bytes, 1 direct caller; ELF symbol)
 *   convention: stdcall (the callee pops 8 bytes)
 *   params:
 *     arg_0 (stack +0x0): unk32 — caller stack argument
 *     arg_1 (stack +0x4): unk32 — caller stack argument
 *   return: u32 in eax (consumed by 1/1 direct call site)
 */
u32 weigh(unk32 arg_0, unk32 arg_1) {
  usize v_1 = arg_0;
  sink = v_1;
  return (v_1 * 5 + arg_1);
}
```

```stderr
xref: load 62.4µs, total 812.2µs
```
<!-- /xref -->

### Calls through a table of functions

`read_pair` in `tests/fixtures/native/ops.c` calls `s->ops->read(s, first, 8)`. The code
sets only `edx` before the first call, because `s` and `first` are in their registers
already. `meter` stores the double that such a call returns:

<!-- xref:run max=30 -->
```console
$ xref -b ops.x86_64.so c 0x1570 0x1640
```

```c output
/*
 * read_pair — 0x1570..0x15a3 (51 bytes, 0 direct callers; ELF symbol)
 *   params:
 *     arg_0 (rdi): const void * — reads +0x0 (8B)
 *     arg_1 (rsi): unk64 — 64-bit register (signedness unconstrained)
 *     arg_2 (rdx): unk64 — 64-bit register (signedness unconstrained)
 *   return: unk64 in rax
 */
unk64 read_pair(const void *arg_0, unk64 arg_1, unk64 arg_2) {
  unk64 v_1 = *(u64 *)(*(u64 *)(arg_0) + 8)(arg_0, arg_1, 8);
  return (*(u64 *)(*(u64 *)(arg_0) + 8)(arg_0, arg_2, 8) + v_1);
}
/*
 * meter — 0x1640..0x1659 (25 bytes, 0 direct callers; ELF symbol)
 *   params:
 *     arg_0 (rdi): void * — writes +0x8 (8B)
 *   return: void (no return path sets rax)
 */
void meter(void *arg_0) {
  const void *ptr_1 = *(u64 *)(arg_0);
  f64 fp_164f = *(u64 *)(*(u64 *)(ptr_1) + 8)(ptr_1, 2);
  *(f64 *)(arg_0 + 8) = fp_164f;
  return;
}
```

```stderr
xref: load 70.2µs, total 719.9µs
```
<!-- /xref -->

### A part of a register

`low_half` in `tests/fixtures/native/widths.c` stores its 64-bit argument and compares the
low half of it (`cmp edi, 5`). `low_byte` compares one byte of a value (`cmp cl, 7`), and
`long_text` reads only the low half of what `measure` returns, so the variable has 32 bits:

<!-- xref:run max=40 -->
```console
$ xref -b widths.x86_64.elf c 0x201290 0x2012b0 0x201320
```

```c output
/*
 * low_half — 0x201290..0x2012a3 (19 bytes, 0 direct callers; ELF symbol)
 *   params:
 *     arg_0 (rdi): unk64 — 64-bit register (signedness unconstrained)
 *   return: u32 in rax
 */
u32 low_half(unk64 arg_0) {
  *(u64 *)0x202360 = arg_0;
  return (2 - ((u32)arg_0 < 5));
}
/*
 * low_byte — 0x2012b0..0x2012c4 (20 bytes, 0 direct callers; ELF symbol)
 *   params:
 *     arg_0 (rdi): const void * — reads +0x0 (4B)
 *   return: u32 in rax
 */
u32 low_byte(const void *arg_0) {
  unk64 v_1 = *(u32 *)(arg_0);
  *(u64 *)0x202360 = v_1;
  return (((u8)v_1 != 7) + 1);
}
/*
 * long_text — 0x201320..0x201335 (21 bytes, 0 direct callers; ELF symbol)
 *   params:
 *     arg_0 (rdi): unk64 — 64-bit register (signedness unconstrained)
 *   return: u32 in rax
 */
u32 long_text(unk64 arg_0) {
  i32 v_1 = measure(arg_0);
  if (v_1 >= 81) {
    *(u32 *)0x202368 = v_1;
  }
  return 0;
}
```

```stderr
xref: load 76.8µs, total 749.5µs
```
<!-- /xref -->

### Casts that keep the value

A listing has a cast where C would compute something else than the instructions. `half` in
`tests/fixtures/native/calls.c` adds the low half of what `size` returns to its argument
(`call size; mov eax, eax`), and `word` adds 16 bits of what `low` returns. `before` reads the
sign of a difference (`cmp dil, sil; setns al`), which can overflow, so it is no comparison:

<!-- xref:run max=40 -->
```console
$ xref -b calls.x86_64.elf c 0x201450 0x201460 0x201540
```

```c output
/*
 * half — 0x201450..0x201460 (16 bytes, 0 direct callers; ELF symbol)
 *   params:
 *     arg_0 (rdi): unk64 — 64-bit register (signedness unconstrained)
 *   return: unk64 in rax
 */
unk64 half(unk64 arg_0) {
  return ((u32)size(arg_0) + arg_0);
}
/*
 * word — 0x201460..0x201472 (18 bytes, 0 direct callers; ELF symbol)
 *   params:
 *     arg_0 (rdi): u32 — 32-bit register read
 *     arg_1 (rsi): u32 — 32-bit register read
 *   return: unk64 in rax
 */
unk64 word(u32 arg_0, u32 arg_1) {
  u32 v_1 = arg_0;
  u32 v_2 = low(arg_0, arg_1);
  return ((u64)(u16)v_2 + v_1);
}
/*
 * before — 0x201540..0x201549 (9 bytes, 0 direct callers; ELF symbol)
 *   params:
 *     arg_0 (rdi): u8 — 8-bit register read
 *     arg_1 (rsi): u8 — 8-bit register read
 *   return: u8 in rax
 */
u8 before(u8 arg_0, u8 arg_1) {
  return (i8)(arg_0 - arg_1) >= 0;
}
```

```stderr
xref: load 76.8µs, total 786.1µs
```
<!-- /xref -->

### Numbers in floating point

`less` in `tests/fixtures/native/simd.c` is `x < y ? 1.5 : y`. The compiler makes a mask of the
comparison and joins the two numbers with it, without a branch. `sizes` adds up absolute values,
with the mask for the sign loaded in front of the loop:

<!-- xref:run max=60 -->
```console
$ xref -b simd.x86_64.elf c 0x2015a0 0x201640
```

```c output
/*
 * less — 0x2015a0..0x2015ba (26 bytes, 0 direct callers; ELF symbol)
 *   params:
 *     arg_f0 (xmm0): f64 — scalar SSE argument read before written
 *     arg_f1 (xmm1): f64 — scalar SSE argument read before written
 *   return: f64 in xmm0 (scalar SSE result on every return path)
 */
f64 less(f64 arg_f0, f64 arg_f1) {
  return (arg_f0 < arg_f1 ? 1.5 : arg_f1);
}
/*
 * sizes — 0x201640..0x201676 (54 bytes, 0 direct callers; ELF symbol)
 *   params:
 *     arg_0 (rdi): const u64 * — dereferenced by load
 *     arg_1 (rsi): i64 — signed comparison/arithmetic
 *   return: f64 in xmm0 (scalar SSE result on every return path)
 */
f64 sizes(const u64 *arg_0, i64 arg_1) {
  f64 zmm0;

  zmm0 = 0;
  if ((i64)arg_1 > 0) {
    usize v_1 = 0;
    do {
      f64 fp_201669 = (zmm0 + fabs(((f64 *)arg_0)[v_1]));
      v_1 = (v_1 + 1);
      zmm0 = fp_201669;
    } while (arg_1 != v_1);
  }
  return zmm0;
}
```

```stderr
xref: load 80.5µs, total 964.9µs
```
<!-- /xref -->

### Constants behind a register

Free Pascal reads its constants through a register. This is `Frexp` of its runtime, which takes a
number apart: the absolute value, 0.5 and 1.0 stand where the code loads their addresses:

<!-- xref:run max=45 -->
```console
$ xref -b items.x86_64.elf c 0x4047f0
```

```c output
/*
 * fn_4047f0 — 0x4047f0..0x404891 (161 bytes, 0 direct callers; synthetic FDE entry)
 *   params:
 *     arg_0 (rdi): void * — writes +0x0 (8B)
 *     arg_1 (rsi): void * — writes +0x0 (4B)
 *     arg_f0 (xmm0): f64 — scalar SSE argument read before written
 *   return: void * in rax; xmm0 still holds the f64 that was stored
 */
void *fn_4047f0(void *arg_0, void *arg_1, f64 arg_f0) {
  *(u32 *)(arg_1) = 0;
  f64 fp_404804 = fabs(arg_f0);
  if (fp_404804 < 0.5) {
    while (1) {
      f64 fp_404841 = fabs(arg_f0);
      if (isnan(fp_404841)) break;
      if (fp_404841 >= 0.5) {
        *(f64 *)(arg_0) = arg_f0;
        return arg_0; /* xmm0 = arg_f0 (f64) */
      }
      f64 fp_40482f = (arg_f0 * 2.0);
      *(u32 *)(arg_1) = (*(u32 *)(arg_1) - 1);
      arg_f0 = fp_40482f;
    }
    *(f64 *)(arg_0) = arg_f0;
    return arg_0; /* xmm0 = arg_f0 (f64) */
  }
  while (1) {
    f64 fp_404879 = fabs(arg_f0);
    if (!(fp_404879 > 1.0)) {
      *(f64 *)(arg_0) = arg_f0;
      return arg_0; /* xmm0 = arg_f0 (f64) */
    }
    f64 fp_404867 = (arg_f0 * 0.5);
    *(u32 *)(arg_1) = (*(u32 *)(arg_1) + 1);
    arg_f0 = fp_404867;
  }
}
```

```stderr
xref: load 666.1µs, total 2.1ms
```
<!-- /xref -->

### The x87 unit

32-bit code without SSE computes on the stack of the x87 unit, and on x86-64 a `long double` does.
`both` in `tests/fixtures/native/x87.c` is `third(x) + third(y) * z` with a `double`, a `float` and
an `int`, and `sum` adds up an array. A number has the type `f80` while it is on that stack:

<!-- xref:run max=70 -->
```console
$ xref -b x87.i386.elf c 0x401330 0x401460
```

```c output
/*
 * both — 0x401330..0x401367 (55 bytes, 0 direct callers; ELF symbol)
 *   convention: cdecl
 *   params:
 *     arg_0 (stack +0x0): f64 — caller stack argument
 *     arg_2 (stack +0x8): f32 — caller stack argument
 *     arg_3 (stack +0xc): unk32 — caller stack argument
 *   return: f80 in st(0) (one value is on the x87 stack at every return)
 */
f80 both(f64 arg_0, f32 arg_2, unk32 arg_3) {
  f64 slot_0; /* [esp+0x0] */
  u32 slot_c; /* [esp+0xc] */
  f64 slot_10; /* [esp+0x10] */

  u32 v_1 = arg_3;
  slot_0 = arg_0;
  slot_10 = third(arg_0);
  slot_0 = arg_2;
  f80 fp_40134f = third(arg_2);
  slot_c = v_1;
  return ((fp_40134f * (i32)slot_c) + slot_10);
}
/*
 * sum — 0x401460..0x401489 (41 bytes, 0 direct callers; ELF symbol)
 *   convention: cdecl
 *   params:
 *     arg_0 (stack +0x0): unk32 — caller stack argument
 *     arg_1 (stack +0x4): unk32 — caller stack argument
 *   return: f80 in st(0) (one value is on the x87 stack at every return)
 */
f80 sum(unk32 arg_0, unk32 arg_1) {
  f80 x87_0;

  i32 v_1 = arg_1;
  x87_0 = 0.0;
  if (v_1 > 0) {
    u64 *ptr_2 = arg_0;
    usize v_3 = 0;
    x87_0 = 0.0;
    do {
      f80 fp_401480 = (x87_0 + ((f64 *)ptr_2)[v_3]);
      v_3 = (v_3 + 1);
      x87_0 = fp_401480;
    } while (v_1 != v_3);
  }
  return x87_0;
}
```

```stderr
xref: load 60.5µs, total 845.3µs
```
<!-- /xref -->

### Position-independent 32-bit code

32-bit code cannot name data by its distance from the instruction. With `-fpic` a function asks for its
own address first, `call next; next: pop eax` from clang and a call of `__x86.get_pc_thunk.ax` from GCC,
and counts everything from the global offset table. `c` computes these addresses, so the listing names
strings, variables, imports and the arms of a `switch` as it does for other code. `say` and `choose` are
from `tests/fixtures/native/position.c`, built as a shared library:

<!-- xref:run max=70 -->
```console
$ xref -b position.i386.so c 0x15e0 0x1670
```

```c output
/*
 * say — 0x15e0..0x1619 (57 bytes, 0 direct callers; ELF symbol)
 *   convention: cdecl
 *   params:
 *     arg_0 (stack +0x0): unk32 — caller stack argument
 *   return: unk32 in eax
 */
unk32 say(unk32 arg_0) {
  u32 slot_0; /* [esp+0x0] */
  u32 slot_4; /* [esp+0x4] */

  slot_4 = arg_0;
  slot_0 = "value: %d";
  /* [PLT] printf */
  printf("value: %d", arg_0);
  slot_0 = "done";
  /* [PLT] puts */
  return puts("done");
}
/*
 * choose — 0x1670..0x16bd (77 bytes, 0 direct callers; ELF symbol)
 *   convention: cdecl
 *   params:
 *     arg_0 (stack +0x0): unk32 — caller stack argument
 *   return: u32 in eax
 */
u32 choose(unk32 arg_0) {
  u32 v_2; /* eax */

  usize v_1 = arg_0;
  if (v_1 > 5) {
    v_2 = 1;
    return v_2;
  }
  v_2 = 11;
  switch (v_1) { // table 0x378
    case 0 (0x0):
      return *(u32 *)(own);
    case 1 (0x1):
      return v_2;
    case 2 (0x2):
      return hidden;
    case 3 (0x3):
      return 77;
    case 4 (0x4):
      return 36;
    case 5 (0x5):
      return 0xfffffffc;
  }
}
```

```stderr
xref: load 71.4µs, total 882.7µs
```
<!-- /xref -->

### Two calls, one place

32-bit code passes arguments on the stack, and two calls in one function use the same places. `both` in
`tests/fixtures/native/passed.c` is `first(n ^ 5, x) + last(x, n + 8)`. The first call has the upper half of
the `double` at `[esp+8]`, and the second one has an `int` there:

<!-- xref:run max=40 -->
```console
$ xref -b passed.i386.elf c 0x401340
```

```c output
/*
 * both — 0x401340..0x401383 (67 bytes, 0 direct callers; ELF symbol)
 *   convention: cdecl
 *   params:
 *     arg_0 (stack +0x0): f64 — caller stack argument
 *     arg_2 (stack +0x8): unk32 — caller stack argument
 *   return: f80 in st(0) (one value is on the x87 stack at every return)
 */
f80 both(f64 arg_0, unk32 arg_2) {
  unk64 slot_0; /* [esp+0x0] */
  f64 slot_4; /* [esp+0x4] */
  f64 slot_18; /* [esp+0x18] */
  f64 slot_20; /* [esp+0x20] */

  slot_18 = arg_0;
  u32 v_1 = arg_2;
  slot_4 = arg_0;
  slot_0 = (v_1 ^ 5);
  slot_20 = first((v_1 ^ 5), arg_0);
  *(u32 *)((u8 *)&slot_4 + 4) = (v_1 + 8);
  f80 fp_40136c = slot_18;
  slot_0 = f64_bits(fp_40136c);
  return (last(fp_40136c, (v_1 + 8)) + (f80)slot_20);
}
```

```stderr
xref: load 58.5µs, total 874.6µs
```
<!-- /xref -->

The assignments to `slot_` variables are the stores of the code. A call has the value itself, or the variable
when a load behind another call or store could give something else.

### A division by a constant

Compilers multiply by a magic number when the divisor is a constant. `level` in
`tests/fixtures/native/pushed.s` does so in one arm of a `switch`, with a value that another arm changes:

<!-- xref:run max=40 -->
```console
$ xref -b pushed.x86_64.elf c 0x2017b1
```

```c output
/*
 * level — 0x2017b1..0x2017e7 (54 bytes, 0 direct callers; ELF symbol)
 *   params:
 *     arg_0 (rdi): u32 — 32-bit register read
 *     arg_1 (rsi): u32 — 32-bit register read
 *     arg_2 (rdx): u32 — 32-bit register read
 *   return: u32 in rax
 */
u32 level(u32 arg_0, u32 arg_1, u32 arg_2) {
  u32 v_1 = arg_2;
  if (arg_1 > 3) {
    return (v_1 + arg_1);
  }
  switch (arg_1) { // table 0x2001b0
    case 0 (0x0):
      v_1 = (arg_0 >> 7);
      return (v_1 + arg_1);
    case 1 (0x1):
      v_1 = (v_1 / 11);
      return (v_1 + arg_1);
    case 2 (0x2):
      v_1 = (v_1 + 9);
      return (v_1 + arg_1);
    case 3 (0x3):
      v_1 = (v_1 ^ 77);
      return (v_1 + arg_1);
  }
}
```

```stderr
xref: load 53.8µs, total 1.0ms
```
<!-- /xref -->

The multiplication by `0xba2e8ba3` and the shift by 35 in `case 1` are `v_1 / 11`. Up to v0.14.16 the listing
had `arg_0 / 1408` there: `arg_0 >> 7`, the value from `case 0`, divided by 11.

### A `switch` in a loop

When the value of a `switch` does not change in a loop, a compiler reads the jump table in front of the loop
and keeps the address of the arm in a register. `turns` in `tests/fixtures/native/pushed.s` does that:

<!-- xref:run max=50 -->
```console
$ xref -b pushed.x86_64.elf c 0x2018f0
```

```c output
/*
 * turns — 0x2018f0..0x20191b (43 bytes, 0 direct callers; ELF symbol)
 *   params:
 *     arg_0 (rdi): u32 — 32-bit register read
 *     arg_1 (rsi): unk64 — 64-bit register (signedness unconstrained)
 *     arg_2 (rdx): u32 — 32-bit register read
 *   return: usize in rax
 */
usize turns(u32 arg_0, unk64 arg_1, u32 arg_2) {
  u32 v_1 = arg_1; /* rsi */

  usize v_2 = arg_2;
  if (v_1 == 0) {
    return v_2;
  }
  usize v_3 = 0x2001d0;
  i64 v_6 = (arg_0 & 3);
  usize v_4 = v_6;
  while (1) {
    switch (v_4) { // table 0x2001d0
      case 0 (0x0):
        v_2 = (u32)(v_2 + 9);
        break;
      case 1 (0x1):
        v_2 = (v_2 ^ v_1);
        break;
      case 2 (0x2):
        v_2 = (u32)(v_2 * 3);
        break;
      case 3 (0x3): break;
    }
    v_1 = (v_1 - 1);
    if (v_1 == 0) {
      return v_2;
    }
  }
}
```

```stderr
xref: load 68.0µs, total 916.9µs
```
<!-- /xref -->

The index is `arg_0 & 3`, and `v_4` has it in the loop. v0.14.15 to v0.14.17 declared `v_4` and never set it.

### A conditional move behind a comparison

A `cmov` can take the flags of a comparison from the block before, and the code can change an operand of that
comparison before the result is stored. `limit` in `tests/fixtures/native/pushed.s` does both:

<!-- xref:run max=40 -->
```console
$ xref -b pushed.x86_64.elf c 0x20191b
```

```c output
/*
 * limit — 0x20191b..0x201945 (42 bytes, 0 direct callers; ELF symbol)
 *   params:
 *     arg_0 (rdi): u32 — 32-bit register read
 *     arg_1 (rsi): u16 — 16-bit register read
 *     arg_2 (rdx): u32 — 32-bit register read
 *   return: u32 in rax
 */
u32 limit(u32 arg_0, u16 arg_1, u32 arg_2) {
  u32 v_1 = arg_0;
  u32 v_2 = arg_2;
  if (v_1 != v_2) {
    u32 v_3 = (v_1 < v_2 ? v_1 : 11);
    v_2 = ((i16)arg_1 + 255);
    v_1 = v_3;
  }
  return (v_1 * v_2);
}
```

```stderr
xref: load 51.9µs, total 904.3µs
```
<!-- /xref -->

`v_3` keeps the choice, because `v_2` changes in the next line. Up to v0.14.18 the listing had the choice behind
that line and tested the new value.

### A string instruction

`append` in `tests/fixtures/native/strings.c` copies bytes with `rep movsb` and writes a 0
behind them, and `length` looks for that 0 with `repne scasb`. The registers of the addresses
are pointers in the signature, and the ones that the instruction leaves have their values:

<!-- xref:run max=40 -->
```console
$ xref -b strings.x86_64.elf c 0x201230 0x201250
```

```c output
/*
 * length — 0x201230..0x201246 (22 bytes, 1 direct caller; ELF symbol)
 *   params:
 *     arg_0 (rdi): const u8 * — dereferenced by load
 *   return: unk64 in rax (consumed by 1/1 direct call site)
 */
unk64 length(const u8 *arg_0) {
  return strlen(arg_0);
}
/*
 * append — 0x201250..0x20125c (12 bytes, 1 direct caller; ELF symbol)
 *   params:
 *     arg_0 (rdi): u8 * — dereferenced by store
 *     arg_1 (rsi): const u8 * — dereferenced by load
 *     arg_2 (rdx): unk64 — 64-bit register (signedness unconstrained)
 *   return: void (rax proven unread at 1 direct call site)
 */
void append(u8 *arg_0, const u8 *arg_1, unk64 arg_2) {
  /* rep movsb [rdi], [rsi]; rcx = arg_2, rsi = arg_1, rdi = arg_0 */
  u8 *ptr_1 = (arg_0 + arg_2);
  *(u8 *)(ptr_1) = 0;
  return; /* callers ignore rax */
}
```

```stderr
xref: load 77.8µs, total 1.1ms
```
<!-- /xref -->

## Arguments and results of calls

Starting with v0.14.8 `c` finds more of what a call passes and returns:

- **Registers.** For a callee without code in the file, such as a function pointer or an
  import, the arguments are the registers set for the call and all before the last of
  them. One that nothing has written still holds the function's own parameter. When no
  register is set and the call goes through a table read from the first parameter, that
  object is passed. The register that held only the address of the table is no argument,
  and neither is one behind a place that nothing fills: `rcx` without `rdx` is left over
  (v0.14.9). When the note behind the call names the methods it can reach, the call has no
  more arguments than they read. A method that hands its own parameters on without touching
  them has them in the call when every method in the note reads them (v0.14.10).
- **The stack.** Values stored at `[rsp+N]` stand in the call as many as the callee reads:
  every argument after the fourth on Windows x64, records passed by value on Linux.
- **Parts of a stack argument.** A read of a small field prints as a part of its 8 bytes:
  `(u16)arg_8`, `(u8)(arg_8 >> 24)`, `(i32)(arg_8 >> 32)`. Its address is `&arg_8`. Functions
  without a frame have their stack arguments too.
- **Floating point.** An xmm register that is set and not read before the call is an
  argument, loaded with `movsd` or `movq`. When the code behind the call reads `xmm0` first, the call has returned a
  number, which gets a name such as `fp_201b77`.
- **Kept registers.** What a callee does not change keeps its value over the call.
  Registers that a function only saves for its caller are no statements and no arguments.
- **No result.** A function that never sets a result register is `void`.

Other forms that a listing can have:

- `f64_bits(x)` and `f64_from_bits(v)` are the 64 bits of a double, moved without a
  conversion; `low64(x)` is the low half of a vector register. `f80_from_bits(low, high)` is a `long double`
  that the code pushes as its 64 bits of mantissa and the 16 bits above them (v0.14.16).
- `bits_1dbcb` are 8 bytes that only pass through an xmm register.
- `(a < b ? c : d)` is also what a compiler makes with `cmpltsd`, `andpd`, `andnpd` and `orpd`,
  or with `vblendvpd`. `fabs(x)`, `-x` and `copysign(x, y)` stand for masks of the sign, also when
  the mask is loaded in front of a loop. `f64_from_bits(-(u64)(a < b))` is such a mask itself
  (v0.14.12). The mask and other constants are found through a register too, as Free Pascal reads
  them: `lea rdx, [mask]; andpd xmm1, [rdx]` (v0.14.13). The `lea` can stand in front of a loop, and
  the address can come as a number, `mov edx, offset mask` (v0.14.14).
- `f80` is a `long double` of 80 bits, and `x87_0`, `x87_1` are the places of the x87 stack from the
  bottom, for values that live over the end of a block. `(f80)*(f64 *)(p) * *(f64 *)(q)` has the cast
  because C would compute it with 53 bits of precision and the unit does it with 64. Constants have
  as many digits as they need, `3.1415926535897932385L`, and `fldpi` is `M_PIl` (v0.14.14).
- `scalbl(x, truncl(y))` is `fscale`, which takes an exponent of any size. With an exponent of 32 bits
  it is `ldexpl(x, n)` (v0.14.15).
- `cc_b_401317 = v_1 < 10;` names a condition that depends on the way the code came: two blocks leave the
  flags for one `cmovb` or jump behind them, and each says what the condition is (v0.14.15).
- `u32 ret_2013f0 = change(arg_0);` is a call that stands in an expression with a load from memory or with
  another call. C does not say which of them comes first, so the call has a line of its own (v0.14.15).
- `slot_m4 = arg_0;` in 32-bit code can be `push`: another block, a call or a store stands between
  the push and the call that takes the value (v0.14.15). The same goes for x86-64 code (v0.14.16).
- `usize old_40137a = v_1;` in front of a `switch` keeps the index, because the code loads something else into
  its register before it jumps (v0.14.16), or stores something else in its place on the stack (v0.14.17).
  `old_5d53ca_at8` is the old value of 4 or 8 bytes inside of a number, here from byte 8 on (v0.14.16).
- `(usize)ptr_1 & 7` and `v_2 + (usize)ptr_1` have the cast because C has no bit operation for a pointer
  and adds no two pointers (v0.14.15). It shifts, multiplies and divides none either: `(usize)ptr_1 << 1` (v0.14.17).
- `(i32)total` is a load with a sign from a global variable that has a name and no type (v0.14.17).
- `switch (((arg_0 * 2) & 6) / 2)` jumps through a table of which the index reaches only every second
  entry, and `switch (v_1 / 4)` through one whose index the code has multiplied before (v0.14.15).
- `(i32)x` for an `fistp` is a cast from C: the code sets the rounding of the control word around
  the store, and the listing leaves the control word out. With another rounding it is
  `llrintl(x)`, `floorl(x)` or `ceill(x)` (v0.14.14).
- `slot_6 = fnstcw();` is the control word itself, where the code does more with it than change the rounding.
  A compiler can leave its upper bits in the register of a byte (v0.14.17).
- `*(u8 *)&slot_8 = (slot_8 ^ 20);` changes one byte of a longer number on the stack, and a later line reads
  all of it (v0.14.18).
- On AArch64, if one path returns the first argument in `x0` unchanged and another writes `w0`, XRef keeps
  all 64 bits of the argument and result. A comparison on `w0` still reads only the low half. The same
  instructions can come from a function declared with `u32` in the source.
- `f64_from_bits(0xfffffffd00000000)` is a constant whose bits are those of a NaN. `NAN` stands for
  `0x7ff8000000000000` alone (v0.14.18).
- `(a > b ? 0 : a < b ? 0x100 : a == b ? 0x4000 : 0x4500)` is the x87 status word after a
  comparison. It prints only where the code does more with it than `sahf` or `test ah, 0x41` in
  front of a jump, which read as `a > b` (v0.14.14).
- `u128 wide_201223 = (*(u128 *)(arg_0) & ((u128)0x7fff... << 64 | 0x7fff...))` is a mask for the sign
  of two doubles or four floats at once. For one number the same instruction is `fabs(x)`
  (v0.14.14).
- `*(u32 *)((u8 *)&slot_18 + 4)` is a part of a number on the stack that the code moves in halves
  (v0.14.14). So is a byte or a word of a whole number: `*(u8 *)&slot_m4 = 7;` leaves the other three
  bytes (v0.14.15).
- `v_1 = (v_1 | 0xc00);` is `or ah, 0xc`: the second byte of a register is a part of its variable
  (v0.14.14).
- `v_1 = rcx; /* after cpuid */` names what an instruction without pseudo-C has left in a register
  (v0.14.14).
- `(f64)(i32)(x)` is a double that `cvttpd2dq` or `cvttsd2si` has cut to a whole number. For a
  NaN and for what does not fit, the processor gives `i32_min`, and C leaves it open.
- `(f32)(x)` in front of an operand keeps the operation in single precision: the variable of the
  register is a `f64`, because it has doubles elsewhere (v0.14.12).
- `((u128)slot_8 << 64 | slot_0)` are two stack slots that the code reads with one move of 16
  bytes. A store of 16 bytes to two slots prints as two lines (v0.14.12).
- `old_2015f0` is what a stack slot had before a store, when a later line still needs it
  (v0.14.12).
- A string instruction is a comment, and the registers behind it have their values:
  `ptr_1 = (arg_0 + arg_2)` after `rep movsb`. `repne scasb` that looks for the end of a text is
  `strlen(arg_0)`. Where the count depends on the memory the line says so:
  `v_1 = rcx; /* after repne scasw */` (v0.14.9).
- An offset behind an address counts bytes: `*(u8 *)(&arg_8 + 3)` is the fourth byte of
  `arg_8`, as `arg_0 + 8` is 8 bytes behind the address in `arg_0`.
- `lhs_201853` is the value that a comparison read before the next instruction changed it.
- `(u32)(c - 48) <= 9` and `(u8)(c + 224) <= 94` compare a sum that wraps at 32 or 8 bits,
  without a sign. C alone would compute both sums as an `int`.
- `(u32)size(arg_0)` is the low half of a result. The code of `size` says how much it returns,
  and there is no cast when that is no more than the code takes (v0.14.10).
- `(i64)n + m` and `(u64)u * 5` are computed in 64 bits, as the instruction does it: C adds two
  `i32` in 32 bits, whatever the sum goes to (v0.14.10).
- `(i32)(a - b) < 0` is the sign of a difference (`cmp a, b; js`). `a < b` differs from it when
  the difference overflows (v0.14.10).
- `((x << 7) | (x >> 25))` is a rotation (v0.14.10).
- `(u32)arg_0 < 5` compares the low half of a variable that can have more, as `cmp edi, 5`
  does. There is no cast where the instructions that set the variable leave the rest 0
  (v0.14.9).
- `/* 0x201d83: the binary tests a constant, 0x201d85..0x201d8a never runs */` stands for a
  branch on a constant in the binary and the code that is left out because of it. With
  `--from`, `--to` or an address in that code the listing keeps it.

## How the listings are checked

`scripts/roundtrip.py` makes random C functions, compiles them for x86-64 and arm64 with `-O0`,
`-O1` and `-O2`, lists them with `c`, compiles the listings and compares the results. A function
that differs prints with its first pair of arguments, its source and its listing (v0.14.10). It
needs clang and `ld.lld`:

```sh
python3 scripts/roundtrip.py target/release/xref 200 7
python3 scripts/roundtrip.py --memory target/release/xref 200 7
python3 scripts/roundtrip.py --numbers target/release/xref 200 7
python3 scripts/roundtrip.py --extended target/release/xref 200 7
python3 scripts/roundtrip.py --flow target/release/xref 200 7
python3 scripts/roundtrip.py --flow-memory target/release/xref 200 7
```

`200` is the number of functions and `7` the seed. There are six kinds, `--extended` since v0.14.14,
`--flow` since v0.14.18 and `--flow-memory` since v0.14.19:

- Without an option the functions mix the widths and the signs of integers, with loops, divisions
  and calls, and run with 1024 pairs of arguments.
- With `--memory` they work with a structure behind a pointer: fields of all widths, an array, and
  copies of two fields. What the structure has afterwards counts, too.
- With `--numbers` they compute with `double` and `float`: comparisons, choices, conversions to
  integers and back, and calls. The arguments include 0.0 and -0.0, infinities and a NaN.
- With `--extended` they compute with a `long double` and with fields of every numeric type, and all
  80 bits of the result count. Only x86-64 has this type, so the check needs a host that runs such
  code: Linux on x86-64, or macOS with Rosetta.
- With `--flow` they nest `switch`, loops and `if`. The arms fall through, return early or leave with a
  `goto`, and a loop has a `break` or a `continue`.
- With `--flow-memory` they do the same with the fields and the array of the structure.

`scripts/roundtrip_globals.py` does the same for code with global variables, tables, `switch` and calls,
starting with v0.14.15. It covers 32-bit code (`--32`) and position-independent code (`--pic`), compares the
globals too, and takes the objects of another compiler with `--objects`. Since v0.14.16 the calls also pass
`float`, `double` and `long double` between integers of 32 and 64 bits. Since v0.14.17 the functions divide by
constants, and `--goto` checks the listings with labels:

```sh
python3 scripts/roundtrip_globals.py --32 --pic target/release/xref 60 7 8 9
```

`60` is the number of functions for each of the seeds behind it. The programs are for Linux. On another
host `--keep DIR` writes them to a folder, to run them elsewhere.

Not in these functions: packed vectors, recursion, structures passed by value, and
fields shorter than 8 bytes in a structure on the stack.

## Limits

- Types are inferred from how values are used, not recovered from debug
  information; `unk64` means the code does not constrain the type.
- `v = total(r); r->a = v; return v;` with a `u8` field `a` can come out as a `u8` function. The code
  stores the low byte and returns, and what stands above it may be a leftover. A caller in the same file
  that reads the whole result settles the type.
- Instructions the lifter does not model are kept as assembly comments, never
  silently dropped. Starting with v0.14.6 the comment says what the registers it
  reads hold (`/* rcl eax, 1; rax = arg_0 */`), and a condition on the flags such an
  instruction leaves prints as `cc_e`, `cc_b` and so on: which test it is, xref does
  not know. Cross-check critical code with `xref asm`. Starting with v0.14.12 this is so for
  vector registers too, `/* paddq xmm0, xmm1; zmm0 = slot_10 */`, and the lines behind the comment
  read `zmm0`, not the value from before it.
- Control flow the structurer cannot express without `goto` uses skip flags;
  `--goto` keeps the original labels instead.
- A call that takes the address of a stack slot (`fn(&slot_130)`) may read more
  than that slot. When the statements right before the call store the slots
  after it, a comment above the call names them with the values they hold
  there: `/* &slot_130 passes the object stored above: slot_130 = slot_60,
  slot_140 = slot_70 */`. Two calls with the same `&slot_130` then show which
  object each one receives.

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.14.19 (the remapped Linux x86-64 release build of be36cdaf, made with the flags of scripts/package-release.sh) on Linux x86-64, on `rg` = ripgrep 14.1.1 (official stripped release); `same.aarch64.elf` = tests/fixtures/arm64/same.aarch64.elf, `same.rs` built for aarch64 Linux; `items.x86_64.elf` = tests/fixtures/pascal/items.x86_64.elf, `items.pas` built with Free Pascal 3.2.2 and copied without `.symtab`; `app.exe` = tests/fixtures/pe/app.exe, `app.c` built for Windows x86-64 with clang 18 and lld-link; `Shapes.dll` = tests/fixtures/dotnet/Shapes.dll, `Shapes.cs` built with the .NET 7 SDK (7.0.317), read with its portable PDB `Shapes.pdb`; `app.i386.elf` = tests/fixtures/i386/app.elf, `app.c` built for i686 Linux with clang 20 and ld.lld; `Plain.dll` = tests/fixtures/dotnet/Plain.dll, `Plain.cs` built with the .NET 7 SDK (7.0.317), read with its portable PDB `Plain.pdb`; `Async.dll` = tests/fixtures/dotnet/Async.dll, `Async.cs` built with the .NET 7 SDK (7.0.317), no PDB; `Flow.dll` = tests/fixtures/dotnet/Flow.dll, `Flow.cs` built with the csc of Mono 6.12; `code.x86_64.elf` = tests/fixtures/native/code.x86_64.elf, `code.c` built for Linux x86-64 with clang and lld; `ops.x86_64.so` = tests/fixtures/native/ops.x86_64.so, `ops.c` built for Linux x86-64 with clang and lld; `simd.x86_64.elf` = tests/fixtures/native/simd.x86_64.elf, `simd.c` built for Linux x86-64 with clang and lld; `strings.x86_64.elf` = tests/fixtures/native/strings.x86_64.elf, `strings.c` built for Linux x86-64 with clang and lld; `calls.x86_64.elf` = tests/fixtures/native/calls.x86_64.elf, `calls.c` built for Linux x86-64 with clang and lld; `widths.x86_64.elf` = tests/fixtures/native/widths.x86_64.elf, `widths.c` built for Linux x86-64 with clang and lld. Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
