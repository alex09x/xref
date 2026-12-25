/*
 * XRef — the `Hashtable` a protector's runtime keeps its method bodies and assemblies in
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A `System.Collections.Hashtable` of the evaluator's values, keyed by value equality (strings by
//! their text). A JIT hook keeps an entry for each protected method in one, tens of thousands.

use std::collections::HashMap;

use super::eval::Machine;
use super::fold::Const;
use super::runtime::Value;

/// Its entries in the order they were added, and where each key's entry is.
#[derive(Debug, Default)]
pub struct Hashtable {
    pub entries: Vec<(Value, Value)>,
    at: HashMap<Value, usize>,
}

impl Hashtable {
    fn get(&self, key: &Value) -> Option<&Value> {
        self.at.get(key).map(|&at| &self.entries[at].1)
    }

    fn set(&mut self, key: &Value, value: Value) {
        if let Some(&at) = self.at.get(key) {
            self.entries[at].1 = value;
        } else {
            self.at.insert(key.clone(), self.entries.len());
            self.entries.push((key.clone(), value));
        }
    }

    fn remove(&mut self, key: &Value) {
        let Some(removed) = self.at.remove(key) else { return };
        self.entries.remove(removed);
        for at in self.at.values_mut().filter(|at| **at > removed) {
            *at -= 1;
        }
    }
}

const fn int(value: i32) -> Value {
    Value::Int(Const::I32(value))
}

impl Machine<'_, '_> {
    /// A call on a `Hashtable`; `None` for one this does not model.
    pub(super) fn hashtable_call(&mut self, name: &str, args: &[Value]) -> Option<Value> {
        let (_, member) = name.rsplit_once("::")?;
        if member == ".ctor" {
            self.allocate(1)?;
            self.hashtables.push(Hashtable::default());
            return Some(Value::Hashtable(self.hashtables.len() - 1));
        }
        let [Value::Hashtable(index), rest @ ..] = args else { return None };
        let table = self.hashtables.get(*index)?;
        Some(match (member, rest) {
            ("ContainsKey" | "Contains", [key]) => int(i32::from(table.get(key).is_some())),
            ("get_Item", [key]) => table.get(key).cloned().unwrap_or(Value::Null),
            ("get_Count", []) => int(i32::try_from(table.entries.len()).ok()?),
            ("Add" | "set_Item", [key, value]) => {
                // `Add` of a key already there throws.
                if member == "Add" && table.get(key).is_some() {
                    return None;
                }
                self.allocate(2)?;
                self.hashtables.get_mut(*index)?.set(key, value.clone());
                Value::Null
            }
            ("Remove", [key]) => {
                self.hashtables.get_mut(*index)?.remove(key);
                Value::Null
            }
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Hashtable, int};
    use crate::dotnet::deobf::runtime::Value;

    #[test]
    fn keys_are_equal_by_value_and_keep_their_entries_after_a_removal() {
        let mut table = Hashtable::default();
        let text = |text: &str| Value::Str(text.to_owned());
        for (key, value) in [(text("a"), 1), (int(7), 2), (text("b"), 3), (int(7), 4)] {
            table.set(&key, int(value));
        }
        assert_eq!(table.entries.len(), 3);
        assert_eq!(table.get(&int(7)), Some(&int(4)));
        table.remove(&text("a"));
        table.remove(&text("absent"));
        assert_eq!((table.get(&text("a")), table.get(&text("b"))), (None, Some(&int(3))));
        assert_eq!(table.get(&int(7)), Some(&int(4)));
    }
}
