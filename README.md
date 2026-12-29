<div align="center">

<img src="docs/logo-banner.svg" alt="XRef (xref)" width="732"/>

<br/><br/>

**English** · [Русский](https://github.com/alex09x/xref/blob/main/readme/README.ru.md) · [简体中文](https://github.com/alex09x/xref/blob/main/readme/README.zh-CN.md) · [Español](https://github.com/alex09x/xref/blob/main/readme/README.es.md) · [Português (Brasil)](https://github.com/alex09x/xref/blob/main/readme/README.pt-BR.md) · [日本語](https://github.com/alex09x/xref/blob/main/readme/README.ja.md) · [Deutsch](https://github.com/alex09x/xref/blob/main/readme/README.de.md) · [Français](https://github.com/alex09x/xref/blob/main/readme/README.fr.md) · [한국어](https://github.com/alex09x/xref/blob/main/readme/README.ko.md) · [العربية](https://github.com/alex09x/xref/blob/main/readme/README.ar.md)

**Ultra Blazing Fast reverse engineering tool for ELF, Mach-O and PE binaries (x86-64, arm64, i386), .NET assemblies and Unity IL2CPP games.**

Find cross-references, recover struct layouts, slice programs, and read structured pseudo-C. Inspect live Linux x86-64 processes using the same static evidence.

Zero-index binary analysis in pure safe Rust (`#![forbid(unsafe_code)]`). Function boundaries come directly from `.eh_frame` unwind tables (with span fallback) and whole-binary queries decode across all CPU cores in milliseconds — even on completely stripped Rust release binaries where symbol tables are empty.

<br/>

[**Interactive Workbench (xrefcode.com)**](https://xrefcode.com) · By [Alexander Panasenko](https://prod.codes/about/)

<br/>

[![GitHub release](https://img.shields.io/github/v/release/alex09x/xref?color=e8c57a&labelColor=1a1d24&style=flat-square)](https://github.com/alex09x/xref/releases)
[![Crates.io](https://img.shields.io/crates/v/xref-code?color=e8c57a&label=crates.io&labelColor=1a1d24&style=flat-square)](https://crates.io/crates/xref-code)
[![DOI](https://img.shields.io/badge/DOI-10.5281%2Fzenodo.23878789-7ef0b3?labelColor=1a1d24&style=flat-square)](https://doi.org/10.5281/zenodo.23878789)
[![CI](https://img.shields.io/github/actions/workflow/status/alex09x/xref/ci.yml?branch=main&color=2ea043&labelColor=1a1d24&style=flat-square)](https://github.com/alex09x/xref/actions)
[![License](https://img.shields.io/badge/license-MIT_%2F_Apache--2.0-e8c57a?labelColor=1a1d24&style=flat-square)](LICENSE-MIT)
[![Rust](https://img.shields.io/badge/rust-edition_2024-dea584?labelColor=1a1d24&style=flat-square)](Cargo.toml)
[![Safety](https://img.shields.io/badge/unsafe-forbidden-2ea043?labelColor=1a1d24&style=flat-square)](Cargo.toml)

<br/>

[**Why**](#why) · [**Install**](#installation) · [**Quick Start**](#quick-start) · [**Live Analysis**](#live-analysis-linux-x86-64) · [**Recorded Examples**](#recorded-examples) · [**CLI Reference**](#command-reference) · [**Architecture**](#architecture) · [**Benchmarks**](#recorded-performance) · [**Limitations**](#scope--limitations) · [**Citation**](#citation)

</div>

---

## Why

Traditional reverse-engineering suites assume one interactive analyst willing to wait minutes for an upfront whole-program database import before asking the first question. Stripped Rust binaries make this worse: symbols are gone, strings are non-NUL `(ptr, len)` slices in `.rodata` pools, and bounds-check panics shatter loops into cold edges that turn naive decompilers into unreadable `goto` spaghetti.

**XRef** (`xref`) is built for fast iterative investigation by both reverse engineers and autonomous AI agents:

- **No upfront index, no stale cache.** Analysis commands map the ELF image in memory, extract exact function ranges from `.eh_frame` unwind records (with automatic span fallback), and scan functions in parallel via `rayon`. `xref field` is the exception: it keeps an optional on-disk index keyed by the input and xref executable contents, and may replay a stored report or ask a background field daemon, both keyed by the canonical file path and its metadata (device, inode, size, modification and change times); any change rebuilds or bypasses them.
- **Native structured typed pseudo-C (`xref c`).** Lifts x86-64 machine code directly to readable C without external tools — recovering immutable `arg_0..arg_5` signatures, SSA live-range webs (`ptr_*`, `v_*`, `slot_*`), element-indexed SIB arrays, 1-operand `128-bit` widening `mul`/`imul`/`div`/`idiv`, multi-precision `adc`/`sbb` carry/borrow chains, signed arithmetic overflow intrinsics, scalar SSE/AVX floating point (`f32`/`f64` parameters, returns and call results), indirect calls through constant vtables listed with the branch condition that selects each target, recognised library code (a `HashMap` entry get-or-compute callee, an inlined chrono `timestamp_millis` named with its inputs), and structured `if`/`else`/`while`/`do-while`/`switch` regions. Starting with v0.14.8, calls show the arguments that stay in a register or stand on the stack, and the doubles that function pointers and imports take and return.
- **Rust-aware stripped binary recovery.** Recognizes stripped Rust runtime helpers (`rust_panic_bounds_check`, `rust_slice_index_fail`, `rust_capacity_overflow`), slices exact `(ptr, len)` `&str` literals, maps `core::panic::Location` (`file:line:col`) descriptors back to original crate paths, and resolves `Display` jump-table arms.
- **Slicing & cross-build diffing (`xref slice`, `xref match`, `xref diff-c`).** Isolates balanced statements and control guards reaching an exact call or instruction IP, relocates shifted stripped functions across builds, and diffs normalized pseudo-C with volatile hex addresses abstracted away. Starting with v0.14.7, a slice follows values through loops: what one pass leaves for the next is in it, and so is every `return`, `break` or `goto` that decides whether the target runs.
- **Serialized field search (`xref field`).** Connects serialized key strings to struct field offsets with instruction witnesses and ranks candidate writer functions, optionally only those writing through a returned, argument or loaded pointer (`--writer-root`). Results are candidates with their evidence, not proof of a source type.
- **Error origins & constant arguments (`xref origin`, `xref callargs`).** `origin` starts from an error message and lists the code that builds it: stores of its enum tag with the matching value, width and layout, inner-to-outer conversions, calls that pass the tag to the store, and the conditions guarding each site. A passed tag is followed through callee-saved copies, spills, stack objects, frame pointers, stack argument slots, copies into records, and the loops that later read those records by value. `callargs` lists every call passing a constant, grouped by callee. Sites are candidates with their evidence.
- **Provenance & typed data (`xref deps`, `xref data`).** Reads the dependency manifest [`cargo-auditable`](https://github.com/rust-secure-code/cargo-auditable) embeds in Rust binaries (`.dep-v0`) and the Go module list (`.go.buildinfo`), with compiler/linker strings and the Build-ID; `data` reads typed values (`u8`..`u64`, `f32`/`f64`, bytes, strings) at a virtual address.
- **Constants, call order & reachability (`xref const`, `xref calls --order`, `xref path`).** `const` finds a value instead of its address: aligned copies of a float, integer or byte string in data with the instructions loading each, immediates with the same bits, and the pieces code compares a byte string in. `calls --order` reduces a large function to its calls inside the loops and conditions around them. `path --to-any` checks which of many targets a function reaches; `--via-vtables` adds `dyn` calls as candidate edges to every vtable method at that slot, marked as such; with no path, it names the indirect calls it could not follow. Starting with v0.14.1, `--via-vtables` also reads arm64 code, where a `dyn` call is `ldr xN, [xM, #off]` followed by `blr xN`. Starting with v0.14.5, `refs ADDR` says whether each hit reads, writes or takes the address, and finds the globals that code linked at a fixed address names by absolute operands. Starting with v0.14.6, a conditional jump to another function is a call in `calls`, `path` and `c`, and a condition after `bt`, `tzcnt` or a locked `cmpxchg` reads as what that instruction tested.
- **Enum variants & serialized keys (`xref variant`, `xref disp --who-serializes`, `xref layout`).** `variant` lists every arm of a jump table with its calls and literals and can name the arms from another dispatcher's table (`--names-from`); `disp --who-serializes` names the key a struct field is serialized under; `layout` lists the constants each field is tested against.
- **Serde wire formats & error enums (`xref schema`, `xref errors`, `xref route`).** `schema` reads what serde's derive macros leave in a binary and prints the shape of each type: fields in declaration order, the ones a short input may leave out and the ones the serializer leaves out, enum variants with their indices and tagging, and what a newtype variant carries; `--diff` compares two builds. `errors` lists every variant of an error enum from one of its messages, with the message template of each, and pairs the rows of two builds. `route` goes from a variant's wire name to the enums holding it, the jump tables that dispatch over them and the handlers of its arm. Starting with v0.14.1, an enum whose variants are renamed to short keys gets its list of keys from the match whose arms call its variants' visitors, so each key stands next to the Rust variant it builds. Starting with v0.14.2, a binary built by an older rustc (1.88 and earlier) gives its variant lists and field names too. Starting with v0.14.4, `schema` also shows what each field holds: the width of a number, an `option`, a list, map or tuple with its elements, or the type that is read there. For a build by rustc 1.101 it reads the field order from the type's derived `Debug`.
- **Copies, execution & build-to-build changes (`xref twins`, `xref run`, `xref changes`).** `twins` lists the other monomorphized copies of a function in the same binary, scored by shared panic locations, strings, control flow and callees. `run` executes one function in an x86-64 interpreter on given registers, memory and stubbed imports and prints what it returns or why it stopped; the input binary itself is never executed. `changes` reads two builds and ranks what differs: serde shapes, error tables, functions whose constants or control flow changed, and functions found in one build only.
- **ARM64 code (`xref refs`, `xref asm`, `xref c`, `xref match`).** Starting with v0.9.0, aarch64 ELF and arm64 Mach-O binaries are decoded too: each `adrp` page is followed to the `add`, load or store that completes the address, calls through stubs and PLT entries are named by their imports, and the search, call-graph, listing and source-line commands give the answers they give on an x86-64 build of the same code. Starting with v0.13.0, `c` and `args` lift AArch64 code under AAPCS64, and `callargs`, `card`, `slice`, `dump`, `diff-c`, `path`, `tree`, `imm`, `disp`, `const`, `istr`, `table`, `match` and `twins` answer on it as well; `match` pairs the functions of an arm64 build with those of an x86-64 build of the same source. Starting with v0.13.1, `c` on AArch64 names no registers: values are declared and typed, the registers read before they are written are the parameters (`x8` as `sret`), stack slots are typed by their accesses, and C++ names are demangled. See [ARM64 code analysis](https://github.com/alex09x/xref/blob/main/docs/arm64.md).
- **Free Pascal, Delphi, debug names & Windows input (`xref classes`, `xref resources`).** Starting with v0.10.0, a binary that kept its DWARF but lost its symbol table takes its function names, ranges and source lines from the DWARF. In a Free Pascal binary, `classes` lists the classes from their VMTs with their fields, properties and virtual slots; `c` names a method's fields (`arg_0->Market->Price`), reads string constants as literals and, when the binary has no symbols at all, names methods from the RTTI; `resources` lists the forms and files in `fpc.resources`. PE32+ x86-64 executables and DLLs are read too. The pseudo-C reads sign and abs masks as `-x` and `fabs(x)`, a multiply by a magic number as `/` or `%`, and x87 code. Starting with v0.11.0, `c` also names the fields inside a record field (`arg_0->Content.Price`) and those of an object cast with `as`. Starting with v0.12.0 it also follows typed-pointer fields (`arg_0->Order->Price`), names field addresses (`&arg_0->Content`) and types a temporary by the assignment that reaches each line. Starting with v0.13.0, Delphi Win64 executables are read the same way: `classes` reads Delphi VMTs, a binary without symbols has its methods named from the class method tables, string constants read as literals, `resources` lists the resource directory and the forms in it, `refs` finds UTF-16 text, and an RTTI address reads `TypeInfo(Name)`. Starting with v0.13.1, the System unit's helpers are named by what their code does (`@AsClass`, `@GetMem`, `@UStrClr` and others), the result of an `as` cast is typed by its class, float constants print as values, and `classes` lists virtual methods and published properties. Starting with v0.13.3, the virtual methods the run-time library declares are named when the class's VMT holds the abstract stub where the declaration puts it (`TThread.Execute`, and the override in a worker class), `System.ErrorAt` and `System.Error` are named, and a double negated with `pxor` reads as `-x`. Starting with v0.14.0, the mangled Free Pascal symbols of `.symtab` read as unit, class and method names (DWARF names win where both exist), `refs` also finds the instructions that hold a text's or an address's value as an immediate, `sym --data` lists global variables and the pseudo-C names them at their addresses, and the object a function returns or a dynamic array holds is typed from DWARF. Starting with v0.14.3, `c --type arg_1=TSettings` states the class of a variable by hand, and the header suggests a class when every offset read through a parameter is one of its fields. Starting with v0.14.5, `classes` also lists the Free Pascal records whose extended RTTI names their fields, with the global variables of each type, and the pseudo-C names the fields of such a global; a virtual call on an object of a known class names that class's method; and `classes --exact` takes a whole name. Starting with v0.14.6, `classes` lists instances of generic classes such as `TList<System.LongInt>`, and the fields of an object that a constructor makes read by name. See [names from DWARF](https://github.com/alex09x/xref/blob/main/docs/dwarf-names.md) and [PE32+ inputs](https://github.com/alex09x/xref/blob/main/docs/pe.md).
- **.NET assemblies & Unity IL2CPP (`xref classes`, `xref c`).** Starting with v0.13.0, a .NET assembly is read through its metadata and IL: types, methods and fields by name, `refs` over the user strings and the `ldstr` loading each, `callers` and `calls` through call tokens, `asm` as IL with resolved operands, and `c` as pseudo-C#. A portable PDB next to the assembly adds source lines and local names, and the native code of a ReadyToRun image is named after the methods it was compiled from. A Unity IL2CPP game's `GameAssembly.dll`, `GameAssembly.dylib` or `libil2cpp.so` takes its method names, generic instances, field offsets and string literals from `global-metadata.dat`, so `classes --fields` lists the layouts and `c` names the fields. Starting with v0.13.1, `c` prints structured C# (`if`/`else`, loops, `foreach`, `switch`), and the common forms of obfuscation are undone without running the assembly: folded constants, proxy stubs read as the methods they forward to, strings decrypted by evaluating the decryptor, and delegate maps an obfuscator builds at run time from an encrypted resource. When an obfuscator decrypts its strings through its own virtual machine, xref runs that runtime statically in its IL evaluator, so the keys and strings come out, and members an obfuscator renamed get names generated from their roles (`set_Price`, `add_Changed`), marked as generated; `stats` says when an assembly looks obfuscated and what is left. Starting with v0.13.3, only a sign an obfuscator alone leaves renames members, and a portable PDB next to the assembly keeps the real names; an iterator's state machine reads as `yield return`; constants read as `true`, `false` and enum members; a static property of a library type reads as a property; and `c --out DIR` and `dump --out DIR` write each method to its own file with the strings decrypted once for all of them. Starting with v0.14.0, `members` lists the assemblies an image carries: the files of a .NET single-file bundle, and the assemblies a resolver decrypts from resources, also from a container that an `AppDomain.ResourceResolve` handler decrypts and decompresses; each opens as a target with `-b APP!NAME`. Method bodies a protector keeps encrypted are restored by running its module initializer in the evaluator, whether it writes them over their stubs or hands them to the JIT from a `compileMethod` hook; decryptor keys a static constructor sets fold; and an async method's state machine reads as `await`. Starting with v0.14.4, what a recovery gave (the method bodies and the assemblies) is kept on disk for the next command, `members --clear-cache` deletes it, and `members --out DIR` writes the assemblies to files. Starting with v0.14.5, `c` keeps a value that was read before a statement changes its source in a temporary, so `items[i++] = x` and obfuscated code read in the order they run; `callers` follows calls through an instance of a generic type; `classes --fields` prints the values of enum members and constants; and a constant next to an enum value reads as its member. Starting with v0.14.6, a `return`, `break` or `continue` inside a `try`, `lock` or `foreach` prints as one, and the code behind the statement stays in the listing; async lambdas and local functions read as `await`; and `callers` also lists the calls through the interface or base method that a method implements or overrides. See [.NET assemblies](https://github.com/alex09x/xref/blob/main/docs/dotnet.md) and [Unity IL2CPP](https://github.com/alex09x/xref/blob/main/docs/il2cpp.md).
- **32-bit x86 & universal binaries (`xref c`, `xref args`, `--arch`).** Starting with v0.13.0, PE32 and ELF32 i386 images load: the search, call-graph and listing commands decode 32-bit code, and `c` and `args` read cdecl, stdcall, fastcall and thiscall functions, telling them apart by `ret N` and by the registers a function reads first. A universal (fat) Mach-O is read one slice at a time, chosen with `--arch`, and an x86-64 Mach-O with compact unwind only takes its function ranges from its function starts. Starting with v0.13.1, a PE32 import thunk is a function of its own, and a call through it prints the import with its arguments. See [32-bit x86 input](https://github.com/alex09x/xref/blob/main/docs/i386.md) and [universal binaries](https://github.com/alex09x/xref/blob/main/docs/macho.md#universal-binaries).
- **Structured output for agents (`xref query`, `xref mcp`).** Versioned JSON for one immutable image: `info` starts with a first-contact triage (language, toolchains, embedded dependencies, ready-to-run next queries), every answer carries a confidence tier (`observed`, `derived`, `inferred`) and a deterministic evidence ID, and binary contents are marked as untrusted data. `--compact` keeps MCP responses short. Starting with v0.14.4, Windows x64, 32-bit x86 and .NET code reads here as it does on the command line. Earlier versions read it as Linux x86-64 code: discard the `c` answers they gave on such images.
- **Live Linux process inspection (`xref live`).** Attaches the static view to a running x86-64 Linux process: finds values in its memory, resolves runtime pointers to static functions, counts calls and callers with bounded uprobes, names the instruction that writes a field with hardware watchpoints, records ordered per-thread call windows (`live trace`), bounded CPU profiles (`live profile`, which can also follow forked children and every process started with a given name), where a process waits (`live sched`: off-CPU time with the stacks it blocked in, context switches, wakeups and every system call with its latency), allocations by call site (`live alloc`: counts, bytes and bytes still live) and the call stacks that hold anonymous memory (`live heap`) — each result states its coverage and limits. On Apple Silicon macOS, `live profile` samples a process through the system's `sample` tool.
- **Profiles & offline traces (`xref profile`, `xref symbolize`, `xref edges`).** Summarizes, annotates and compares `.xprof` recordings, names frames in shared libraries, the kernel and the vDSO, splits samples by thread, imports `perf.data` (including programs started by `perf record -- CMD` and bounded Intel PT decoding) and `perf script` text, and maps saved stacks and observed call edges onto the selected executable. `profile diff` pairs library and kernel functions by name, so a removed `memset` shows as gone. Starting with v0.13.1, `profile report --windows FILE --merge-windows` reads a whole log of windows as one report (`--by-label` gives one per label), and unwinding finds each frame's rules by binary search over the FDEs, so a large binary no longer makes a report slow. Starting with v0.13.2, the rows of a recording of several events rank by the leading event, and `profile report --sort EVENT` makes another recorded event lead: its column comes first and `--top` keeps the rows it counts most.

Explore **114 verbatim recorded CLI runs** against stripped `xref` itself in the static browser workbench at **[xrefcode.com](https://xrefcode.com)**.

---

## Installation

### One line (Linux & macOS)

```bash
curl -fsSL https://xrefcode.com/install.sh | sh
```

The script picks the method itself: the release binary for your platform, checked against its published SHA-256, or `cargo install xref-code --locked` when no prebuilt binary fits. `XREF_VERSION=v0.14.16` pins a release; `XREF_INSTALL_DIR` sets the directory (default `/usr/local/bin` when writable, otherwise `~/.local/bin`). [Read the script](https://xrefcode.com/install.sh) first if you prefer.

### Windows (x86-64 & ARM64)

```powershell
irm https://xrefcode.com/install.ps1 | iex
```

The installer uses `%LOCALAPPDATA%\Programs\xref` by default and adds it to the user PATH. Set `XREF_VERSION` to choose a release or `XREF_INSTALL_DIR` to change the directory. The Windows [ZIP](https://github.com/alex09x/xref/releases/latest) and checksums are on the latest release page.

### Homebrew (Linux & macOS)

Installs the prebuilt `xref` binary directly from the [`alex09x/homebrew-apps`](https://github.com/alex09x/homebrew-apps) tap (no Cargo compilation required):

```bash
brew tap alex09x/apps
brew trust alex09x/apps   # Homebrew 7 and later trust a third-party tap first
brew install xref
xref --version
```

### Prebuilt release archives

Prebuilt archives for `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `x86_64-unknown-linux-musl`, `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc` contain `xref`/`xref.exe`, `README.md`, `LICENSE-MIT`, `LICENSE-APACHE`, `CITATION.cff` in Unix `.tar.gz` and Windows `.zip` files; both GNU targets require `glibc >= 2.34`, musl supports older Linux, and macOS Intel, Linux ARM64, musl and Windows archives begin with v0.14.0.

```bash
curl -fsSLO https://github.com/alex09x/xref/releases/download/v0.14.16/xref-v0.14.16-x86_64-unknown-linux-gnu.tar.gz
curl -fsSLO https://github.com/alex09x/xref/releases/download/v0.14.16/xref-v0.14.16-x86_64-unknown-linux-gnu.tar.gz.sha256
sha256sum -c xref-v0.14.16-x86_64-unknown-linux-gnu.tar.gz.sha256
tar -xzf xref-v0.14.16-x86_64-unknown-linux-gnu.tar.gz
./xref --version
```

### Cargo & `crates.io` (Linux, macOS & Windows)

Published on [`crates.io` as `xref-code`](https://crates.io/crates/xref-code), which installs the `xref` CLI binary (requires `rustc 1.88+` for Edition 2024 `let` chains; prebuilt binaries also work via [`cargo-binstall`](https://github.com/cargo-bins/cargo-binstall)):

```bash
cargo install xref-code --locked
# or prebuilt via cargo-binstall:
cargo binstall xref-code -y
# or directly from the pinned release tag:
cargo install --git https://github.com/alex09x/xref --tag v0.14.16 --locked
```

---

## Quick Start

Pass `-b <BINARY>` on each command or export `XREF_BIN=/path/to/binary` once per shell session. Addresses are static image VAs in `0x` hex or decimal; Mach-O RVAs use `__TEXT.vmaddr` as the base. Starting with v0.13.0 the global option `--arch x86_64|arm64|arm64e` (or `XREF_ARCH`) picks the slice of a universal Mach-O; by default xref reads the host's slice, else the only readable one, and `stats` lists every slice. See [Universal binaries](https://github.com/alex09x/xref/blob/main/docs/macho.md#universal-binaries).

```bash
export XREF_BIN=./xref.stripped

xref stats                                      # function count, .text bytes, pointers, panic locations
xref refs "goto L_"                             # code & data references to strings or addresses (--inline)
xref where src/loops.rs                         # stripped function ranges compiled from a Rust source file
xref layout 0xa2270 --reg rsi --callees         # recover struct field offsets, sizes, strides & 1-hop callees
xref c 0x9a8a0 --fields                         # structured typed pseudo-C with inferred ->f_<off> hints
xref c 0x9a8a0 --only-paths-to 0x9a950          # pseudo-C containing only basic blocks that reach ADDR
xref slice 0xc7d60 --to fn_160bb0               # backward slice of statements & guards reaching a target
xref origin "number out of range"               # code that builds an error message: tag stores, conversions, guards
xref deps                                       # embedded cargo-auditable / Go build manifest, toolchains, Build-ID
xref const --f64 1e9                            # a constant by value: copies in data, loads, equal immediates
xref calls 0x9a8a0 --order                      # calls in program order with the loops and conditions around them
xref query '{"operation":"info"}'              # versioned JSON for one immutable image
xref mcp                                       # local read-only stdio MCP server
```

---

## Use with AI Agents (MCP)

`xref mcp` serves a read-only stdio MCP server for one binary and exposes the `xref_query` tool. The `tools/call` arguments wrap the query in `request`, so start with `{"request":{"operation":"info"}}`. On the command line the query goes without the wrapper: `xref query '{"operation":"info"}'`.

Claude Code:

```bash
claude mcp add xref -- xref -b /path/to/binary mcp
```

Codex: add this to `~/.codex/config.toml` (or `config.toml` in your Codex home directory):

```toml
[mcp_servers.xref]
command = "xref"
args = ["-b", "/path/to/binary", "mcp"]
```

Cursor: add this to `.cursor/mcp.json` in your project or `~/.cursor/mcp.json` globally:

```json
{
  "mcpServers": {
    "xref": { "command": "xref", "args": ["-b", "/path/to/binary", "mcp"] }
  }
}
```

See the [MCP CLI reference](https://github.com/alex09x/xref/blob/main/docs/cli/mcp.md) and [structured query documentation](https://github.com/alex09x/xref/blob/main/docs/mcp.md).

---

## Live Analysis (Linux x86-64)

Starting with v0.3.0, `xref live` connects a running Linux x86-64 process to the static analysis of its verified executable. Pass the same ELF with `-b`; xref checks it against `/proc/<pid>/exe` (GNU build-id or SHA-256) before it translates any address.

```bash
xref -b ./app live maps --pid PID                        # mappings, binary match, PIE slide
xref -b ./app live memscan --pid PID 0x4441454d4f4e5632  # find u64 values; classify neighbouring words
xref -b ./app live resolve --pid PID 0x55d1c0ffc9d0      # runtime address -> static VA, function, file offset
sudo xref -b ./app live probe --pid PID --callers 0x1f9f0       # bounded uprobe hit counts, callers, registers
sudo xref -b ./app live watch --pid PID 0x55d1e1c3adc8          # DR0-DR3 write watch: writer instruction and value
sudo xref -b ./app live trace --pid PID --start 0x1f9f0 --stop-return 0x1f9f0 --callees-of 0x1f9f0 # ordered per-thread call windows
sudo xref -b ./app live profile --pid PID --duration 10s --out app.xprof # bounded CPU sampling profile
sudo xref -b ./app live profile --pid PID --event cycles --event cache-misses --duration 10s # a column per event, misses per 1k cycles
xref -b ./app profile report app.xprof --by callsite --of '*memcpy*' # the calls into a hot leaf, inline chains, constant lengths
xref -b ./app profile report app.xprof --by line --of scan --exclude 'verify*' # one function's lines and inlined helpers, a pass left out
xref -b ./app args memcpy                                # every call of an import with its constant arguments
sudo xref -b ./app live profile --comm app --follow-children --duration 12s # every instance started, and their forked children
sudo xref -b ./app live sched --pid PID --duration 10s         # off-CPU time, switches, wakeups, syscall latency
sudo xref -b ./app live alloc --pid PID --duration 10s         # malloc/free by call site: allocations, bytes, live bytes
sudo xref -b ./app live heap --pid PID --duration 60s           # call stacks holding the process's anonymous memory
xref live stat --tid TID -e instructions,cycles --json --out a1.json # exact counter totals of one thread, no sampling
xref stat diff a1.json a2.json -- b1.json b2.json        # change of each counter, with each side's spread
xref -b ./app mcp --allow-live-pid PID                   # opt-in xref_live MCP tool pinned to one process
```

- `maps`, `resolve` and `memscan` only read `/proc/<pid>/maps` and `/proc/<pid>/mem` (ptrace access to the target is required; the process is not stopped).
- `probe` and `watch` open perf events on the target and need privileged perf access (root or `CAP_PERFMON`). Every hit is a trap in the target, so keep observation windows short on busy processes.
- `trace` uses an isolated `tracefs` uprobe instance and needs writable tracefs (normally root); its windows close on the stated stop address or return and stop at explicit window, event and time limits. `profile` samples with perf events and fails when the kernel policy does not permit the requested events instead of silently switching them. `heap` follows the memory syscalls (`mmap`, `munmap`, `mremap`, `brk`) through kernel tracepoints and unwinds the user stack at each one; it does not hook `malloc`. Only memory mapped while xref observes is attributed, and arena memory a later `malloc` reuses counts for the stack that first grew it.
- `profile --follow-children` also samples the processes a sampled process forks (a daemon started by `fork`, `setsid` and a second `fork` included); `--comm NAME` and `--argv-match TEXT` add every process of the same executable that starts with that name or command line, each with its own address layout.
- `sched` records context switches and the `raw_syscalls` tracepoints: off-CPU time by the stack the thread blocked in (including the library call, such as `libc.so.6:poll`), voluntary and preempted switches, wakeups per second and per-call latency histograms. `alloc` puts uprobes on the allocator's `malloc`, `calloc`, `realloc` and `free` and unwinds each allocation; only the outermost allocator call of a thread counts. Both write `.xprof` recordings for `profile report` and `profile diff`.
- `stat` counts events without sampling, with one perf counter per thread and event, as `perf stat` does: `--pid` counts every thread with the threads it creates, `--tid` a thread alone. Its JSON keeps the enabled and running time of each counter, and `xref stat diff` compares runs of two builds with the spread of each side, for an A/B gate.
- `profile` with `--event` repeated samples up to four events in one session, each with its own sampler per thread, and the reports give one column per event with cache misses per thousand cycles and instructions per cycle. `profile report --by callsite --of FUNCTION` attributes a hot leaf such as `memcpy` to the calls that entered it, each with the inline chain at the call from DWARF and the constant arguments it was made with. The rows rank by the first event recorded; `profile report --sort instructions` ranks them by another, whose column then comes first.
- `profile report --of FUNCTION` reads the samples through one function, inline frames counted from DWARF: `--by line` gives its own lines with the generic instance inlined on each, `--by caller` the frame that called it (a library function such as `memcmp` too), and `--by caller-path --depth N` the chains above it. `--exclude PATTERN` leaves out a pass the measured path does not run and says how much it was. `profile diff --other` pairs two builds by symbol name, and `--windows-before`/`--windows-after` compare two runs over the log windows both cover, such as block heights. With several events, `--json` gives every row each event's counts. `live alloc` also traces mimalloc or jemalloc linked into a Rust program, by their own entry points.
- On macOS (Apple Silicon), `live profile` runs `/usr/bin/sample` on the process and checks the binary's `LC_UUID`; an arm64 Mach-O is read for its symbols and function starts only, so `profile report` and `profile diff` work and `annotate` does not.
- Results distinguish observation from inference: a zero count covers only the stated window and threads, a reported writer is a candidate with an explicit confidence, and dropped events or late-attached threads make counts a lower bound.

Step-by-step recorded session (memory search → static function → call counts → field writer → buffer move): **[Live Analysis walkthrough](https://xrefcode.com/live-walkthrough)**. Contract and limits: [docs/live.md](https://github.com/alex09x/xref/blob/main/docs/live.md); MCP: [docs/mcp.md](https://github.com/alex09x/xref/blob/main/docs/mcp.md).

---

## Recorded Examples

All outputs below are complete, unedited runs captured against `xref.stripped` (`1,962,608` bytes, `0` symbols, `sha256:3f3ba3b311f3eca8e26a929285d4fc9ffef4e4b6e8fc015105766180a2a6869d`) and verified in CI to match `docs/recorded-data.js` line-for-line (modulo trailing line-end spaces).

### 1. Structured Typed Pseudo-C with Field Offset Hints (`xref c --fields`)

```c
$ xref -b xref.stripped c 0x9a8a0 --fields
/* field offsets: arg_0 [+0x0:u64, +0x8:u64, +0x10:u64, +0x18:u64] */
/*
 * fn_9a8a0 — 0x9a8a0..0x9a97a (218 bytes, 1 direct caller; synthetic FDE entry)
 *   source: src/cfg.rs:154:22, src/cfg.rs:75:25, src/cfg.rs:154:57
 *   params:
 *     arg_0 (rdi): const void * — reads +0x0 (8B), +0x8 (8B), +0x10 (8B), +0x18 (8B)
 *     arg_1 (rsi): unk64 — 64-bit register (signedness unconstrained)
 *     arg_2 (rdx): unk64 — 64-bit register (signedness unconstrained)
 *   return: u8 in rax (consumed by 1/1 direct call site)
 */
u8 fn_9a8a0(const void *arg_0, unk64 arg_1, unk64 arg_2) {
  usize v_1 = arg_1; /* rsi */
  u64 v_6; /* rbx */
  const u8 *ptr_9; /* rax */
  unk64 slot_0; /* [rsp+0x0], addr-taken */
  unk64 slot_8; /* [rsp+0x8] */

  if (v_1 == 0) {
    ptr_9 = 0;
    return ptr_9;
  }
  u64 v_2 = arg_0->f_8;
  if (v_1 >= v_2) {
    usize v_12 = v_1;
    /* [runtime] rust_panic_bounds_check(index, len, loc) -> noreturn */
    rust_panic_bounds_check(v_12, v_2, "src/cfg.rs:154:22");
  }
  if (((u64 *)arg_0->f_0)[v_1] != 1) {
    ptr_9 = 0;
    return ptr_9;
  }
  const void *ptr_3 = arg_0->f_18;
  unk64 v_4 = *(u64 *)(arg_0->f_10);
  if (v_1 == v_4 + 2) {
    usize v_5 = (v_4 + 1);
    v_6 = *(u64 *)(ptr_3 + 16);
    if (v_5 >= v_6) {
      /* [runtime] rust_panic_bounds_check(index, len, loc) -> noreturn */
      rust_panic_bounds_check(v_5, v_6, "src/cfg.rs:154:57");
    }
    usize v_7 = v_1;
    unk64 v_8 = ((v_5 * 96) + *(u64 *)(ptr_3 + 8));
    slot_8 = arg_2;
    slot_0 = 1;
    /* &slot_0 passes the object stored above: slot_0 = 1, slot_8 = arg_2 */
    ptr_9 = fn_fb8e0(v_8, &slot_0);
    u8 v_10 = ptr_9;
    ptr_9 = 1;
    v_1 = v_7;
    if (v_10 != 0) {
      return ptr_9;
    }
  } else {
    v_6 = *(u64 *)(ptr_3 + 16);
  }
  usize v_11 = (v_1 - 1);
  if (v_11 < v_6) {
    ptr_9 = *(u64 *)(ptr_3 + 8);
    ptr_9 = (((u8 *)ptr_9)[(v_11 * 96)] & 5) != 0;
    return ptr_9;
  }
  usize v_13 = v_11;
  /* [runtime] rust_panic_bounds_check(index, len, loc) -> noreturn */
  rust_panic_bounds_check(v_13, v_6, "src/cfg.rs:75:25");
}
```

### 2. Interprocedural Struct Layout Recovery (`xref layout --callees`)

```text
$ xref -b xref.stripped layout 0xa2270 --reg rsi --callees
layout of rsi in 0xa2270..0xa2566:
  +0       size  4  u32   r:0  w:2 
  +8       size  8  u64   r:2  w:0 
  +10      size  8  u64   r:2  w:0 
  +20      size  8  u64   r:1  w:0 
  +28      size  8  u64   r:1  w:0   stride=0x8  checks nonzero
5 fields (min span 0x30)
other pointer args: rdi (3 fields), rdx (1 fields)  (use --reg <REG>)
```

### 3. Backward Program Slicing (`xref slice`)

```c
$ xref -b xref.stripped slice 0xc7d60 --to fn_160bb0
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

### 4. Cross-Build Relocation & Normalized Pseudo-C Diff (`xref diff-c`)

The indented `  ...` lines below are emitted directly by `xref diff-c` to mark unchanged normalized lines outside the diff hunk:

```diff
$ xref -b xref.stripped diff-c --other xref-v0.0.2.stripped 0xd57c0
  warning: scores, ratios and pseudo-C similarities are heuristics, not calibrated probabilities or semantic equivalence proof
  warning: candidate list capped at 128 of 397; omitted plausible candidates keep ambiguity
  warning: pseudo-C ordering is heuristic inference; structural scores remain explicit
=== diff 0xd57c0..0xd6301 (current) vs 0xd5530..0xd6071 (other, score 1384: locs:240 strs:0 imms:4 disps:10 nbrs:105 size:0xb41 callees:8 same-code:+1000) ===
  ...
      }
      const void *@var_56 = (@slot_10 + @var_42);
-     usize @var_57 = 0xc2bc;
+     usize @var_57 = 0xc518;
      @var_29 = @slot_9;
      switch (*(u64 *)(@var_56)) {
  ...
```

---

## Command Reference

See [advanced options](https://github.com/alex09x/xref/blob/main/docs/advanced-options.md) for stack displacement searches and label-preserving output.

[Structured queries and local MCP](https://github.com/alex09x/xref/blob/main/docs/mcp.md) provide machine-readable access to the same analysis core.

[Bounded investigations](https://github.com/alex09x/xref/blob/main/docs/investigations.md) connect strings, references, calls, argument evidence and an explicitly selected slice while preserving alternatives and limits.

[Field-origin investigations](https://github.com/alex09x/xref/blob/main/docs/field-origin.md) distinguish entry-relative addresses from loaded values and attach memory/callee instruction evidence.

### Inventory, Symbols & Cross-References
```text
xref -b BIN stats                                    # functions, .text bytes, pointers, imports, panic locations
xref -b BIN sym PATTERN                              # symbol search (non-stripped binaries)
xref -b BIN func 0xa1b50                             # function span containing an address
xref -b BIN refs "goto L_" 0xa1b50                   # .rodata / pointer / code xrefs; an address: who reads and writes it (--inline for mov/movabs stores)
xref -b BIN istr "text"                              # shorthand for refs --inline
xref -b BIN imm 24 --in 0xa1b50                      # immediate constants (--store, --cmp, --in FN)
xref -b BIN find --src src/loops.rs --calls 0x160bb0 # single-pass multi-predicate function search (--any K)
xref -b BIN find --insn 'divsd xmm*' --size 0x10..0x400 # functions containing matching instructions
xref -b BIN classes TShape --fields                  # Pascal and Delphi VMTs and records, .NET and IL2CPP types (--properties, --methods, --exact)
xref -b BIN resources                                # Free Pascal fpc.resources: forms, images, text
xref -b BIN sym Price --data                         # global variables: DWARF variables and .symtab objects
xref -b BIN c 0x401100 --type arg_1=TSettings        # a parameter's fields by name, once its class is stated
xref -b App.exe members                              # files a .NET bundle or resolver carries; open one with -b App.exe!NAME
xref -b App.exe members --out DIR                    # write them to files
```

### Struct Layouts, Displacements & Call Graphs
```text
xref -b BIN disp 0x20 0x28 --all                     # field loads/stores/leas (--write, --lea, --stride, --in FN)
xref -b BIN disp 0x48 --who-serializes               # the serialized key each access of a field is written under
xref -b BIN layout 0xa2270 --reg rsi --callees       # aggregate field offsets, widths, strides & 1-hop callees
xref -b BIN card 0xa2270                             # function summary card: inputs, exits, stores, callees (--json)
xref -b BIN field --keys c,m,e --write --writes-all-of m,e # serialized keys -> field layout & ranked writers
xref -b BIN callers 0xcafb0                          # direct calls/tail-jumps, address-taken & pointer-table xrefs
xref -b BIN calls 0xcafb0                            # outgoing calls and tail-jumps in instruction order
xref -b BIN calls 0xcafb0 --order                    # calls in program order inside their loops and conditions
xref -b BIN args 0xa2270 --max 20                    # constant & symbolic arguments across all call sites
xref -b BIN args 0xa2270 --filter 'rdx == 0'         # preflight probe filter against call-site arguments
xref -b BIN callargs 39 --arg r9                     # every call passing 39 in r9, grouped by callee
xref -b BIN path 0xc7fc0 0x160bb0 --depth 8          # shortest call chains between two functions
xref -b BIN path 0xc7fc0 --to-any 0x160bb0,0xa2270   # which of several targets are reachable within --depth
xref -b BIN path 0xc7fc0 0x160bb0 --via-vtables      # chains also through dyn calls, marked as candidates
xref -b BIN tree 0xd0aa0 --callers --depth 2         # indented caller/callee tree with panic source anchors
```

### Disassembly, Pseudo-C, Slicing, Crate Export & Diffing
```text
xref -b BIN asm 0xc7d60 --from A --to B              # annotated Intel disassembly (strings, slots, targets)
xref -b BIN c 0x9a8a0 --fields                       # structured typed pseudo-C (--out DIR for parallel batch export)
xref -b BIN slice 0xc7d60 --to fn_160bb0 --fields    # backward slice to target call, hex IP, offset, or string
xref -b BIN slice 0xc7d60 --to-field "+0x10 of rax@0xc7d60" # slice focused on accesses to a struct field
xref -b BIN dump --out DIR --src src/loops.rs        # parallel modular .c export grouped by panic source paths
xref -b App.dll dump --out DIR                       # every .NET method as pseudo-C#, an obfuscator's strings decrypted once
xref -b BIN match --other OLD_BIN 0xc7d60 --top 3    # relocate shifted stripped functions across two builds
xref -b BIN diff-c --other OLD_BIN 0xd57c0           # normalized cross-build pseudo-C LCS diff
xref -b BIN diff-c 0xd57c0 0xd5a00                   # two functions of one binary, callee names kept
```

### Rust Source Locations & Enum Jump Tables
```text
xref -b BIN src 0x9a8a0                              # core::panic::Location (file:line:col) descriptors in function
xref -b BIN where src/image.rs --line 46             # stripped functions referencing a Rust file (and line)
xref -b BIN files src/                               # distinct Rust source files recovered from panic descriptors
xref -b BIN error "invalid"                          # jump-table discriminant whose Display arm names text
xref -b BIN variant 0xc7fc0 1 2                      # inverse of error: texts referenced by jump-table arms
xref -b BIN variant 0xc7fc0 --names-from 0xc8a00     # every arm, named from another dispatcher's table
xref -b BIN arm 0xc8010                              # jump-table indices whose arm contains an address
```

### Error Origins, Provenance & Typed Data
```text
xref -b BIN origin "number out of range"            # tag stores, conversions, passed tags, guards & record readers
xref -b BIN deps --filter tokio --json               # embedded cargo-auditable / Go manifest, toolchains, Build-ID
xref -b BIN data 0x492c0b --as str                   # typed values at a VA (u8..u64, i8..i64, f32, f64, bytes, str)
xref -b BIN table 0x1da3e0 --stride 0x20             # fixed-size records / vtables with their relocated pointers
xref -b BIN const --f64 1e9                          # a constant by value (--f32, --u64, --u32, --bytes)
```

### Serde Shapes, Error Enums, Copies & Build Changes
```text
xref -b BIN schema Query                             # serde shape of a type, variant or field and what it reads
xref -b BIN schema --diff OLD_BIN                    # serde fields and variants added, removed or changed
xref -b BIN errors "unclosed character class"        # every variant of an error enum: index, template, placeholders
xref -b BIN errors "queue is full" --diff OLD_BIN    # the same enum in another build: shifted, new, removed rows
xref -b BIN route slice                              # a variant's wire name -> enums, dispatch tables, handlers
xref -b BIN twins 0x18eec0                           # other monomorphized copies of one function, scored
xref -b BIN run 0x1234 --arg edi=0x2003              # run a function in an x86-64 interpreter (--mem, --stub, --cases)
xref changes OLD_BIN NEW_BIN --top 10                # one ranked report of what changed between two builds
```

### Profiles & Offline Traces
```text
xref -b BIN profile report app.xprof --by function --top 30 # summarize a recorded or imported profile
xref -b BIN profile annotate app.xprof 0x1234 --c    # sample shares on pseudo-C (or assembly without --c)
xref -b BIN profile diff before.xprof after.xprof    # compare two profiles normalized by their sample counts
xref -b OLD profile diff a.xprof b.xprof --other NEW # two builds, paired by symbol name (--windows-before/--windows-after: the same log blocks)
xref -b BIN profile report app.xprof --by thread     # each thread with its hottest functions
xref -b BIN profile report app.xprof --sort instructions # rows of a several-event recording ranked by another event
xref -b BIN profile report app.xprof --windows slow.txt --merge-windows # every window of a log as one report
xref -b BIN profile import perf.data --out app.xprof --pid PID # native perf.data / perf script import (bounded Intel PT)
xref -b BIN live heap --pid PID --interval 30s --out heap/ # anonymous memory by call stack; snapshots for profile diff
xref -b BIN live sched --pid PID --out wait.xprof    # off-CPU time by blocking stack; profile report / diff read it
xref -b BIN live alloc --pid PID --out alloc/        # alloc.xprof (bytes allocated) and live.xprof (bytes still live)
xref -b BIN symbolize --input addresses.txt --base 0x555555554000 # saved addresses/stacks -> static functions
xref -b BIN edges import --format perf --input stacks.perf.txt --out observed.json # observed call edges for callers/tree/path
```

---

## Architecture

```mermaid
flowchart LR
    ELF["ELF / Mach-O / PE Image\nx86-64, arm64, i386\n(load maps, unwind, linkage)"] --> Span["Span & Runtime Discovery\n(.eh_frame FDEs + fallback,\npanic Location & helper map)"]
    Span --> Decode["Parallel Decode (rayon)\niced-x86 & AArch64 streams\n& jump-table recovery"]
    Decode --> Xref["Direct Xref & Layout Queries\nrefs / disp / layout / find /\ncallers / args / match"]
    Decode --> CFG["CFG & Region Structurer\nnatural loops, cold noreturn\ninlining & skip-flag guards"]
    CFG --> SSA["SSA Webs & Lifting\n128-bit widening ALU, carry/borrow,\nbidirectional types & SIB arrays"]
    SSA --> Emit["C Emitter, Slicer & Differ\nxref c / slice / dump / diff-c"]
```

---

## Recorded Performance

Single-run CLI wall times reported by `xref 0.0.5` (`stderr`) on `AMD Ryzen 9 9950X` (16 cores / 32 threads, Linux 6.8 `x86_64`, warm OS page cache) analyzing stripped `xref.stripped` (`1.96 MB`, `1,974` functions, `0` symbols):

| Operation | Command | ELF Load | Total Time |
|---|---|---:|---:|
| Binary inventory (`1,974` functions, `588` panic locations) | `xref -b xref.stripped stats` | `0.84 ms` | **`2.2 ms`** |
| Whole-binary string & pointer cross-reference scan | `xref -b xref.stripped refs "goto L_"` | `0.80 ms` | **`3.9 ms`** |
| Rust module mapping from embedded panic locations | `xref -b xref.stripped where src/loops.rs` | `0.79 ms` | **`3.4 ms`** |
| Interprocedural struct layout recovery (1-hop callees) | `xref -b xref.stripped layout 0xa2270 --reg rsi --callees` | `0.81 ms` | **`2.6 ms`** |
| Backward program slice + field offset hints | `xref -b xref.stripped slice 0xc7d60 --to fn_160bb0 --fields` | `0.81 ms` | **`5.1 ms`** |
| Cross-build function matching & normalized pseudo-C diff | `xref -b xref.stripped diff-c --other xref-v0.0.2.stripped 0xc7d60` | `0.86 ms` | **`13.4 ms`** |

---

## Scope & Limitations

- **Supported hosts:** Static commands run on Linux, macOS and Windows on x86-64 and ARM64. `live ...` and recording profiles are available only on Linux or macOS and are absent from the Windows CLI.

- **Supported input:** `x86-64` ELF binaries/shared objects (`ET_EXEC`, `ET_DYN`). Starting with v0.2.0, xref also supports thin little-endian x86-64 Mach-O executables, dylibs and bundles with DWARF unwind metadata; see [Mach-O inputs](https://github.com/alex09x/xref/blob/main/docs/macho.md). Published v0.1.0 remains ELF-only. Starting with v0.7.0, a thin arm64 Mach-O is read for profiles (symbols and `LC_FUNCTION_STARTS`, for `live profile` on macOS, `profile report` and `profile diff`). Starting with v0.9.0, the code of little-endian aarch64 ELF and thin arm64 Mach-O binaries is decoded for `func`, `sym`, `refs`, `callers`, `calls`, `asm`, `src`, `where`, `files`, `stats`, `deps` and `data`; see [ARM64 code analysis](https://github.com/alex09x/xref/blob/main/docs/arm64.md). Starting with v0.10.0, PE32+ x86-64 executables and DLLs are read, with functions from `.pdata`, imports, base relocations and exports; starting with v0.12.0 their code is read with the Microsoft x64 calling convention. See [PE32+ inputs](https://github.com/alex09x/xref/blob/main/docs/pe.md). Starting with v0.13.0, PE32 and ELF32 i386 images, .NET assemblies, Unity IL2CPP binaries with their `global-metadata.dat`, universal (fat) Mach-O binaries (one slice at a time, chosen with `--arch`) and x86-64 Mach-O binaries with compact unwind only are read too; see [32-bit x86 input](https://github.com/alex09x/xref/blob/main/docs/i386.md), [.NET assemblies](https://github.com/alex09x/xref/blob/main/docs/dotnet.md) and [Unity IL2CPP](https://github.com/alex09x/xref/blob/main/docs/il2cpp.md). On i386, `card`, `callargs` and the other commands that lift code still read x86-64 only, and a .NET method an obfuscator virtualized is run when it computes keys or strings but is not lifted back to C#. Mach-O i386, 32-bit ARM and big-endian inputs are unsupported.
- **Function boundary discovery:** Exact function spans come from `.eh_frame` unwind tables (emitted by default by `rustc`, `clang`, and `gcc` on `x86-64` even after `strip --strip-all`), with gap/call-target span fallback when unwind entries are absent. Binaries stripped of `.eh_frame` (`strip -R .eh_frame`) rely on heuristic span boundaries.
- **Live analysis:** Linux x86-64, except `live profile`, which also runs on Apple Silicon macOS through `sample` (timer samples over whole seconds, frame-pointer stacks, counts per frame). One target executable per session; `--follow-children`, `--comm` and `--argv-match` add processes of that same executable only. Writers and callers inside shared libraries are reported as outside the target executable without a static function or written value. `probe`, `watch`, `trace`, `sched` and `alloc` require privileged perf or tracefs access and add traps to the observed process (`alloc` stops a thread twice per allocator call); `alloc` sees an allocator that exports `malloc` and `free`, or mimalloc or jemalloc linked into the program, found by its symbols. Whether `profile` runs unprivileged depends on the kernel `perf_event_paranoid` policy, ptrace access to the target and the selected events; its `--trigger-probe` mode needs system-wide perf access and writable tracefs.
- **Serialized field search:** writer ranking is a heuristic over instruction evidence, not proof that a function handles a given object. Whole-image scans are bounded (262,144 functions, 128 MiB of code, edge and 30-second budgets) and report in their coverage when a limit was hit.
- **Error origins:** `origin` lists candidate sites, ranked by how much of the tag's value, width and layout matches, with the guards around them; it does not prove that a site runs. A passed tag is followed through at most `--arg-depth` calls and 64 functions; a record field moved by a 16- or 32-byte vector load is listed at that load and not followed further.
- **Serde shapes, copies & execution:** `schema` recognizes only what serde's derive macros write (a hand-written `Deserialize` leaves none of it), prints wire names and the kind of value each field's reader takes (a newtype shows what it wraps, not its Rust name), and takes the function that writes every field name once as a key for the serializer. `route` ties a jump table to an enum by its tag encoding or by its number of arms, since nothing in a stripped binary names the enum a `match` is over. A `twins` score and a related row are heuristics, not proof of a copy. `run` executes one thread without system calls, x87, MMX, AVX or `fs`/`gs` accesses; a value the dynamic loader would write stops the run unless the case gives it. A unit or newtype variant renamed to a short key has no visitor, and the binary keeps no Rust name for it.
- **Indirect calls:** `path --via-vtables` treats every vtable method stored at a call's slot offset as a possible callee, without knowing the concrete type; those edges are candidates and are marked. `disp --who-serializes` and `variant --names-from` read keys and names from literals next to the code, so a key built at run time is not found.
- **Provenance:** `deps` reports only what the binary embeds. A Rust binary built without `cargo-auditable` has no manifest, and crates are not guessed from strings; versions are the recorded strings, not checked against a registry or advisory database.
- **Static pseudo-C & offset inference:** Parameter signatures (`arg_*`), inferred pointer/integer types (`const void *`, `usize`, `unk64`, etc.), and `--fields` offset hints (`->f_<off>`) are conservative static reconstructions from machine-code uses, not DWARF source types. Unmodeled SIMD/system instructions are preserved inline as explicit `/* 0xaddr: ... */` assembly comments rather than silently dropped — always cross-check critical invariants with `xref asm`.

---

## Development & Testing

See [CONTRIBUTING](https://github.com/alex09x/xref/blob/main/CONTRIBUTING.md) for contribution guidelines.

Report a problem or a wrong result as a [GitHub issue](https://github.com/alex09x/xref/issues/new/choose). Starting with v0.13.2, `xref --version` prints that address and what an issue needs: the version line (`xref -V` prints it alone), the operating system, the exact command with its full output, what you expected instead, and a binary or the steps that reproduce it. Describe a private binary instead of attaching it.

`rustc` must be available on `PATH` when running tests: the end-to-end suite compiles `tests/fixtures/sample.rs` into a temporary ELF fixture and verifies CLI subcommands against it.

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

---

## Citation

For machine-readable software metadata, see [`CITATION.cff`](CITATION.cff). The entry below is the latest archived snapshot (`v0.14.16`).

```bibtex
@software{panasenko_2026_25755900,
  author       = {Panasenko, Alexander},
  title        = {XRef — Ultra Blazing Fast Reverse Engineering of
                   ELF, Mach-O and PE Binaries and .NET Assemblies:
                   Pseudo-C, Live Linux Process Inspection, Profiling
                   and Local MCP
                  },
  month        = dec,
  year         = 2026,
  publisher    = {Zenodo},
  version      = {0.14.16},
  doi          = {10.5281/zenodo.25755900},
  url          = {https://doi.org/10.5281/zenodo.25755900}
}
```

- Alexander Panasenko (2026). *XRef — Ultra Blazing Fast Reverse Engineering of ELF, Mach-O and PE Binaries and .NET Assemblies: Pseudo-C, Live Linux Process Inspection, Profiling and Local MCP* (v0.14.16). Zenodo. https://doi.org/10.5281/zenodo.25755900 ([concept DOI: 10.5281/zenodo.23878789](https://doi.org/10.5281/zenodo.23878789))

---

## License

Copyright © 2026 [Alexander Panasenko](https://prod.codes/about/) (`alex@prod.codes`).

Dual-licensed under either of:
- **Apache License, Version 2.0** ([`LICENSE-APACHE`](LICENSE-APACHE) or http://www.apache.org/licenses/LICENSE-2.0)
- **MIT License** ([`LICENSE-MIT`](LICENSE-MIT) or http://opensource.org/licenses/MIT)

at your option.
