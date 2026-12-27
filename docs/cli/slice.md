# xref slice

Backward program slice: minimal pseudo-C statements and branches reaching a target address or text.

Starting with v0.14.7, the slice follows every way through the function, loops included. A value that one
pass of a loop leaves for the next is in it, and so is each `return`, `break`, `continue` or `goto` that
decides whether the target runs.

## Usage

<!-- xref:usage slice -->
```text
xref slice [OPTIONS] <ADDR>
```
<!-- /xref -->

## Arguments and options

<!-- xref:options slice -->
**Arguments**

| Option | Description | Default |
| --- | --- | --- |
| `<ADDR>` | Function address or symbol name. |  |

**Options**

| Option | Description | Default |
| --- | --- | --- |
| `--to <TO>` | Target hex address, call name, field offset, or string substring inside the function. |  |
| `--arch <ARCH>` | The slice of a universal Mach-O to read: `x86_64`, `arm64` or `arm64e`. By default the host's architecture, else the only readable slice. On a thin input it must name its architecture. Environment: `XREF_ARCH`. |  |
| `--to-field <FIELD>` | Target memory field: offset relative to a base register at an instruction address (`+0x10 of rax@0xVA`). |  |
| `--fields` | Rewrite raw pointer offsets as inferred `->f_<off>` field hints before slicing. |  |
| `--goto` | Keep residual labels and gotos in the sliced pseudo-C. |  |
<!-- /xref -->

## Examples

All examples were recorded on public binaries; see [Provenance](#provenance).

### A call in a loop

`drain` in `tests/fixtures/native/queue.c` sends each job of a queue and takes the
next one at the end of the loop. The slice to `send` has `take`, which gives the next
pass its job. The byte count that only `report` gets is not in it:

<!-- xref:run max=30 -->
```console
$ xref -b queue.x86_64.elf slice 0x201280 --to send
```

```text output
/* slice of 0x201280..0x2012c3 -> send (13/25 lines) */
unk64 drain(const void *arg_0) {
  if (arg_0 != 0) {
    const void *ptr_1 = arg_0;
    while (1) {
      send(*(u64 *)(ptr_1), *(u64 *)(ptr_1 + 8));
      const void *v_3 = take(ptr_1);
      ptr_1 = v_3;
      if (v_3 == 0) {
        return /* report(v_2) */;
      }
    }
  }
}
```

```stderr
xref: load 74.9µs, total 999.5µs
```
<!-- /xref -->

### To fn_160bb0

<!-- xref:run max=40 -->
```console
$ xref -b xref.stripped slice 0xc7d60 --to fn_160bb0
```

```text output
/* slice of 0xc7d60..0xc7fbf -> fn_160bb0 (37/130 lines) */
/* objects that its calls get: &slot_28 up to slot_40 */
void fn_c7d60(void *arg_0, const void *arg_1, usize arg_2) {
  u8 slot_28; /* [rsp+0x28], addr-taken */
  usize slot_30; /* [rsp+0x30] */
  unk64 slot_40; /* [rsp+0x40], addr-taken */
  if (arg_2 == 0) {
    return; /* callers ignore rax */
  }
  const void *ptr_1 = arg_1;
  const void *v_2 = arg_1 + arg_2 * 24;
  void *v_4 = &slot_40;
  do {
    const u8 *ptr_6 = *(u64 *)(ptr_1 + 8);
    usize v_7 = *(u64 *)(ptr_1 + 16);
    /* fn_160550: source core/src/str/pattern.rs:1398; calls rust_slice_index_fail, rust_panic_bounds_check */
    fn_160550(v_4, ptr_6, v_7, "goto L_", 7);
    /* fn_124d50: source core/src/str/pattern.rs:1131; calls fn_160bb0, rust_panic_bounds_check */
    fn_124d50(&slot_28, v_4);
    if (slot_28 != 0) {
      usize v_8 = slot_30;
      usize v_9 = (v_8 + 7);
      if (v_9 != 0) {
        if (v_9 < v_7) {
          if ((i8)((u8 *)ptr_6)[v_9] < -64) {
            /* fn_160bb0: noreturn; source core/src/str/mod.rs:486; calls fn_160bc0 */
            fn_160bb0(ptr_6, v_7, v_9, v_7, "src/loops.rs:45:36");
          }
        } else {
          if (v_9 != v_7) {
            /* fn_160bb0: noreturn; source core/src/str/mod.rs:486; calls fn_160bc0 */
            fn_160bb0(ptr_6, v_7, v_9, v_7, "src/loops.rs:45:36");
          }
        }
      }
    }
    ptr_1 = (ptr_1 + 24);
  } while (ptr_1 != v_2);
}
```

```stderr
xref: load 879.8µs, total 12.1ms
```
<!-- /xref -->

### To fn_160bb0 --fields

<!-- xref:run max=40 -->
```console
$ xref -b xref.stripped slice 0xc7d60 --to fn_160bb0 --fields
```

```text output
/* slice of 0xc7d60..0xc7fbf -> fn_160bb0 (37/131 lines) */
/* objects that its calls get: &slot_28 up to slot_40 */
void fn_c7d60(void *arg_0, const void *arg_1, usize arg_2) {
  u8 slot_28; /* [rsp+0x28], addr-taken */
  usize slot_30; /* [rsp+0x30] */
  unk64 slot_40; /* [rsp+0x40], addr-taken */
  if (arg_2 == 0) {
    return; /* callers ignore rax */
  }
  const void *ptr_1 = arg_1;
  const void *v_2 = arg_1 + arg_2 * 24;
  void *v_4 = &slot_40;
  do {
    const u8 *ptr_6 = *(u64 *)(ptr_1 + 8);
    usize v_7 = *(u64 *)(ptr_1 + 16);
    /* fn_160550: source core/src/str/pattern.rs:1398; calls rust_slice_index_fail, rust_panic_bounds_check */
    fn_160550(v_4, ptr_6, v_7, "goto L_", 7);
    /* fn_124d50: source core/src/str/pattern.rs:1131; calls fn_160bb0, rust_panic_bounds_check */
    fn_124d50(&slot_28, v_4);
    if (slot_28 != 0) {
      usize v_8 = slot_30;
      usize v_9 = (v_8 + 7);
      if (v_9 != 0) {
        if (v_9 < v_7) {
          if ((i8)((u8 *)ptr_6)[v_9] < -64) {
            /* fn_160bb0: noreturn; source core/src/str/mod.rs:486; calls fn_160bc0 */
            fn_160bb0(ptr_6, v_7, v_9, v_7, "src/loops.rs:45:36");
          }
        } else {
          if (v_9 != v_7) {
            /* fn_160bb0: noreturn; source core/src/str/mod.rs:486; calls fn_160bc0 */
            fn_160bb0(ptr_6, v_7, v_9, v_7, "src/loops.rs:45:36");
          }
        }
      }
    }
    ptr_1 = (ptr_1 + 24);
  } while (ptr_1 != v_2);
}
```

```stderr
xref: load 813.2µs, total 12.1ms
```
<!-- /xref -->

### To fn_124d50

<!-- xref:run max=40 -->
```console
$ xref -b xref.stripped slice 0xc7d60 --to fn_124d50
```

```text output
/* slice of 0xc7d60..0xc7fbf -> fn_124d50 (19/130 lines) */
/* objects that its calls get: &slot_28 up to slot_40 */
void fn_c7d60(void *arg_0, const void *arg_1, usize arg_2) {
  u8 slot_28; /* [rsp+0x28], addr-taken */
  unk64 slot_40; /* [rsp+0x40], addr-taken */
  if (arg_2 == 0) {
    return; /* callers ignore rax */
  }
  const void *ptr_1 = arg_1;
  const void *v_2 = arg_1 + arg_2 * 24;
  void *v_4 = &slot_40;
  do {
    const u8 *ptr_6 = *(u64 *)(ptr_1 + 8);
    usize v_7 = *(u64 *)(ptr_1 + 16);
    /* fn_160550: source core/src/str/pattern.rs:1398; calls rust_slice_index_fail, rust_panic_bounds_check */
    fn_160550(v_4, ptr_6, v_7, "goto L_", 7);
    /* fn_124d50: source core/src/str/pattern.rs:1131; calls fn_160bb0, rust_panic_bounds_check */
    fn_124d50(&slot_28, v_4);
    ptr_1 = (ptr_1 + 24);
  } while (ptr_1 != v_2);
}
```

```stderr
xref: load 767.5µs, total 10.4ms
```
<!-- /xref -->

### To fn_fb8e0

<!-- xref:run max=40 -->
```console
$ xref -b xref.stripped slice 0x9a8a0 --to fn_fb8e0
```

```text output
/* slice of 0x9a8a0..0x9a97a -> fn_fb8e0 (22/64 lines) */
u8 fn_9a8a0(const void *arg_0, unk64 arg_1, unk64 arg_2) {
  usize v_1 = arg_1; /* rsi */
  const u8 *ptr_9; /* rax */
  unk64 slot_0; /* [rsp+0x0], addr-taken */
  unk64 slot_8; /* [rsp+0x8] */
  if (v_1 == 0) {
    return /* ptr_9 */;
  }
  if (((u64 *)*(u64 *)(arg_0))[v_1] != 1) {
    return /* ptr_9 */;
  }
  const void *ptr_3 = *(u64 *)(arg_0 + 24);
  unk64 v_4 = *(u64 *)(*(u64 *)(arg_0 + 16));
  if (v_1 == v_4 + 2) {
    usize v_5 = (v_4 + 1);
    unk64 v_8 = ((v_5 * 96) + *(u64 *)(ptr_3 + 8));
    slot_8 = arg_2;
    slot_0 = 1;
    /* &slot_0 passes the object stored above: slot_0 = 1, slot_8 = arg_2 */
    ptr_9 = fn_fb8e0(v_8, &slot_0);
  }
}
```

```stderr
xref: load 740.9µs, total 3.9ms
```
<!-- /xref -->

## Reading the output

- The header gives the function, the target and how many of the function's pseudo-C lines the slice keeps (`37/130 lines`).
- The slice has the statements and conditions that decide whether the target runs, and those that set a value it reads.
- A declaration such as `u32 v_5;` can stand for a line that also sets the variable in the full listing. Nothing in the slice reads the value set there.
- `return /* v_7 */;` ends the run. The target does not depend on the value, so the slice does not say where it comes from.
- `v_5 = slot_8;` is left out when `v_5` and `slot_8` hold the same value already. Compilers save a register on the stack before a call and load it back.
- `/* objects that its calls get: &slot_28 up to slot_40 */` says how much of an object on the stack the slice counts. It is there only when the listing has another slot behind that place, so check that the object does not go on (v0.14.8).
- `--fields` adds field-offset hints as in [`c --fields`](c.md).

## Limits

- The slice is static and stays in one function. A call that gets the address of a stack object is taken to read and change it up to the next address that the function takes on the stack, or to the end of its locals (24 bytes before v0.14.8).
- Writes through other pointers are not followed. Use `--to-field` to slice to the accesses of a field.
- A call that never returns, such as a panic, is an ordinary call to the slice: the check in front of it is left out when it only guards the target.

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.14.8 (the remapped Linux x86-64 release build of 48979682, made with the flags of scripts/package-release.sh) on Linux x86-64, on `xref.stripped` = a stripped xref build (the binary of the home-page examples); `queue.x86_64.elf` = tests/fixtures/native/queue.x86_64.elf, `queue.c` built for Linux x86-64 with clang and lld. Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
