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
use crate::simplify::simplify_linear;
use crate::source::location_at;

/// The argument and callee-saved registers of the convention this run reads code with (#301).
pub use crate::abi::{ABI_ARGS, CALLEE_SAVED};
pub const IGNORED: [Mnemonic; 3] = [Mnemonic::Nop, Mnemonic::Endbr64, Mnemonic::Leave];
/// Moves, with the two-operand VEX forms of the SSE ones (`vmovsd xmm0, [m]`, `vmovaps xmm1, xmm0`);
/// the three-operand `vmovsd`/`vmovss` register merges are lifted by `float_alu`.
pub const MOVES: [Mnemonic; 19] = [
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
    pub arg_base_rsp: Option<i64>,
    pub cur_norm_sp: Option<i64>,
    /// Where above the frame the current instruction reads or writes a stack argument.
    pub cur_arg_sp: Option<i64>,
    pub uses_fp: bool,
    pub arg_base_rbp: Option<i64>,
    pub in_prologue: bool,
    /// Variable standing for a non-GPR register between blocks (`arg_f0` for a float parameter in
    /// `xmm0`); registers not listed use their own name.
    pub homes: Vec<(Register, String)>,
    /// The x87 register stack, `st(0)` last (`crate::float_alu::x87`).
    pub x87: Vec<String>,
    /// On 32-bit x86, the number the first stack argument takes: after `ecx` and `edx` for a
    /// fastcall or thiscall function (`crate::abi::stack_arg_first`).
    pub stack_arg_first: usize,
    /// On 32-bit x86, the values stored at `[esp+N]` since `esp` last moved: the outgoing stack
    /// arguments of the next call, by `N`.
    pub outgoing: std::collections::BTreeMap<i64, String>,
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

    pub fn reg(&mut self, reg: Register) -> String {
        let full = reg.full_register();
        self.dirty.retain(|r| *r != full);
        self.regs.get(&full).cloned().unwrap_or_else(|| self.home(full))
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
    if matches!(pre, "(-" | "(~") && val.contains(' ') && trim_parens(val) == val {
        format!("{pre}({val}){post}")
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

pub fn describe_rip(image: &Image, locations: &[Location], place: u64, is_lea: bool, size: MemorySize) -> String {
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
    if is_lea { format!("{place:#x}") } else { format!("*({} *){place:#x}", mem_type(size)) }
}

fn caller_arg_name(state: &State, base: Register, disp: i64) -> Option<String> {
    // Stack arguments follow the register ones, above the return address and the Windows x64
    // shadow area.
    let abi = crate::abi::current();
    let shadow = i64::try_from(abi.shadow()).unwrap_or(0);
    let ptr = abi.ptr();
    let idx = if let Some(above) = state.arg_base_rbp
        && base == Register::RBP
        && disp >= above + shadow
        && (disp - above) % ptr == 0
    {
        (disp - above - shadow) / ptr
    } else if let Some(ab) = state.arg_base_rsp
        && base == Register::RSP
        && disp >= ab + shadow
        && (disp - ab) % ptr == 0
        && !state.stack.contains_key(&disp)
    {
        (disp - ab - shadow) / ptr
    } else {
        return None;
    };
    let first = if abi == crate::abi::Abi::I386 { state.stack_arg_first } else { abi.register_args() };
    (idx < 8).then(|| format!("arg_{}", first + usize::try_from(idx).unwrap_or(0)))
}

pub fn mem_expr(image: &Image, locations: &[Location], state: &mut State, instruction: &Instruction) -> String {
    let is_lea = instruction.mnemonic() == Mnemonic::Lea;
    if instruction.is_ip_rel_memory_operand() {
        return describe_rip(image, locations, instruction.ip_rel_memory_address(), is_lea, instruction.memory_size());
    }
    let seg = match instruction.segment_prefix() {
        Register::FS => Some("fs:"),
        Register::GS => Some("gs:"),
        _ => None,
    };
    let base = instruction.memory_base();
    let index = instruction.memory_index();
    let disp = instruction.memory_displacement64().cast_signed();
    if seg.is_none()
        && !is_lea
        && index == Register::None
        && (base.full_register() != Register::RSP || state.cur_norm_sp.is_none())
        && let Some(arg) = caller_arg_name(state, base.full_register(), state.cur_arg_sp.unwrap_or(disp))
    {
        return arg;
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
    let ty = mem_type(instruction.memory_size());
    let (msz, scale) = (instruction.memory_size().size(), i64::from(instruction.memory_index_scale()));
    if seg.is_none()
        && base != Register::None
        && index != Register::None
        && !is_lea
        && ((msz == 1 && scale == 1 && disp == 0) || (msz == 8 && scale == 8 && disp % 8 == 0))
    {
        let (b, i) = (state.reg(base), state.reg(index));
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
    if base != Register::None {
        parts.push(state.reg(base));
    }
    if index != Register::None {
        let i = state.reg(index);
        let scale = instruction.memory_index_scale();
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
