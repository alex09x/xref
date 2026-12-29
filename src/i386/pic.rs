/*
 * XRef — position-independent 32-bit code as if it knew its address
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! 32-bit code cannot name an address by its distance from `eip`, so position-independent code asks where it
//! is: clang writes `call next; next: pop eax`, GCC calls `__x86.get_pc_thunk.ax`. What it adds to the answer
//! is known, and so is every address that it makes from it. The analyses read the code with these addresses in
//! place, which is what the compiler writes without `-fpic` (#587).

use std::collections::{BTreeMap, HashMap};

use iced_x86::{FlowControl, Instruction, InstructionInfoFactory, Mnemonic, OpAccess, OpKind, Register};

use crate::image::{Image, Slot};
use crate::scan::branch_target;
use crate::tables::Table;

const REGISTERS: [Register; 8] = [
    Register::EAX,
    Register::ECX,
    Register::EDX,
    Register::EBX,
    Register::ESP,
    Register::EBP,
    Register::ESI,
    Register::EDI,
];

fn index(register: Register) -> Option<usize> {
    let full = register.full_register32();
    REGISTERS.iter().position(|&known| known == full)
}

/// What is known in front of an instruction.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Known {
    /// The addresses in the registers.
    registers: [Option<u32>; 8],
    /// `esp` and `ebp`, from the value of `esp` at the entry.
    stack: Option<i64>,
    frame: Option<i64>,
    /// The addresses that the code keeps on the stack, by their places.
    slots: BTreeMap<i64, u32>,
    /// The lowest place on the stack whose address the code has taken.
    taken: Option<i64>,
    /// The address of the global offset table.
    base: Option<u32>,
}

impl Known {
    fn of(&self, register: Register) -> Option<u32> {
        register.is_gpr32().then(|| self.registers[index(register)?]).flatten()
    }

    fn common(&self, other: &Self) -> Self {
        let same = |one: Option<i64>, two: Option<i64>| one.filter(|_| one == two);
        Self {
            registers: std::array::from_fn(|at| {
                self.registers[at].filter(|_| self.registers[at] == other.registers[at])
            }),
            stack: same(self.stack, other.stack),
            frame: same(self.frame, other.frame),
            taken: self.taken.into_iter().chain(other.taken).min(),
            base: self.base,
            slots: self
                .slots
                .iter()
                .filter(|(at, to)| other.slots.get(at) == Some(to))
                .map(|(&at, &to)| (at, to))
                .collect(),
        }
    }

    /// Forgets the variables that another function or a pointer can reach: those from the lowest place on whose address
    /// the code has taken. The address of the global offset table, `base`, is in none.
    fn forget_taken(&mut self, base: Option<u32>) {
        if let Some(taken) = self.taken {
            self.slots.retain(|&at, value| at + 4 <= taken || Some(*value) == base);
        }
    }

    /// Notes what `ins` puts on the stack.
    fn keep(&mut self, ins: &Instruction, before: &Self) {
        let reads = matches!(ins.mnemonic(), Mnemonic::Cmp | Mnemonic::Test | Mnemonic::Bt);
        let (place, value, size) = if ins.mnemonic() == Mnemonic::Push {
            let value = if ins.op0_kind() == OpKind::Register { before.of(ins.op0_register()) } else { None };
            (before.stack.map(|stack| stack - 4), value, 4)
        } else if ins.op0_kind() == OpKind::Memory && !reads {
            let on_stack =
                ins.memory_base() == Register::ESP || ins.memory_base() == Register::EBP && before.frame.is_some();
            let moves = ins.mnemonic() == Mnemonic::Mov && ins.op1_kind() == OpKind::Register;
            let value = if moves { before.of(ins.op1_register()) } else { None };
            let size = i64::try_from(ins.memory_size().size()).unwrap_or(4);
            match before.place(ins) {
                Some(place) => (Some(place), value, size),
                None if on_stack => (None, None, size),
                // The store can go through the address of a variable.
                None => {
                    self.forget_taken(before.base);
                    return;
                }
            }
        } else {
            return;
        };
        let Some(place) = place else {
            self.slots.clear();
            return;
        };
        self.slots.retain(|&at, _| at + 4 <= place || at >= place + size.max(1));
        self.slots.extend(value.map(|value| (place, value)));
    }

    /// The place on the stack that `ins` names, from `esp` at the entry.
    fn place(&self, ins: &Instruction) -> Option<i64> {
        let base = match ins.memory_base() {
            Register::ESP => self.stack?,
            Register::EBP => self.frame?,
            _ => return None,
        };
        let inside = i64::from(ins.memory_displacement32().cast_signed());
        (ins.memory_index() == Register::None).then_some(base + inside)
    }
}

/// The instruction `bytes` in the place of `ins`.
fn replaced(ins: &Instruction, bytes: &[u8]) -> Instruction {
    let mut made = iced_x86::Decoder::with_ip(32, bytes, ins.ip(), iced_x86::DecoderOptions::NONE).decode();
    made.set_len(ins.len());
    made.set_next_ip(ins.next_ip());
    made
}

/// The instruction `start` with the 32-bit number `value` behind it in the place of `ins`.
fn with_immediate(ins: &Instruction, start: &[u8], value: u32) -> Instruction {
    replaced(ins, &[start, &value.to_le_bytes()].concat())
}

/// `lea register, [address]` in the place of `ins`.
fn address_in(ins: &Instruction, register: Register, address: u32) -> Option<Instruction> {
    let number = u8::try_from(index(register)?).ok()?;
    let [a, b, c, d] = address.to_le_bytes();
    Some(replaced(ins, &[0x8d, 0x05 | number << 3, a, b, c, d]))
}

/// The register that the function at `start` gives its return address: `mov ebx, [esp]; ret`.
fn thunk(image: &Image, start: u64) -> Option<Register> {
    let bytes = image.read(start, 8).or_else(|| image.read(start, 4))?;
    let mut code = iced_x86::Decoder::with_ip(32, bytes, start, iced_x86::DecoderOptions::NONE);
    let mut first = code.decode();
    if first.mnemonic() == Mnemonic::Endbr32 {
        first = code.decode();
    }
    let loads = first.mnemonic() == Mnemonic::Mov
        && first.op0_register().is_gpr32()
        && first.op1_kind() == OpKind::Memory
        && first.memory_base() == Register::ESP
        && first.memory_index() == Register::None
        && first.memory_displacement32() == 0;
    (loads && code.decode().mnemonic() == Mnemonic::Ret).then(|| first.op0_register())
}

/// Replaces the instructions that ask for the address of the code; the first one that has it, if there are any.
fn answer(image: &Image, insns: &mut [Instruction]) -> Option<usize> {
    let mut found = None;
    for at in 0..insns.len() {
        let ins = insns[at];
        if ins.flow_control() != FlowControl::Call {
            continue;
        }
        let Some(target) = branch_target(&ins) else { continue };
        let next = u32::try_from(ins.next_ip()).unwrap_or(0);
        if target == ins.next_ip() {
            let pops = insns.get(at + 1).filter(|pop| pop.mnemonic() == Mnemonic::Pop && pop.op0_register().is_gpr32());
            let Some(pop) = pops.copied() else { continue };
            let Some(address) = address_in(&pop, pop.op0_register(), next) else { continue };
            insns[at] = replaced(&ins, &[0x90]);
            insns[at + 1] = address;
            found = found.or(Some(at + 1));
        } else if let Some(address) = thunk(image, target).and_then(|register| address_in(&ins, register, next)) {
            insns[at] = address;
            found = found.or(Some(at));
        }
    }
    found
}

/// `ins` with the known registers of its operand in memory in the displacement.
fn with_address(known: &Known, ins: &Instruction) -> Option<Instruction> {
    let in_memory = (0..ins.op_count()).any(|operand| ins.op_kind(operand) == OpKind::Memory);
    if !in_memory || matches!(ins.segment_prefix(), Register::FS | Register::GS) {
        return None;
    }
    let (base, index) = (known.of(ins.memory_base()), known.of(ins.memory_index()));
    let index = index.filter(|_| ins.memory_index_scale() == 1);
    if base.is_none() && index.is_none() {
        return None;
    }
    let mut made = *ins;
    let sum = base.unwrap_or(0).wrapping_add(index.unwrap_or(0));
    let sum = ins.memory_displacement32().wrapping_add(sum);
    if base.is_some() {
        made.set_memory_base(Register::None);
    }
    if index.is_some() {
        made.set_memory_index(Register::None);
    } else if base.is_some() && ins.memory_index() != Register::None && ins.memory_index_scale() == 1 {
        made.set_memory_base(ins.memory_index());
        made.set_memory_index(Register::None);
    }
    made.set_memory_displacement32(sum);
    made.set_memory_displ_size(4);
    Some(made)
}

/// The address in the slot at `place`, when it is the same in every run: an entry of the global offset table.
fn constant_slot(image: &Image, place: u64) -> Option<u32> {
    let got = image.metadata.got.as_ref()?;
    if !got.constant.iter().any(|constant| constant.contains(&place)) {
        return None;
    }
    let target = match image.slot(place) {
        Some(Slot::Pointer(target)) => target,
        // Nothing fills the slots of a program without a loader.
        None if !got.dynamic => u64::from(image.read_u32(place)?),
        _ => return None,
    };
    u32::try_from(target).ok().filter(|_| crate::imm_refs::mapped(image, target))
}

/// `ins` with what is known in front of it, or itself.
fn rewritten(image: &Image, known: &Known, ins: &Instruction) -> Instruction {
    let made = with_address(known, ins).unwrap_or(*ins);
    let slot = || {
        let kept = known.place(&made).and_then(|place| known.slots.get(&place).copied());
        kept.or_else(|| constant_slot(image, crate::scan::memory_address(&made)?))
    };
    // `push dword ptr [ebx-0x24]` passes the address that the global offset table has.
    if made.mnemonic() == Mnemonic::Push && made.op0_kind() == OpKind::Memory && made.memory_size().size() == 4 {
        return slot().map_or(made, |value| with_immediate(ins, &[0x68], value));
    }
    let to = made.op0_register();
    if !to.is_gpr32() || made.op0_kind() != OpKind::Register {
        return made;
    }
    let number = |register| index(register).and_then(|at| u8::try_from(at).ok()).unwrap_or(0);
    let from_memory = made.op1_kind() == OpKind::Memory;
    let address = match made.mnemonic() {
        Mnemonic::Mov if from_memory => slot(),
        Mnemonic::Mov if made.op1_kind() == OpKind::Register => known.of(made.op1_register()),
        Mnemonic::Add | Mnemonic::Sub => {
            let by = crate::scan::immediates(&made).next().map(|by| (by & 0xffff_ffff) as u32);
            let adds = made.mnemonic() == Mnemonic::Add;
            let sum = |(to, by): (u32, u32)| if adds { to.wrapping_add(by) } else { to.wrapping_sub(by) };
            known.of(to).zip(by).map(sum)
        }
        _ => None,
    };
    if let Some(made) = address.and_then(|address| address_in(ins, to, address)) {
        return made;
    }
    let from = made.op1_register();
    let by = match made.op1_kind() {
        OpKind::Memory => slot(),
        OpKind::Register if from != Register::ESP => known.of(from),
        _ => return made,
    };
    // `add eax, ebx` behind the load from a table of distances, and `add ebx, eax`.
    match (made.mnemonic(), by) {
        (Mnemonic::Add, Some(by)) => with_immediate(ins, &[0x81, 0xc0 | number(to)], by),
        (Mnemonic::Sub, Some(by)) => with_immediate(ins, &[0x81, 0xe8 | number(to)], by),
        (Mnemonic::Cmp, Some(by)) => with_immediate(ins, &[0x81, 0xf8 | number(to)], by),
        (Mnemonic::Add, None) if !from_memory => {
            let sum = known.of(to).map(|by| with_immediate(ins, &[0x8d, 0x80 | number(to) << 3 | number(from)], by));
            sum.unwrap_or(made)
        }
        _ => made,
    }
}

/// Whether `ins` sets another register than `ebp`, the frame pointer.
fn to_other(ins: &Instruction) -> bool {
    ins.op0_kind() != OpKind::Register || ins.op0_register() != Register::EBP
}

/// Which of `eax`, `ecx` and `edx` the function that `call` calls can change. GCC knows it of a function in the same
/// file. This looks only at one that calls nothing but thunks: the tables of jumps in others need this answer first.
fn changed_by(image: &Image, factory: &mut InstructionInfoFactory, call: &Instruction) -> [bool; 3] {
    let all = [true; 3];
    let function = branch_target(call).and_then(|start| image.function_at(start).filter(|code| code.start == start));
    let Some((function, bytes)) = function.and_then(|function| Some((function.clone(), image.code(&function)?))) else {
        return all;
    };
    let mut changed = [false; 3];
    for ins in iced_x86::Decoder::with_ip(32, bytes, function.start, iced_x86::DecoderOptions::NONE) {
        let target = branch_target(&ins);
        match ins.flow_control() {
            FlowControl::Next | FlowControl::Return => {}
            FlowControl::Call if target == Some(ins.next_ip()) => {}
            FlowControl::Call => match target.and_then(|target| thunk(image, target)).and_then(index) {
                Some(register) if register < 3 => changed[register] = true,
                Some(_) => {}
                None => return all,
            },
            FlowControl::ConditionalBranch | FlowControl::UnconditionalBranch
                if target.is_some_and(|target| function.contains(&target)) => {}
            _ => return all,
        }
        let used = factory.info(&ins).used_registers().iter();
        for used in used.filter(|used| !matches!(used.access(), OpAccess::Read | OpAccess::CondRead)) {
            if let Some(changed) = index(used.register()).and_then(|register| changed.get_mut(register)) {
                *changed = true;
            }
        }
    }
    changed
}

/// What is known behind `ins`, which has the addresses in place.
fn behind(image: &Image, factory: &mut InstructionInfoFactory, ins: &Instruction, before: &Known) -> Known {
    let mut after = before.clone();
    if matches!(ins.flow_control(), FlowControl::Call | FlowControl::IndirectCall | FlowControl::Interrupt) {
        // `eax`, `ecx` and `edx`
        if after.registers[..3].iter().any(Option::is_some) {
            let changed = changed_by(image, factory, ins);
            for (register, _) in after.registers.iter_mut().zip(changed).filter(|(_, changed)| *changed) {
                *register = None;
            }
        }
    }
    let used = factory.info(ins).used_registers();
    let written = used.iter().filter(|used| !matches!(used.access(), OpAccess::Read | OpAccess::CondRead));
    for register in written.filter_map(|used| index(used.register())) {
        after.registers[register] = None;
    }
    let to = (ins.op0_kind() == OpKind::Register).then(|| ins.op0_register());
    if let Some(register) = to.filter(|to| ins.mnemonic() == Mnemonic::Lea && to.is_gpr32()).and_then(index) {
        after.registers[register] = crate::scan::memory_address(ins).and_then(|place| u32::try_from(place).ok());
    }
    after.keep(ins, before);
    let calls = matches!(ins.flow_control(), FlowControl::Call | FlowControl::IndirectCall);
    if calls || ins.is_string_instruction() {
        after.forget_taken(before.base);
    }
    let copies = ins.mnemonic() == Mnemonic::Mov && ins.op1_register() == Register::ESP && to_other(ins);
    let address = if copies { before.stack } else { before.place(ins).filter(|_| ins.mnemonic() == Mnemonic::Lea) };
    after.taken = after.taken.into_iter().chain(address).min();
    (after.stack, _) = crate::stack_pointer::step(image, ins, before.stack, before.frame);
    if to == Some(Register::EBP) {
        let frame = ins.mnemonic() == Mnemonic::Mov && ins.op1_register() == Register::ESP;
        after.frame = before.stack.filter(|_| frame);
    } else if ins.mnemonic() == Mnemonic::Leave {
        after.frame = None;
    }
    after
}

/// Whether `ins` calls the system, which reads the registers.
fn asks_system(ins: &Instruction) -> bool {
    let vsyscall = ins.flow_control() == FlowControl::IndirectCall && ins.segment_prefix() == Register::GS;
    vsyscall || ins.mnemonic() == Mnemonic::Sysenter || ins.mnemonic() == Mnemonic::Int && ins.immediate8() == 0x80
}

/// The instructions that can run after each one.
fn successors(insns: &[Instruction], tables: &[Table]) -> Vec<Vec<usize>> {
    let at = |ip: u64| insns.binary_search_by_key(&ip, Instruction::ip).ok();
    let next = |ins: &Instruction| -> Vec<usize> {
        let target = branch_target(ins).and_then(at);
        match ins.flow_control() {
            // `int 0x80` is a call of the system.
            FlowControl::Interrupt if asks_system(ins) => at(ins.next_ip()).into_iter().collect(),
            FlowControl::Return | FlowControl::Interrupt | FlowControl::Exception => Vec::new(),
            FlowControl::ConditionalBranch => target.into_iter().chain(at(ins.next_ip())).collect(),
            FlowControl::UnconditionalBranch => target.into_iter().collect(),
            FlowControl::IndirectBranch => {
                let table = tables.iter().find(|table| table.jumps_at(ins.ip()));
                table.map(|table| table.arms.iter().filter_map(|&arm| at(arm)).collect()).unwrap_or_default()
            }
            _ => at(ins.next_ip()).into_iter().collect(),
        }
    };
    insns.iter().map(next).collect()
}

/// The address of the global offset table. A program without a loader does not say it, but the code adds the distance
/// to its own address: `pop ebx; add ebx, N`.
fn table_of(image: &Image, insns: &[Instruction], first: usize) -> Option<u32> {
    const NEAR: usize = 8;
    let known = image.metadata.got.as_ref().and_then(|got| got.base);
    let summed = || {
        let (own, register) = (crate::scan::lea_address(&insns[first])?, insns[first].op0_register());
        let adds = |ins: &&Instruction| ins.mnemonic() == Mnemonic::Add && ins.op0_register() == register;
        let sum = insns[first + 1..].iter().take(NEAR).find(adds)?;
        Some((own + crate::scan::immediates(sum).next()?) & 0xffff_ffff)
    };
    known.or_else(summed).and_then(|base| u32::try_from(base).ok())
}

/// What is known in front of each instruction; none for one that nothing reaches.
fn flow(image: &Image, insns: &[Instruction], succs: &[Vec<usize>], base: Option<u32>) -> Vec<Option<Known>> {
    let mut before: Vec<Option<Known>> = vec![None; insns.len()];
    before[0] = Some(Known { stack: Some(0), base, ..Known::default() });
    let mut factory = InstructionInfoFactory::new();
    let mut work = vec![0];
    while let Some(at) = work.pop() {
        let Some(known) = before[at].clone() else { continue };
        let ins = rewritten(image, &known, &insns[at]);
        let after = behind(image, &mut factory, &ins, &known);
        for &next in &succs[at] {
            let met = before[next].as_ref().map_or_else(|| after.clone(), |other| other.common(&after));
            if before[next].as_ref() != Some(&met) {
                before[next] = Some(met);
                work.push(next);
            }
        }
    }
    before
}

/// Drops the stores that keep the address of the global offset table on the stack, when nothing reads it there now.
fn drop_stores(base: Option<u32>, insns: &mut [Instruction], before: &[Option<Known>]) {
    let Some(base) = base else { return };
    let keeps = |ins: &Instruction, known: &Known| {
        let register = ins.mnemonic() == Mnemonic::Mov && ins.op1_kind() == OpKind::Register;
        let value = known.of(ins.op1_register()).filter(|_| register && ins.op0_kind() == OpKind::Memory);
        known.place(ins).filter(|_| value.is_some_and(|value| value == base))
    };
    let named = |ins: &Instruction, known: &Known| known.place(ins).map(|place| (place, ins.memory_size().size()));
    let known = || insns.iter().zip(before).filter_map(|(ins, known)| Some((ins, known.as_ref()?)));
    let others: Vec<(i64, usize)> = known()
        .filter(|(ins, known)| keeps(ins, known).is_none())
        .filter_map(|(ins, known)| named(ins, known))
        .collect();
    // Another value at the place has its own store and loads: only a load of this one is gone.
    let reads: Vec<i64> = known()
        .filter(|(ins, known)| {
            keeps(ins, known).is_none() && known.place(ins).is_some_and(|at| known.slots.contains_key(&at))
        })
        .filter(|(ins, _)| !(ins.op0_kind() == OpKind::Memory && ins.mnemonic() == Mnemonic::Mov))
        .filter_map(|(ins, known)| known.place(ins))
        .collect();
    let taken = |place: i64| others.iter().any(|&(at, size)| size == 0 && at <= place);
    let gone: Vec<usize> = (insns.iter().zip(before).enumerate())
        .filter_map(|(at, (ins, known))| Some((at, keeps(ins, known.as_ref()?)?)))
        .filter(|&(_, place)| !reads.iter().any(|at| (at - place).abs() < 4) && !taken(place))
        .map(|(at, _)| at)
        .collect();
    for at in gone {
        insns[at] = replaced(&insns[at], &[0x90]);
    }
}

/// Drops each address in a register that nothing reads now that the code names what it is for.
fn drop_unread(base: Option<u32>, insns: &mut [Instruction], succs: &[Vec<usize>], before: &[Option<Known>]) {
    let mut factory = InstructionInfoFactory::new();
    let mut effect = |ins: &Instruction, known: &Known, leaves: bool| {
        let (mut reads, mut writes) = ([false; 8], [false; 8]);
        for used in factory.info(ins).used_registers() {
            let Some(at) = index(used.register()) else { continue };
            let (access, whole) = (used.access(), used.register().is_gpr32());
            reads[at] |= !matches!(access, OpAccess::Write | OpAccess::CondWrite);
            writes[at] |= access == OpAccess::Write && whole;
        }
        let ends = ins.flow_control() == FlowControl::Return;
        let calls = matches!(ins.flow_control(), FlowControl::Call | FlowControl::IndirectCall);
        if asks_system(ins) {
            reads = [true; 8];
        } else if ends || calls || leaves {
            // The table is never an argument in a register or a result, and `edx` holds no address behind a function.
            let passed = |at: usize| known.registers[at].is_none_or(|value| Some(value) != base);
            reads[0] |= passed(0);
            reads[1] |= passed(1) && !ends;
            reads[2] |= passed(2) && !ends;
        }
        (reads, writes)
    };
    let unknown = Known::default();
    let effects: Vec<_> = (insns.iter().zip(before).zip(succs))
        .map(|((ins, known), next)| effect(ins, known.as_ref().unwrap_or(&unknown), next.is_empty()))
        .collect();
    let mut live = vec![[false; 8]; insns.len()];
    let behind = |live: &[[bool; 8]], at: usize| -> [bool; 8] {
        std::array::from_fn(|register| succs[at].iter().any(|&next| live[next][register]))
    };
    loop {
        let mut changed = false;
        for at in (0..insns.len()).rev() {
            let (reads, writes) = effects[at];
            let after = behind(&live, at);
            let now: [bool; 8] = std::array::from_fn(|r| reads[r] || after[r] && !writes[r]);
            changed |= now != live[at];
            live[at] = now;
        }
        if !changed {
            break;
        }
    }
    for at in 0..insns.len() {
        let ins = insns[at];
        let address = ins.mnemonic() == Mnemonic::Lea && crate::scan::memory_address(&ins).is_some();
        let written = index(ins.op0_register()).filter(|_| address && before[at].is_some());
        if written.is_some_and(|register| !behind(&live, at)[register]) {
            insns[at] = replaced(&ins, &[0x90]);
        }
    }
}

/// Whether some of `insns` ask for the address of the code.
pub fn asks(image: &Image, insns: &[Instruction]) -> bool {
    image.metadata.i386
        && insns.iter().any(|ins| {
            ins.flow_control() == FlowControl::Call
                && branch_target(ins).is_some_and(|to| to == ins.next_ip() || thunk(image, to).is_some())
        })
}

/// Whether the code behind the `add` at `from` can read the flags that it leaves.
fn reads_flags(insns: &[Instruction], succs: &[Vec<usize>], from: usize) -> bool {
    let mut seen = std::collections::HashSet::new();
    let mut work: Vec<(usize, u32)> = succs[from].iter().map(|&next| (next, crate::bit_ops::STATUS)).collect();
    while let Some((at, left)) = work.pop() {
        let ins = &insns[at];
        if !seen.insert((at, left)) {
            continue;
        }
        if ins.rflags_read() & left != 0 {
            return true;
        }
        let left = left & !ins.rflags_modified();
        // Nobody knows what stands at a target outside of the function.
        let branches = matches!(
            ins.flow_control(),
            FlowControl::UnconditionalBranch | FlowControl::ConditionalBranch | FlowControl::IndirectBranch
        );
        let targets = match ins.flow_control() {
            FlowControl::ConditionalBranch => 2,
            FlowControl::IndirectBranch => usize::MAX,
            _ => 1,
        };
        if left != 0 && branches && succs[at].len() < targets {
            return true;
        }
        if left != 0 && !matches!(ins.flow_control(), FlowControl::Call | FlowControl::IndirectCall) {
            work.extend(succs[at].iter().map(|&next| (next, left)));
        }
    }
    false
}

/// Puts the addresses that position-independent code computes in their place. `insns` are those of one function,
/// from its start. The answer has the address in the register of each `add ebx, [ecx*4+T]`, by the place of the
/// instruction: the load from a table and the sum in one.
pub fn canonical(image: &Image, insns: &mut [Instruction], tables: &[Table]) -> HashMap<u64, u64> {
    if !asks(image, insns) {
        return HashMap::new();
    }
    let Some(first) = answer(image, insns) else { return HashMap::new() };
    let succs = successors(insns, tables);
    let base = table_of(image, insns, first);
    let before = flow(image, insns, &succs, base);
    for at in 0..insns.len() {
        let Some(known) = &before[at] else { continue };
        let made = rewritten(image, known, &insns[at]);
        // `lea` leaves the flags that `add` sets.
        let sums = matches!(insns[at].mnemonic(), Mnemonic::Add | Mnemonic::Sub) && made.mnemonic() == Mnemonic::Lea;
        if !sums || !reads_flags(insns, &succs, at) {
            insns[at] = made;
        }
    }
    let sum = |(ins, known): (&Instruction, &Option<Known>)| {
        let adds = ins.mnemonic() == Mnemonic::Add
            && ins.op0_kind() == OpKind::Register
            && ins.op1_kind() == OpKind::Memory
            && (ins.memory_index() != Register::None || ins.memory_base() != Register::None);
        let held = known.as_ref()?.of(ins.op0_register()).filter(|_| adds)?;
        Some((ins.ip(), u64::from(held)))
    };
    let sums = insns.iter().zip(&before).filter_map(sum).collect();
    drop_stores(base, insns, &before);
    drop_unread(base, insns, &succs, &before);
    sums
}
