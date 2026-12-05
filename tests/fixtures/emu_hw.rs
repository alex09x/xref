// Fixture for tests/emu_run_hw_e2e.rs: single instructions whose result the processor defines,
// run natively by `main` and under `xref run`.

use std::arch::asm;
use std::hint::black_box;

/// `shl eax, cl` on a full 64-bit `x`; a count of 32 masks to zero.
#[no_mangle]
pub extern "C" fn hw_shl32(x: u64, count: u64) -> u64 {
    let out: u64;
    unsafe { asm!("shl eax, cl", inout("rax") x => out, in("rcx") count, options(nomem, nostack)) };
    out
}

/// `shld ax, dx, cl` (or `shrd`): the 16-bit result in bits 0..16 and CF in bit 16.
macro_rules! double_shift16 {
    ($name:ident, $op:literal) => {
        #[no_mangle]
        pub extern "C" fn $name(dst: u64, src: u64, count: u64) -> u64 {
            let out: u64;
            unsafe {
                asm!(
                    concat!($op, " ax, dx, cl"),
                    "setc r8b",
                    "movzx r8d, r8b",
                    "shl r8d, 16",
                    "movzx eax, ax",
                    "or eax, r8d",
                    inout("rax") dst => out,
                    in("rdx") src,
                    in("rcx") count,
                    out("r8") _,
                    options(nomem, nostack)
                )
            };
            out
        }
    };
}

double_shift16!(hw_shld16, "shld");
double_shift16!(hw_shrd16, "shrd");

/// `cmpsd xmm0, xmm1, IMM` with the predicate's high bits set, as raw bytes.
macro_rules! compare {
    ($name:ident, $imm:literal) => {
        #[no_mangle]
        pub extern "C" fn $name(a: f64, b: f64) -> u64 {
            let out: f64;
            unsafe {
                asm!(
                    concat!(".byte 0xf2, 0x0f, 0xc2, 0xc1, ", $imm),
                    inout("xmm0") a => out,
                    in("xmm1") b,
                    options(nomem, nostack)
                )
            };
            out.to_bits()
        }
    };
}

compare!(hw_cmpsd8, "8");
compare!(hw_cmpsd13, "13");

/// `cmpxchg ecx, edx` with `acc` in `rax`: the destination register or the accumulator afterwards.
macro_rules! cmpxchg32 {
    ($name:ident, $result:literal) => {
        #[no_mangle]
        pub extern "C" fn $name(acc: u64, dst: u64, src: u64) -> u64 {
            let out: u64;
            unsafe {
                asm!(
                    "cmpxchg ecx, edx",
                    concat!("mov r8, ", $result),
                    inout("rax") acc => _,
                    inout("rcx") dst => _,
                    in("rdx") src,
                    out("r8") out,
                    options(nomem, nostack)
                )
            };
            out
        }
    };
}

cmpxchg32!(hw_cmpxchg32_dst, "rcx");
cmpxchg32!(hw_cmpxchg32_acc, "rax");

/// `xadd [rax], rax` (or its 32-bit form) on a stack slot holding `value`, the source register
/// being the slot's own address. With `sum` what the slot gained over that address and `old`
/// what the register took, the result is `3 * sum + old`: `4 * value` whatever the address is.
macro_rules! xadd_mem {
    ($name:ident, $instruction:literal, $bits:literal) => {
        #[no_mangle]
        pub extern "C" fn $name(value: u64) -> u64 {
            let mut slot = value;
            let address = std::ptr::addr_of_mut!(slot) as u64;
            let old: u64;
            unsafe { asm!($instruction, inout("rax") address => old, options(nostack)) };
            let mask = u64::MAX >> (64 - $bits);
            let stored = unsafe { std::ptr::read_volatile(std::ptr::addr_of!(slot)) };
            let sum = (stored & mask).wrapping_sub(address & mask) & mask;
            // The bytes of the slot the instruction does not write stay as they were.
            let kept = (stored & !mask) ^ (value & !mask);
            sum.wrapping_mul(3).wrapping_add(old).wrapping_add(kept)
        }
    };
}

xadd_mem!(hw_xadd_mem64, "xadd qword ptr [rax], rax", 64);
xadd_mem!(hw_xadd_mem32, "xadd dword ptr [rax], eax", 32);

fn number(text: &str) -> u64 {
    match text.strip_prefix("0x") {
        Some(hex) => u64::from_str_radix(hex, 16).unwrap(),
        None => text.parse().unwrap(),
    }
}

/// `emu_hw FUNCTION ARGS...` prints the result in hexadecimal; float arguments are their bits.
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let n: Vec<u64> = args[1..].iter().map(|arg| number(arg)).collect();
    let result = match args[0].as_str() {
        "hw_shl32" => black_box(hw_shl32 as extern "C" fn(u64, u64) -> u64)(n[0], n[1]),
        "hw_shld16" => black_box(hw_shld16 as extern "C" fn(u64, u64, u64) -> u64)(n[0], n[1], n[2]),
        "hw_shrd16" => black_box(hw_shrd16 as extern "C" fn(u64, u64, u64) -> u64)(n[0], n[1], n[2]),
        "hw_cmpsd8" => black_box(hw_cmpsd8 as extern "C" fn(f64, f64) -> u64)(f64::from_bits(n[0]), f64::from_bits(n[1])),
        "hw_cmpsd13" => {
            black_box(hw_cmpsd13 as extern "C" fn(f64, f64) -> u64)(f64::from_bits(n[0]), f64::from_bits(n[1]))
        }
        "hw_cmpxchg32_dst" => black_box(hw_cmpxchg32_dst as extern "C" fn(u64, u64, u64) -> u64)(n[0], n[1], n[2]),
        "hw_cmpxchg32_acc" => black_box(hw_cmpxchg32_acc as extern "C" fn(u64, u64, u64) -> u64)(n[0], n[1], n[2]),
        "hw_xadd_mem64" => black_box(hw_xadd_mem64 as extern "C" fn(u64) -> u64)(n[0]),
        "hw_xadd_mem32" => black_box(hw_xadd_mem32 as extern "C" fn(u64) -> u64)(n[0]),
        other => panic!("unknown function {other}"),
    };
    println!("{result:#x}");
}
