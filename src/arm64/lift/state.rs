/*
 * XRef — AArch64 pseudo-C: registers as pending expressions within a block (#347)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Within a basic block a register's value is kept as an expression and substituted where the
//! register is read, so `adrp`/`add` pairs, loads feeding a call and address arithmetic read as
//! one expression. A pending expression becomes a statement when the register is live past the
//! block, when a register it reads is about to change, or, if it reads memory, before a store or
//! a call. An argument register the function reads before writing is named `arg_N`.

use super::access::Regs;
use crate::idents::has_ident;

/// A register's value: its text, the registers it reads, and whether it reads memory.
#[derive(Clone, Debug)]
pub struct Value {
    pub text: String,
    pub reads: Regs,
    pub memory: bool,
    /// A call's result read once where it is used: the reading consumes it.
    pub once: bool,
}

impl Value {
    pub fn constant(text: impl Into<String>) -> Self {
        Self { text: text.into(), reads: 0, memory: false, once: false }
    }
}

/// What an instruction changes besides registers.
#[derive(Clone, Copy)]
pub enum Change<'s> {
    Memory,
    Slot(&'s str),
    Call,
}

/// The state of one block's lifting.
pub struct State {
    /// The pending value of each register (0..=30 general, 32..=63 SIMD), if any.
    pending: Vec<Option<Value>>,
    /// The names registers go by: `x19`, `arg_0`, `d0`.
    names: Vec<String>,
    pub statements: Vec<String>,
    /// The last instruction that set the flags.
    pub flags: Option<super::compare::Comparison>,
    /// After a conditional compare: the condition under which it compared, and the flags it set
    /// otherwise (`nzcv`).
    pub guard: Option<(String, u8)>,
    /// The registers that the guard names, and whether it reads memory.
    pub guard_reads: (Regs, bool),
    /// The conditions, a bit for each code, that this instruction and those behind it read from the flags as
    /// they are. The comparison keeps its values for them.
    pub flag_codes: u16,
    /// The address of the instruction, for the names of kept values.
    pub pc: u64,
    /// The types of the registers and slots, by the names they have here.
    pub types: std::rc::Rc<crate::c_types::Types>,
}

/// The indirect result register: AAPCS64 passes in `x8` where a returned object goes.
pub const SRET: usize = 8;

/// The name of a parameter register: `arg_N`, or `sret` for `x8`.
pub fn parameter_name(register: usize) -> String {
    if register == SRET { "sret".to_owned() } else { format!("arg_{register}") }
}

/// A register's variable name.
pub fn register_name(register: usize, arguments: Regs) -> String {
    match register {
        0..=SRET if arguments & (1 << register) != 0 => parameter_name(register),
        0..=30 => format!("x{register}"),
        32..=63 => format!("v{}", register - 32),
        _ => "sp".to_owned(),
    }
}

impl State {
    /// A block's state; `arguments` names the argument registers the function never writes.
    pub fn new(arguments: Regs) -> Self {
        Self {
            pending: vec![None; 64],
            names: (0..64).map(|register| register_name(register, arguments)).collect(),
            statements: Vec::new(),
            flags: None,
            guard: None,
            guard_reads: (0, false),
            flag_codes: 0,
            pc: 0,
            types: std::rc::Rc::default(),
        }
    }

    /// The entry block: the argument registers the function reads start out as `arg_N` (`x8` as
    /// `sret`).
    pub fn enter(&mut self, parameters: Regs) {
        for (register, pending) in self.pending.iter_mut().enumerate().take(SRET + 1) {
            if parameters & (1 << register) != 0 {
                // The parameter and the register are one variable.
                let text = parameter_name(register);
                *pending = Some(Value { text, reads: 1 << register, memory: false, once: false });
            }
        }
    }

    pub fn name(&self, register: usize) -> &str {
        &self.names[register]
    }

    /// The value of a register read now.
    pub fn read(&self, register: usize) -> Value {
        match self.pending.get(register).cloned().flatten() {
            Some(value) => value,
            // A parameter's name stands for its value, whatever the register holds later.
            None if self.names[register].starts_with("arg_") || self.names[register] == "sret" => {
                Value::constant(self.names[register].clone())
            }
            None if register < 64 => {
                Value { text: self.names[register].clone(), reads: 1 << register, memory: false, once: false }
            }
            None => Value::constant("0"),
        }
    }

    /// After an instruction read `registers`: a call result read once is gone.
    pub fn consume(&mut self, registers: Regs) {
        for (register, pending) in self.pending.iter_mut().enumerate() {
            if registers & (1 << register) != 0 && pending.as_ref().is_some_and(|value| value.once) {
                *pending = None;
            }
        }
    }

    /// Emit a statement.
    pub fn emit(&mut self, statement: impl Into<String>) {
        self.statements.push(statement.into());
    }

    /// Make a pending value a statement: `name = value;`.
    fn materialize(&mut self, register: usize) {
        if let Some(value) = self.pending[register].take()
            && value.text != self.names[register]
        {
            self.keep_flags(1 << register, &|_, _| false);
            let statement = format!("{} = {};", self.names[register], trim(&value.text));
            self.statements.push(statement);
        }
    }

    /// Before the variables of `changed` registers, or memory, get new values: names what the comparison has
    /// read of them, when a condition still needs it.
    fn keep_flags(&mut self, changed: Regs, memory: &dyn Fn(&str, bool) -> bool) {
        // `subs w1, w1, #1; b.ne` tests the new value against 0.
        const OF_RESULT: u16 = 0b11_0011;
        if self.flag_codes == 0 {
            return;
        }
        let pc = self.pc;
        if let Some((guard, _)) = &mut self.guard
            && (self.guard_reads.0 & changed != 0 || memory(guard, self.guard_reads.1))
        {
            let name = format!("cond_{pc:x}");
            self.statements.push(format!("u8 {name} = {guard};"));
            *guard = format!("{name} != 0");
            self.guard_reads = (0, false);
        }
        let Some(flags) = &mut self.flags else { return };
        if flags.reads & changed == 0 && !memory(&flags.left, flags.memory) && !memory(&flags.right, flags.memory) {
            return;
        }
        if self.guard.is_none()
            && self.flag_codes & !OF_RESULT == 0
            && let Some(result) = flags.result.filter(|&result| changed == 1 << result)
        {
            let name = self.names[result].clone();
            *flags = super::compare::Comparison::with_zero(name, 1 << result, flags.bits);
            return;
        }
        let float = flags.how == super::compare::How::Float;
        let ty = match (float, flags.bits) {
            (true, 32) => "f32",
            (true, _) => "f64",
            (false, 32) => "u32",
            _ => "u64",
        };
        for (text, side) in [(&mut flags.left, "lhs"), (&mut flags.right, "rhs")] {
            if text.parse::<f64>().is_ok() || text.starts_with("0x") {
                continue;
            }
            let name = format!("{side}_{pc:x}");
            self.statements.push(format!("{ty} {name} = {};", trim(text)));
            std::rc::Rc::make_mut(&mut self.types).declare(name.clone(), ty);
            *text = name;
        }
        (flags.reads, flags.memory) = (0, false);
    }

    /// Before `changed` registers take new values, keep the pending values that read them.
    pub fn before_write(&mut self, changed: Regs) {
        let keep: Vec<usize> = (0..64)
            .filter(|&register| {
                self.pending[register].as_ref().is_some_and(|value| value.reads & changed & !(1 << register) != 0)
            })
            .collect();
        for register in keep {
            self.materialize(register);
        }
    }

    /// Before memory changes or a call: keep the pending values that read memory. A store to a stack slot
    /// changes its local, `slot`, and a call can change every local whose address it knows.
    pub fn before_memory_change(&mut self, change: Change<'_>) {
        let reads = |text: &str, memory: bool| {
            memory
                || match change {
                    Change::Memory => false,
                    Change::Slot(slot) => has_ident(text, slot),
                    Change::Call => text.contains("local_") || text.contains("stack_"),
                }
        };
        let read =
            |register: &usize| self.pending[*register].as_ref().is_some_and(|value| reads(&value.text, value.memory));
        let keep: Vec<usize> = (0..64).filter(read).collect();
        for register in keep {
            self.materialize(register);
        }
        self.keep_flags(0, &reads);
    }

    /// Give a register a new value.
    pub fn write(&mut self, register: usize, value: Value) {
        if register >= 64 {
            return;
        }
        self.before_write(1 << register);
        self.pending[register] = Some(value);
        // The register does not have the result of the comparison any more.
        if let Some(flags) = self.flags.as_mut().filter(|flags| flags.result == Some(register)) {
            flags.result = None;
        }
    }

    /// A register's value is now whatever a statement assigned it, by name.
    pub fn assigned(&mut self, register: usize) {
        if register < 64 {
            self.pending[register] = None;
        }
    }

    /// Forget a register's value without a statement (a call clobbered it).
    pub fn clobber(&mut self, registers: Regs) {
        for (register, pending) in self.pending.iter_mut().enumerate() {
            if registers & (1 << register) != 0 {
                *pending = None;
            }
        }
    }

    /// At the end of a block: keep the pending values of the registers live past it.
    pub fn finish(&mut self, live_out: Regs) {
        for register in 0..64 {
            if live_out & (1 << register) != 0 {
                self.materialize(register);
            }
        }
    }
}

/// `x` for `(x)` when the parentheses hold the whole text.
pub fn trim(text: &str) -> &str {
    let Some(inner) = text.strip_prefix('(').and_then(|rest| rest.strip_suffix(')')) else { return text };
    let mut depth = 0;
    for c in inner.chars() {
        match c {
            '(' => depth += 1,
            ')' if depth == 0 => return text,
            ')' => depth -= 1,
            _ => {}
        }
    }
    inner
}

#[cfg(test)]
mod tests {
    use super::{SRET, register_name};

    #[test]
    fn the_indirect_result_register_reads_as_sret() {
        assert_eq!(register_name(SRET, 1 << SRET), "sret");
        assert_eq!(register_name(1, 1 << 1), "arg_1");
        // Not a parameter: a plain register.
        assert_eq!(register_name(SRET, 0), "x8");
    }
}
