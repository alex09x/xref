/*
 * XRef — whether a call through a table passes the object that has the table (#529)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `mov rax, [rdi]; call [rax+200]` calls a method of the object in `rdi`. `mov rax, [library]; call
//! [rax+200]` calls a function out of a record of pointers, and no class has anything to do with it. Values
//! are followed from one jump target to the next, through registers and the stack.

use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use iced_x86::{FlowControl, Instruction, InstructionInfoFactory, Mnemonic, OpAccess, OpKind, Register};

use crate::expr::ABI_ARGS;

/// What the code around a call through a table says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Receiver {
    /// The object is an argument, or the table itself is: a class method.
    Passed,
    /// The call has another first argument or none: it is not virtual.
    Absent,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Value {
    /// What the register had at the last jump target.
    Entry(Register),
    Number(u64),
    /// The 8 bytes at a distance from an address.
    Load(Rc<Self>, i64),
    /// A value and a distance that is not 0.
    Sum(Rc<Self>, i64),
    /// What an instruction makes of these operands: an index, or a part of a register.
    Made(Mnemonic, Rc<[Self]>),
    /// The result of the instruction at an address.
    Other(u64),
    /// Nothing the code has put there: a call has changed the register.
    Left,
}

impl Value {
    fn plus(self, distance: i64) -> Self {
        let (base, distance) = match self {
            Self::Number(number) => return Self::Number(number.wrapping_add_signed(distance)),
            Self::Sum(base, before) => (base, before.wrapping_add(distance)),
            other => (Rc::new(other), distance),
        };
        if distance == 0 { Rc::unwrap_or_clone(base) } else { Self::Sum(base, distance) }
    }
}

#[derive(Default)]
struct State {
    registers: HashMap<Register, Value>,
    /// What the code has stored on the stack, by address.
    stored: Vec<(Value, Value)>,
}

impl State {
    fn get(&self, register: Register) -> Value {
        let full = register.full_register();
        self.registers.get(&full).cloned().unwrap_or(Value::Entry(full))
    }

    fn set(&mut self, register: Register, value: Value) {
        self.registers.insert(register.full_register(), value);
    }

    /// The address of the memory operand of `ins`.
    fn address(&self, ins: &Instruction) -> Option<Value> {
        if ins.is_ip_rel_memory_operand() {
            return Some(Value::Number(ins.ip_rel_memory_address()));
        }
        if ins.segment_prefix() != Register::None {
            return None;
        }
        let distance = ins.memory_displacement64();
        let start = match ins.memory_base() {
            Register::None => Value::Number(distance),
            base => self.get(base).plus(distance.cast_signed()),
        };
        if ins.memory_index() == Register::None {
            return Some(start);
        }
        let scale = Value::Number(u64::from(ins.memory_index_scale()));
        Some(Value::Made(Mnemonic::Lea, [start, self.get(ins.memory_index()), scale].into()))
    }

    /// The operand of an instruction that computes, with the bits that it reads.
    fn operand(&self, ins: &Instruction, operand: u32) -> Option<Value> {
        let (value, size) = match ins.op_kind(operand) {
            OpKind::Register if ins.op_register(operand).is_gpr() => {
                (self.get(ins.op_register(operand)), ins.op_register(operand).size())
            }
            OpKind::Memory => (self.load(self.address(ins)?), ins.memory_size().size()),
            _ => return ins.try_immediate(operand).ok().map(Value::Number),
        };
        if size == 8 {
            return Some(value);
        }
        Some(Value::Made(Mnemonic::Mov, [value, Value::Number(size as u64)].into()))
    }

    /// What an instruction that only computes leaves in its first operand.
    fn made(&self, ins: &Instruction) -> Option<Value> {
        use Mnemonic as M;
        let from = match ins.mnemonic() {
            M::Movsxd | M::Movsx | M::Movzx | M::Mov => 1,
            M::Add | M::Sub | M::Imul | M::Shl | M::And => 0,
            _ => return None,
        };
        let operands: Option<Vec<Value>> = (from..ins.op_count()).map(|operand| self.operand(ins, operand)).collect();
        Some(Value::Made(ins.mnemonic(), operands?.into()))
    }

    fn on_stack(address: &Value) -> bool {
        let base = if let Value::Sum(base, _) = address { base } else { address };
        matches!(base, Value::Entry(Register::RSP | Register::RBP))
    }

    /// Forgets what stands in the `size` bytes at `address`.
    fn overwrite(&mut self, address: &Value, size: i64) {
        let place = |value: &Value| match value {
            Value::Sum(base, distance) => (base.as_ref().clone(), *distance),
            other => (other.clone(), 0),
        };
        let (base, from) = place(address);
        self.stored.retain(|(at, _)| {
            let (other, start) = place(at);
            other != base || start + 8 <= from || from + size <= start
        });
    }

    fn load(&self, address: Value) -> Value {
        if let Some((_, value)) = self.stored.iter().find(|(at, _)| *at == address) {
            return value.clone();
        }
        match address {
            Value::Sum(base, distance) => Value::Load(base, distance),
            other => Value::Load(Rc::new(other), 0),
        }
    }

    fn step(&mut self, factory: &mut InstructionInfoFactory, ins: &Instruction) {
        let register = |operand: u32| (ins.op_kind(operand) == OpKind::Register).then(|| ins.op_register(operand));
        let whole = |operand: u32| register(operand).filter(|register| register.is_gpr64());
        if matches!(ins.flow_control(), FlowControl::Call | FlowControl::IndirectCall) {
            for scratch in [Register::RCX, Register::RDX, Register::R8, Register::R9, Register::R10, Register::R11] {
                self.set(scratch, Value::Left);
            }
            if crate::abi::shadow() == 0 {
                self.set(Register::RDI, Value::Left);
                self.set(Register::RSI, Value::Left);
            }
            self.set(Register::RAX, Value::Other(ins.ip()));
            return;
        }
        let immediate = (ins.op_count() > 1).then(|| ins.try_immediate(1).ok()).flatten();
        let stack = |state: &Self, by: i64| state.get(Register::RSP).plus(by);
        match ins.mnemonic() {
            Mnemonic::Push => {
                let value = whole(0).map_or_else(|| Value::Other(ins.ip()), |from| self.get(from));
                let top = stack(self, -8);
                self.overwrite(&top, 8);
                self.stored.push((top.clone(), value));
                self.set(Register::RSP, top);
                return;
            }
            Mnemonic::Pop if whole(0).is_some() => {
                let value = self.load(self.get(Register::RSP));
                let top = stack(self, 8);
                self.set(ins.op0_register(), value);
                self.set(Register::RSP, top);
                return;
            }
            Mnemonic::Sub | Mnemonic::Add if ins.op0_register() == Register::RSP && immediate.is_some() => {
                let by = immediate.unwrap_or(0).cast_signed();
                let top = stack(self, if ins.mnemonic() == Mnemonic::Sub { -by } else { by });
                self.set(Register::RSP, top);
                return;
            }
            _ => {}
        }
        let compares = matches!(ins.mnemonic(), Mnemonic::Cmp | Mnemonic::Test);
        if ins.op0_kind() == OpKind::Memory && !compares {
            if let Some(address) = self.address(ins).filter(Self::on_stack) {
                self.overwrite(&address, i64::try_from(ins.memory_size().size()).unwrap_or(8).max(1));
                if let Some(from) = whole(1).filter(|_| ins.mnemonic() == Mnemonic::Mov) {
                    self.stored.push((address, self.get(from)));
                }
            }
            if ins.mnemonic() == Mnemonic::Mov {
                return;
            }
        }
        let value = match ins.mnemonic() {
            Mnemonic::Mov if ins.op1_kind() == OpKind::Memory && whole(0).is_some() => {
                self.address(ins).map(|address| self.load(address))
            }
            Mnemonic::Mov if whole(0).is_some() && whole(1).is_some() => Some(self.get(ins.op1_register())),
            Mnemonic::Mov if register(0).is_some_and(|to| to.size() >= 4) && immediate.is_some() => {
                let kept = if whole(0).is_some() { u64::MAX } else { 0xffff_ffff };
                immediate.map(|number| Value::Number(number & kept))
            }
            Mnemonic::Lea if whole(0).is_some() => self.address(ins),
            Mnemonic::Xor if crate::sig::zero_idiom_reg(ins).is_some() => Some(Value::Number(0)),
            _ if register(0).is_some_and(|to| to.is_gpr() && to.size() >= 4) => self.made(ins),
            _ => None,
        };
        for used in factory.info(ins).used_registers() {
            if !matches!(used.access(), OpAccess::Read | OpAccess::CondRead) {
                self.set(used.register(), Value::Other(ins.ip()));
            }
        }
        if let (Some(value), Some(to)) = (value, register(0)) {
            self.set(to, value);
        }
    }

    /// Whether the table of the call `ins` through `[base+N]` is that of the object that the function got
    /// first, when the code has come here straight from the start.
    fn is_self(&self, ins: &Instruction) -> bool {
        let own = Value::Load(Rc::new(Value::Entry(ABI_ARGS[0])), 0);
        self.get(ins.memory_base()) == own && self.get(ABI_ARGS[0]) == Value::Entry(ABI_ARGS[0])
    }

    /// What the call `ins` through `[base+N]` passes.
    fn receiver(&self, ins: &Instruction) -> Receiver {
        let base = ins.memory_base().full_register();
        if base == ABI_ARGS[0] {
            return Receiver::Passed;
        }
        // What a virtual call passes: the object, or the table itself to a class method.
        let (wanted, elsewhere) = match self.get(base) {
            Value::Load(address, distance) => {
                let object = Rc::unwrap_or_clone(address).plus(distance);
                // The table stands in a variable or in the middle of something else.
                let elsewhere = matches!(object, Value::Number(_) | Value::Sum(..));
                (object, elsewhere)
            }
            table @ Value::Number(_) => (table, false),
            _ => return Receiver::Unknown,
        };
        // A function that returns a record can get the place for it first.
        let [first, second] = [ABI_ARGS[0], ABI_ARGS[1]].map(|register| self.get(register));
        if first == wanted || second == wanted {
            return Receiver::Passed;
        }
        let other = matches!(first, Value::Number(_) | Value::Left | Value::Sum(..));
        if elsewhere || other { Receiver::Absent } else { Receiver::Unknown }
    }
}

/// Whether `ins` calls through `[register+N]`.
pub fn is_through_table(ins: &Instruction) -> bool {
    matches!(ins.flow_control(), FlowControl::IndirectCall | FlowControl::IndirectBranch)
        && ins.op0_kind() == OpKind::Memory
        && ins.memory_base() != Register::None
        && !ins.is_ip_rel_memory_operand()
        && ins.memory_index() == Register::None
}

/// The receiver of each call of `insns` through `[register+N]`, by its address. `targets` are the addresses
/// that a jump of the function goes to.
pub fn receivers<'a>(insns: impl Iterator<Item = &'a Instruction>, targets: &BTreeSet<u64>) -> HashMap<u64, Receiver> {
    calls(insns, targets).into_iter().map(|(ip, (receiver, _))| (ip, receiver)).collect()
}

/// The same with whether the receiver is the object that the function got first.
pub fn calls<'a>(
    insns: impl Iterator<Item = &'a Instruction>,
    targets: &BTreeSet<u64>,
) -> HashMap<u64, (Receiver, bool)> {
    let mut found = HashMap::new();
    let mut factory = InstructionInfoFactory::new();
    let (mut state, mut straight) = (State::default(), true);
    for ins in insns {
        if targets.contains(&ins.ip()) {
            (state, straight) = (State::default(), false);
        }
        if is_through_table(ins) {
            found.insert(ins.ip(), (state.receiver(ins), straight && state.is_self(ins)));
        }
        state.step(&mut factory, ins);
        // Only a jump leads to the code behind this one.
        if matches!(ins.flow_control(), FlowControl::Return | FlowControl::UnconditionalBranch) {
            (state, straight) = (State::default(), false);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use iced_x86::Instruction;

    use super::{Receiver, receivers};

    fn receiver(bytes: &[u8], targets: &[u64]) -> Receiver {
        let insns: Vec<Instruction> = crate::scan::decoder(bytes, 0x1000).into_iter().collect();
        let found = receivers(insns.iter(), &BTreeSet::from_iter(targets.iter().copied()));
        found.into_values().next().unwrap_or_else(|| panic!("no call"))
    }

    #[test]
    fn a_virtual_call_passes_the_object_that_has_the_table() {
        // mov rax, [rdi]; call [rax+200]
        assert_eq!(receiver(&[0x48, 0x8b, 0x07, 0xff, 0x90, 200, 0, 0, 0], &[]), Receiver::Passed);
        // mov rbx, rdi; mov rax, [rbx]; mov rdi, rbx; call [rax+200]
        let copied = [0x48, 0x89, 0xfb, 0x48, 0x8b, 0x03, 0x48, 0x89, 0xdf, 0xff, 0x90, 200, 0, 0, 0];
        assert_eq!(receiver(&copied, &[]), Receiver::Passed);
        // mov [rbp-8], rdi; mov rdi, [rbp-8]; mov rax, [rbp-8]; mov rax, [rax]; call [rax+200]
        let kept = [
            0x48, 0x89, 0x7d, 0xf8, 0x48, 0x8b, 0x7d, 0xf8, 0x48, 0x8b, 0x45, 0xf8, 0x48, 0x8b, 0x00, 0xff, 0x90, 200,
            0, 0, 0,
        ];
        assert_eq!(receiver(&kept, &[]), Receiver::Passed);
        // movsxd rax, r13d; mov rdi, [rbx+rax*8]; movsxd rax, r13d; mov rax, [rbx+rax*8]; mov rax, [rax];
        // call [rax+200]: an element of an array
        let element = [
            0x49, 0x63, 0xc5, 0x48, 0x8b, 0x3c, 0xc3, 0x49, 0x63, 0xc5, 0x48, 0x8b, 0x04, 0xc3, 0x48, 0x8b, 0x00, 0xff,
            0x90, 200, 0, 0, 0,
        ];
        assert_eq!(receiver(&element, &[]), Receiver::Passed);
        // lea rdi, [rbx+16]; mov rax, [rbx+16]; call [rax+200]: an object inside of another one
        let inside = [0x48, 0x8d, 0x7b, 0x10, 0x48, 0x8b, 0x43, 0x10, 0xff, 0x90, 200, 0, 0, 0];
        assert_eq!(receiver(&inside, &[]), Receiver::Passed);
        // call [rdi+200]: a class method gets the table
        assert_eq!(receiver(&[0xff, 0x97, 200, 0, 0, 0], &[]), Receiver::Passed);
    }

    #[test]
    fn a_table_that_no_argument_has_is_no_class() {
        // mov rax, [0x2850]; call [rax+200]
        let library = [0x48, 0x8b, 0x04, 0x25, 0x50, 0x28, 0, 0, 0xff, 0x90, 200, 0, 0, 0];
        assert_eq!(receiver(&library, &[]), Receiver::Absent);
        // mov rax, [rbx+24]; mov rdi, rbx; call [rax+200]: a field that points to the table
        let field = [0x48, 0x8b, 0x43, 0x18, 0x48, 0x89, 0xdf, 0xff, 0x90, 200, 0, 0, 0];
        assert_eq!(receiver(&field, &[]), Receiver::Absent);
        // lea rax, [rip+0x100]; mov edi, 5; call [rax+200]: a table of functions
        let table = [0x48, 0x8d, 0x05, 0, 1, 0, 0, 0xbf, 5, 0, 0, 0, 0xff, 0x90, 200, 0, 0, 0];
        assert_eq!(receiver(&table, &[]), Receiver::Absent);
        // The same without the number: rdi can have the table from before.
        let table = [0x48, 0x8d, 0x05, 0, 1, 0, 0, 0xff, 0x90, 200, 0, 0, 0];
        assert_eq!(receiver(&table, &[]), Receiver::Unknown);
        // lea rax, [rip+0x100]; mov rdi, rax; call [rax+200]: a class
        let class = [0x48, 0x8d, 0x05, 0, 1, 0, 0, 0x48, 0x89, 0xc7, 0xff, 0x90, 200, 0, 0, 0];
        assert_eq!(receiver(&class, &[]), Receiver::Passed);
        // mov rax, [rbx]; mov edi, 5; call [rax+200]
        let number = [0x48, 0x8b, 0x03, 0xbf, 5, 0, 0, 0, 0xff, 0x90, 200, 0, 0, 0];
        assert_eq!(receiver(&number, &[]), Receiver::Absent);
    }

    #[test]
    fn a_changed_slot_is_not_the_object_any_more() {
        // mov [rsp], rdi; mov rax, [rsp]; mov rax, [rax]; call [rax+200], and with add qword [rsp], 8 or
        // mov dword [rsp+4], 1 behind the store
        let save = [0x48, 0x89, 0x3c, 0x24];
        let call = [0x48, 0x8b, 0x04, 0x24, 0x48, 0x8b, 0x00, 0xff, 0x90, 200, 0, 0, 0];
        assert_eq!(receiver(&[&save[..], &call].concat(), &[]), Receiver::Passed);
        let add = [0x48, 0x83, 0x04, 0x24, 8];
        assert_eq!(receiver(&[&save[..], &add, &call].concat(), &[]), Receiver::Unknown);
        let half = [0xc7, 0x44, 0x24, 4, 1, 0, 0, 0];
        assert_eq!(receiver(&[&save[..], &half, &call].concat(), &[]), Receiver::Unknown);
    }

    #[test]
    fn a_jump_target_forgets_what_the_code_before_it_did() {
        // mov rax, [rbx]; mov rdi, rbx; call [rax+200], with a jump to the second instruction
        let code = [0x48, 0x8b, 0x03, 0x48, 0x89, 0xdf, 0xff, 0x90, 200, 0, 0, 0];
        assert_eq!(receiver(&code, &[]), Receiver::Passed);
        assert_eq!(receiver(&code, &[0x1003]), Receiver::Unknown);
    }
}
