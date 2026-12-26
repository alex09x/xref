/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Command line. Addresses are static image virtual addresses: `0x` hex or decimal.

use std::path::PathBuf;

use clap::{Parser, Subcommand};

/// `xref --version`: the version, then where to report a problem and what the issue needs. `-V`
/// prints the version line alone, for scripts.
const LONG_VERSION: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    "\nReport a problem or a wrong result as an issue: https://github.com/alex09x/xref/issues/new/choose",
    "\nGive the version line above, the operating system, the exact command with its full output,",
    "\nwhat you expected instead, and a binary or the steps that reproduce it (describe a private",
    "\nbinary instead of attaching it)."
);

#[derive(Parser)]
#[command(
    name = "xref",
    version,
    long_version = LONG_VERSION,
    about ="Ultra blazing fast cross-references and pseudo-C for ELF, Mach-O and PE binaries and .NET assemblies"
)]
pub struct Cli {
    /// The ELF, Mach-O or PE binary or .NET assembly (optional for `xref live`, not read by `xref changes`, which
    /// takes its two builds as paths; required for the other static commands).
    #[arg(short, long, env = "XREF_BIN")]
    pub bin: Option<PathBuf>,
    /// The slice of a universal Mach-O to read: `x86_64`, `arm64` or `arm64e`. By default the host's
    /// architecture, else the only readable slice. On a thin input it must name its architecture.
    #[arg(long, global = true, env = "XREF_ARCH", value_name = "ARCH")]
    pub arch: Option<String>,
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Analyze a recorded sampling profile.
    Profile {
        #[command(subcommand)]
        command: crate::profile::cli::ProfileCommand,
    },
    /// Run a versioned structured query supplied as a JSON object.
    Query {
        /// The request as one JSON object, e.g. `{"operation":"info"}`.
        request: String,
    },
    /// Symbolize bounded offline addresses, perf-script callchains, or folded stacks.
    Symbolize(crate::trace_frontend::cli::SymbolizeArgs),
    /// Import observed stack-adjacency evidence for opt-in graph queries.
    Edges {
        #[command(subcommand)]
        command: crate::trace_frontend::cli::EdgeCommand,
    },
    /// Serve read-only MCP over stdio for this one immutable binary snapshot (or opt-in live PID inspection).
    #[cfg_attr(windows, command(about = "Serve read-only MCP over stdio for this one immutable binary snapshot."))]
    Mcp {
        /// Explicitly enable the PID-bound `xref_live` MCP tool for this single verified Linux process.
        #[cfg(not(windows))]
        #[arg(long, value_name = "PID")]
        allow_live_pid: Option<u32>,
        /// Omit verbose JSON outputSchema from tools/list and emit concise text summaries alongside structuredContent.
        #[arg(long, env = "XREF_MCP_COMPACT")]
        compact: bool,
    },
    /// Embedded Rust (`.dep-v0` / `cargo-auditable`), Go (`.go.buildinfo`), and toolchain provenance.
    Deps(crate::provenance::cli::DepsArgs),
    /// Internal: background `field` server for one binary, started by `xref field` (see `XREF_NO_DAEMON`).
    #[command(hide = true)]
    #[cfg(unix)]
    FieldDaemon,
    /// Functions, code size, data pointers, imports and panic locations; for a binary without
    /// `.symtab`, the names and line table its DWARF gives.
    Stats,
    /// Function names containing a pattern: `.symtab` symbols, or the DWARF subprograms of a binary
    /// without them. With `--data`, global variables (DWARF variables, symtab section objects).
    Sym {
        /// Substring of the raw (mangled) symbol name; with `--data`, of a variable's name, or the
        /// `0x` address of a byte inside the variable.
        pattern: String,
        /// List global variables: address, name, size and type when known.
        #[arg(long)]
        data: bool,
    },
    /// Classes: each Free Pascal or Delphi VMT with its class name, instance size, parent and unit,
    /// the records whose extended RTTI names their fields, the types of a .NET assembly or of a Unity
    /// IL2CPP game's metadata, and their fields, properties and methods when asked.
    Classes {
        /// Substring of the class name; all classes when omitted.
        pattern: Option<String>,
        /// Take the pattern as the whole name: `TMarket` lists `TMarket` alone. A .NET type answers to
        /// its full name and to its name without the namespace.
        #[arg(long, requires = "pattern")]
        exact: bool,
        /// List each class's published properties and the fields they read and write.
        #[arg(long)]
        properties: bool,
        /// List each class's virtual methods by VMT slot.
        #[arg(long)]
        methods: bool,
        /// List the fields its RTTI names: published fields, and every field with extended RTTI; of a
        /// .NET type each field, with the value of a constant.
        #[arg(long)]
        fields: bool,
    },
    /// Resources: each entry of Free Pascal's `fpc.resources` or of a PE image's resource directory
    /// (`.rsrc`), with its type, name, size and what its bytes start with (a form says its class).
    Resources {
        /// Substring of the resource name; all resources when omitted.
        pattern: Option<String>,
    },
    /// Members: the files an image carries inside it that open as targets with `-b FILE!NAME`: the
    /// members of a .NET single-file bundle (name, kind, size, deflate size when compressed), or
    /// the assemblies a .NET resolver loads from encrypted resources, each with where it comes
    /// from and its size, or why it could not be recovered.
    Members {
        /// Also write each member's bytes to a file below this directory: a bundle's member at its
        /// path, a recovered assembly as `NAME.dll` or `NAME.exe`.
        #[arg(long, value_name = "DIR")]
        out: Option<PathBuf>,
        /// Delete what earlier commands recovered from this file and kept on disk, and stop.
        #[arg(long, conflicts_with = "out")]
        clear_cache: bool,
    },
    /// The function containing each address: its unwind range (`.eh_frame`, else `.debug_frame`), its
    /// name, and its source line when the names come from DWARF.
    Func {
        /// Addresses to look up (`0x...` hex or decimal).
        #[arg(required = true, value_parser = parse_number)]
        addrs: Vec<u64>,
    },
    /// Code and data slots naming addresses (`0x...`) or text (anything else).
    Refs {
        /// Addresses (`0x...`) or texts to search references to.
        #[arg(required = true)]
        targets: Vec<String>,
        /// Also accept references this many bytes before a text (rustc format pieces start with a length byte).
        #[arg(long, default_value_t = 1)]
        back: u64,
        /// Search for strings built inline from immediate stores (`movabs` / `mov [mem], imm`).
        #[arg(long)]
        inline: bool,
    },
    /// Strings built inline from immediate stores (`movabs` / `mov [mem], imm`).
    Istr {
        /// Texts to search for.
        #[arg(required = true)]
        targets: Vec<String>,
    },
    /// Instructions with an immediate operand.
    Imm {
        /// Immediate value (`0x...` hex or decimal).
        #[arg(value_parser = parse_number)]
        value: u64,
        /// Only `mov [memory], imm`.
        #[arg(long)]
        store: bool,
        /// Only `cmp`.
        #[arg(long)]
        cmp: bool,
        /// Only inside the function containing this address.
        #[arg(long = "in", value_parser = parse_number)]
        within: Option<u64>,
    },
    /// A constant by value: its aligned copies in data with the instructions loading each, and immediates with the same bits.
    #[command(group(clap::ArgGroup::new("value").required(true).args(["f64", "f32", "u64", "u32", "bytes"])))]
    Const {
        /// A double, e.g. `1.01` or `-0.5`.
        #[arg(long, allow_hyphen_values = true)]
        f64: Option<f64>,
        /// A float, e.g. `0.25`.
        #[arg(long, allow_hyphen_values = true)]
        f32: Option<f32>,
        /// A 64-bit integer (`0x...` hex or decimal).
        #[arg(long, value_parser = parse_number)]
        u64: Option<u64>,
        /// A 32-bit integer (`0x...` hex or decimal).
        #[arg(long, value_parser = parse_number)]
        u32: Option<u64>,
        /// A byte string in memory order (`0x0011..`, `00 11 ..`, `00:11:..`), e.g. a 20-byte address; also
        /// lists the 16/8/4-byte pieces code compares it in and the functions using them.
        #[arg(long)]
        bytes: Option<String>,
        /// Users listed per copy (and for immediates).
        #[arg(long, default_value_t = 100)]
        limit: usize,
    },
    /// Instructions reading or writing struct fields: non-stack memory operands with these displacements.
    Disp {
        /// Field displacements (`0x...` hex or decimal).
        #[arg(required = true, value_parser = parse_number)]
        values: Vec<u64>,
        /// Only instructions writing the memory operand.
        #[arg(long)]
        write: bool,
        /// Only `lea` instructions taking the field's address.
        #[arg(long)]
        lea: bool,
        /// Functions accessing all of the given displacements (an intersection), with per-function counts.
        #[arg(long)]
        all: bool,
        /// Only accesses whose base or index register was computed with this array element stride.
        #[arg(long, value_parser = parse_number)]
        stride: Option<u64>,
        /// Include stack displacements and fields relative to explicitly address-taken stack buffers.
        #[arg(long)]
        stack: bool,
        /// Only inside the function containing this address.
        #[arg(long = "in", value_parser = parse_number)]
        within: Option<u64>,
        /// The key each displacement is serialized under: calls passing a `(ptr, len)` key literal
        /// together with the field, or "not serialized".
        #[arg(long, conflicts_with_all = ["write", "lea", "all", "stride", "stack"])]
        who_serializes: bool,
    },
    /// Direct calls and jumps to an address, and code taking its address or loading a slot holding it.
    Callers {
        /// Address or function name whose callers and references to list, or an import by its name
        /// (`memcpy`), GOT slot or PLT stub: the calls through its stubs and its slot.
        addr: String,
        /// Explicit observed-edge store tied to this binary; sample counts are not call counts.
        #[arg(long)]
        with_observed: Option<PathBuf>,
    },
    /// Calls and tail jumps of the function containing an address, in code order (`--order`: in
    /// program order with the loops and conditions around them).
    Calls {
        /// An address inside the function.
        #[arg(value_parser = parse_number)]
        addr: u64,
        /// The calls in program order inside the loops and conditions holding them (a skeleton of
        /// the pseudo-C keeping only calls and the blocks around them).
        #[arg(long)]
        order: bool,
    },
    /// Fixed-size records (vtables) from an address, each 8-byte field with the relocated pointer that fills it.
    Table {
        /// Address of the first record.
        #[arg(value_parser = parse_number)]
        addr: u64,
        /// Bytes per record (a multiple of 8).
        #[arg(long, value_parser = parse_number, default_value = "32")]
        stride: u64,
        /// Records to dump.
        #[arg(long, value_parser = parse_number, default_value = "1")]
        count: u64,
    },
    /// Constant and symbolic arguments at every call site of a function (rdi..r9 and stack0..N).
    Args {
        /// Function address or symbol name, or an import by its name (`memcpy`), GOT slot or PLT
        /// stub: its calls through the PLT and its GOT slot (`--filter` too).
        addr: String,
        /// Maximum number of stack argument slots to inspect.
        #[arg(long, default_value_t = 4)]
        max: usize,
        /// Filter predicate to preflight against call-site arguments (e.g. "rdx == 0").
        #[arg(long)]
        filter: Option<String>,
    },
    /// Call sites binary-wide passing the constant N as an argument, grouped by callee with the other constants it receives there.
    Callargs {
        /// The constant (decimal or 0x hex), compared with the whole argument register or stack slot.
        #[arg(value_parser = parse_number)]
        value: u64,
        /// Only this argument: rdi, rsi, rdx, rcx, r8, r9 or stack0..stack7.
        #[arg(long, value_parser = crate::callargs::Slot::parse)]
        arg: Option<crate::callargs::Slot>,
        /// Only calls to this function (address or symbol name).
        #[arg(long)]
        callee: Option<String>,
        /// Call sites listed; every callee is summarized.
        #[arg(long, default_value_t = 100)]
        limit: usize,
    },
    /// Function summary card: inputs, return registers, field stores, calls with arguments, error paths.
    Card {
        /// Target function address or symbol name.
        #[arg(value_name = "FN")]
        addr: String,
        /// Emit the function card as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Functions satisfying multiple predicates in one parallel pass.
    Find {
        /// Function calls or tail-jumps to ADDR (repeatable).
        #[arg(long)]
        calls: Vec<String>,
        /// Function references string or hex address (repeatable).
        #[arg(long)]
        refs: Vec<String>,
        /// Function uses immediate constant N (repeatable).
        #[arg(long, value_parser = parse_number)]
        imm: Vec<u64>,
        /// Only `mov [mem], imm` stores for `--imm`.
        #[arg(long)]
        store: bool,
        /// Only `cmp` instructions for `--imm`.
        #[arg(long)]
        cmp: bool,
        /// Function accesses struct field at displacement OFF (repeatable).
        #[arg(long, value_parser = parse_number)]
        disp: Vec<u64>,
        /// Only memory writes for `--disp`.
        #[arg(long)]
        write: bool,
        /// Only `lea` address-of uses for `--disp`.
        #[arg(long)]
        lea: bool,
        /// Function references panic Location matching PATTERN (repeatable).
        #[arg(long)]
        src: Vec<String>,
        /// Function byte size range (`MIN..MAX`, `MIN..`, `..MAX`, or `EXACT`).
        #[arg(long)]
        size: Option<String>,
        /// Minimum number of predicates to satisfy (default: all); ranks by match count.
        #[arg(long)]
        any: Option<usize>,
        /// Bytes before each `--refs` string to include in reachability window.
        #[arg(long, default_value_t = 16, value_parser = parse_number)]
        back: u64,
        /// Instruction mnemonic with optional Intel operand glob (repeatable).
        #[arg(long)]
        insn: Vec<String>,
        /// Instruction class; currently `float` (repeatable).
        #[arg(long)]
        class: Vec<String>,
    },
    /// Shortest call chains from function FROM to function TO over direct calls, tail jumps and pointer slots (also `mov reg, [slot]; call reg`); with no chain, the indirect calls it could not follow.
    Path {
        /// Function where chains start (address or symbol name).
        from: String,
        /// Function where chains end (address or symbol name), or an import (`memcpy`, its GOT slot or
        /// PLT stub), reached by the calls through its slot or stubs.
        #[arg(required_unless_present = "to_any")]
        to: Option<String>,
        /// Instead of TO: which of these functions or code addresses (comma-separated or repeated; an
        /// address inside a function stands for it) are reachable within --depth, each with its shortest chain.
        #[arg(long, value_delimiter = ',', num_args = 1.., conflicts_with_all = ["to", "with_observed"])]
        to_any: Vec<String>,
        /// Maximum call-chain depth (hops).
        #[arg(long, default_value_t = 8)]
        depth: usize,
        /// Explicit observed-edge store tied to this binary; sample counts are not call counts.
        #[arg(long)]
        with_observed: Option<PathBuf>,
        /// Also follow `dyn` calls (`call [reg+off]`; on arm64 `ldr xN, [xM, #off]` then `blr xN`)
        /// to every vtable method stored at that offset: candidate edges, marked `?`.
        #[arg(long, conflicts_with_all = ["to_any", "with_observed"])]
        via_vtables: bool,
    },
    /// Indented caller or callee tree of a function, with ranges and first panic locations.
    Tree {
        /// Root function (address or symbol name).
        addr: String,
        /// Show callers instead of callees.
        #[arg(long)]
        callers: bool,
        /// Show callees (default).
        #[arg(long)]
        callees: bool,
        /// Maximum tree depth.
        #[arg(long, default_value_t = 3)]
        depth: usize,
        /// Explicit observed-edge store tied to this binary; sample counts are not call counts.
        #[arg(long)]
        with_observed: Option<PathBuf>,
    },
    /// Counterpart of each function in another build of the binary, scored by shared locations, strings, immediates and call graph.
    #[command(visible_alias = "diff")]
    Match(crate::matching_cli::MatchArgs),
    /// Other monomorphized copies of a function in the same binary, scored by shared locations, strings, control flow, instruction classes and callees.
    Twins {
        /// Function address or symbol name.
        #[arg(value_name = "ADDR")]
        addr: String,
        /// Maximum number of twins listed, and of related rows.
        #[arg(long, default_value_t = 20, value_parser = crate::twins::parse_top)]
        top: usize,
        /// Minimum twin score (0 to 1).
        #[arg(long, default_value_t = crate::twins::DEFAULT_MIN_SCORE, value_parser = crate::twins::parse_min_score)]
        min_score: f64,
        /// Emit the report as JSON.
        #[arg(long)]
        json: bool,
    },
    /// The chain of one enum variant by its wire name: the enums holding it with its index, the functions writing and reading the name, the jump tables dispatching over the enum and the handlers of its arm.
    Route {
        /// Wire name of the variant (its serde name), matched exactly.
        #[arg(value_name = "NAME")]
        name: String,
        /// Maximum number of dispatch tables listed per enum.
        #[arg(long, default_value_t = 10, value_parser = crate::twins::parse_top)]
        top: usize,
        /// Calls from the arm listed below it: 1 lists the handlers, up to 4 their callees too.
        #[arg(long, default_value_t = 1, value_parser = crate::route::parse_depth)]
        depth: usize,
        /// Emit the report as JSON (`schema_version` 1).
        #[arg(long)]
        json: bool,
    },
    /// Annotated disassembly of the function containing an address.
    Asm {
        /// An address inside the function; optional with --from, whose function is used.
        #[arg(value_parser = parse_number, required_unless_present = "from")]
        addr: Option<u64>,
        /// First address to print.
        #[arg(long, value_parser = parse_number)]
        from: Option<u64>,
        /// End address (exclusive).
        #[arg(long, value_parser = parse_number)]
        to: Option<u64>,
    },
    /// Pseudo-C decompilation of the functions containing each address.
    #[command(visible_alias = "decomp")]
    C {
        /// Addresses inside the functions to decompile.
        #[arg(required = true, value_parser = parse_number)]
        addrs: Vec<u64>,
        /// First address to print.
        #[arg(long, value_parser = parse_number)]
        from: Option<u64>,
        /// End address (exclusive).
        #[arg(long, value_parser = parse_number)]
        to: Option<u64>,
        /// Write each decompiled function to `<OUT>/<start>.c` (`<start>.cs` for a .NET method) in parallel and print path, size and elapsed time.
        #[arg(long)]
        out: Option<PathBuf>,
        /// Rewrite raw pointer offsets as inferred `->f_<off>` field hints using layout recovery.
        #[arg(long)]
        fields: bool,
        /// Keep residual labels and gotos instead of introducing skip flags; retain structured loops and branches.
        #[arg(long = "goto")]
        keep_gotos: bool,
        /// Emit only basic blocks that can reach this instruction address.
        #[arg(long = "only-paths-to", value_name = "ADDR", value_parser = parse_number)]
        only_paths_to: Option<u64>,
        /// Read a variable as an object of a class `classes` lists, its fields by name: `arg_1=TSettings`, `slot_80=TRequest`, `arg_0->Owner=TForm`; or an address as a record: `0x4302c0=TConfig`. Repeat for several.
        #[arg(long = "type", value_name = "VAR=CLASS", value_parser = crate::pascal::stated::parse)]
        types: Vec<(String, String)>,
    },
    /// Backward program slice: minimal pseudo-C statements and branches reaching a target address or text.
    Slice {
        /// Function address or symbol name.
        addr: String,
        /// Target hex address, call name, field offset, or string substring inside the function.
        #[arg(long, required_unless_present = "to_field", conflicts_with = "to_field")]
        to: Option<String>,
        /// Target memory field: offset relative to a base register at an instruction address (`+0x10 of rax@0xVA`).
        #[arg(long = "to-field", value_name = "FIELD")]
        to_field: Option<String>,
        /// Rewrite raw pointer offsets as inferred `->f_<off>` field hints before slicing.
        #[arg(long)]
        fields: bool,
        /// Keep residual labels and gotos in the sliced pseudo-C.
        #[arg(long = "goto")]
        keep_gotos: bool,
    },
    /// Normalized cross-build pseudo-C diff between counterpart functions in two binaries, or of
    /// two functions in this binary (`diff-c A B`).
    #[command(name = "diff-c")]
    DiffC {
        /// The other binary build to compare against; without it, `diff-c A B` compares two
        /// functions of this binary and keeps callee names.
        #[arg(long)]
        other: Option<PathBuf>,
        /// Functions in this binary to compare (addresses or symbol names).
        #[arg(required = true)]
        addrs: Vec<String>,
        /// Explicit counterpart address/symbol in `--other` (auto-matched when omitted).
        #[arg(long)]
        target: Option<String>,
        /// Rewrite raw pointer offsets as inferred `->f_<off>` field hints before diffing.
        #[arg(long)]
        fields: bool,
    },
    /// Parallel modular pseudo-C dump grouped by recovered Rust source paths (`<OUT>/crate/src/mod.c`); on a .NET assembly, every method as pseudo-C# to `<OUT>/<start>.cs`.
    Dump {
        /// Output directory for grouped `.c` module files.
        #[arg(long)]
        out: PathBuf,
        /// Optional substring filter on source path or symbol name (e.g. `src/loops.rs`).
        #[arg(long)]
        src: Option<String>,
        /// Rewrite raw pointer offsets as inferred `->f_<off>` field hints.
        #[arg(long)]
        fields: bool,
        /// Keep residual labels and gotos in every dumped function.
        #[arg(long = "goto")]
        keep_gotos: bool,
    },
    /// Enum variant whose `Display`/`match` arm names a text: the jump-table index of the referencing arm.
    Error {
        /// Text (or part of it) the variant's message contains.
        text: String,
        /// Also accept references this many bytes before the text (rustc format pieces start with a length byte).
        #[arg(long, default_value_t = 1)]
        back: u64,
    },
    /// What changed between two builds of one program, in one ranked report: serde shapes, error tables, constants, block and instruction counts, new and removed functions.
    ///
    /// Takes the two binaries as paths, OLD first, and needs no `--bin`.
    Changes(crate::changes::ChangesArgs),
    /// Compare `live stat --json` runs: the change of each counter, and the spread of the runs on each side.
    ///
    /// Reads the JSON files only and needs no `--bin`.
    Stat(crate::profile::stat::StatCommand),
    /// Every variant of the enum whose `Display` arm names a text: index, message template and placeholder count.
    Errors {
        /// Text (or part of it) one variant's message contains, or a `0x` address inside the `Display` function.
        target: String,
        /// The jump table (or data table) to read, when the text is referenced from several.
        #[arg(long, value_parser = parse_number)]
        table: Option<u64>,
        /// Also accept references this many bytes before the text (rustc format pieces start with a length byte).
        #[arg(long, default_value_t = 1)]
        back: u64,
        /// Find the same enum in another binary and compare the two variant lists by template.
        #[arg(long, value_name = "OTHER_BIN")]
        diff: Option<std::path::PathBuf>,
        /// Emit the result as JSON (`schema_version` 1).
        #[arg(long)]
        json: bool,
    },
    /// Candidate checks that build an error: stores of the message's enum tag (value, width, layout), possible inner→outer conversions, and the conditions guarding each.
    Origin {
        /// Text (or part of it) the variant's message contains, or an address inside its `Display` arm.
        target: String,
        /// Also accept references this many bytes before the text (rustc format pieces start with a length byte).
        #[arg(long, default_value_t = 1)]
        back: u64,
        /// Conversion levels followed from the message's enum inward.
        #[arg(long, default_value_t = 3)]
        depth: usize,
        /// Sites rendered with their guarding pseudo-C; the rest are listed.
        #[arg(long, default_value_t = 12)]
        limit: usize,
        /// Also print the backward slice of every rendered site.
        #[arg(long)]
        slice: bool,
        /// Calls a tag passed as an argument is followed through after the function it is passed to.
        #[arg(long, default_value_t = 3)]
        arg_depth: usize,
    },
    /// Jump-table arms of the function containing an address for enum variant indices (all when
    /// none are given), with the texts they name and the calls each arm makes.
    Variant {
        /// An address inside the function.
        #[arg(value_parser = parse_number)]
        addr: u64,
        /// Enum variant indices or inclusive ranges (`7 0x2c 218-222`); every index when omitted.
        indices: Vec<String>,
        /// Only the jump table at this address (`table` in the output).
        #[arg(long, value_parser = parse_number)]
        table: Option<u64>,
        /// Name each index after a function writing the enum's variant names (its `Display`,
        /// `Serialize` or `Debug`), matched through the tag value when both tag loads are found.
        #[arg(long, value_parser = parse_number)]
        names_from: Option<u64>,
    },
    /// Execute a function in an x86-64 interpreter and print what it returns or why it stopped.
    ///
    /// Registers start at zero except those given with `--arg` and `rsp`, which points into a private
    /// stack and cannot be set; the image's data is mapped, writable data copied per run. Calls to
    /// imports stop unless stubbed or covered by a native helper
    /// (libm rounding, `sqrt`, `fmod`, `mem*`, `strlen`), which gives the result and the memory
    /// effects of its C function but sets no `errno`. Any instruction not reproduced exactly
    /// (system calls, AVX, unknown instructions) is a stop, not a guess.
    Run {
        /// The function: an address or a symbol name.
        addr: String,
        /// A register value `REG=VALUE`: `rdi=0x10`, `edi=-1` (zero-extended), `xmm0=1.5` (f64),
        /// `xmm0=f32:1.5` or `xmm0=bits:0x3ff8000000000000`.
        #[arg(long = "arg", value_name = "REG=VALUE")]
        args: Vec<String>,
        /// Bytes written at an address before the run (`0x500000000000=2a000000`); the pages appear on demand.
        #[arg(long, value_name = "ADDR=HEX")]
        mem: Vec<String>,
        /// A call to ADDR (a function, PLT stub or GOT slot address, or an import name) returns RET in
        /// rax instead (`xmm0:1.5` returns a float).
        #[arg(long = "stub", value_name = "ADDR=RET")]
        stubs: Vec<String>,
        /// Run one case per line of a JSON-lines file (`-` reads stdin): `{"args": [...], "mem": [...],
        /// "stubs": [...]}` on top of the flags above; prints one JSON line per case.
        #[arg(long, value_name = "FILE")]
        cases: Option<String>,
        /// Step budget before the run stops with `step_limit`: an instruction is one step, a `rep`
        /// string instruction one per element (one when the count is 0); a repeat that would not
        /// fit in what is left stops before it starts.
        #[arg(long, default_value_t = 1_000_000)]
        max_steps: u64,
        /// Print one JSON object (`schema_version` 1) for the single run; `--cases` prints JSON
        /// lines with or without it.
        #[arg(long)]
        json: bool,
    },
    /// Jump-table indices whose arm holds each address (closest preceding arm of every table, best first).
    Arm {
        /// Code addresses to place in jump-table arms.
        #[arg(required = true, value_parser = parse_number)]
        addrs: Vec<u64>,
    },
    /// Source places in the function containing an address: the Rust panic locations it passes, or the
    /// DWARF line table of a binary without panic locations.
    Src {
        /// An address inside the function.
        #[arg(value_parser = parse_number)]
        addr: u64,
    },
    /// Functions whose source places are in a file containing a pattern (and optionally at one line):
    /// Rust panic locations, or the DWARF line table.
    Where {
        /// Substring of the source file path.
        pattern: String,
        /// Only locations on this line.
        #[arg(long)]
        line: Option<u32>,
    },
    /// Distinct source files (optionally containing a pattern) with counts: of the panic locations,
    /// or of the lines with code in the DWARF line table.
    Files {
        /// Substring of the source file path; all files when omitted.
        pattern: Option<String>,
    },
    /// Reconstructed struct field layout accessed via an argument register (and optionally callees receiving it).
    Layout {
        /// Function address or symbol name.
        addr: String,
        /// Parameter or general-purpose register holding the struct pointer.
        #[arg(long, default_value = "rdi")]
        reg: String,
        /// Follow direct/slot calls one hop where the struct pointer is forwarded.
        #[arg(long)]
        callees: bool,
    },
    /// Candidate Serde field layouts backed by key-string and memory-access instruction witnesses.
    Field {
        /// Single serialized key to query; with only --within, every key that function passes.
        #[arg(required_unless_present_any = ["keys", "within"], conflicts_with = "keys")]
        name: Option<String>,
        /// Exact comma-separated set of sibling serialized keys (`--keys c,m,e`).
        #[arg(long, value_name = "KEYS")]
        keys: Option<String>,
        /// Only functions containing this address or symbol.
        #[arg(long)]
        within: Option<String>,
        /// Emit the structured report as JSON.
        #[arg(long)]
        json: bool,
        /// Require this many distinct serialized offsets on the same input root in an accessor.
        #[arg(long, default_value_t = 2)]
        min_offsets: usize,
        /// Accept a key-set candidate matching at least N requested keys; defaults to the full set.
        #[arg(long)]
        min_keys: Option<usize>,
        /// Include partial key-reference seeds even when no direct-call path combines them.
        #[arg(long, requires = "keys")]
        exhaustive_key_seeds: bool,
        /// Maximum sibling helper functions selected into the discovery context (1..=8192).
        #[arg(long, default_value_t = crate::serde_fields::DEFAULT_KEY_FUNCTION_BUDGET)]
        max_functions: usize,
        /// Maximum decoded instructions per function for key/value analysis (1..=65536); also admits functions up to 8 bytes per instruction (32 KiB at the default).
        #[arg(long, default_value_t = crate::serde_fields::DEFAULT_KEY_INSTRUCTION_BUDGET)]
        max_instructions: usize,
        /// Show accessor instructions that may write the queried field.
        #[arg(long)]
        write: bool,
        /// Require writes to every comma-separated field name.
        #[arg(long, requires = "write", conflicts_with = "layout_only")]
        writes_all_of: Option<String>,
        /// Only writers whose offsets are relative to this kind of pointer (`returned`: a pointer
        /// returned by a call, such as a map lookup).
        #[arg(long, value_enum, default_value_t, requires = "write", conflicts_with = "layout_only")]
        writer_root: crate::serde_fields::WriterRoot,
        /// Maximum accessor rows (1..=128).
        #[arg(long, default_value_t = 64)]
        limit: usize,
        /// Skip the global accessor search while inspecting layout evidence.
        #[arg(long)]
        layout_only: bool,
    },
    /// Serde type shapes: fields in declaration order with the ones a short input may leave out,
    /// enum variants with their indices and tagging, and the types each one goes on to read.
    Schema {
        /// A Rust type name, the wire name of a variant or a field, or an address (`0x...`) of
        /// a visitor or of its evidence; every type when omitted.
        root: Option<String>,
        /// Compare with the types of another build: `this` is the binary given with --bin,
        /// `other` is this one.
        #[arg(long, value_name = "OTHER_BIN")]
        diff: Option<std::path::PathBuf>,
        /// Emit the structured report as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Inspect a live Linux process via procfs (maps, address translation, and xref memory scan).
    #[cfg(not(windows))]
    Live(crate::live::cli::LiveCommand),
    /// Read typed data at a virtual address.
    Data {
        /// Virtual address to read from (`0x...` hex or decimal).
        #[arg(value_parser = parse_number)]
        va: u64,
        /// Data type to read (f64, f32, u64, u32, u16, u8, i64, i32, i16, i8, bytes, str).
        #[arg(long = "as")]
        as_type: crate::data::DataType,
        /// Number of elements to read (byte count for bytes; default 1, or 64 for bytes).
        #[arg(long)]
        count: Option<usize>,
        /// Maximum string length to read up to the first NUL (default 256).
        #[arg(long = "max-len", default_value_t = 256)]
        max_len: usize,
    },
}

pub fn parse_number(text: &str) -> Result<u64, String> {
    let parsed = text.strip_prefix("0x").map_or_else(|| text.parse::<u64>(), |hex| u64::from_str_radix(hex, 16));
    parsed.map_err(|error| format!("{text}: {error}"))
}

/// A `0x` hex address argument; anything else is text.
pub fn hex_address(text: &str) -> Option<u64> {
    u64::from_str_radix(text.strip_prefix("0x")?, 16).ok()
}

#[cfg(test)]
mod tests {
    use super::{hex_address, parse_number};

    #[test]
    fn numbers_are_hex_with_a_prefix_and_decimal_without() {
        assert_eq!(parse_number("0x194"), Ok(404));
        assert_eq!(parse_number("404"), Ok(404));
        assert!(parse_number("0xzz").is_err());
        assert_eq!(hex_address("0x439041"), Some(0x43_9041));
        assert_eq!(hex_address("some text"), None);
        assert_eq!(hex_address("404"), None);
    }

    #[test]
    fn version_says_where_to_report_a_problem_and_v_stays_one_line() {
        use clap::CommandFactory;
        let short = super::Cli::command().render_version();
        assert_eq!(short.trim_end(), concat!("xref ", env!("CARGO_PKG_VERSION")));
        let long = super::Cli::command().render_long_version();
        assert_eq!(long.lines().next(), Some(short.trim_end()), "{long}");
        assert!(long.contains("https://github.com/alex09x/xref/issues/new/choose"), "{long}");
        assert!(long.contains("the exact command with its full output"), "{long}");
    }
}
