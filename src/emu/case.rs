/*
 * XRef — Inputs of one `run` case: registers, memory and stubs
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Parsing of `--arg REG=VALUE`, `--mem ADDR=HEX` and `--stub ADDR=RET`.

use crate::cli::parse_number;

const GPR64: [&str; 16] =
    ["rax", "rcx", "rdx", "rbx", "rsp", "rbp", "rsi", "rdi", "r8", "r9", "r10", "r11", "r12", "r13", "r14", "r15"];
const GPR32: [&str; 16] = [
    "eax", "ecx", "edx", "ebx", "esp", "ebp", "esi", "edi", "r8d", "r9d", "r10d", "r11d", "r12d", "r13d", "r14d",
    "r15d",
];
const GPR16: [&str; 16] =
    ["ax", "cx", "dx", "bx", "sp", "bp", "si", "di", "r8w", "r9w", "r10w", "r11w", "r12w", "r13w", "r14w", "r15w"];
const GPR8: [&str; 16] =
    ["al", "cl", "dl", "bl", "spl", "bpl", "sil", "dil", "r8b", "r9b", "r10b", "r11b", "r12b", "r13b", "r14b", "r15b"];

/// What a stubbed call returns: `rax`, or `xmm0` (the bits of a float).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StubRet {
    Int(u64),
    Xmm(u128),
}

/// A stubbed call target: an address (PLT stub, GOT slot or function) or an import name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StubKey {
    Addr(u64),
    Name(String),
}

#[derive(Clone, Debug, Default)]
pub struct Case {
    /// `(register index, value)` of general registers.
    pub gprs: Vec<(usize, u64)>,
    /// `(register index, bits)` of xmm registers.
    pub xmms: Vec<(usize, u128)>,
    pub mem: Vec<(u64, Vec<u8>)>,
    pub stubs: Vec<(StubKey, StubRet)>,
}

/// The register index and width of a general register name.
fn gpr(name: &str) -> Option<(usize, u32)> {
    [(GPR64, 64), (GPR32, 32), (GPR16, 16), (GPR8, 8)]
        .iter()
        .find_map(|(names, bits)| names.iter().position(|known| *known == name).map(|index| (index, *bits)))
}

/// A decimal (optionally negative) or `0x` hexadecimal integer that fits `bits`, zero-extended.
pub fn parse_int(text: &str, bits: u32) -> Result<u64, String> {
    let limit = super::alu::mask(bits);
    let value = if let Some(magnitude) = text.strip_prefix('-') {
        let magnitude = parse_number(magnitude)?;
        if bits < 64 && magnitude > (limit >> 1) + 1 || bits == 64 && magnitude > 1 << 63 {
            return Err(format!("{text} does not fit {bits} bits"));
        }
        magnitude.wrapping_neg() & limit
    } else {
        parse_number(text)?
    };
    if value > limit {
        return Err(format!("{text} does not fit {bits} bits"));
    }
    Ok(value)
}

/// An xmm value: a decimal `f64`, `f32:VALUE` or `bits:INTEGER` (raw low bits).
pub fn parse_xmm(text: &str) -> Result<u128, String> {
    if let Some(raw) = text.strip_prefix("bits:") {
        let parsed = raw.strip_prefix("0x").map_or_else(|| raw.parse::<u128>(), |hex| u128::from_str_radix(hex, 16));
        return parsed.map_err(|error| format!("{text}: {error}"));
    }
    if let Some(value) = text.strip_prefix("f32:") {
        let value: f32 = value.parse().map_err(|error| format!("{text}: {error}"))?;
        return Ok(u128::from(value.to_bits()));
    }
    let value: f64 = text.parse().map_err(|error| format!("{text}: {error}"))?;
    Ok(u128::from(value.to_bits()))
}

fn split(text: &str, what: &str) -> Result<(String, String), String> {
    let (key, value) = text.split_once('=').ok_or_else(|| format!("{what} {text:?} is not KEY=VALUE"))?;
    Ok((key.trim().to_ascii_lowercase(), value.trim().to_owned()))
}

fn parse_hex_bytes(text: &str) -> Result<Vec<u8>, String> {
    let digits: Vec<u8> = text.bytes().filter(|byte| !byte.is_ascii_whitespace()).collect();
    if let Some(&bad) = digits.iter().find(|byte| !byte.is_ascii_hexdigit()) {
        return Err(format!("{text:?}: {:?} is not a hex digit", char::from(bad)));
    }
    if !digits.len().is_multiple_of(2) {
        return Err(format!("{text:?} has an odd number of hex digits"));
    }
    digits
        .chunks(2)
        .map(|pair| {
            let pair = std::str::from_utf8(pair).map_err(|error| error.to_string())?;
            u8::from_str_radix(pair, 16).map_err(|error| format!("{text:?}: {error}"))
        })
        .collect()
}

impl Case {
    /// Apply one `--arg REG=VALUE`.
    pub fn arg(&mut self, text: &str) -> Result<(), String> {
        let (name, value) = split(text, "--arg")?;
        if let Some(index) = name.strip_prefix("xmm").and_then(|n| n.parse::<usize>().ok()).filter(|n| *n < 16) {
            self.xmms.push((index, parse_xmm(&value)?));
            return Ok(());
        }
        let (index, bits) = gpr(&name).ok_or_else(|| format!("unknown register {name:?}"))?;
        if index == super::machine::RSP {
            return Err("rsp is the emulated stack pointer and cannot be set".to_owned());
        }
        self.gprs.push((index, parse_int(&value, bits)?));
        Ok(())
    }

    /// Apply one `--mem ADDR=HEX`.
    pub fn mem(&mut self, text: &str) -> Result<(), String> {
        let (addr, bytes) = split(text, "--mem")?;
        let (addr, bytes) = (parse_number(&addr)?, parse_hex_bytes(&bytes)?);
        if super::memory::span(addr, bytes.len(), super::stop::Reason::UnmappedWrite).is_err() {
            return Err(format!("--mem {text:?} runs past the end of the address space"));
        }
        self.mem.push((addr, bytes));
        Ok(())
    }

    /// Apply one `--stub ADDR=RET` (`ADDR` may be an import name; `RET` may be `xmm0:VALUE`).
    pub fn stub(&mut self, text: &str) -> Result<(), String> {
        let (key, value) = text.split_once('=').ok_or_else(|| format!("--stub {text:?} is not ADDR=RET"))?;
        let key = key.trim();
        // An import name keeps its case; only the prefix of an address is lowered.
        let upper_hex = key.strip_prefix("0X").map(|digits| format!("0x{digits}"));
        let key = if key.is_empty() {
            return Err(format!("--stub {text:?} has no address or import name"));
        } else if key.starts_with(|c: char| c.is_ascii_digit()) {
            StubKey::Addr(parse_number(upper_hex.as_deref().unwrap_or(key))?)
        } else {
            StubKey::Name(key.to_owned())
        };
        let value = value.trim();
        let ret = match value.strip_prefix("xmm0:") {
            Some(float) => StubRet::Xmm(parse_xmm(float)?),
            None => StubRet::Int(parse_int(value, 64)?),
        };
        self.stubs.push((key, ret));
        Ok(())
    }

    pub fn parse(args: &[String], mem: &[String], stubs: &[String]) -> Result<Self, String> {
        let mut case = Self::default();
        args.iter().try_for_each(|text| case.arg(text))?;
        mem.iter().try_for_each(|text| case.mem(text))?;
        stubs.iter().try_for_each(|text| case.stub(text))?;
        Ok(case)
    }
}
