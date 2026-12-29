/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Symbolic expressions, operands, and stack/TLS addressing for pseudo-C lifting.

use std::collections::HashMap;

use iced_x86::{Instruction, MemorySize, Mnemonic, OpKind, Register};

pub use crate::cond::{FlagOp, Flags, cond_expr, neg_cond_expr};
use crate::image::{Image, Slot};
use crate::locations::Location;
use crate::reduce::trim_parens;
use crate::simplify::{addend, simplify_linear};
use crate::source::location_at;
use crate::stack_args::Place;

/// The argument and callee-saved registers of the convention this run reads code with (#301).
pub use crate::abi::{ABI_ARGS, CALLEE_SAVED};
pub const IGNORED: [Mnemonic; 3] = [Mnemonic::Nop, Mnemonic::Endbr64, Mnemonic::Leave];
/// Moves, with the two-operand VEX forms of the SSE ones (`vmovsd xmm0, [m]`, `vmovaps xmm1, xmm0`);
/// the three-operand `vmovsd`/`vmovss` register merges are lifted by `float_alu`.
pub const MOVES: [Mnemonic; 21] = [
    Mnemonic::Movapd,
    Mnemonic::Vmovapd,
    Mnemonic::Movupd,
    Mnemonic::Vmovupd,
    Mnemonic::Mov,
    Mnemonic::Movzx,
    Mnemonic::Movsx,
    Mnemonic::Movsxd,
    Mnemonic::Movaps,
    Mnemonic::Movups,
    Mnemonic::Movsd,
    Mnemonic::Movss,
    Mnemonic::Movdqa,
    Mnemonic::Movdqu,
    Mnemonic::Vmovaps,
    Mnemonic::Vmovups,
    Mnemonic::Vmovsd,
    Mnemonic::Vmovss,
    Mnemonic::Vmovdqa,
    Mnemonic::Vmovdqu,
    Mnemonic::Lea,
];
pub const BIN_OPS: &[(Mnemonic, &str)] = &[
    (Mnemonic::Add, "+"),
    (Mnemonic::Sub, "-"),
    (Mnemonic::And, "&"),
    (Mnemonic::Or, "|"),
    (Mnemonic::Xor, "^"),
    (Mnemonic::Shl, "<<"),
    (Mnemonic::Shr, ">>"),
    (Mnemonic::Sar, ">>"),
    (Mnemonic::Imul, "*"),
];
pub const UNARY_OPS: &[(Mnemonic, &str, &str)] = &[
    (Mnemonic::Inc, "(", " + 1)"),
    (Mnemonic::Dec, "(", " - 1)"),
    (Mnemonic::Neg, "(-", ")"),
    (Mnemonic::Not, "(~", ")"),
    (Mnemonic::Bswap, "__builtin_bswap64(", ")"),
    (Mnemonic::Popcnt, "__builtin_popcountll(", ")"),
];

/// The registers a call changes in the convention this run reads code with.
use crate::abi::VOLATILE as SCRATCH;

const MEM_TYPES: &[(MemorySize, &str)] = &[
    (MemorySize::UInt8, "u8"),
    (MemorySize::Int8, "u8"),
    (MemorySize::UInt16, "u16"),
    (MemorySize::Int16, "u16"),
    (MemorySize::UInt32, "u32"),
    (MemorySize::Int32, "u32"),
    (MemorySize::DwordOffset, "u32"),
];

#[derive(Default)]
pub struct State {
    pub regs: HashMap<Register, String>,
    pub inline_regs: HashMap<Register, String>,
    pub stack: HashMap<i64, String>,
    pub dirty: Vec<Register>,
    pub pushed: Vec<String>,
    pub noted_callees: Vec<u64>,
    pub flags: Option<Flags>,
    pub switch_idx: Option<String>,
    pub rodata_ptrs: HashMap<Register, u64>,
    /// The constant (0 or -1) each web with one definition holds, by web.
    pub const_saved: HashMap<usize, String>,
    /// The function address each web with one definition holds, by web.
    pub fn_saved: HashMap<usize, String>,
    /// The webs the current instruction reads, by register.
    pub read_webs: Vec<(Register, usize)>,
    pub cur_norm_sp: Option<i64>,
    /// The stack argument that the current instruction names.
    pub cur_arg: Option<Place>,
    /// The place on the stack that the current instruction adds an index register to.
    pub cur_indexed: Option<i64>,
    pub uses_fp: bool,
    pub in_prologue: bool,
    /// Variable standing for a non-GPR register between blocks (`arg_f0` for a float parameter in
    /// `xmm0`); registers not listed use their own name.
    pub homes: Vec<(Register, String)>,
    /// The x87 register stack, `st(0)` last (`crate::fpu`).
    pub x87: Vec<String>,
    /// What the last x87 comparison left in the status word.
    pub fpu_status: Option<crate::fpu::status::Status>,
    /// The number the first stack argument takes, after those in registers
    /// (`crate::abi::stack_arg_first`).
    pub stack_arg_first: usize,
    /// On 32-bit x86, the values stored at `[esp+N]` since `esp` last moved: the outgoing stack
    /// arguments of the next call, by `N`.
    pub outgoing: std::collections::BTreeMap<i64, String>,
    /// On 32-bit x86, the values on the stack for a call behind the next one, by their places from `esp` at the entry.
    pub waiting: std::collections::BTreeMap<i64, String>,
    /// What the 32-bit call that the current instruction makes finds on the stack.
    pub call: Option<crate::i386::passed::Call>,
    /// The code has moved `esp` down for them behind the prologue, so what it stores there are arguments.
    pub allocated: bool,
    /// What x86-64 code has stored in the frame since the start of the block.
    pub stores: crate::outgoing::Stores,
    /// The floating-point side of the call that the current instruction makes, when it is known.
    pub call_floats: Option<crate::call_floats::CallFloats>,
    /// The stack arguments of the call that the current instruction makes.
    pub stack_args: Vec<String>,
    /// The parameters and slots that are declared as numbers in floating point, with their types.
    pub numbers: std::rc::Rc<HashMap<String, &'static str>>,
    /// The names of single-precision values.
    pub singles: std::collections::HashSet<String>,
    /// The calls whose text waits in an expression that is not printed yet.
    pub pending_calls: Vec<crate::inlined_calls::Pending>,
}

impl State {
    /// What `known` (`const_saved` or `fn_saved`) holds for the web the current instruction reads in
    /// `reg`.
    pub fn saved(&self, known: &HashMap<usize, String>, reg: Register) -> Option<String> {
        let full = reg.full_register();
        let &(_, web) = self.read_webs.iter().find(|(read, _)| *read == full)?;
        known.get(&web).cloned()
    }

    /// The arguments that the code has put on the stack for the next call.
    pub fn passed(&mut self) -> impl Iterator<Item = &mut String> {
        self.pushed.iter_mut().chain(self.outgoing.values_mut()).chain(self.waiting.values_mut())
    }

    pub fn reg(&mut self, reg: Register) -> String {
        let full = reg.full_register();
        self.dirty.retain(|r| *r != full);
        self.regs.get(&full).cloned().unwrap_or_else(|| self.home(full))
    }

    /// The name of the stack argument at `place`.
    pub fn stack_arg(&self, place: Place) -> String {
        format!("arg_{}", self.stack_arg_first + place.index)
    }

    pub fn home(&self, reg: Register) -> String {
        let full = reg.full_register();
        self.homes.iter().find(|(r, _)| *r == full).map_or_else(|| reg_name(full), |(_, name)| name.clone())
    }

    pub fn set_reg(&mut self, reg: Register, value: String) {
        let full = reg.full_register();
        self.dirty.retain(|r| *r != full);
        self.dirty.push(full);
        self.regs.insert(full, value);
    }

    pub fn clear_scratch(&mut self) {
        for reg in SCRATCH {
            self.regs.remove(&reg);
            self.rodata_ptrs.remove(&reg);
        }
        self.inline_regs.clear();
        self.dirty.clear();
        self.pushed.clear();
    }

    /// A call clobbers the xmm registers in `mask` (all of them under the ABI): a later read shows
    /// the register itself (or the call's float result, bound afterwards), never a value or float
    /// parameter name from before the call.
    pub fn clobber_xmm(&mut self, mask: u16) {
        for z in (0..16).filter(|i| mask & (1 << i) != 0).map(crate::sig::xmm::zmm) {
            if self.regs.contains_key(&z) || self.homes.iter().any(|(r, _)| *r == z) {
                self.regs.insert(z, reg_name(z));
            }
        }
    }
}

pub fn reg_name(reg: Register) -> String {
    let full = reg.full_register();
    // 32-bit x86 code names its registers `eax`..`edi`.
    let full = if full.is_gpr64() && crate::abi::ptr() == 4 { reg.full_register32() } else { full };
    format!("{full:?}").to_ascii_lowercase()
}

pub fn stack_name(disp: i64) -> String {
    if disp >= 0 { format!("slot_{disp:x}") } else { format!("slot_m{:x}", disp.unsigned_abs()) }
}

pub fn wrap_unary(pre: &str, val: &str, post: &str) -> String {
    if pre == "(-" && val.starts_with('-') && crate::brackets::is_one(val) {
        format!("({}{post}", crate::brackets::negate(val))
    } else if matches!(pre, "(-" | "(~") && val.contains(' ') && trim_parens(val) == val {
        format!("{pre}({val}){post}")
    } else if post.starts_with([' ', '+', '-']) {
        format!("{pre}{}{post}", addend(val))
    } else {
        format!("{pre}{val}{post}")
    }
}

pub fn num(val: u64) -> String {
    let signed = val.cast_signed();
    if (-64..=1024).contains(&signed) { format!("{signed}") } else { format!("{val:#x}") }
}

pub fn mem_type(size: MemorySize) -> &'static str {
    if size.size() == 16 {
        return "u128";
    }
    MEM_TYPES.iter().find(|(s, _)| *s == size).map_or("u64", |(_, name)| *name)
}

/// The type of the value that `ins` reads or writes in memory: `movsx` and `movsxd` load a signed one.
pub fn access_type(ins: &Instruction) -> &'static str {
    let ty = mem_type(ins.memory_size());
    if !matches!(ins.mnemonic(), Mnemonic::Movsx | Mnemonic::Movsxd) {
        return ty;
    }
    match ty {
        "u8" => "i8",
        "u16" => "i16",
        "u32" => "i32",
        other => other,
    }
}

/// What the code at an address names; else the load of type `ty` from it.
pub fn describe_rip(
    image: &Image,
    locations: &[Location],
    place: u64,
    is_lea: bool,
    (size, ty): (MemorySize, &str),
) -> String {
    if let Some(loc) = location_at(locations, place) {
        return format!("\"{}:{}:{}\"", crate::callee_meta::sanitize_panic_path(&loc.file), loc.line, loc.col);
    }
    if image.function_at(place).is_some() {
        return crate::names::c_name(image, place);
    }
    match image.slot(place) {
        Some(Slot::Import(name)) => return name.to_owned(),
        Some(Slot::Pointer(target)) if is_lea || size == MemorySize::UInt64 => {
            if image.function_at(target).is_some() {
                return crate::names::c_name(image, target);
            }
            if let Some((text, true)) = image.rodata_preview(target) {
                return format!("{text:?}");
            }
            return format!("{target:#x}");
        }
        _ => {}
    }
    if is_lea && let Some(text) = crate::pascal::strings::literal(image, place) {
        return text;
    }
    // The slot an IL2CPP method reads a string literal through (#350).
    if !is_lea
        && size == MemorySize::UInt64
        && let Some(text) = crate::il2cpp::il2cpp(image).and_then(|il2cpp| il2cpp.literal_at(place))
    {
        return format!("{text:?}");
    }
    if is_lea && let Some((text, true)) = image.rodata_preview(place) {
        return format!("{text:?}");
    }
    if is_lea { format!("{place:#x}") } else { format!("*({ty} *){place:#x}") }
}

pub fn mem_expr(image: &Image, locations: &[Location], state: &mut State, instruction: &Instruction) -> String {
    let is_lea = instruction.mnemonic() == Mnemonic::Lea;
    if instruction.is_ip_rel_memory_operand() {
        let access = (instruction.memory_size(), access_type(instruction));
        return describe_rip(image, locations, instruction.ip_rel_memory_address(), is_lea, access);
    }
    // Only code that asks for its own address has an address without a register here (`i386::pic`).
    if let Some(place) = crate::scan::lea_address(instruction) {
        return describe_rip(image, locations, place, true, (MemorySize::UInt32, "u32"));
    }
    // 32-bit code reads the slot of an import by its address.
    if !is_lea
        && image.metadata.i386
        && instruction.memory_size().size() == 4
        && let Some(Slot::Import(name)) = crate::scan::memory_address(instruction).and_then(|place| image.slot(place))
    {
        return name.to_owned();
    }
    let seg = match instruction.segment_prefix() {
        Register::FS => Some("fs:"),
        Register::GS => Some("gs:"),
        _ => None,
    };
    let base = instruction.memory_base();
    let index = instruction.memory_index();
    let disp = instruction.memory_displacement64().cast_signed();
    // `[edx-0x4d]` in 32-bit code, where the decoder gives the 32 bits.
    let below = (0x8000_0000..=0xffff_ffff).contains(&disp);
    let place = || crate::imm_refs::mapped(image, disp.cast_unsigned());
    let short = crate::abi::ptr() == 4 && base != Register::None && below && (disp >= 0xffff_0000 || !place());
    let disp = if short { disp - 0x1_0000_0000 } else { disp };
    // The name of a place on the stack stands for the base register of an indexed access (#491).
    let on_stack = match state.cur_arg {
        Some(place) => Some(crate::stack_args::address(&state.stack_arg(place), place)),
        None => state.cur_indexed.map(|norm| format!("&{}", stack_name(norm))),
    };
    if let Some(place) = state.cur_arg.filter(|_| index == Register::None) {
        let name = state.stack_arg(place);
        return if is_lea {
            crate::stack_args::address(&name, place)
        } else {
            crate::stack_args::read(instruction, &name, place, access_type(instruction))
        };
    }
    if seg.is_none()
        && index == Register::None
        && (base.full_register() == Register::RSP
            || (state.uses_fp && base.full_register() == Register::RBP && state.cur_norm_sp.is_some()))
    {
        let norm = state.cur_norm_sp.unwrap_or(disp);
        let slot = stack_name(norm);
        return if is_lea { format!("&{slot}") } else { state.stack.get(&norm).cloned().unwrap_or(slot) };
    }
    let ty = access_type(instruction);
    let disp = if on_stack.is_some() { 0 } else { disp };
    let (msz, scale) = (instruction.memory_size().size(), i64::from(instruction.memory_index_scale()));
    if seg.is_none()
        && base != Register::None
        && index != Register::None
        && !is_lea
        && ((msz == 1 && scale == 1 && disp == 0) || (msz == 8 && scale == 8 && disp % 8 == 0))
    {
        let (b, i) = (on_stack.unwrap_or_else(|| state.reg(base)), state.reg(index));
        let elem_off = if scale > 0 { disp / scale } else { 0 };
        let idx = match elem_off.cmp(&0) {
            std::cmp::Ordering::Greater => simplify_linear(&format!("{i} + {}", num(elem_off.cast_unsigned()))),
            std::cmp::Ordering::Less => simplify_linear(&format!("{i} - {}", num(elem_off.unsigned_abs()))),
            std::cmp::Ordering::Equal => i,
        };
        // The base is a sum of bytes: the cast must take all of it (#432).
        return format!("(({ty} *){})[{idx}]", crate::simplify::grouped(&b));
    }
    let mut parts = Vec::new();
    let doubled = base != Register::None && base == index && on_stack.is_none() && scale > 0;
    if base != Register::None && !doubled {
        let text = on_stack.unwrap_or_else(|| addend(&state.reg(base)));
        // A table of longer numbers that starts like a text is no text.
        let table =
            state.rodata_ptrs.get(&base.full_register()).filter(|_| text.starts_with('"') && msz > 1 && !is_lea);
        parts.push(table.map_or(text, |place| format!("{place:#x}")));
    }
    if index != Register::None {
        let i = addend(&state.reg(index));
        let scale = instruction.memory_index_scale() + u32::from(doubled);
        let wrapped = if scale > 1 && i.contains(' ') && trim_parens(&i) == i { format!("({i})") } else { i };
        parts.push(if scale > 1 { format!("{wrapped} * {scale}") } else { wrapped });
    }
    let mut addr = parts.join(" + ");
    if disp > 0 || addr.is_empty() {
        let d = num(disp.cast_unsigned());
        addr = if addr.is_empty() { d } else { format!("{addr} + {d}") };
    } else if disp < 0 {
        addr = format!("{addr} - {}", num(disp.unsigned_abs()));
    }
    let addr = simplify_linear(&addr);
    let prefixed = seg.map_or_else(|| addr.clone(), |p| format!("{p}{addr}"));
    if is_lea { prefixed } else { format!("*({ty} *)({prefixed})") }
}

pub fn op_expr(
    image: &Image,
    locations: &[Location],
    state: &mut State,
    instruction: &Instruction,
    operand: u32,
) -> String {
    match instruction.op_kind(operand) {
        OpKind::Register => state.reg(instruction.op_register(operand)),
        OpKind::Memory => mem_expr(image, locations, state, instruction),
        // A Free Pascal string constant is passed by the address of its text.
        _ => {
            let value = instruction.immediate(operand);
            crate::pascal::strings::literal(image, value).unwrap_or_else(|| num(value))
        }
    }
}

#[cfg(test)]
mod tests;
