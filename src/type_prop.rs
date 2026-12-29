/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Intra-procedural type evidence extraction and fixed-point web/slot type propagation.

use crate::callee_meta::{import_sig, is_target_noreturn};
use crate::graph::call_target;
use crate::image::Image;
use crate::locations::Location;
use crate::runtime::RuntimeMap;
use crate::source::location_at;
use crate::ssa_webs::{InsnMeta, SsaCfg, WebInfo};
use iced_x86::{
    ConditionCode, FlowControl, Instruction, InstructionInfoFactory, MemorySize, Mnemonic, OpAccess, OpKind, Register,
};
use std::collections::HashMap;

const EV_CODE_PTR: u16 = 1 << 0;
const EV_STACK_REF: u16 = 1 << 1;
const EV_NON_1B_MEM: u16 = 1 << 2;
const EV_SCALE8_MEM: u16 = 1 << 3;
const EV_NON_8B_MEM: u16 = 1 << 4;
const EV_IS_INDEX: u16 = 1 << 5;
const EV_SIGNED: u16 = 1 << 6;
const EV_UNSIGNED: u16 = 1 << 7;
const EV_BIT_OPS: u16 = 1 << 8;
/// An operand of a multiplication or a shift: C takes no pointer there.
const EV_NUMBER: u16 = 1 << 15;
const EV_MOVZX_1B: u16 = 1 << 9;
const EV_MOVZX_2B: u16 = 1 << 10;
const EV_ALL_32B: u16 = 1 << 11;
const EV_ALL_CALL: u16 = 1 << 12;

#[derive(Clone, Default)]
pub struct WebEv {
    pub flags: u16,
    pub loads: usize,
    pub stores: usize,
    pub scale_factor: Option<u64>,
    pub max_read_bytes: u8,
    pub plt_ty: Option<(&'static str, String)>,
}

impl WebEv {
    pub const fn has(&self, mask: u16) -> bool {
        (self.flags & mask) != 0
    }

    /// A table index or masked value is an integer selector. Comparisons alone are not: a
    /// function pointer is routinely null-checked before an indirect call.
    pub const fn is_int_operand(&self) -> bool {
        self.has(EV_IS_INDEX | EV_BIT_OPS)
    }
}

pub struct LocalTypes {
    pub web_ty: Vec<&'static str>,
    pub web_ev: Vec<WebEv>,
    pub slot_ty: HashMap<i64, &'static str>,
}

fn reg_op_webs<'a>(ins: &'a Instruction, meta: &'a InsnMeta) -> impl Iterator<Item = usize> + Clone + 'a {
    (0..ins.op_count())
        .filter(move |&op| ins.op_kind(op) == OpKind::Register)
        .filter_map(move |op| meta.web_of_read(ins.op_register(op)))
}

/// How many bytes `ins` itself reads of `reg`. A call says nothing: the callee can take less than the whole
/// register.
fn own_read(ins: &Instruction, reg: Register) -> u8 {
    let calls = ins.flow_control() != FlowControl::Next;
    let operands = (0..ins.op_count()).filter(|&k| ins.op_kind(k) == OpKind::Register).map(|k| ins.op_register(k));
    // `ah` is the upper byte of `ax`.
    let size = |named: Register| if crate::widths::is_high(named) { 2 } else { named.size() };
    let named = operands.filter(|named| named.full_register() == reg).map(size).max();
    let address = [ins.memory_base(), ins.memory_index()].into_iter().any(|part| part.full_register() == reg);
    let size = match named {
        // `lea ecx, [rdi+rdi*2]` takes the low half of the sum.
        _ if address && ins.mnemonic() == Mnemonic::Lea => ins.op0_register().size(),
        _ if address => 8,
        Some(size) => size,
        None if calls => 0,
        // `mul`, `cdqe` and the others that have a register without an operand. `rep movsb` moves bytes, and
        // `rdi`, `rsi` and `rcx` are read as a whole (#558).
        None => {
            let mut factory = InstructionInfoFactory::new();
            // `cmpxchg [rdi], ecx` reads `eax`, and what it can write is all of `rax`.
            let reads = |access| {
                use OpAccess::{CondRead, Read, ReadCondWrite, ReadWrite};
                matches!(access, Read | CondRead | ReadWrite | ReadCondWrite)
            };
            let used = factory.info(ins).used_registers().iter();
            let read = used.filter(|used| used.register().full_register() == reg && reads(used.access()));
            read.map(|used| size(used.register())).max().unwrap_or(0)
        }
    };
    u8::try_from(size.min(8)).unwrap_or(8)
}

fn is_movzx_sz(ins: &Instruction, msz: MemorySize, rsz: usize) -> bool {
    ins.mnemonic() == Mnemonic::Movzx
        && ((ins.op1_kind() == OpKind::Memory && ins.memory_size() == msz)
            || (ins.op1_kind() == OpKind::Register && ins.op1_register().size() == rsz))
}

fn collect_evidence(image: &Image, locs: &[Location], runtime: &RuntimeMap, ssa: &SsaCfg) -> Vec<WebEv> {
    let mut ev = vec![WebEv::default(); ssa.webs.len()];
    for (wid, w) in ssa.webs.iter().enumerate() {
        if !w.defs.is_empty() {
            // A variable that starts as a parameter has the width of that too (#564).
            let own = w.init_from_arg.is_none();
            let m1 = own && w.defs.iter().all(|&d| is_movzx_sz(&ssa.insns[d], MemorySize::UInt8, 1));
            let m2 = own && w.defs.iter().all(|&d| is_movzx_sz(&ssa.insns[d], MemorySize::UInt16, 2));
            let ac = w
                .defs
                .iter()
                .all(|&d| matches!(ssa.insns[d].flow_control(), FlowControl::Call | FlowControl::IndirectCall));
            let a32 = !m1
                && !m2
                && !ac
                && w.defs
                    .iter()
                    .all(|&d| ssa.insns[d].op0_kind() == OpKind::Register && ssa.insns[d].op0_register().size() == 4);
            ev[wid].flags |= (u16::from(m1) * EV_MOVZX_1B)
                | (u16::from(m2) * EV_MOVZX_2B)
                | (u16::from(ac) * EV_ALL_CALL)
                | (u16::from(a32) * EV_ALL_32B);
        }
    }
    let (mut cur_block, mut cmp_webs, mut test_self) = (usize::MAX, Vec::new(), false);
    for (i, ins) in ssa.insns.iter().enumerate() {
        let meta = &ssa.metas[i];
        if meta.block != cur_block {
            (cur_block, test_self) = (meta.block, false);
            cmp_webs.clear();
        }
        let m = ins.mnemonic();
        // A jump out of the function hands its arguments on as a call does.
        let calls = matches!(ins.flow_control(), FlowControl::Call | FlowControl::UnconditionalBranch);
        let callee = calls.then(|| crate::scan::branch_target(ins)).flatten();
        for &(reg, web) in &meta.read_webs[..usize::from(meta.read_cnt)] {
            // Nothing has cut a parameter or a result that goes on to a callee as it is.
            let sets = ssa.webs[web].defs.iter().any(|&at| sets_whole(&ssa.insns[at]));
            let parameter = ssa.webs[web].is_param.is_some() || ssa.webs[web].init_from_arg.is_some();
            let whole = parameter || ev[web].has(EV_ALL_CALL) || sets;
            let handed_on = callee.filter(|_| whole).map_or(0, |callee| crate::passed_bytes::read(image, callee, reg));
            // `mov rax, rsi; mov [rdi], eax; ret` returns all of the parameter, and `mov rax, [rdi]` all that it
            // loads.
            let returns = ins.flow_control() == FlowControl::Return
                && reg == Register::RAX
                && (ssa.webs[web].is_param.is_some() || sets)
                && !ssa.returns_byte;
            let handed_on = if returns { ssa.caller_stats.ret_rax_bytes() } else { handed_on };
            ev[web].max_read_bytes = ev[web].max_read_bytes.max(own_read(ins, reg)).max(handed_on);
        }
        for k in 0..ins.op_count() {
            if m == Mnemonic::Imul
                && ins.op_count() >= 2
                && ins.op_kind(k) == OpKind::Register
                && let Some(rw) = meta.web_of_read(ins.op_register(k))
            {
                let last = ins.op_count() - 1;
                if matches!(
                    ins.op_kind(last),
                    OpKind::Immediate8 | OpKind::Immediate32 | OpKind::Immediate8to64 | OpKind::Immediate32to64
                ) {
                    ev[rw].flags |= EV_IS_INDEX;
                    ev[rw].scale_factor = Some(ins.immediate(last));
                }
            }
        }
        if matches!(m, Mnemonic::Cmp | Mnemonic::Test) {
            cmp_webs.clear();
            cmp_webs.extend(reg_op_webs(ins, meta));
            test_self = m == Mnemonic::Test
                && ins.op0_kind() == OpKind::Register
                && ins.op1_kind() == OpKind::Register
                && ins.op0_register() == ins.op1_register();
        }
        step_alu_and_cc(ins, meta, &cmp_webs, test_self, &mut ev);
        step_mem_and_calls(image, locs, runtime, ssa, i, ins, &mut ev);
    }
    ev
}

fn step_alu_and_cc(ins: &Instruction, meta: &InsnMeta, cmp_webs: &[usize], test_self: bool, ev: &mut [WebEv]) {
    let cc_flag = match ins.condition_code() {
        ConditionCode::l | ConditionCode::le | ConditionCode::g | ConditionCode::ge => EV_SIGNED,
        ConditionCode::s | ConditionCode::ns if test_self => EV_SIGNED,
        ConditionCode::b | ConditionCode::be | ConditionCode::a | ConditionCode::ae => EV_UNSIGNED,
        _ => 0,
    };
    for &w in cmp_webs.iter().filter(|_| cc_flag != 0) {
        ev[w].flags |= cc_flag;
    }
    let m = ins.mnemonic();
    let is_ext_sign =
        matches!(m, Mnemonic::Cqo | Mnemonic::Cdq | Mnemonic::Cdqe | Mnemonic::Cwde | Mnemonic::Cbw | Mnemonic::Cwd)
            || (m == Mnemonic::Imul && ins.op_count() == 1);
    let is_wide_rax =
        is_ext_sign || (matches!(m, Mnemonic::Mul | Mnemonic::Div | Mnemonic::Idiv) && ins.op_count() == 1);
    let alu_flag = if is_ext_sign
        || matches!(m, Mnemonic::Sar | Mnemonic::Idiv | Mnemonic::Movsx | Mnemonic::Movsxd | Mnemonic::Neg)
    {
        EV_SIGNED
    } else if matches!(m, Mnemonic::Shr | Mnemonic::Div | Mnemonic::Mul) {
        EV_UNSIGNED
    } else {
        0
    };
    let number = matches!(
        m,
        Mnemonic::Shl | Mnemonic::Shr | Mnemonic::Sar | Mnemonic::Imul | Mnemonic::Mul | Mnemonic::Div | Mnemonic::Idiv
    );
    if number {
        for web in reg_op_webs(ins, meta).chain(meta.def_web) {
            ev[web].flags |= EV_NUMBER;
        }
    }
    // `lea rcx, [rax+rax*4]` is a product too.
    let product = m == Mnemonic::Lea
        && ins.memory_index() != Register::None
        && (ins.memory_base() == ins.memory_index() || ins.memory_base() == Register::None)
        && ins.memory_displacement64() < 0x1_0000;
    if let Some(web) = meta.def_web.filter(|_| product) {
        ev[web].flags |= EV_NUMBER;
    }
    if alu_flag != 0 {
        let implicit_rax = is_wide_rax.then(|| meta.web_of_read(Register::RAX)).flatten();
        for rw in reg_op_webs(ins, meta).chain(implicit_rax).chain(meta.def_web).chain(meta.rdx_def_web) {
            ev[rw].flags |= alu_flag;
        }
    } else if matches!(m, Mnemonic::Add | Mnemonic::Sub) {
        for rw in reg_op_webs(ins, meta) {
            ev[rw].flags |= EV_NON_8B_MEM;
        }
    } else if matches!(m, Mnemonic::Shl | Mnemonic::And | Mnemonic::Or | Mnemonic::Xor)
        && let Some(dw) = meta.def_web
    {
        ev[dw].flags |= EV_BIT_OPS;
    }
}

/// Notes what `ins` does with the memory at the address in a register.
fn dereferenced(ins: &Instruction, address: &mut WebEv) {
    if ins.mnemonic() == Mnemonic::Lea {
        address.flags |= EV_NON_8B_MEM;
        return;
    }
    let msz = ins.memory_size().size();
    if ins.op0_kind() == OpKind::Memory && !matches!(ins.mnemonic(), Mnemonic::Cmp | Mnemonic::Test) {
        address.stores += 1;
    } else {
        address.loads += 1;
    }
    if msz != 1 {
        address.flags |= EV_NON_1B_MEM;
    }
    let is_u64_idx = msz == 8
        && ins.memory_index() != Register::None
        && ins.memory_index_scale() == 8
        && ins.memory_displacement64().cast_signed() % 8 == 0;
    address.flags |= if is_u64_idx { EV_SCALE8_MEM } else { EV_NON_8B_MEM };
}

fn step_mem_and_calls(
    image: &Image,
    locs: &[Location],
    runtime: &RuntimeMap,
    ssa: &SsaCfg,
    i: usize,
    ins: &Instruction,
    ev: &mut [WebEv],
) {
    let (meta, m) = (&ssa.metas[i], ins.mnemonic());
    // The addresses of a string instruction have no operand with a base register.
    for k in 0..ins.op_count() {
        let (reg, stores) = match ins.op_kind(k) {
            // `cmps` has it behind the other one, and `scas` behind `al`.
            OpKind::MemoryESRDI | OpKind::MemoryESEDI => (Register::RDI, k == 0),
            OpKind::MemorySegRSI | OpKind::MemorySegESI => (Register::RSI, false),
            _ => continue,
        };
        if let Some(web) = meta.web_of_read(reg) {
            *(if stores { &mut ev[web].stores } else { &mut ev[web].loads }) += 1;
            ev[web].flags |= EV_NON_8B_MEM | if ins.memory_size().size() == 1 { 0 } else { EV_NON_1B_MEM };
        }
    }
    if m == Mnemonic::Mov
        && ins.op1_register().full_register() == Register::RSP
        && let Some(dw) = meta.def_web
    {
        ev[dw].flags |= EV_STACK_REF;
    }
    if (0..ins.op_count()).any(|k| ins.op_kind(k) == OpKind::Memory) && !ins.is_ip_rel_memory_operand() {
        let breg = ins.memory_base().full_register();
        // `rbp` is an ordinary register in a function without a frame.
        let placed = || ssa.stack.norm_by_ip.contains_key(&ins.ip()) || ssa.stack.indexed_by_ip.contains_key(&ins.ip());
        let frame = breg == Register::RSP || breg == Register::RBP && placed();
        if m == Mnemonic::Lea && frame {
            if let Some(dw) = meta.def_web {
                ev[dw].flags |= EV_STACK_REF;
            }
        } else if meta.offset_base
            && let Some(iw) = meta.web_of_read(breg)
        {
            ev[iw].flags |= EV_IS_INDEX;
        } else if let Some(bw) = meta.web_of_read(breg) {
            dereferenced(ins, &mut ev[bw]);
        }
        let ireg = ins.memory_index().full_register();
        if ireg != Register::None
            && let Some(iw) = meta.web_of_read(ireg)
        {
            if meta.offset_base && breg != ireg && breg != Register::None && ins.memory_index_scale() == 1 {
                dereferenced(ins, &mut ev[iw]);
            } else if m != Mnemonic::Lea || ins.memory_index_scale() > 1 {
                ev[iw].flags |= EV_IS_INDEX;
            }
            if ins.memory_index_scale() > 1 {
                let extra = u64::from(m == Mnemonic::Lea && breg == ireg);
                ev[iw].scale_factor = Some(u64::from(ins.memory_index_scale()) + extra);
            }
        }
    }
    if matches!(ins.flow_control(), FlowControl::IndirectCall | FlowControl::IndirectBranch)
        && call_target(image, ins).is_none()
        && ins.op0_kind() == OpKind::Register
        && let Some(cw) = meta.web_of_read(ins.op0_register())
        && !ev[cw].is_int_operand()
        && !meta.offset_base
    {
        ev[cw].flags |= EV_CODE_PTR;
    }
    if matches!(ins.flow_control(), FlowControl::Call | FlowControl::IndirectCall)
        && let Some(ct) = call_target(image, ins)
    {
        if let Some(imp) = runtime.label(image, ct)
            && let Some(isig) = import_sig(imp)
        {
            for (pos, &cr) in meta.call_arg_regs.iter().enumerate() {
                if let (Some(w), Some(&(pty, role))) = (meta.web_of_read(cr), isig.params.get(pos)) {
                    ev[w].plt_ty = Some((pty, format!("via {imp} param `{role}`")));
                }
            }
        } else if is_target_noreturn(image, runtime, ct) && meta.call_arg_regs.len() == 3 {
            let has_loc = (i.saturating_sub(4)..=i).any(|k| {
                ssa.insns[k].is_ip_rel_memory_operand()
                    && location_at(locs, ssa.insns[k].ip_rel_memory_address()).is_some()
            });
            if has_loc {
                for &cr in meta.call_arg_regs.iter().take(2) {
                    if let Some(w) = meta.web_of_read(cr) {
                        ev[w].flags |= EV_IS_INDEX;
                    }
                }
            }
        }
    }
}

/// Whether the base register of `ins` is an offset: a table at a fixed address has a place of its own in the
/// displacement, and an address does not count twice.
pub fn is_offset(image: &Image, ins: &Instruction, base: Register) -> bool {
    let in_memory = (0..ins.op_count()).any(|operand| ins.op_kind(operand) == OpKind::Memory);
    if base == Register::None || !in_memory || ins.is_ip_rel_memory_operand() {
        return false;
    }
    let place = u64::from(ins.memory_displacement32());
    let fixed = || image.metadata.i386 || crate::data_access::is_fixed(image);
    ins.memory_index().full_register() == base && ins.memory_index_scale() == 1
        || place >= 0x1_0000 && ins.memory_index() == Register::None && fixed() && crate::imm_refs::mapped(image, place)
}

/// How many bytes the code reads of the parameter that the variable `web` stands for, in all registers
/// that hold it.
fn param_read(ssa: &SsaCfg, web: &WebInfo, ev: &[WebEv]) -> u8 {
    let same = ssa.webs.iter().zip(ev).filter(|(other, _)| web.is_param.is_some() && other.is_param == web.is_param);
    same.map(|(_, ev)| ev.max_read_bytes).max().unwrap_or(0)
}

fn initial_web_type(ssa: &SsaCfg, wid: usize, all: &[WebEv]) -> &'static str {
    let (w, ev) = (&ssa.webs[wid], &all[wid]);
    let param_read = param_read(ssa, w, all);
    let is_int_operand = ev.is_int_operand();
    if (ev.has(EV_CODE_PTR) && !is_int_operand) || ev.has(EV_STACK_REF) {
        return if ev.has(EV_CODE_PTR) && !is_int_operand { "code_ptr" } else { "void *" };
    }
    // C multiplies no pointer. The code can keep an index and an address in one variable.
    if ev.loads > 0 || ev.stores > 0 || w.deref_base || w.deref_store {
        if ev.scale_factor.is_some() || ev.has(EV_NUMBER | EV_MOVZX_1B | EV_MOVZX_2B) {
            return "usize";
        }
        let mut_p = ev.stores > 0 || w.deref_store;
        if !ev.has(EV_NON_1B_MEM) && (ev.loads + ev.stores) > 0 {
            return if mut_p { "u8 *" } else { "const u8 *" };
        }
        if ev.has(EV_SCALE8_MEM) && !ev.has(EV_NON_8B_MEM) {
            return if mut_p { "u64 *" } else { "const u64 *" };
        }
        return if mut_p { "void *" } else { "const void *" };
    }
    if let Some((pty, _)) = ev.plt_ty {
        return pty;
    }
    // `setae bh` sets the second byte.
    let second = |&at: &usize| crate::widths::is_high(ssa.insns[at].op0_register());
    if w.defs.iter().any(second) {
        return if w.max_read_bytes.max(w.max_write_bytes) > 4 { "u64" } else { "u32" };
    }
    if (w.only_setcc && !w.defs.is_empty())
        || ev.has(EV_MOVZX_1B)
        || (w.max_write_bytes == 1 && w.max_read_bytes <= 1)
        || (ev.has(EV_ALL_CALL) && ev.max_read_bytes == 1)
        || param_read == 1
    {
        return "u8";
    }
    if ev.has(EV_MOVZX_2B) || (w.max_write_bytes == 2 && w.max_read_bytes <= 2) || param_read == 2 {
        return "u16";
    }
    if ev.has(EV_IS_INDEX) {
        return "usize";
    }
    let is_32 = (ev.has(EV_ALL_32B) && ev.max_read_bytes <= 4) || param_read == 4;
    if ev.has(EV_SIGNED) && !ev.has(EV_UNSIGNED) {
        return if is_32 { "i32" } else { "i64" };
    }
    if (ev.has(EV_UNSIGNED) || ev.has(EV_BIT_OPS)) && !ev.has(EV_SIGNED) {
        return if is_32 { "u32" } else { "u64" };
    }
    if is_32 { "u32" } else { "unk64" }
}

/// `width` is that of the slot, and `read` how many bytes the code reads of the variable.
fn sync_slot(slot_ty: &mut HashMap<i64, &'static str>, (norm, width): (i64, u8), wty: &mut &'static str, read: u8) {
    let cur = slot_ty.get(&norm).copied().unwrap_or("unk64");
    if cur == "unk64" && *wty != "unk64" && holds(wty, width) {
        slot_ty.insert(norm, *wty);
    } else if *wty == "unk64" && !matches!(cur, "unk64" | "u128") && holds(cur, read) {
        *wty = cur;
    }
}

/// Whether `ins` sets all 8 bytes of its register: for the lower half a compiler takes the shorter
/// `mov eax, [rdi]` and `add eax, ecx`.
fn sets_whole(ins: &Instruction) -> bool {
    let whole = ins.op0_kind() == OpKind::Register && ins.op0_register().is_gpr64();
    let constant = ins.op_count() == 2 && !matches!(ins.op1_kind(), OpKind::Register | OpKind::Memory);
    let sets = matches!(
        ins.mnemonic(),
        Mnemonic::Mov
            | Mnemonic::Lea
            | Mnemonic::Add
            | Mnemonic::Sub
            | Mnemonic::Or
            | Mnemonic::Xor
            | Mnemonic::And
            | Mnemonic::Imul
            | Mnemonic::Neg
            | Mnemonic::Not
    );
    // `shr rax, 3` of a product of 64 bits leaves more than 32 bits, and `shr rax, 35` of a shorter one does not.
    let shifts = matches!(ins.mnemonic(), Mnemonic::Shr | Mnemonic::Sar) && ins.op1_kind() == OpKind::Immediate8;
    let shifts = shifts && ins.immediate8() < 32 || ins.mnemonic() == Mnemonic::Shl;
    // `cmovne rax, rcx` chooses one of two longer values.
    let chooses = ins.condition_code() != iced_x86::ConditionCode::None;
    whole && (chooses || shifts || sets && !(constant && ins.mnemonic() == Mnemonic::Mov))
}

/// Whether a variable of which the code reads `bytes` bytes can have the type `ty` (#540).
fn holds(ty: &str, bytes: u8) -> bool {
    if crate::abi::ptr() == 4 && (ty == "usize" || ty.ends_with('*')) {
        return bytes <= 4;
    }
    let bits = ty.strip_prefix(['u', 'i']).and_then(|bits| bits.parse::<u8>().ok());
    bits.is_none_or(|bits| bits >= bytes.saturating_mul(8))
}

/// Counts the 8 bytes that a `ret` reads of each result with a sign in its upper half: `movsxd rax, ebx; ret` (#618).
fn read_signs(ssa: &SsaCfg, read: &mut [u8]) {
    let extends = |&at: &usize| {
        let ins = &ssa.insns[at];
        let long = ins.op0_register().size() == 8;
        ins.mnemonic() == Mnemonic::Cdqe || matches!(ins.mnemonic(), Mnemonic::Movsxd | Mnemonic::Movsx) && long
    };
    for (ins, meta) in ssa.insns.iter().zip(&ssa.metas) {
        if ins.flow_control() == FlowControl::Return
            && let Some(web) = meta.web_of_read(Register::RAX)
            && ssa.webs[web].defs.iter().any(extends)
        {
            read[web] = 8;
        }
    }
}

/// `ev` says which of the variables the code multiplies or shifts: those take no address.
fn unify_webs(web_ty: &mut [&'static str], (read, ev): (&[u8], &[WebEv]), a: usize, b: usize) {
    let refuses = |web: usize, other: usize| ev[web].has(EV_NUMBER) && web_ty[other].ends_with('*');
    if refuses(a, b) || refuses(b, a) {
        return;
    }
    if web_ty[a] == "unk64" && web_ty[b] != "unk64" && holds(web_ty[b], read[a]) {
        web_ty[a] = web_ty[b];
    } else if web_ty[b] == "unk64" && web_ty[a] != "unk64" && holds(web_ty[a], read[b]) {
        web_ty[b] = web_ty[a];
    }
}

impl LocalTypes {
    pub fn analyze(image: &Image, locs: &[Location], runtime: &RuntimeMap, ssa: &SsaCfg) -> Self {
        let web_ev = collect_evidence(image, locs, runtime, ssa);
        let mut web_ty: Vec<&'static str> = (0..ssa.webs.len()).map(|w| initial_web_type(ssa, w, &web_ev)).collect();
        let mut read: Vec<u8> = web_ev.iter().map(|ev| ev.max_read_bytes).collect();
        read_signs(ssa, &mut read);
        let slot_w = |mw| match mw {
            1 => "u8",
            2 => "u16",
            4 => "u32",
            16 => "u128",
            _ => "unk64",
        };
        let mut slot_ty: HashMap<i64, &'static str> =
            ssa.stack.slots.values().map(|sl| (sl.offset, slot_w(sl.max_width))).collect();

        for _ in 0..4 {
            for (i, ins) in ssa.insns.iter().enumerate() {
                let (meta, m) = (&ssa.metas[i], ins.mnemonic());
                if let Some(&norm) = ssa.stack.norm_by_ip.get(&ins.ip()) {
                    let width = ssa.stack.slots.get(&norm).map_or(8, |slot| slot.max_width);
                    // The low half of an address is none.
                    let half = ins.memory_size().size() < usize::try_from(crate::abi::ptr()).unwrap_or(8)
                        && slot_ty.get(&norm).is_some_and(|ty| ty.ends_with('*'));
                    if m == Mnemonic::Mov && !half {
                        if let Some(w) = (ins.op0_kind() == OpKind::Memory && ins.op1_kind() == OpKind::Register)
                            .then(|| meta.web_of_read(ins.op1_register()))
                            .flatten()
                            .or(meta.def_web)
                        {
                            sync_slot(&mut slot_ty, (norm, width), &mut web_ty[w], read[w]);
                        }
                    } else if m == Mnemonic::Cmp {
                        for rw in reg_op_webs(ins, meta) {
                            sync_slot(&mut slot_ty, (norm, width), &mut web_ty[rw], read[rw]);
                        }
                    }
                }
                let whole = i64::try_from(ins.op0_register().size()).ok() == Some(crate::abi::ptr());
                if let Some(dw) = meta.def_web.filter(|&dw| whole || !copies_address(ins, meta, dw, &web_ty)) {
                    if m == Mnemonic::Mov
                        && ins.op1_kind() == OpKind::Register
                        && let Some(sw) = meta.web_of_read(ins.op1_register())
                    {
                        unify_webs(&mut web_ty, (&read, &web_ev), dw, sw);
                    } else if m == Mnemonic::Lea
                        && !ins.is_ip_rel_memory_operand()
                        && web_ty[dw] == "unk64"
                        && let Some(bw) = meta.web_of_read(ins.memory_base())
                        && web_ty[bw].ends_with('*')
                    {
                        web_ty[dw] = if web_ty[bw].starts_with("const ") { "const void *" } else { "void *" };
                    } else if matches!(m, Mnemonic::Add | Mnemonic::Sub) && ins.op1_kind() != OpKind::Memory {
                        let any_ptr =
                            reg_op_webs(ins, meta).find_map(|rw| web_ty[rw].ends_with('*').then_some(web_ty[rw]));
                        let any_usize = reg_op_webs(ins, meta).any(|rw| web_ty[rw] == "usize");
                        if web_ty[dw] == "unk64" {
                            if m == Mnemonic::Add
                                && whole
                                && let Some(pty) = any_ptr
                            {
                                web_ty[dw] = pty;
                            } else if any_usize && any_ptr.is_none() {
                                web_ty[dw] = "usize";
                            }
                        } else if web_ty[dw] == "usize" && any_ptr.is_none() {
                            for rw in reg_op_webs(ins, meta) {
                                if web_ty[rw] == "unk64" {
                                    web_ty[rw] = "usize";
                                }
                            }
                        }
                    }
                }
                if m == Mnemonic::Cmp
                    && ins.op0_kind() == OpKind::Register
                    && ins.op1_kind() == OpKind::Register
                    && let (Some(w0), Some(w1)) =
                        (meta.web_of_read(ins.op0_register()), meta.web_of_read(ins.op1_register()))
                {
                    unify_webs(&mut web_ty, (&read, &web_ev), w0, w1);
                }
            }
        }
        numbers_in_slots(ssa, &web_ev, (&mut web_ty, &mut slot_ty));
        written_through_copies(ssa, &mut web_ty);
        let tested = tested_bytes(ssa);
        for ((web, ty), tested) in ssa.webs.iter().zip(&mut web_ty).zip(tested) {
            *ty = as_read(web, ty, tested);
        }
        no_partial_pointers(ssa, &mut web_ty);
        Self { web_ty, web_ev, slot_ty }
    }
}

/// Whether `ins` is a `mov` from or to a variable that is an address: `mov ecx, eax` in 64-bit code takes the low half
/// of one, which is none.
fn copies_address(ins: &Instruction, meta: &InsnMeta, to: usize, web_ty: &[&'static str]) -> bool {
    let address = |web: usize| web_ty[web].ends_with('*');
    ins.mnemonic() == Mnemonic::Mov && (address(to) || meta.web_of_read(ins.op1_register()).is_some_and(address))
}

/// `imul ecx, [rsp+8]` of a place that has held an address before: the variable is no pointer.
fn numbers_in_slots(
    ssa: &SsaCfg,
    ev: &[WebEv],
    (web_ty, slot_ty): (&mut [&'static str], &mut HashMap<i64, &'static str>),
) {
    // A copy of such a slot is a number, too.
    for (web, ty) in ev.iter().zip(web_ty).filter(|(web, _)| web.has(EV_NUMBER)) {
        if ty.ends_with('*') && web.loads + web.stores == 0 {
            *ty = "unk64";
        }
    }
    for (ins, meta) in ssa.insns.iter().zip(&ssa.metas) {
        use Mnemonic as M;
        let computes = matches!(
            ins.mnemonic(),
            M::Imul | M::Mul | M::Div | M::Idiv | M::Shl | M::Shr | M::Sar | M::Rol | M::Ror | M::Neg
        );
        // `mov rax, [rsp+8]; shl rax, 32`
        let loaded = ins.mnemonic() == M::Mov && meta.def_web.is_some_and(|web| ev[web].has(EV_NUMBER));
        let norm = ssa.stack.norm_by_ip.get(&ins.ip()).filter(|_| computes || loaded);
        let slot = norm.and_then(|norm| slot_ty.get_mut(norm));
        if let Some(ty) = slot.filter(|ty| ty.ends_with('*')) {
            *ty = if crate::abi::ptr() == 4 { "u32" } else { "unk64" };
        }
    }
}

/// A pointer whose copy the code stores through is not `const`: `mov rbp, r12; mov [rbp+0x10], r13`.
fn written_through_copies(ssa: &SsaCfg, web_ty: &mut [&'static str]) {
    let copies = |(ins, meta): (&Instruction, &crate::ssa_webs::InsnMeta)| {
        let from = match ins.mnemonic() {
            Mnemonic::Mov if ins.op1_kind() == OpKind::Register => ins.op1_register(),
            Mnemonic::Lea if ins.memory_index() == Register::None => ins.memory_base(),
            _ => return None,
        };
        meta.def_web.zip(meta.web_of_read(from))
    };
    let copies: Vec<(usize, usize)> = ssa.insns.iter().zip(&ssa.metas).filter_map(copies).collect();
    let mut changed = true;
    while std::mem::take(&mut changed) {
        // A copy of a copy stands further down.
        for &(to, from) in copies.iter().rev() {
            let stored = web_ty[to].ends_with('*') && !web_ty[to].starts_with("const ");
            if let Some(ty) = web_ty[from].strip_prefix("const ").filter(|_| stored) {
                web_ty[from] = ty;
                changed = true;
            }
        }
    }
}

/// `mov al, 1` in the register of a pointer makes it a number: C cuts and joins no other. A register of 32-bit code
/// holds no more than 32 bits.
fn no_partial_pointers(ssa: &SsaCfg, web_ty: &mut [&'static str]) {
    for web in ssa.metas.iter().filter(|meta| meta.partial_merge.is_some()).filter_map(|meta| meta.def_web) {
        if web_ty[web].ends_with('*') {
            web_ty[web] = "u64";
        }
    }
    if crate::abi::ptr() == 4 {
        for ty in web_ty {
            *ty = match *ty {
                "unk64" => "unk32",
                "u64" => "u32",
                "i64" => "i32",
                ty => ty,
            };
        }
    }
}

/// How many bytes of each variable a jump tests with the flags of the instruction that sets it: `shl eax, 10; jne`.
fn tested_bytes(ssa: &SsaCfg) -> Vec<u8> {
    let mut tested = vec![0; ssa.webs.len()];
    for (at, (ins, meta)) in ssa.insns.iter().zip(&ssa.metas).enumerate() {
        // The flags of `bsr` are about another value.
        let own = crate::expr::BIN_OPS.iter().any(|&(mnemonic, _)| mnemonic == ins.mnemonic())
            || matches!(ins.mnemonic(), Mnemonic::Inc | Mnemonic::Dec | Mnemonic::Neg);
        let Some(web) = meta.def_web.filter(|_| own) else { continue };
        let size = u8::try_from(ins.op0_register().size()).unwrap_or(0);
        if size > ssa.webs[web].max_read_bytes.max(tested[web]) && crate::inlined_calls::flag_reads(ssa, at) > 0 {
            tested[web] = size;
        }
    }
    tested
}

/// The type of a variable of which the code reads the low half or byte only: it is no longer than that
/// (#523). `ty` is the type that its other uses give, and `tested` says how many bytes a jump looks at.
fn as_read(web: &WebInfo, ty: &'static str, tested: u8) -> &'static str {
    let long = ty.ends_with('*') || matches!(ty, "unk64" | "u64" | "i64" | "usize");
    let own = web.is_param.is_none() && !web.defs.is_empty();
    match web.max_read_bytes.max(tested) {
        1 if own && !matches!(ty, "u8" | "i8" | "code_ptr") => "u8",
        2..=4 if own && long && crate::abi::ptr() == 8 => {
            if ty == "i64" {
                "i32"
            } else {
                "u32"
            }
        }
        _ => ty,
    }
}
