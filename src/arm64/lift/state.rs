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
    /// A call, or what is made of one: it is read once where it is used, and the reading consumes it.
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
    /// The registers that are another variable than the parameter in them.
    apart: Regs,
    /// The SIMD registers with one variable for vectors and one for numbers.
    shared: Regs,
    /// Whether the current instruction leaves a vector in the SIMD register that it writes.
    pub vector: bool,
    pub statements: Vec<String>,
    /// The last instruction that set the flags.
    pub flags: Option<super::compare::Comparison>,
    /// The start of the block whose conditions have names, when several comparisons lead to it.
    pub joined: Option<u64>,
    /// After a conditional compare: the condition under which it compared.
    pub guard: Option<super::compare::Guard>,
    /// The registers that the guard names, and whether it reads memory.
    pub guard_reads: (Regs, bool, bool),
    /// The conditions, a bit for each code, that this instruction and those behind it read from the flags as
    /// they are. The comparison keeps its values for them.
    pub flag_codes: u16,
    /// The address of the instruction, for the names of kept values.
    pub pc: u64,
    /// The registers that a line behind this one reads.
    pub live: Regs,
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
fn simd_name(register: usize, vector: bool) -> String {
    format!("{}{register}", if vector { 'q' } else { 'v' })
}

pub fn register_name(register: usize, arguments: Regs) -> String {
    match register {
        0..=SRET if arguments & (1 << register) != 0 => parameter_name(register),
        0..=30 => format!("x{register}"),
        32..=63 => simd_name(register - 32, false),
        _ => "sp".to_owned(),
    }
}

impl State {
    /// A block's state; `arguments` names the argument registers the function never writes.
    pub fn new(arguments: Regs) -> Self {
        Self {
            pending: vec![None; 64],
            names: (0..64).map(|register| register_name(register, arguments)).collect(),
            apart: 0,
            shared: 0,
            vector: false,
            statements: Vec::new(),
            flags: None,
            joined: None,
            guard: None,
            guard_reads: (0, false, false),
            flag_codes: 0,
            pc: 0,
            live: Regs::MAX,
            types: std::rc::Rc::default(),
        }
    }

    /// The block starts with vectors in `registers`. Those of the `shared` ones have a variable of their own.
    pub fn with_vectors(&mut self, registers: Regs, shared: Regs) {
        self.shared = shared;
        for register in (32..64).filter(|register| registers & shared & (1 << register) != 0) {
            self.names[register] = simd_name(register - 32, true);
        }
    }

    /// The entry block: the argument registers the function reads start out as `arg_N` (`x8` as `sret`, `s0`
    /// as `d0`). A parameter and its register are one variable, but for the registers `apart`.
    pub fn enter(&mut self, parameters: Regs, apart: Regs) {
        self.apart = apart;
        for (register, pending) in self.pending.iter_mut().enumerate() {
            let own = apart & (1 << register) != 0;
            if own || register <= SRET && parameters & (1 << register) != 0 {
                let text = if register < 32 { parameter_name(register) } else { format!("d{}", register - 32) };
                let reads = if own { 0 } else { 1 << register };
                *pending = Some(Value { text, reads, memory: false, once: false });
            }
        }
    }

    /// The variable that a statement assigns when `register` gets a value. The one of a parameter keeps what
    /// the caller passed: a register that no other block reads the new value of has a second variable.
    pub fn target(&mut self, register: usize) -> &str {
        if self.names[register].starts_with("arg_") || self.names[register] == "sret" {
            self.names[register] = format!("w{register}");
            let types = std::rc::Rc::make_mut(&mut self.types);
            types.alias(&format!("x{register}"), format!("w{register}"));
        }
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

    /// The calls among the pending values of `registers` become statements.
    pub fn keep_calls(&mut self, registers: Regs) {
        let calls = |&register: &usize| {
            registers & (1 << register) != 0 && self.pending[register].as_ref().is_some_and(|value| value.once)
        };
        let calls = (0..64).filter(calls).fold(0, |set, register| set | 1 << register);
        self.settle(calls, &mut []);
    }

    /// Emit a statement.
    pub fn emit(&mut self, statement: impl Into<String>) {
        self.statements.push(statement.into());
    }

    /// Makes the pending values of `registers` statements. One that reads the old content of a register comes
    /// before the statement that changes it, also when it is not one of them itself (#547). `readers` are the
    /// values that the current instruction has read already.
    fn settle(&mut self, registers: Regs, readers: &mut [Value]) {
        let named = |register: &usize| registers & (1 << register) != 0;
        let mut waiting: Vec<usize> =
            (0..64).filter(named).filter(|&register| self.pending[register].is_some()).collect();
        let reads = |state: &Self, reader: usize, register: usize| {
            reader != register && state.pending[reader].as_ref().is_some_and(|value| value.reads & (1 << register) != 0)
        };
        let mut at = 0;
        while at < waiting.len() {
            let readers = (0..64).filter(|&reader| reads(self, reader, waiting[at]));
            let more: Vec<usize> = readers.filter(|reader| !waiting.contains(reader)).collect();
            waiting.extend(more);
            at += 1;
        }
        waiting.sort_unstable();
        while !waiting.is_empty() {
            let free = |&register: &usize| !waiting.iter().any(|&reader| reads(self, reader, register));
            let next = waiting.iter().position(free).unwrap_or_else(|| {
                // Two registers change places: the first one keeps its old content under another name.
                self.keep_old(waiting[0], readers);
                0
            });
            let next = waiting.remove(next);
            if readers.iter().any(|value| value.reads & (1 << next) != 0) {
                self.keep_old(next, readers);
            }
            self.materialize(next);
        }
    }

    /// Gives the content of `register` a name of its own, which the pending values and `readers` read from now
    /// on.
    fn keep_old(&mut self, register: usize, readers: &mut [Value]) {
        let name = self.names[register].clone();
        let mut old = format!("old_{:x}_{register}", self.pc);
        while self.types.declared_bits(&old).is_some() {
            old.push('b');
        }
        let otherwise = if register < 32 { "u64" } else { "f64" };
        let ty = std::rc::Rc::make_mut(&mut self.types).copy(&name, &old, otherwise);
        self.statements.push(format!("{ty} {old} = {name};"));
        let values = self.pending.iter_mut().flatten().chain(readers);
        for value in values.filter(|value| value.reads & (1 << register) != 0) {
            value.text = crate::idents::replace_ident(&value.text, &name, &old);
            if register <= SRET && self.apart & (1 << register) == 0 {
                // The first block has the parameter under its own name.
                value.text = crate::idents::replace_ident(&value.text, &parameter_name(register), &old);
            }
            value.reads &= !(1 << register);
        }
    }

    /// Make a pending value a statement: `name = value;`.
    fn materialize(&mut self, register: usize) {
        if let Some(value) = self.pending[register].take()
            && value.text != self.names[register]
        {
            self.keep_flags(1 << register, &|_, _| false);
            let long = self.types.is_wide(&value.text, 32) || self.types.is_negative(&value.text);
            let statement = format!("{} = {};", self.target(register), trim(&value.text));
            self.limit(register, if long { 64 } else { 32 });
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
        if let Some(guard) = &mut self.guard
            && (self.guard_reads.0 & changed != 0 || memory(&guard.holds, self.guard_reads.1))
        {
            let name = format!("cond_{pc:x}");
            self.statements.push(format!("u8 {name} = {};", trim(&guard.holds)));
            (guard.holds, guard.fails) = (format!("{name} != 0"), format!("{name} == 0"));
            self.guard_reads = (0, false, false);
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
        let ty = flags.kept_type();
        for (text, side) in [(&mut flags.left, "lhs"), (&mut flags.right, "rhs")] {
            if text.parse::<f64>().is_ok() || text.starts_with("0x") {
                continue;
            }
            let name = format!("{side}_{pc:x}");
            self.statements.push(format!("{ty} {name} = {};", trim(text)));
            std::rc::Rc::make_mut(&mut self.types).declare(name.clone(), ty);
            *text = name;
        }
        (flags.reads, flags.memory, flags.once) = (0, false, false);
    }

    /// Takes `flags` from another block: the names that [`Self::keep_flags`] gives have their types here, too.
    pub fn take_flags(&mut self, flags: Option<super::compare::Comparison>) {
        for name in flags.iter().flat_map(|flags| [&flags.left, &flags.right]) {
            if name.starts_with("lhs_") || name.starts_with("rhs_") {
                let ty = flags.as_ref().map_or("u64", super::compare::Comparison::kept_type);
                std::rc::Rc::make_mut(&mut self.types).declare(name.clone(), ty);
            }
        }
        self.flags = flags;
    }

    /// Names what the comparison has read when the code behind this block, where only the registers `live` have a value,
    /// needs it, too: a call runs once.
    pub fn keep_flags_for_others(&mut self, live: Regs) {
        let flags = self.flags.as_ref().is_some_and(|flags| flags.once || flags.reads & !live != 0);
        if flags || self.guard.is_some() && (self.guard_reads.2 || self.guard_reads.0 & !live != 0) {
            self.keep_flags(Regs::MAX, &|_, _| true);
        }
    }

    /// Before `changed` registers take new values, keep the pending values that read them.
    pub fn before_write(&mut self, changed: Regs, readers: &mut [Value]) {
        let reads = |register: &usize| {
            self.pending[*register].as_ref().is_some_and(|value| value.reads & changed & !(1 << register) != 0)
        };
        // This line has read what no other one does.
        let keep = (0..64).filter(reads).fold(0, |set, register| set | 1 << register) & (self.live | changed);
        self.settle(keep, readers);
    }

    /// Before memory changes or a call: keep the pending values that read memory. A store to a stack slot
    /// changes its local, `slot`, and a call can change every local whose address it knows.
    pub fn before_memory_change(&mut self, change: Change<'_>, readers: &mut [Value]) {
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
        let keep = (0..64).filter(read).fold(0, |set, register| set | 1 << register);
        self.settle(keep, readers);
        self.keep_flags(0, &reads);
    }

    /// Give a register a new value.
    pub fn write(&mut self, register: usize, mut value: Value) {
        if register >= 64 {
            return;
        }
        self.before_write(1 << register, std::slice::from_mut(&mut value));
        if register >= 32 {
            self.names[register] = simd_name(register - 32, self.vector && self.shared & (1 << register) != 0);
        }
        self.pending[register] = Some(value);
        // The register does not have the result of the comparison any more.
        if let Some(flags) = self.flags.as_mut().filter(|flags| flags.result == Some(register)) {
            flags.result = None;
        }
    }

    /// The variable of `register` has a value of `bits` bits.
    pub fn limit(&mut self, register: usize, bits: u8) {
        let name = &self.names[register];
        std::rc::Rc::make_mut(&mut self.types).limit(name, bits);
    }

    /// A register's value is now whatever a statement assigned it, by name.
    pub fn assigned(&mut self, register: usize) {
        if register < 64 {
            self.limit(register, 64);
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

    /// At the end of a block: keep the pending values of the registers live past it. The branch there still
    /// reads those of `read`.
    pub fn finish(&mut self, live_out: Regs, read: Regs) {
        // Nothing reads the others any more.
        self.clobber(!(live_out | read));
        self.settle(live_out, &mut []);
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
