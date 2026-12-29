/*
 * XRef — jump tables that the code names by a displacement
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Code linked at a fixed address: `movsxd rX, [rI*4+T]; lea rX, [rX+T]; jmp rX` and `jmp [rI*8+T]`, or the load and
//! the jump apart. 32-bit code that asked for its own address, with the addresses in place (`crate::i386::pic`):
//! `mov ecx, [eax*4+T]; add ecx, B; jmp ecx`, where the entries count from the global offset table `B`.

use std::collections::{HashMap, HashSet};

use iced_x86::{FlowControl, Instruction, Mnemonic, OpKind, Register};

use super::checks::{Checks, Reach};
use super::{Dispatch, Entry, immediate, multiplies};

pub struct ByAddress<'a> {
    fixed: bool,
    /// The addresses that `add ebx, [ecx*4+T]` finds in its register, where the control flow says them.
    sums: &'a HashMap<u64, u64>,
    /// The size of an address.
    width: u64,
    /// The register holding an entry of a table, until the table's address is added to it.
    loaded: HashMap<Register, Dispatch>,
    /// The registers that hold an index multiplied by the size of an entry.
    scaled: HashMap<Register, Scaled>,
    /// The registers with an address that 32-bit code has made from its own.
    places: HashMap<Register, u64>,
    /// The places on the stack where the code has put an entry, with the instructions that brought it there.
    aside: HashMap<(Register, u32), (Dispatch, Vec<u64>)>,
    /// The instructions that brought the entry in each register of `loaded` there, behind its load.
    carriers: HashMap<Register, Vec<u64>>,
    /// Those of the entry that the last jump took.
    pub taken: Vec<u64>,
}

/// The entries of tables in registers, each with the instructions that brought it there.
pub type Entries = HashMap<Register, (Dispatch, Vec<u64>)>;

/// An index that the code has multiplied.
#[derive(Clone, Copy)]
struct Scaled {
    /// How many indices pass a check in front of that.
    most: Option<u64>,
    /// The register that still has the index: GCC also checks it later.
    index: Option<Register>,
}

/// The register that `ins` writes, if its first operand is one.
fn written(ins: &Instruction) -> Option<Register> {
    (ins.op0_kind() == OpKind::Register).then(|| ins.op0_register().full_register())
}

/// Whether `ins` names memory by an index register and a displacement alone.
fn is_indexed(ins: &Instruction) -> bool {
    (0..ins.op_count()).any(|index| ins.op_kind(index) == OpKind::Memory)
        && ins.memory_base() == Register::None
        && ins.memory_index() != Register::None
}

impl<'a> ByAddress<'a> {
    /// `width` is the size of an address, and the code names tables by a displacement when it is `fixed`.
    pub fn new(fixed: bool, width: u64, sums: &'a HashMap<u64, u64>) -> Self {
        Self {
            fixed,
            sums,
            width,
            loaded: HashMap::new(),
            scaled: HashMap::new(),
            places: HashMap::new(),
            aside: HashMap::new(),
            carriers: HashMap::new(),
            taken: Vec::new(),
        }
    }

    /// The entries in the registers, with the instructions that brought them there.
    pub fn leave(&self) -> Entries {
        let carriers = |register| self.carriers.get(register).cloned().unwrap_or_default();
        self.loaded.iter().map(|(register, &load)| (*register, (load, carriers(register)))).collect()
    }

    /// Adds the entries that the code in front of a jump to here has in its registers, but for those that are `changed`
    /// on the way from the code above.
    pub fn enter(&mut self, entries: Entries, changed: &HashSet<Register>) {
        for (register, (load, carriers)) in entries.into_iter().filter(|(register, _)| !changed.contains(register)) {
            if let std::collections::hash_map::Entry::Vacant(free) = self.loaded.entry(register) {
                free.insert(load);
                self.carriers.insert(register, carriers);
            }
        }
    }

    /// The array or table `instruction` names by its address with an index: another one ends there.
    pub fn names(&self, instruction: &Instruction) -> Option<u64> {
        (self.fixed && instruction.memory_index() != Register::None && crate::data_access::names_global(instruction))
            .then(|| u64::from(instruction.memory_displacement32()))
    }

    /// The dispatch `ins` completes.
    pub fn step(&mut self, ins: &Instruction, checks: &Checks) -> Option<Dispatch> {
        if !self.fixed {
            return None;
        }
        if let Some(jump) = self.jump(ins) {
            return Some(jump);
        }
        let (load, sum) = (self.load(ins, checks), self.sum(ins));
        let complete = sum.filter(|(_, load, to)| load.entry == Entry::Distance && load.table == *to);
        let brought = self.brought(ins, sum);
        let back = self.put_aside(ins);
        self.follow(ins, checks);
        if let Some(register) = written(ins) {
            self.loaded.remove(&register);
            if let Some(load) = load.filter(|load| load.ip == ins.ip()) {
                self.carriers.insert(register, Vec::new());
                self.loaded.insert(register, load);
            }
            if let Some((load, carriers)) = back {
                self.loaded.insert(register, load);
                self.carriers.insert(register, carriers);
            }
            if let Some((source, load)) = brought {
                let mut before = self.carriers.get(&source).cloned().unwrap_or_default();
                before.push(ins.ip());
                self.carriers.insert(register, before);
                self.loaded.insert(register, load);
            }
        }
        // The next instruction belongs to another block, or a call changed the registers.
        match ins.flow_control() {
            // The code behind a check goes on with the index and the entry.
            FlowControl::Next | FlowControl::ConditionalBranch => {}
            flow => {
                let calls = matches!(flow, FlowControl::Call | FlowControl::IndirectCall);
                self.loaded.retain(|&register, _| calls && super::is_kept_by_calls(register));
                self.scaled.clear();
            }
        }
        // The places are other ones when the stack pointer moves.
        if matches!(ins.mnemonic(), Mnemonic::Push | Mnemonic::Pop) || written(ins) == Some(Register::RSP) {
            self.aside.retain(|(base, _), _| base.full_register() != Register::RSP);
        }
        if matches!(ins.flow_control(), FlowControl::Call | FlowControl::IndirectCall) {
            for register in [Register::RAX, Register::RCX, Register::RDX] {
                self.places.remove(&register);
            }
        }
        complete.map(|(_, load, _)| load)
    }

    /// The load `ins` of an entry from the table at its displacement, with the index in one register, multiplied or not.
    fn found(&self, ins: &Instruction, checks: &Checks, entry: Entry) -> Option<Dispatch> {
        let width = if let Entry::Address(width) = entry { width } else { 4 };
        let (register, reach) = if is_indexed(ins) {
            let index = ins.memory_index().full_register();
            (index, checks.reach(index, ins.memory_index_scale().into(), width)?)
        } else {
            // A small displacement is a slot of a table of methods, or a field.
            let place = ins.memory_displacement64() >= 0x1_0000 || !self.places.is_empty();
            let base = ins.memory_base().full_register();
            let alone = ins.memory_index() == Register::None && base != Register::None && place;
            // Without optimization the index is multiplied first: `shl edx, 2; mov edx, [edx+T]`.
            let most = |scaled: &Scaled| scaled.most.or_else(|| checks.held_behind(scaled.index?));
            let scaled = self.scaled.get(&base).and_then(most).map(|most| Reach {
                by: width,
                stride: width,
                bound: Some(most),
                mask: u64::MAX,
            });
            let reach = scaled.or_else(|| checks.reach(base, 1, width)).filter(|reach| reach.bound.is_some());
            (base, reach.filter(|_| alone && !ins.is_ip_rel_memory_operand())?)
        };
        let table = u64::from(ins.memory_displacement32());
        let multiplied = (reach.by > 1).then_some((register, reach.by));
        let Reach { stride, bound, mask, .. } = reach;
        Some(Dispatch { ip: ins.ip(), jump: None, table, stride, bound, mask, entry, multiplied })
    }

    /// The jump `ins` through an entry: `jmp [rI*8+T]` or `mov rX, [rI*8+T]; jmp rX`.
    fn jump(&mut self, ins: &Instruction) -> Option<Dispatch> {
        if ins.flow_control() != FlowControl::IndirectBranch {
            return None;
        }
        // `jmp [rsp+0x20]` in a loop, with the entry from in front of it (#624).
        if ins.op0_kind() == OpKind::Memory
            && let Some((load, carriers)) = self.aside.get(&(ins.memory_base(), ins.memory_displacement32()))
            && ins.memory_index() == Register::None
            && load.entry != Entry::Distance
        {
            self.taken.clone_from(carriers);
            let load = *load;
            self.loaded.clear();
            self.scaled.clear();
            return Some(Dispatch { jump: Some(ins.ip()), ..load });
        }
        let through = written(ins).and_then(|register| Some((register, *self.loaded.get(&register)?)));
        if let Some((register, load)) = through.filter(|(_, load)| load.entry != Entry::Distance) {
            self.taken = self.carriers.remove(&register).unwrap_or_default();
            self.loaded.clear();
            self.scaled.clear();
            return Some(Dispatch { jump: Some(ins.ip()), ..load });
        }
        None
    }

    /// The entry that `ins` loads into its register.
    fn load(&self, ins: &Instruction, checks: &Checks) -> Option<Dispatch> {
        let from_memory = ins.op_count() == 2 && ins.op1_kind() == OpKind::Memory && written(ins).is_some();
        let size = u64::try_from(ins.memory_size().size()).ok().filter(|_| from_memory)?;
        match ins.mnemonic() {
            Mnemonic::Movsxd => self.found(ins, checks, Entry::Distance),
            Mnemonic::Mov if size == self.width => self.found(ins, checks, Entry::Address(size)),
            // `add eax, [edx*4+T]` with the global offset table in `eax`.
            Mnemonic::Add if size == 4 => {
                let to = *self.sums.get(&ins.ip()).or_else(|| self.places.get(&written(ins)?))?;
                self.found(ins, checks, Entry::From(to))
            }
            _ => None,
        }
    }

    /// `lea rX, [rX+T]` or `add rX, T` behind a load: the register that has the entry, its load and the address.
    fn sum(&self, ins: &Instruction) -> Option<(Register, Dispatch, u64)> {
        let (register, to) = match ins.mnemonic() {
            Mnemonic::Lea if ins.memory_index() == Register::None => {
                (ins.memory_base().full_register(), u64::from(ins.memory_displacement32()))
            }
            Mnemonic::Add => (written(ins)?, immediate(ins, 1)?),
            _ => return None,
        };
        Some((register, *self.loaded.get(&register)?, to))
    }

    /// `mov [ebp-0x24], ecx` with an entry in `ecx`, and the entry that `mov edx, [ebp-0x24]` takes back.
    fn put_aside(&mut self, ins: &Instruction) -> Option<(Dispatch, Vec<u64>)> {
        let on_stack = matches!(ins.memory_base().full_register(), Register::RSP | Register::RBP);
        let moves = ins.mnemonic() == Mnemonic::Mov && on_stack && ins.memory_index() == Register::None;
        let place = (ins.memory_base(), ins.memory_displacement32());
        if ins.op0_kind() == OpKind::Memory {
            self.aside.remove(&place);
            let register = ins.op1_register().full_register();
            let load = self.loaded.get(&register).filter(|_| moves && ins.op1_kind() == OpKind::Register)?;
            let mut carriers = self.carriers.get(&register).cloned().unwrap_or_default();
            carriers.push(ins.ip());
            self.aside.insert(place, (*load, carriers));
            return None;
        }
        let (load, mut carriers) = self.aside.get(&place).filter(|_| moves).cloned()?;
        carriers.push(ins.ip());
        Some((load, carriers))
    }

    /// The entry that `ins` puts in its register from another one, or adds the global offset table to.
    fn brought(&self, ins: &Instruction, sum: Option<(Register, Dispatch, u64)>) -> Option<(Register, Dispatch)> {
        if let Some((register, load, to)) = sum.filter(|(_, load, _)| load.entry == Entry::Address(4)) {
            return Some((register, Dispatch { entry: Entry::From(to), ..load }));
        }
        let copies = ins.mnemonic() == Mnemonic::Mov && ins.op1_kind() == OpKind::Register;
        let source = ins.op1_register().full_register();
        self.loaded.get(&source).filter(|_| copies).map(|&load| (source, load))
    }

    /// Notes the address or the multiplied index that `ins` computes.
    fn follow(&mut self, ins: &Instruction, checks: &Checks) {
        let Some(register) = written(ins) else { return };
        match crate::scan::lea_address(ins).filter(|_| self.width == 4) {
            Some(place) => self.places.insert(register, place),
            None => self.places.remove(&register),
        };
        let shifts = ins.mnemonic() == Mnemonic::Shl && immediate(ins, 1) == Some(self.width.ilog2().into());
        let index = multiplies(ins, self.width).or_else(|| shifts.then_some(register));
        let reads = matches!(ins.mnemonic(), Mnemonic::Cmp | Mnemonic::Test | Mnemonic::Push | Mnemonic::Bt);
        if reads {
            return;
        }
        for scaled in self.scaled.values_mut() {
            scaled.index = scaled.index.filter(|&index| index != register);
        }
        match index {
            Some(index) => {
                let kept = Some(index).filter(|&index| index != register);
                self.scaled.insert(register, Scaled { most: checks.most(index), index: kept })
            }
            None => self.scaled.remove(&register),
        };
    }

    /// `jmp [rI*8+T]`, and with an index that the code has multiplied before `jmp [rI*4+T]` or `jmp [rI+T]`.
    pub fn direct(&self, ins: &Instruction, checks: &Checks) -> Option<Dispatch> {
        let in_memory = ins.op_count() > 0 && ins.op0_kind() == OpKind::Memory;
        if !self.fixed || !in_memory || ins.flow_control() != FlowControl::IndirectBranch {
            return None;
        }
        let width = u64::try_from(ins.memory_size().size()).ok().filter(|width| [4, 8].contains(width))?;
        self.found(ins, checks, Entry::Address(width))
    }
}
