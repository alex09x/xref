/*
 * XRef — copies of floating-point parameters
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Where the values are that the parameters had on entry. A function often copies its parameter to another
//! register (`movapd xmm2, xmm0`), or puts it aside on the stack before a call (`movapd [rsp], xmm0`), and
//! reads the copy as a number only in a later block (#567).

use std::collections::BTreeMap;

use iced_x86::{Instruction, OpKind, Register};

/// An `xmm` register, or a place on the stack by its base register and displacement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Place {
    Register(u8),
    Slot(Register, i64),
    /// A general register, by its place in `GPRS`: `movq rbx, xmm0` keeps a parameter over a call.
    General(u8),
}

impl Place {
    /// The place on the stack that `ins` reads or writes.
    pub fn slot(ins: &Instruction) -> Option<Self> {
        let memory = (0..ins.op_count()).any(|operand| ins.op_kind(operand) == OpKind::Memory);
        let base = ins.memory_base();
        let fixed = matches!(base, Register::RSP | Register::RBP) && ins.memory_index() == Register::None;
        (memory && fixed).then(|| Self::Slot(base, ins.memory_displacement64().cast_signed()))
    }
}

/// What one block does with the values that its places have on entry to it.
#[derive(Clone, Default)]
pub struct Copies {
    /// The places with another value than on entry to the block, and the one whose value that is.
    changed: BTreeMap<Place, Option<Place>>,
    /// Whether `rsp` has moved: `[rsp+16]` is another place then.
    moved: bool,
    /// The `xmm` registers that calls have changed, of those that `changed` does not name.
    called: u16,
    /// The general registers that have another value than on entry, when `changed` does not say which.
    general: u16,
    /// The width of the first use of each value as a number.
    uses: BTreeMap<Place, &'static str>,
    /// What `xmm0`..`xmm7` hold at each call, by its address.
    passed: BTreeMap<u64, [Option<Place>; 8]>,
}

impl Copies {
    fn holds(&self, place: Place) -> Option<Place> {
        let kept = match place {
            Place::Register(register) => self.called & 1 << register == 0,
            Place::General(register) => self.general & 1 << register == 0,
            Place::Slot(base, _) => !self.moved || base != Register::RSP,
        };
        self.changed.get(&place).copied().unwrap_or_else(|| kept.then_some(place))
    }

    /// An instruction reads `place` as a number of the type `width`.
    pub fn read(&mut self, place: Place, width: &'static str) {
        if let Some(value) = self.holds(place) {
            self.uses.entry(value).or_insert(width);
        }
    }

    /// An instruction writes `place`: what `from` holds, or something new.
    pub fn write(&mut self, place: Place, from: Option<Place>) {
        let value = from.and_then(|from| self.holds(from));
        self.changed.insert(place, value);
    }

    /// An instruction moves `rsp`.
    pub fn move_stack(&mut self) {
        self.moved = true;
        self.changed.retain(|place, _| !matches!(place, Place::Slot(Register::RSP, _)));
    }

    /// What the call or jump at `ip` can pass on.
    pub fn pass(&mut self, ip: u64) {
        let index = |index: usize| u8::try_from(index).unwrap_or(0);
        self.passed.insert(ip, std::array::from_fn(|register| self.holds(Place::Register(index(register)))));
    }

    /// A call changes the `xmm` registers in `registers`, and the general ones that the convention gives it.
    pub fn call(&mut self, registers: u16) {
        let general = crate::ssa_cfg::scratch_mask();
        self.called |= registers;
        self.general |= general;
        self.changed.retain(|place, _| match place {
            Place::Slot(..) => true,
            Place::Register(register) => registers & 1 << register == 0,
            Place::General(register) => general & 1 << register == 0,
        });
    }

    /// An instruction writes the general registers in `registers`.
    pub fn set_general(&mut self, registers: u16) {
        self.general |= registers;
        self.changed.retain(|place, _| !matches!(place, Place::General(register) if registers & 1 << register != 0));
    }
}

impl Copies {
    /// The function that the call at `ip` calls takes a number of the type `width` in `xmm{index}`.
    pub fn takes(&mut self, ip: u64, index: u8, width: &'static str) {
        let holds = self.passed.get(&ip).and_then(|passed| passed.get(usize::from(index)).copied().flatten());
        if let Some(value) = holds {
            self.uses.entry(value).or_insert(width);
        }
    }
}

/// The width with which each of `xmm0`..`xmm7` is used as a number while a place still holds its value on
/// entry to the function, whichever block that is in and whichever way leads there.
pub fn uses(blocks: &[&Copies], succs: &[Vec<usize>]) -> [Option<&'static str>; 8] {
    let mut found = [None; 8];
    // The parameters that each place can hold on entry to a block, one bit each.
    let mut entry: Vec<BTreeMap<Place, u8>> = vec![BTreeMap::new(); blocks.len()];
    let Some(first) = entry.first_mut() else { return found };
    first.extend((0..8).map(|index| (Place::Register(index), 1 << index)));
    let mut work = vec![0];
    while let Some(at) = work.pop() {
        let (block, on_entry) = (blocks[at], &entry[at]);
        let kept = on_entry.iter().filter(|(place, _)| block.holds(**place) == Some(**place));
        let mut on_exit: Vec<(Place, u8)> = kept.map(|(&place, &held)| (place, held)).collect();
        on_exit.extend(block.changed.iter().filter_map(|(&place, value)| Some((place, *on_entry.get(&(*value)?)?))));
        for &next in &succs[at] {
            let mut grows = false;
            for &(place, held) in &on_exit {
                let known = entry[next].entry(place).or_default();
                grows |= held & !*known != 0;
                *known |= held;
            }
            if grows {
                work.push(next);
            }
        }
    }
    for (block, on_entry) in blocks.iter().zip(&entry) {
        for (place, width) in &block.uses {
            let held = on_entry.get(place).copied().unwrap_or(0);
            for (_, slot) in found.iter_mut().enumerate().filter(|(index, _)| held & (1 << index) != 0) {
                slot.get_or_insert(*width);
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::{Copies, Place, uses};
    use iced_x86::Register;

    const fn xmm(index: u8) -> Place {
        Place::Register(index)
    }

    fn copies(steps: impl Fn(&mut Copies)) -> Copies {
        let mut block = Copies::default();
        steps(&mut block);
        block
    }

    #[test]
    fn a_copy_is_the_parameter_in_later_blocks() {
        // movapd xmm2, xmm0 | addsd xmm2, xmm1
        let first = copies(|block| block.write(xmm(2), Some(xmm(0))));
        let second = copies(|block| {
            block.read(xmm(2), "f64");
            block.read(xmm(1), "f64");
            block.write(xmm(2), None);
        });
        let found = uses(&[&first, &second], &[vec![1], vec![1]]);
        assert_eq!((found[0], found[1], found[2]), (Some("f64"), Some("f64"), None));
    }

    #[test]
    fn a_parameter_stays_on_the_stack_over_a_call() {
        let slot = Place::Slot(Register::RSP, 16);
        let spilled = copies(|block| {
            block.write(slot, Some(xmm(1)));
            block.call(u16::MAX);
            block.read(xmm(0), "f64");
            block.read(slot, "f32");
        });
        let found = uses(&[&spilled], &[vec![]]);
        assert_eq!((found[0], found[1]), (None, Some("f32")));
    }

    #[test]
    fn a_register_with_another_value_holds_no_parameter() {
        let copies_first = copies(|block| block.write(xmm(9), Some(xmm(0))));
        let writes_new = copies(|block| block.write(xmm(9), None));
        let reads = copies(|block| block.read(xmm(9), "f32"));
        assert_eq!(uses(&[&copies_first, &writes_new, &reads], &[vec![1], vec![2], vec![]]), [None; 8]);
        // One way around the write is enough.
        let found = uses(&[&copies_first, &writes_new, &reads], &[vec![1, 2], vec![2], vec![]]);
        assert_eq!(found[0], Some("f32"));
        let calls = copies(|block| block.call(u16::MAX));
        assert_eq!(uses(&[&copies_first, &calls, &reads], &[vec![1], vec![2], vec![]]), [None; 8]);
    }
}
