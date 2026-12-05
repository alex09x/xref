/*
 * XRef — fixture of `route`: two serde enums, a generic dispatcher and one handler per variant
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Reads JSON lines from stdin. An `Action` goes through `dispatch` for two ledgers of different
//! layout, an `Admin` through `admin_dispatch`; both are written back. `Admin` shares the wire
//! names `freeze` and `audit` with `Action`.
//!
//! `Charge` is the one variant of `Action` that fills the enum, so the compiler keeps the tag in
//! the niche of its `String`: the tag is `index + 0x8000000000000000`, and `Charge` is whatever
//! else that word holds. `Admin` has two variants as large, so its tag is a field of its own
//! holding the plain index.

use std::hint::black_box;
use std::io::{BufRead, Write};

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Action {
    Deposit(u64),
    Withdraw(u64),
    Transfer { from: u32, to: u32, amount: u64 },
    Freeze,
    Unfreeze,
    Close,
    Open { name: String },
    Rename(String),
    SetLimit(u64),
    ClearLimit,
    AddTag(String),
    RemoveTag(String),
    Audit,
    Snapshot { label: String },
    Restore(u64),
    Pause,
    Resume,
    Charge { fee: u64, memo: String },
    Refund(u64),
    Ping,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Admin {
    Grant { role: String },
    Revoke(String),
    Freeze,
    Audit { depth: u32 },
    Rotate,
    Shutdown,
}

trait Ledger {
    fn post(&mut self, account: u32, amount: u64) -> u64;
    fn mark(&mut self, text: &str) -> u64;
}

struct Book {
    entries: Vec<(u32, u64)>,
    marks: usize,
}

impl Ledger for Book {
    fn post(&mut self, account: u32, amount: u64) -> u64 {
        self.entries.push((account, amount));
        self.entries.len() as u64
    }

    fn mark(&mut self, text: &str) -> u64 {
        self.marks += text.len();
        self.marks as u64
    }
}

struct Tally {
    totals: [u64; 8],
    count: u32,
    last: u64,
}

impl Ledger for Tally {
    fn post(&mut self, account: u32, amount: u64) -> u64 {
        let slot = &mut self.totals[(account % 8) as usize];
        *slot = slot.wrapping_add(amount);
        self.count += 1;
        self.last = amount;
        *slot
    }

    fn mark(&mut self, text: &str) -> u64 {
        self.last ^= text.len() as u64;
        self.last
    }
}

/// A handler of an amount: posts it to its own account, scaled by its own factor.
macro_rules! amount_handler {
    ($name:ident, $account:literal, $factor:literal) => {
        #[inline(never)]
        fn $name<L: Ledger>(amount: u64, ledger: &mut L) -> u64 {
            let scaled = amount.checked_mul($factor).expect(stringify!($name));
            ledger.post($account, scaled)
        }
    };
}

/// A handler of a text: marks it, then posts its length to its own account.
macro_rules! text_handler {
    ($name:ident, $account:literal, $factor:literal) => {
        #[inline(never)]
        fn $name<L: Ledger>(text: &str, ledger: &mut L) -> u64 {
            let marked = ledger.mark(text);
            let scaled = (text.len() as u64).checked_mul($factor).expect(stringify!($name));
            ledger.post($account, scaled ^ marked)
        }
    };
}

/// A handler without a payload: posts its own constant.
macro_rules! unit_handler {
    ($name:ident, $account:literal, $value:literal) => {
        #[inline(never)]
        fn $name<L: Ledger>(ledger: &mut L) -> u64 {
            let before = ledger.post($account, $value);
            before.checked_add($value).expect(stringify!($name))
        }
    };
}

amount_handler!(on_deposit, 1, 3);
amount_handler!(on_withdraw, 2, 5);
unit_handler!(on_freeze, 4, 0x4004);
unit_handler!(on_unfreeze, 5, 0x5005);
unit_handler!(on_close, 6, 0x6006);
text_handler!(on_open, 7, 7);
text_handler!(on_rename, 8, 11);
amount_handler!(on_set_limit, 9, 13);
unit_handler!(on_clear_limit, 10, 0xa00a);
text_handler!(on_add_tag, 11, 17);
text_handler!(on_remove_tag, 12, 19);
unit_handler!(on_audit, 13, 0xd00d);
text_handler!(on_snapshot, 14, 31);
amount_handler!(on_restore, 15, 23);
unit_handler!(on_pause, 16, 0x1_0010);
unit_handler!(on_resume, 17, 0x1_1011);
amount_handler!(on_refund, 19, 29);
unit_handler!(on_ping, 20, 0x1_4014);

/// The fee of a transfer: the callee of a handler.
#[inline(never)]
fn transfer_fee(amount: u64) -> u64 {
    black_box(amount / 1000 + 25)
}

#[inline(never)]
fn on_transfer<L: Ledger>(from: u32, to: u32, amount: u64, ledger: &mut L) -> u64 {
    let fee = transfer_fee(amount);
    let out = ledger.post(from, amount.checked_add(fee).expect("on_transfer"));
    out ^ ledger.post(to, amount)
}

#[inline(never)]
fn on_charge<L: Ledger>(fee: u64, memo: &str, ledger: &mut L) -> u64 {
    let marked = ledger.mark(memo);
    ledger.post(18, fee.checked_mul(37).expect("on_charge") ^ marked)
}

#[inline(never)]
fn dispatch<L: Ledger>(action: &Action, ledger: &mut L) -> u64 {
    match action {
        Action::Deposit(amount) => on_deposit(*amount, ledger),
        Action::Withdraw(amount) => on_withdraw(*amount, ledger),
        Action::Transfer { from, to, amount } => on_transfer(*from, *to, *amount, ledger),
        Action::Freeze => on_freeze(ledger),
        Action::Unfreeze => on_unfreeze(ledger),
        Action::Close => on_close(ledger),
        Action::Open { name } => on_open(name, ledger),
        Action::Rename(name) => on_rename(name, ledger),
        Action::SetLimit(limit) => on_set_limit(*limit, ledger),
        Action::ClearLimit => on_clear_limit(ledger),
        Action::AddTag(tag) => on_add_tag(tag, ledger),
        Action::RemoveTag(tag) => on_remove_tag(tag, ledger),
        Action::Audit => on_audit(ledger),
        Action::Snapshot { label } => on_snapshot(label, ledger),
        Action::Restore(at) => on_restore(*at, ledger),
        Action::Pause => on_pause(ledger),
        Action::Resume => on_resume(ledger),
        Action::Charge { fee, memo } => on_charge(*fee, memo, ledger),
        Action::Refund(amount) => on_refund(*amount, ledger),
        Action::Ping => on_ping(ledger),
    }
}

#[inline(never)]
fn admin_grant(role: &str, book: &mut Book) -> u64 {
    book.mark(role).checked_mul(41).expect("admin_grant")
}

#[inline(never)]
fn admin_revoke(role: &str, book: &mut Book) -> u64 {
    book.mark(role).checked_mul(43).expect("admin_revoke")
}

#[inline(never)]
fn admin_freeze(book: &mut Book) -> u64 {
    book.post(101, 0xf1f1).checked_add(47).expect("admin_freeze")
}

#[inline(never)]
fn admin_audit(depth: u32, book: &mut Book) -> u64 {
    book.post(102, u64::from(depth)).checked_mul(53).expect("admin_audit")
}

#[inline(never)]
fn admin_rotate(book: &mut Book) -> u64 {
    book.post(103, 0xa0a0).checked_add(59).expect("admin_rotate")
}

#[inline(never)]
fn admin_shutdown(book: &mut Book) -> u64 {
    book.post(104, 0x5d5d).checked_add(61).expect("admin_shutdown")
}

#[inline(never)]
fn admin_dispatch(admin: &Admin, book: &mut Book) -> u64 {
    match admin {
        Admin::Grant { role } => admin_grant(role, book),
        Admin::Revoke(role) => admin_revoke(role, book),
        Admin::Freeze => admin_freeze(book),
        Admin::Audit { depth } => admin_audit(*depth, book),
        Admin::Rotate => admin_rotate(book),
        Admin::Shutdown => admin_shutdown(book),
    }
}

fn main() {
    let mut book = Book { entries: Vec::new(), marks: 0 };
    let mut tally = Tally { totals: [0; 8], count: 0, last: 0 };
    let mut out = std::io::stdout().lock();
    let mut total = 0_u64;
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        if let Ok(action) = serde_json::from_str::<Action>(&line) {
            total = total.wrapping_add(dispatch(black_box(&action), black_box(&mut book)));
            total = total.wrapping_add(dispatch(black_box(&action), black_box(&mut tally)));
            let _ = writeln!(out, "{}", serde_json::to_string(&action).unwrap_or_default());
        } else if let Ok(admin) = serde_json::from_str::<Admin>(&line) {
            total = total.wrapping_add(admin_dispatch(black_box(&admin), black_box(&mut book)));
            let _ = writeln!(out, "{}", serde_json::to_string(&admin).unwrap_or_default());
        }
    }
    let _ = writeln!(out, "{total} {} {} {}", book.entries.len(), tally.count, tally.last);
}
