/* xref - functions that mix the widths and the signs of integers: scripts/roundtrip.py --source 150 7
   Copyright (c) 2026 Alexander Panasenko
   Contact: alex@prod.codes
   Author: https://prod.codes/about/
   Project: https://github.com/alex09x/xref
   SPDX-License-Identifier: MIT OR Apache-2.0 */
typedef unsigned char u8; typedef unsigned short u16; typedef unsigned u32; typedef unsigned long u64;
typedef signed char i8; typedef short i16; typedef int i32; typedef long i64;
__attribute__((noinline)) u64 mix(u64 a, u64 b) { return a * 3 + (b ^ a >> 7); }
__attribute__((noinline)) u32 low(u32 a, i32 b) { return a / 3 - b; }
__attribute__((noinline)) i64 sign(i64 a) { return a < 0 ? -a : a >> 1; }
u64 f0(u64 a, u64 b) {
  u32 v0 = (u32)sign(a);
  u8 v1 = (u8)((u8)a + (u8)a);
  { u8 n = (u8)((b & 7) + 1); do { v0 = v0 * 3 + (i32)a + n; } while (--n); }
  u8 v3 = (u8)((u8)v0 | (u8)9u);
  return (u16)((u16)v3 / 16);
}
u64 f1(u64 a, u64 b) {
  u64 v0 = (u64)((u64)b > (u64)a);
  u64 v1 = (u64)((u64)b >> 20);
  return (u16)((u16)7u & (u16)v1);
}
u64 f2(u64 a, u64 b) {
  i16 v0 = (i16)((i16)3 << 5);
  i64 v1 = (i64)sign(v0);
  return (i64)((i64)b & (i64)v1);
}
u64 f3(u64 a, u64 b) {
  i64 v0 = (i64)((i64)b & (i64)b);
  i32 v1 = (i32)((i32)58 != (i32)b);
  return (u64)(v0 + v1);
}
u64 f4(u64 a, u64 b) {
  u16 v0 = (u16)((u16)a * (u16)a);
  i32 v1 = (i32)((i32)v0 | (i32)v0);
  u8 v2 = (u8)(((i32)a > (i32)a) ? (u8)v1 : (u8)b);
  return (i64)((i64)v0 | (i64)v0);
}
u64 f5(u64 a, u64 b) {
  u8 v0 = (u8)((u8)b | (u8)a);
  u16 v1 = (u16)((u16)a << 2);
  if ((i16)v0 << 12) v0 += a; else v0 ^= v0;
  if (((i16)b >= (i16)48) ? (u16)b : (u16)v1) v1 += v0; else v1 ^= a;
  return (u64)(v0 + v1);
}
u64 f6(u64 a, u64 b) {
  i8 v0 = (i8)((i8)1 * (i8)a);
  u64 v1 = (u64)((u64)2147483648ul << 16);
  i16 v2 = (i16)sign(a);
  u64 v3 = (u64)((u64)v1 >= (u64)a);
  u32 v4 = (u32)((u32)4294967295u - (u32)v2);
  return (u64)(v0 + v1 + v2 + v3 + v4);
}
u64 f7(u64 a, u64 b) {
  u32 v0 = (u32)((u32)4294967295u + (u32)a);
  i32 v1 = (i32)((i32)a > (i32)v0);
  i16 v2 = (i16)((i16)128 & (i16)v1);
  u32 v3 = (u32)((u32)b | (u32)b);
  return (u32)((u32)v1 >> 22);
}
u64 f8(u64 a, u64 b) {
  i64 v0 = (i64)sign(a);
  u64 v1 = (u64)((u64)a >> 11);
  if ((u64)v0 << 27) v1 += v1; else v1 ^= b;
  i32 v3 = (i32)((i32)a - (i32)a);
  { u32 n = (u32)((v1 & 7) + 1); do { v1 = v1 * 3 + (i8)b + n; } while (--n); }
  u64 v5 = (u64)low(b, b);
  return (u64)(v0 + v1 + v3 + v5);
}
u64 f9(u64 a, u64 b) {
  i32 v0 = (i32)((i32)a * (i32)b);
  u8 v1 = (u8)((u8)5u - (u8)5u);
  u16 v2 = (u16)mix(v0, b);
  { u64 n = (u64)((v2 & 7) + 1); do { v1 = v1 * 3 + (u32)v2 + n; } while (--n); }
  i64 v4 = (i64)mix(b, v1);
  u16 v5 = (u16)mix(v0, a);
  return (u64)((u64)v4 == (u64)v4);
}
u64 f10(u64 a, u64 b) {
  u32 v0 = (u32)(((u8)b == (u8)a) ? (u32)58u : (u32)a);
  i8 v1 = (i8)low(a, a);
  if ((u8)v1 << 6) v0 += v1; else v0 ^= v1;
  { u32 n = (u32)((b & 7) + 1); do { v0 = v0 * 3 + (i16)b + n; } while (--n); }
  { u32 n = (u32)((v1 & 7) + 1); do { v0 = v0 * 3 + (u16)v0 + n; } while (--n); }
  u32 v5 = (u32)((u32)v0 | (u32)v0);
  return (u8)((u8)v1 * (u8)255u);
}
u64 f11(u64 a, u64 b) {
  u64 v0 = (u64)((u64)b & (u64)b);
  u64 v1 = (u64)((u64)7ul & (u64)b);
  u8 v2 = (u8)((u8)7u ^ (u8)1);
  if ((i32)b + (i32)32767) v1 += v1; else v1 ^= v2;
  return (u64)(v0 + v1 + v2);
}
u64 f12(u64 a, u64 b) {
  u8 v0 = (u8)(((u16)a == (u16)200u) ? (u8)a : (u8)255u);
  u8 v1 = (u8)((u8)a % 3);
  u16 v2 = (u16)sign(v1);
  { u32 n = (u32)((v1 & 7) + 1); do { v0 = v0 * 3 + (i64)v1 + n; } while (--n); }
  u16 v4 = (u16)((u16)b < (u16)v0);
  if ((i8)v0 ^ (i8)b) v1 += v4; else v1 ^= v1;
  return (u64)(v0 + v1 + v2 + v4);
}
u64 f13(u64 a, u64 b) {
  i64 v0 = (i64)(((u16)1u == (u16)b) ? (i64)b : (i64)200ul);
  u64 v1 = (u64)((u64)v0 | (u64)b);
  if (((i64)1000ul > (i64)a) ? (u32)b : (u32)256u) v1 += v1; else v1 ^= v0;
  u32 v3 = (u32)((u32)v0 * (u32)5u);
  return (u64)(v0 + v1 + v3);
}
u64 f14(u64 a, u64 b) {
  i8 v0 = (i8)(((i32)2 == (i32)b) ? (i8)b : (i8)a);
  u64 v1 = (u64)((u64)255ul + (u64)4294967295ul);
  { u8 n = (u8)((v1 & 7) + 1); do { v0 = v0 * 3 + (u16)a + n; } while (--n); }
  if ((i64)65535ul << 6) v1 += v1; else v1 ^= v1;
  return (i16)((i16)v1 * (i16)b);
}
u64 f15(u64 a, u64 b) {
  i64 v0 = (i64)((i64)a | (i64)1000ul);
  u64 v1 = (u64)((u64)v0 <= (u64)a);
  i16 v2 = (i16)((i16)10 + (i16)v1);
  i32 v3 = (i32)((i32)a & (i32)v0);
  return (u64)(v0 + v1 + v2 + v3);
}
u64 f16(u64 a, u64 b) {
  u64 v0 = (u64)((u64)b * (u64)1ul);
  u32 v1 = (u32)(((i64)b > (i64)48ul) ? (u32)v0 : (u32)48u);
  u32 v2 = (u32)((u32)4294967295u & (u32)a);
  if ((u8)b % 16) v0 += v1; else v0 ^= a;
  u16 v4 = (u16)((u16)b << 1);
  { u8 n = (u8)((v2 & 7) + 1); do { v2 = v2 * 3 + (u64)v1 + n; } while (--n); }
  return (u64)((u64)v4 * (u64)v1);
}
u64 f17(u64 a, u64 b) {
  i32 v0 = (i32)((i32)b + (i32)b);
  i16 v1 = (i16)((i16)v0 < (i16)a);
  if ((i8)100 + (i8)104) v1 += b; else v1 ^= b;
  i64 v3 = (i64)(((u8)b > (u8)a) ? (i64)v1 : (i64)v1);
  if ((i16)v3 ^ (i16)v0) v0 += v1; else v0 ^= v0;
  return (i16)((i16)v0 * (i16)v0);
}
u64 f18(u64 a, u64 b) {
  u64 v0 = (u64)((u64)3ul + (u64)a);
  i16 v1 = (i16)((i16)b + (i16)a);
  i32 v2 = (i32)mix(a, v0);
  if ((u64)v2 + (u64)v0) v1 += v0; else v1 ^= v0;
  if (((u16)v1 > (u16)255u) ? (u8)b : (u8)7u) v2 += v1; else v2 ^= b;
  { u32 n = (u32)((v0 & 7) + 1); do { v2 = v2 * 3 + (u64)v0 + n; } while (--n); }
  return (i64)((i64)v0 >= (i64)48ul);
}
u64 f19(u64 a, u64 b) {
  u16 v0 = (u16)((u16)b << 2);
  i8 v1 = (i8)((i8)1 - (i8)b);
  if ((i64)v0 == (i64)v0) v0 += v0; else v0 ^= b;
  i64 v3 = (i64)((i64)2147483647ul - (i64)v1);
  { u8 n = (u8)((a & 7) + 1); do { v0 = v0 * 3 + (u16)v1 + n; } while (--n); }
  return (u16)(((i16)v1 >= (i16)v0) ? (u16)v1 : (u16)v3);
}
u64 f20(u64 a, u64 b) {
  u16 v0 = (u16)((u16)a + (u16)b);
  u64 v1 = (u64)((u64)2ul | (u64)a);
  { u32 n = (u32)((b & 7) + 1); do { v1 = v1 * 3 + (i8)a + n; } while (--n); }
  return (u64)(v0 + v1);
}
u64 f21(u64 a, u64 b) {
  i64 v0 = (i64)low(a, a);
  u32 v1 = (u32)(((u8)v0 == (u8)a) ? (u32)b : (u32)128u);
  u64 v2 = (u64)(((i32)a > (i32)v0) ? (u64)b : (u64)b);
  u32 v3 = (u32)((u32)3u % 16);
  u32 v4 = (u32)((u32)5u >> 16);
  u64 v5 = (u64)((u64)127ul + (u64)v3);
  return (i32)((i32)v3 / 16);
}
u64 f22(u64 a, u64 b) {
  u64 v0 = (u64)((u64)a & (u64)a);
  u64 v1 = (u64)((u64)2ul ^ (u64)5ul);
  i32 v2 = (i32)((i32)v1 % 16);
  u64 v3 = (u64)((u64)a + (u64)v1);
  i64 v4 = (i64)((i64)b >= (i64)a);
  return (u32)((u32)32767u | (u32)v2);
}
u64 f23(u64 a, u64 b) {
  u16 v0 = (u16)((u16)b != (u16)7u);
  u8 v1 = (u8)((u8)10u <= (u8)232u);
  { u8 n = (u8)((v0 & 7) + 1); do { v0 = v0 * 3 + (u64)a + n; } while (--n); }
  return (i8)(((u32)v0 >= (u32)v1) ? (i8)v0 : (i8)v0);
}
u64 f24(u64 a, u64 b) {
  u8 v0 = (u8)((u8)b % 5);
  i8 v1 = (i8)((i8)b / 7);
  if (((i16)256 >= (i16)a) ? (i32)v0 : (i32)v0) v1 += v0; else v1 ^= v0;
  if ((u8)v0 << 2) v1 += v1; else v1 ^= b;
  return (u8)((u8)b | (u8)b);
}
u64 f25(u64 a, u64 b) {
  i8 v0 = (i8)((i8)a / 5);
  u32 v1 = (u32)mix(v0, b);
  { u8 n = (u8)((v1 & 7) + 1); do { v0 = v0 * 3 + (i16)v1 + n; } while (--n); }
  u64 v3 = (u64)mix(a, v1);
  u32 v4 = (u32)mix(a, v3);
  return (u64)((u64)v4 ^ (u64)v4);
}
u64 f26(u64 a, u64 b) {
  i8 v0 = (i8)(((u8)b > (u8)b) ? (i8)b : (i8)a);
  i8 v1 = (i8)low(v0, v0);
  if ((i8)58 % 5) v1 += a; else v1 ^= a;
  return (u32)((u32)b ^ (u32)10u);
}
u64 f27(u64 a, u64 b) {
  i16 v0 = (i16)((i16)32767 >= (i16)a);
  u8 v1 = (u8)((u8)a >> 5);
  u16 v2 = (u16)((u16)b * (u16)1u);
  u8 v3 = (u8)((u8)a / 16);
  i16 v4 = (i16)((i16)v3 >> 2);
  return (u64)((u64)v4 + (u64)4294967295ul);
}
u64 f28(u64 a, u64 b) {
  i64 v0 = (i64)sign(a);
  i16 v1 = (i16)((i16)2 ^ (i16)127);
  { u64 n = (u64)((a & 7) + 1); do { v0 = v0 * 3 + (u8)v1 + n; } while (--n); }
  i16 v3 = (i16)sign(b);
  return (i8)((i8)v0 + (i8)v0);
}
u64 f29(u64 a, u64 b) {
  u32 v0 = (u32)(((i8)48 > (i8)a) ? (u32)a : (u32)a);
  i16 v1 = (i16)((i16)3 & (i16)1);
  i16 v2 = (i16)(((u64)7ul < (u64)v0) ? (i16)v1 : (i16)v1);
  i16 v3 = (i16)((i16)b > (i16)b);
  u64 v4 = (u64)((u64)v3 <= (u64)127ul);
  return (i16)((i16)v4 + (i16)v4);
}
u64 f30(u64 a, u64 b) {
  u64 v0 = (u64)((u64)b > (u64)a);
  i8 v1 = (i8)((i8)b ^ (i8)v0);
  return (i8)((i8)v0 + (i8)v0);
}
u64 f31(u64 a, u64 b) {
  i32 v0 = (i32)((i32)2147483647 / 5);
  u16 v1 = (u16)((u16)b / 10);
  u32 v2 = (u32)((u32)v1 << 29);
  if (((u64)b == (u64)v2) ? (i16)v0 : (i16)b) v1 += v1; else v1 ^= v2;
  if ((u8)v1 - (u8)9u) v2 += v1; else v2 ^= v2;
  if ((u16)v1 + (u16)v1) v2 += v1; else v2 ^= v0;
  return (i8)((i8)v2 - (i8)72);
}
u64 f32(u64 a, u64 b) {
  u64 v0 = (u64)((u64)10ul & (u64)a);
  u32 v1 = (u32)((u32)256u > (u32)4294967295u);
  if ((u32)v0 & (u32)v1) v0 += a; else v0 ^= v0;
  i16 v3 = (i16)((i16)a >> 3);
  i8 v4 = (i8)sign(v0);
  return (u64)(v0 + v1 + v3 + v4);
}
u64 f33(u64 a, u64 b) {
  u8 v0 = (u8)low(b, a);
  u32 v1 = (u32)((u32)10u >> 26);
  return (u64)(v0 + v1);
}
u64 f34(u64 a, u64 b) {
  u16 v0 = (u16)((u16)10u >= (u16)a);
  i64 v1 = (i64)mix(b, b);
  { u64 n = (u64)((v1 & 7) + 1); do { v0 = v0 * 3 + (i64)b + n; } while (--n); }
  u64 v3 = (u64)((u64)v0 >= (u64)v1);
  { u8 n = (u8)((v0 & 7) + 1); do { v1 = v1 * 3 + (u16)b + n; } while (--n); }
  u8 v5 = (u8)sign(v0);
  return (i64)(((i32)v3 < (i32)128) ? (i64)v5 : (i64)v5);
}
u64 f35(u64 a, u64 b) {
  u64 v0 = (u64)((u64)b * (u64)b);
  i32 v1 = (i32)((i32)a != (i32)a);
  i16 v2 = (i16)((i16)3 + (i16)v1);
  u8 v3 = (u8)mix(b, v1);
  if ((u8)v3 << 2) v3 += a; else v3 ^= v3;
  if ((i64)a != (i64)b) v1 += v0; else v1 ^= v2;
  return (u64)(v0 + v1 + v2 + v3);
}
u64 f36(u64 a, u64 b) {
  i32 v0 = (i32)sign(a);
  u8 v1 = (u8)((u8)b & (u8)v0);
  i32 v2 = (i32)((i32)v1 / 3);
  return (i64)((i64)v0 + (i64)v0);
}
u64 f37(u64 a, u64 b) {
  u64 v0 = (u64)((u64)a & (u64)a);
  u8 v1 = (u8)((u8)a % 16);
  return (i64)(((u8)b < (u8)v0) ? (i64)b : (i64)b);
}
u64 f38(u64 a, u64 b) {
  u8 v0 = (u8)((u8)a <= (u8)5u);
  i16 v1 = (i16)((i16)b > (i16)32767);
  i16 v2 = (i16)sign(v0);
  if (((i32)b > (i32)a) ? (u32)v1 : (u32)v0) v1 += v1; else v1 ^= b;
  u8 v4 = (u8)(((i8)127 > (i8)a) ? (u8)7u : (u8)v1);
  return (i32)((i32)48 > (i32)v4);
}
u64 f39(u64 a, u64 b) {
  i64 v0 = (i64)((i64)b >> 18);
  u16 v1 = (u16)((u16)v0 * (u16)32767u);
  i16 v2 = (i16)((i16)b ^ (i16)v0);
  if ((i32)128 + (i32)v1) v0 += a; else v0 ^= b;
  i16 v4 = (i16)((i16)a << 14);
  return (i64)((i64)58ul & (i64)v2);
}
u64 f40(u64 a, u64 b) {
  u32 v0 = (u32)mix(a, b);
  u16 v1 = (u16)low(v0, b);
  { u8 n = (u8)((a & 7) + 1); do { v0 = v0 * 3 + (i32)a + n; } while (--n); }
  i8 v3 = (i8)((i8)127 & (i8)b);
  { u32 n = (u32)((v0 & 7) + 1); do { v0 = v0 * 3 + (u8)v0 + n; } while (--n); }
  { u64 n = (u64)((a & 7) + 1); do { v0 = v0 * 3 + (i64)a + n; } while (--n); }
  return (u32)((u32)v3 * (u32)v1);
}
u64 f41(u64 a, u64 b) {
  i64 v0 = (i64)((i64)a & (i64)a);
  u8 v1 = (u8)((u8)a < (u8)128u);
  return (u64)(v0 + v1);
}
u64 f42(u64 a, u64 b) {
  i32 v0 = (i32)((i32)a >> 4);
  i16 v1 = (i16)((i16)v0 - (i16)a);
  return (i8)((i8)v1 * (i8)b);
}
u64 f43(u64 a, u64 b) {
  i64 v0 = (i64)((i64)a << 18);
  i64 v1 = (i64)mix(b, b);
  { u64 n = (u64)((b & 7) + 1); do { v0 = v0 * 3 + (i8)v1 + n; } while (--n); }
  { u8 n = (u8)((v0 & 7) + 1); do { v0 = v0 * 3 + (u8)v1 + n; } while (--n); }
  return (u32)((u32)100u <= (u32)b);
}
u64 f44(u64 a, u64 b) {
  u64 v0 = (u64)((u64)a != (u64)a);
  u16 v1 = (u16)((u16)a == (u16)v0);
  u64 v2 = (u64)((u64)v1 ^ (u64)32767ul);
  i16 v3 = (i16)((i16)a >= (i16)1000);
  { u8 n = (u8)((b & 7) + 1); do { v1 = v1 * 3 + (i16)a + n; } while (--n); }
  return (i16)((i16)v2 == (i16)v2);
}
u64 f45(u64 a, u64 b) {
  i16 v0 = (i16)((i16)100 << 12);
  i64 v1 = (i64)sign(a);
  { u32 n = (u32)((v0 & 7) + 1); do { v0 = v0 * 3 + (u16)v0 + n; } while (--n); }
  return (u8)(((u8)255u > (u8)v1) ? (u8)v0 : (u8)v0);
}
u64 f46(u64 a, u64 b) {
  u32 v0 = (u32)((u32)b << 4);
  u16 v1 = (u16)((u16)7u >> 12);
  return (i32)((i32)200 != (i32)v1);
}
u64 f47(u64 a, u64 b) {
  u8 v0 = (u8)((u8)a > (u8)b);
  i32 v1 = (i32)sign(a);
  i16 v2 = (i16)((i16)b / 7);
  i32 v3 = (i32)((i32)v1 & (i32)a);
  { u8 n = (u8)((a & 7) + 1); do { v2 = v2 * 3 + (u8)v2 + n; } while (--n); }
  i8 v5 = (i8)mix(a, v0);
  return (u16)((u16)v5 % 3);
}
u64 f48(u64 a, u64 b) {
  u32 v0 = (u32)(((i8)a == (i8)1) ? (u32)2147483647u : (u32)a);
  i32 v1 = (i32)((i32)v0 >> 16);
  i8 v2 = (i8)((i8)v1 + (i8)9);
  u64 v3 = (u64)((u64)10ul * (u64)a);
  u32 v4 = (u32)((u32)v2 & (u32)128u);
  return (u16)(((i32)v3 >= (i32)v4) ? (u16)v2 : (u16)v3);
}
u64 f49(u64 a, u64 b) {
  u16 v0 = (u16)((u16)a >= (u16)1u);
  i32 v1 = (i32)((i32)2147483647 << 14);
  { u64 n = (u64)((v0 & 7) + 1); do { v1 = v1 * 3 + (i64)v0 + n; } while (--n); }
  i8 v3 = (i8)((i8)a >> 4);
  i64 v4 = (i64)((i64)v1 == (i64)v0);
  { u64 n = (u64)((a & 7) + 1); do { v1 = v1 * 3 + (u64)v1 + n; } while (--n); }
  return (u8)((u8)v4 >> 5);
}
u64 f50(u64 a, u64 b) {
  i32 v0 = (i32)((i32)b / 16);
  i16 v1 = (i16)mix(v0, a);
  u16 v2 = (u16)((u16)7u / 10);
  i64 v3 = (i64)(((u16)v0 == (u16)100u) ? (i64)v2 : (i64)a);
  if ((i8)v2 / 16) v3 += b; else v3 ^= v1;
  u32 v5 = (u32)((u32)v3 ^ (u32)v3);
  return (i32)((i32)v5 + (i32)200);
}
u64 f51(u64 a, u64 b) {
  u8 v0 = (u8)((u8)b << 5);
  u64 v1 = (u64)((u64)5ul + (u64)a);
  return (u64)(v0 + v1);
}
u64 f52(u64 a, u64 b) {
  i32 v0 = (i32)mix(b, a);
  u64 v1 = (u64)((u64)v0 + (u64)b);
  i32 v2 = (i32)((i32)2 & (i32)b);
  u64 v3 = (u64)((u64)a >> 10);
  if (((i32)v2 >= (i32)v1) ? (i32)v3 : (i32)1000) v3 += a; else v3 ^= b;
  u16 v5 = (u16)((u16)100u & (u16)a);
  return (i16)((i16)v2 + (i16)v3);
}
u64 f53(u64 a, u64 b) {
  u64 v0 = (u64)((u64)b ^ (u64)a);
  u64 v1 = (u64)low(v0, a);
  i64 v2 = (i64)((i64)b ^ (i64)b);
  { u64 n = (u64)((v2 & 7) + 1); do { v0 = v0 * 3 + (u32)v0 + n; } while (--n); }
  i64 v4 = (i64)((i64)b - (i64)5ul);
  u16 v5 = (u16)((u16)v4 != (u16)v0);
  return (u8)((u8)v2 * (u8)v2);
}
u64 f54(u64 a, u64 b) {
  i16 v0 = (i16)((i16)a - (i16)b);
  i8 v1 = (i8)((i8)v0 << 3);
  return (u32)((u32)v0 % 3);
}
u64 f55(u64 a, u64 b) {
  u64 v0 = (u64)(((u16)a < (u16)a) ? (u64)b : (u64)b);
  u32 v1 = (u32)low(v0, v0);
  u32 v2 = (u32)((u32)v1 >> 30);
  u8 v3 = (u8)((u8)255u / 5);
  u16 v4 = (u16)((u16)a >= (u16)v1);
  return (u64)((u64)255ul & (u64)32767ul);
}
u64 f56(u64 a, u64 b) {
  u8 v0 = (u8)((u8)7u % 5);
  u8 v1 = (u8)((u8)a << 5);
  i8 v2 = (i8)low(v0, v1);
  u16 v3 = (u16)((u16)v1 - (u16)a);
  i64 v4 = (i64)((i64)v3 / 16);
  return (u64)((u64)v2 != (u64)v4);
}
u64 f57(u64 a, u64 b) {
  i32 v0 = (i32)low(a, b);
  i64 v1 = (i64)low(b, a);
  if ((u16)v0 * (u16)a) v0 += a; else v0 ^= a;
  { u8 n = (u8)((a & 7) + 1); do { v0 = v0 * 3 + (i16)v0 + n; } while (--n); }
  { u32 n = (u32)((v0 & 7) + 1); do { v1 = v1 * 3 + (i16)a + n; } while (--n); }
  return (u64)(v0 + v1);
}
u64 f58(u64 a, u64 b) {
  u32 v0 = (u32)low(a, b);
  i16 v1 = (i16)((i16)9 < (i16)100);
  return (i16)((i16)b % 5);
}
u64 f59(u64 a, u64 b) {
  i16 v0 = (i16)((i16)b + (i16)1000);
  i32 v1 = (i32)((i32)a - (i32)a);
  u32 v2 = (u32)((u32)v1 & (u32)v0);
  u8 v3 = (u8)((u8)b > (u8)a);
  i32 v4 = (i32)mix(v3, b);
  u32 v5 = (u32)sign(v3);
  return (u64)((u64)v4 << 13);
}
u64 f60(u64 a, u64 b) {
  u16 v0 = (u16)sign(b);
  i32 v1 = (i32)((i32)b / 5);
  if ((u64)v1 * (u64)v1) v0 += v1; else v0 ^= v0;
  u16 v3 = (u16)((u16)b * (u16)b);
  if ((i8)a ^ (i8)v3) v1 += v3; else v1 ^= a;
  if ((i32)a != (i32)32767) v0 += a; else v0 ^= v1;
  return (i32)(((u16)v3 < (u16)v0) ? (i32)v1 : (i32)v0);
}
u64 f61(u64 a, u64 b) {
  u64 v0 = (u64)((u64)3ul | (u64)10ul);
  u16 v1 = (u16)((u16)b ^ (u16)b);
  u16 v2 = (u16)((u16)v1 << 14);
  i16 v3 = (i16)((i16)b > (i16)v1);
  { u32 n = (u32)((a & 7) + 1); do { v0 = v0 * 3 + (i64)a + n; } while (--n); }
  i8 v5 = (i8)((i8)v1 - (i8)v0);
  return (u64)(v0 + v1 + v2 + v3 + v5);
}
u64 f62(u64 a, u64 b) {
  u8 v0 = (u8)((u8)2u << 2);
  i32 v1 = (i32)((i32)a / 7);
  return (i16)((i16)v1 + (i16)v0);
}
u64 f63(u64 a, u64 b) {
  i16 v0 = (i16)((i16)b * (i16)a);
  i64 v1 = (i64)((i64)a % 10);
  i8 v2 = (i8)((i8)b ^ (i8)a);
  if ((u64)48ul - (u64)v0) v2 += v0; else v2 ^= v0;
  u64 v4 = (u64)((u64)v0 ^ (u64)v1);
  return (u64)(v0 + v1 + v2 + v4);
}
u64 f64(u64 a, u64 b) {
  i16 v0 = (i16)(((i64)b >= (i64)a) ? (i16)b : (i16)b);
  i8 v1 = (i8)(((u16)b == (u16)128u) ? (i8)a : (i8)127);
  { u64 n = (u64)((b & 7) + 1); do { v0 = v0 * 3 + (i8)a + n; } while (--n); }
  return (i8)((i8)v0 - (i8)100);
}
u64 f65(u64 a, u64 b) {
  u16 v0 = (u16)(((u16)65535u == (u16)a) ? (u16)a : (u16)a);
  i16 v1 = (i16)((i16)v0 & (i16)v0);
  i16 v2 = (i16)((i16)v0 >= (i16)200);
  { u64 n = (u64)((v1 & 7) + 1); do { v0 = v0 * 3 + (i16)a + n; } while (--n); }
  i16 v4 = (i16)mix(b, v2);
  u16 v5 = (u16)((u16)v2 - (u16)v2);
  return (i16)((i16)1000 << 13);
}
u64 f66(u64 a, u64 b) {
  i64 v0 = (i64)((i64)b << 18);
  i64 v1 = (i64)(((u64)a < (u64)a) ? (i64)v0 : (i64)v0);
  u64 v2 = (u64)(((u32)9u < (u32)b) ? (u64)b : (u64)v1);
  if ((u64)a << 22) v1 += a; else v1 ^= a;
  return (u64)(v0 + v1 + v2);
}
u64 f67(u64 a, u64 b) {
  u8 v0 = (u8)(((u8)b > (u8)b) ? (u8)a : (u8)b);
  i8 v1 = (i8)((i8)a & (i8)58);
  { u32 n = (u32)((b & 7) + 1); do { v1 = v1 * 3 + (i64)b + n; } while (--n); }
  if ((i16)b ^ (i16)v1) v1 += b; else v1 ^= v1;
  return (u64)(v0 + v1);
}
u64 f68(u64 a, u64 b) {
  u8 v0 = (u8)(((u32)b < (u32)256u) ? (u8)b : (u8)a);
  i32 v1 = (i32)((i32)2 / 5);
  u8 v2 = (u8)((u8)a ^ (u8)v0);
  { u32 n = (u32)((b & 7) + 1); do { v1 = v1 * 3 + (i32)a + n; } while (--n); }
  return (u64)(v0 + v1 + v2);
}
u64 f69(u64 a, u64 b) {
  u16 v0 = (u16)(((u64)b >= (u64)b) ? (u16)a : (u16)a);
  u64 v1 = (u64)((u64)a >> 23);
  if ((u8)58u % 10) v1 += v0; else v1 ^= v1;
  return (u64)(v0 + v1);
}
u64 f70(u64 a, u64 b) {
  i32 v0 = (i32)(((i8)b >= (i8)5) ? (i32)a : (i32)a);
  u8 v1 = (u8)((u8)v0 % 10);
  u8 v2 = (u8)((u8)v1 << 7);
  i32 v3 = (i32)sign(v0);
  i16 v4 = (i16)((i16)58 % 10);
  return (i16)((i16)v2 << 15);
}
u64 f71(u64 a, u64 b) {
  i16 v0 = (i16)((i16)a <= (i16)256);
  u32 v1 = (u32)(((i16)b < (i16)v0) ? (u32)2u : (u32)a);
  i16 v2 = (i16)((i16)a >> 7);
  { u8 n = (u8)((v2 & 7) + 1); do { v1 = v1 * 3 + (i64)b + n; } while (--n); }
  u32 v4 = (u32)((u32)v2 >> 17);
  { u32 n = (u32)((v2 & 7) + 1); do { v1 = v1 * 3 + (i8)a + n; } while (--n); }
  return (u32)((u32)58u << 9);
}
u64 f72(u64 a, u64 b) {
  u16 v0 = (u16)((u16)b | (u16)2u);
  i64 v1 = (i64)low(b, b);
  i8 v2 = (i8)((i8)10 >> 1);
  u64 v3 = (u64)low(v1, v1);
  i32 v4 = (i32)((i32)v2 == (i32)v1);
  return (i32)((i32)256 >> 16);
}
u64 f73(u64 a, u64 b) {
  u8 v0 = (u8)((u8)b | (u8)b);
  i64 v1 = (i64)((i64)5ul & (i64)a);
  i64 v2 = (i64)((i64)a % 16);
  return (u64)(v0 + v1 + v2);
}
u64 f74(u64 a, u64 b) {
  u32 v0 = (u32)(((i8)b == (i8)b) ? (u32)b : (u32)b);
  u8 v1 = (u8)((u8)v0 * (u8)a);
  return (u8)((u8)232u / 7);
}
u64 f75(u64 a, u64 b) {
  u64 v0 = (u64)((u64)a / 10);
  i16 v1 = (i16)((i16)a | (i16)b);
  i64 v2 = (i64)((i64)5ul + (i64)a);
  i64 v3 = (i64)((i64)1000ul << 22);
  return (u64)(v0 + v1 + v2 + v3);
}
u64 f76(u64 a, u64 b) {
  u32 v0 = (u32)((u32)a - (u32)2u);
  i32 v1 = (i32)((i32)b / 3);
  u32 v2 = (u32)((u32)v0 ^ (u32)b);
  { u32 n = (u32)((a & 7) + 1); do { v0 = v0 * 3 + (u64)v1 + n; } while (--n); }
  i16 v4 = (i16)((i16)a - (i16)b);
  i32 v5 = (i32)((i32)v4 - (i32)32767);
  return (u16)((u16)1000u + (u16)v4);
}
u64 f77(u64 a, u64 b) {
  u16 v0 = (u16)((u16)48u == (u16)2u);
  u16 v1 = (u16)(((u32)b > (u32)v0) ? (u16)a : (u16)a);
  { u32 n = (u32)((v1 & 7) + 1); do { v1 = v1 * 3 + (u16)b + n; } while (--n); }
  i64 v3 = (i64)sign(a);
  return (u32)((u32)v3 != (u32)v1);
}
u64 f78(u64 a, u64 b) {
  u16 v0 = (u16)((u16)a > (u16)a);
  u16 v1 = (u16)((u16)a << 10);
  u8 v2 = (u8)((u8)b - (u8)255u);
  return (u64)(v0 + v1 + v2);
}
u64 f79(u64 a, u64 b) {
  u16 v0 = (u16)((u16)a < (u16)7u);
  i8 v1 = (i8)((i8)v0 / 3);
  return (u64)((u64)2ul << 3);
}
u64 f80(u64 a, u64 b) {
  i16 v0 = (i16)sign(a);
  i16 v1 = (i16)((i16)b >> 13);
  i32 v2 = (i32)((i32)b - (i32)7);
  u64 v3 = (u64)((u64)1ul & (u64)v2);
  { u32 n = (u32)((v1 & 7) + 1); do { v0 = v0 * 3 + (u8)v0 + n; } while (--n); }
  if ((u16)v3 >= (u16)v3) v1 += v0; else v1 ^= a;
  return (u64)(v0 + v1 + v2 + v3);
}
u64 f81(u64 a, u64 b) {
  u32 v0 = (u32)((u32)100u != (u32)65535u);
  u16 v1 = (u16)((u16)48u <= (u16)b);
  { u64 n = (u64)((v1 & 7) + 1); do { v0 = v0 * 3 + (i32)v0 + n; } while (--n); }
  { u8 n = (u8)((a & 7) + 1); do { v1 = v1 * 3 + (i32)v0 + n; } while (--n); }
  i8 v4 = (i8)mix(v1, v1);
  if ((i32)v1 >> 20) v1 += a; else v1 ^= v0;
  return (i16)((i16)v1 & (i16)v0);
}
u64 f82(u64 a, u64 b) {
  u64 v0 = (u64)mix(b, b);
  i16 v1 = (i16)((i16)1 & (i16)b);
  return (u64)(v0 + v1);
}
u64 f83(u64 a, u64 b) {
  i32 v0 = (i32)mix(a, a);
  i64 v1 = (i64)((i64)v0 != (i64)32767ul);
  i32 v2 = (i32)((i32)v0 & (i32)v0);
  return (i16)((i16)v2 / 10);
}
u64 f84(u64 a, u64 b) {
  i16 v0 = (i16)sign(a);
  i64 v1 = (i64)((i64)b + (i64)1000ul);
  u32 v2 = (u32)((u32)a & (u32)v0);
  u64 v3 = (u64)((u64)4294967295ul + (u64)4294967295ul);
  i32 v4 = (i32)((i32)127 - (i32)1000);
  return (u64)(v0 + v1 + v2 + v3 + v4);
}
u64 f85(u64 a, u64 b) {
  u32 v0 = (u32)((u32)a ^ (u32)a);
  i8 v1 = (i8)((i8)b * (i8)104);
  if ((u64)v1 * (u64)v1) v1 += v0; else v1 ^= a;
  { u8 n = (u8)((a & 7) + 1); do { v1 = v1 * 3 + (u32)v0 + n; } while (--n); }
  return (u32)((u32)v1 >> 25);
}
u64 f86(u64 a, u64 b) {
  i8 v0 = (i8)((i8)127 + (i8)a);
  u8 v1 = (u8)((u8)b * (u8)3u);
  return (u64)(v0 + v1);
}
u64 f87(u64 a, u64 b) {
  u16 v0 = (u16)((u16)a & (u16)b);
  i32 v1 = (i32)((i32)a | (i32)b);
  i8 v2 = (i8)((i8)a | (i8)v1);
  i32 v3 = (i32)((i32)b <= (i32)b);
  { u64 n = (u64)((v3 & 7) + 1); do { v3 = v3 * 3 + (u32)v3 + n; } while (--n); }
  return (u64)(v0 + v1 + v2 + v3);
}
u64 f88(u64 a, u64 b) {
  u16 v0 = (u16)((u16)a >> 2);
  i16 v1 = (i16)((i16)v0 == (i16)b);
  u64 v2 = (u64)((u64)a & (u64)a);
  u8 v3 = (u8)((u8)v0 >> 5);
  return (u64)((u64)v3 == (u64)v1);
}
u64 f89(u64 a, u64 b) {
  u8 v0 = (u8)((u8)58u ^ (u8)a);
  i32 v1 = (i32)((i32)a * (i32)127);
  i8 v2 = (i8)((i8)v1 - (i8)b);
  return (u16)((u16)v2 | (u16)v0);
}
u64 f90(u64 a, u64 b) {
  i8 v0 = (i8)((i8)a != (i8)a);
  u16 v1 = (u16)((u16)v0 != (u16)v0);
  if (((u32)v1 < (u32)256u) ? (i16)a : (i16)127) v1 += a; else v1 ^= b;
  return (u64)(v0 + v1);
}
u64 f91(u64 a, u64 b) {
  i64 v0 = (i64)((i64)a < (i64)b);
  i32 v1 = (i32)((i32)58 | (i32)v0);
  i32 v2 = (i32)((i32)a - (i32)v1);
  u8 v3 = (u8)((u8)a <= (u8)255u);
  { u64 n = (u64)((b & 7) + 1); do { v3 = v3 * 3 + (u64)a + n; } while (--n); }
  return (u64)(v0 + v1 + v2 + v3);
}
u64 f92(u64 a, u64 b) {
  u16 v0 = (u16)(((u16)a > (u16)a) ? (u16)b : (u16)b);
  i64 v1 = (i64)low(v0, b);
  if ((u16)b ^ (u16)a) v0 += b; else v0 ^= a;
  u64 v3 = (u64)mix(v1, b);
  u64 v4 = (u64)sign(v3);
  return (i8)((i8)v1 << 2);
}
u64 f93(u64 a, u64 b) {
  u32 v0 = (u32)((u32)200u << 3);
  u8 v1 = (u8)((u8)v0 << 6);
  if ((u8)b + (u8)v1) v1 += b; else v1 ^= a;
  return (u64)(v0 + v1);
}
u64 f94(u64 a, u64 b) {
  u16 v0 = (u16)((u16)a + (u16)b);
  i8 v1 = (i8)((i8)10 << 1);
  return (u16)((u16)10u % 10);
}
u64 f95(u64 a, u64 b) {
  u64 v0 = (u64)((u64)2ul != (u64)a);
  i32 v1 = (i32)sign(b);
  if ((i8)v1 < (i8)b) v1 += v1; else v1 ^= v0;
  i8 v3 = (i8)sign(a);
  u64 v4 = (u64)((u64)b > (u64)65535ul);
  return (u32)((u32)v4 > (u32)v4);
}
u64 f96(u64 a, u64 b) {
  i64 v0 = (i64)((i64)b / 5);
  u64 v1 = (u64)((u64)v0 + (u64)9ul);
  return (u64)(v0 + v1);
}
u64 f97(u64 a, u64 b) {
  i8 v0 = (i8)((i8)a ^ (i8)a);
  u16 v1 = (u16)((u16)a | (u16)b);
  u16 v2 = (u16)low(v0, v1);
  return (u64)(v0 + v1 + v2);
}
u64 f98(u64 a, u64 b) {
  i8 v0 = (i8)((i8)5 & (i8)a);
  u8 v1 = (u8)((u8)b ^ (u8)v0);
  u8 v2 = (u8)mix(b, v0);
  i8 v3 = (i8)((i8)72 * (i8)v2);
  return (u64)((u64)v1 * (u64)v3);
}
u64 f99(u64 a, u64 b) {
  u32 v0 = (u32)((u32)a - (u32)9u);
  i8 v1 = (i8)((i8)a & (i8)48);
  i64 v2 = (i64)mix(v1, v0);
  return (u64)((u64)v0 >> 18);
}
u64 f100(u64 a, u64 b) {
  u16 v0 = (u16)(((i64)a < (i64)b) ? (u16)255u : (u16)b);
  u8 v1 = (u8)((u8)b < (u8)b);
  u8 v2 = (u8)((u8)a >= (u8)v1);
  u32 v3 = (u32)((u32)v0 + (u32)v1);
  i64 v4 = (i64)((i64)1ul % 3);
  return (u64)(v0 + v1 + v2 + v3 + v4);
}
u64 f101(u64 a, u64 b) {
  u32 v0 = (u32)((u32)2u > (u32)a);
  u64 v1 = (u64)((u64)a > (u64)a);
  u64 v2 = (u64)((u64)a ^ (u64)v0);
  i64 v3 = (i64)((i64)1000ul << 20);
  u64 v4 = (u64)((u64)58ul - (u64)127ul);
  u8 v5 = (u8)((u8)v0 / 5);
  return (u8)((u8)v4 == (u8)v4);
}
u64 f102(u64 a, u64 b) {
  i8 v0 = (i8)(((u32)a >= (u32)a) ? (i8)a : (i8)b);
  i32 v1 = (i32)((i32)v0 * (i32)255);
  u16 v2 = (u16)((u16)v0 + (u16)b);
  return (u32)((u32)4294967295u << 15);
}
u64 f103(u64 a, u64 b) {
  i64 v0 = (i64)((i64)65535ul <= (i64)b);
  i32 v1 = (i32)((i32)b | (i32)a);
  if ((u8)v1 > (u8)b) v1 += v1; else v1 ^= v0;
  return (u64)(v0 + v1);
}
u64 f104(u64 a, u64 b) {
  u64 v0 = (u64)((u64)b ^ (u64)b);
  i64 v1 = (i64)((i64)b + (i64)a);
  return (u64)(v0 + v1);
}
u64 f105(u64 a, u64 b) {
  i64 v0 = (i64)((i64)b >> 6);
  i64 v1 = (i64)((i64)a != (i64)65535ul);
  return (u64)(v0 + v1);
}
u64 f106(u64 a, u64 b) {
  u64 v0 = (u64)((u64)a % 16);
  u8 v1 = (u8)sign(b);
  i8 v2 = (i8)((i8)b < (i8)b);
  { u32 n = (u32)((a & 7) + 1); do { v0 = v0 * 3 + (u8)a + n; } while (--n); }
  { u32 n = (u32)((v0 & 7) + 1); do { v1 = v1 * 3 + (i16)v0 + n; } while (--n); }
  if ((i32)b * (i32)v2) v1 += a; else v1 ^= v0;
  return (u64)(v0 + v1 + v2);
}
u64 f107(u64 a, u64 b) {
  i16 v0 = (i16)((i16)2 << 14);
  i32 v1 = (i32)((i32)1000 + (i32)a);
  if ((u64)a != (u64)v1) v1 += b; else v1 ^= a;
  { u32 n = (u32)((v0 & 7) + 1); do { v1 = v1 * 3 + (i8)v1 + n; } while (--n); }
  return (u8)((u8)v0 <= (u8)v1);
}
u64 f108(u64 a, u64 b) {
  u64 v0 = (u64)((u64)b - (u64)a);
  i64 v1 = (i64)((i64)100ul % 7);
  i8 v2 = (i8)((i8)b - (i8)b);
  i64 v3 = (i64)((i64)v0 != (i64)v2);
  i8 v4 = (i8)mix(v2, v1);
  return (i32)((i32)v2 & (i32)v3);
}
u64 f109(u64 a, u64 b) {
  i16 v0 = (i16)((i16)a < (i16)3);
  i8 v1 = (i8)(((i64)a == (i64)v0) ? (i8)a : (i8)127);
  u16 v2 = (u16)((u16)a % 5);
  if ((u16)b << 7) v2 += v1; else v2 ^= v0;
  i16 v4 = (i16)(((i32)b == (i32)200) ? (i16)v0 : (i16)b);
  return (u64)(v0 + v1 + v2 + v4);
}
u64 f110(u64 a, u64 b) {
  u16 v0 = (u16)((u16)b != (u16)b);
  i16 v1 = (i16)((i16)b + (i16)48);
  i16 v2 = (i16)((i16)127 << 14);
  { u64 n = (u64)((v0 & 7) + 1); do { v1 = v1 * 3 + (i16)v2 + n; } while (--n); }
  i32 v4 = (i32)mix(a, v1);
  return (u64)(v0 + v1 + v2 + v4);
}
u64 f111(u64 a, u64 b) {
  u32 v0 = (u32)((u32)b & (u32)7u);
  u64 v1 = (u64)((u64)a > (u64)7ul);
  return (u64)(v0 + v1);
}
u64 f112(u64 a, u64 b) {
  i64 v0 = (i64)((i64)a >> 12);
  u64 v1 = (u64)mix(a, a);
  i16 v2 = (i16)sign(a);
  if (((i64)v0 == (i64)v0) ? (i64)v2 : (i64)a) v1 += v2; else v1 ^= v2;
  u16 v4 = (u16)(((u64)v0 < (u64)v2) ? (u16)b : (u16)v2);
  i32 v5 = (i32)(((i16)v4 < (i16)v4) ? (i32)v0 : (i32)v1);
  return (u64)(v0 + v1 + v2 + v4 + v5);
}
u64 f113(u64 a, u64 b) {
  i16 v0 = (i16)((i16)a != (i16)1);
  i32 v1 = (i32)((i32)v0 == (i32)5);
  i16 v2 = (i16)sign(a);
  return (u64)(v0 + v1 + v2);
}
u64 f114(u64 a, u64 b) {
  u64 v0 = (u64)((u64)b == (u64)b);
  u64 v1 = (u64)((u64)b ^ (u64)a);
  i8 v2 = (i8)((i8)b | (i8)a);
  if ((i64)v2 < (i64)a) v1 += v1; else v1 ^= a;
  { u32 n = (u32)((b & 7) + 1); do { v1 = v1 * 3 + (i16)v1 + n; } while (--n); }
  { u32 n = (u32)((b & 7) + 1); do { v2 = v2 * 3 + (u64)b + n; } while (--n); }
  return (i32)((i32)v2 - (i32)v0);
}
u64 f115(u64 a, u64 b) {
  i16 v0 = (i16)((i16)32767 & (i16)b);
  i64 v1 = (i64)((i64)a << 12);
  { u8 n = (u8)((v0 & 7) + 1); do { v1 = v1 * 3 + (i32)v0 + n; } while (--n); }
  return (u64)(v0 + v1);
}
u64 f116(u64 a, u64 b) {
  u8 v0 = (u8)((u8)b >> 5);
  i8 v1 = (i8)((i8)v0 <= (i8)v0);
  if ((i32)65535 | (i32)b) v0 += v0; else v0 ^= a;
  { u8 n = (u8)((v1 & 7) + 1); do { v0 = v0 * 3 + (i16)v1 + n; } while (--n); }
  i64 v4 = (i64)((i64)v0 ^ (i64)5ul);
  return (i16)((i16)v1 << 6);
}
u64 f117(u64 a, u64 b) {
  u16 v0 = (u16)((u16)b >> 14);
  i64 v1 = (i64)((i64)a ^ (i64)7ul);
  i8 v2 = (i8)low(a, a);
  u32 v3 = (u32)((u32)255u - (u32)v1);
  i32 v4 = (i32)((i32)b % 3);
  return (u16)((u16)v4 ^ (u16)v2);
}
u64 f118(u64 a, u64 b) {
  u32 v0 = (u32)((u32)10u * (u32)b);
  i16 v1 = (i16)((i16)9 - (i16)a);
  if ((i16)a >> 9) v1 += a; else v1 ^= v1;
  { u8 n = (u8)((a & 7) + 1); do { v1 = v1 * 3 + (i32)b + n; } while (--n); }
  u32 v4 = (u32)((u32)a * (u32)b);
  return (u64)(v0 + v1 + v4);
}
u64 f119(u64 a, u64 b) {
  i16 v0 = (i16)(((i32)a < (i32)127) ? (i16)b : (i16)b);
  i16 v1 = (i16)((i16)a >> 15);
  u8 v2 = (u8)((u8)255u >> 6);
  u8 v3 = (u8)((u8)a | (u8)1);
  i8 v4 = (i8)((i8)v3 * (i8)v3);
  return (i8)((i8)127 | (i8)v4);
}
u64 f120(u64 a, u64 b) {
  i64 v0 = (i64)((i64)a / 5);
  i8 v1 = (i8)((i8)a >> 6);
  { u64 n = (u64)((a & 7) + 1); do { v0 = v0 * 3 + (i64)a + n; } while (--n); }
  { u32 n = (u32)((a & 7) + 1); do { v0 = v0 * 3 + (i64)v1 + n; } while (--n); }
  return (i8)(((u16)v1 == (u16)b) ? (i8)b : (i8)48);
}
u64 f121(u64 a, u64 b) {
  u64 v0 = (u64)((u64)2147483648ul * (u64)3ul);
  i32 v1 = (i32)((i32)b * (i32)v0);
  i32 v2 = (i32)((i32)58 <= (i32)a);
  i16 v3 = (i16)((i16)v1 * (i16)a);
  if ((i64)v1 + (i64)7ul) v1 += v1; else v1 ^= v2;
  return (u64)(v0 + v1 + v2 + v3);
}
u64 f122(u64 a, u64 b) {
  u32 v0 = (u32)mix(b, a);
  i8 v1 = (i8)((i8)1 >= (i8)127);
  u64 v2 = (u64)((u64)b % 7);
  if ((u64)b | (u64)a) v1 += b; else v1 ^= a;
  { u8 n = (u8)((a & 7) + 1); do { v2 = v2 * 3 + (u8)v0 + n; } while (--n); }
  return (i32)((i32)1 | (i32)v2);
}
u64 f123(u64 a, u64 b) {
  u32 v0 = (u32)((u32)5u - (u32)58u);
  i16 v1 = (i16)(((i32)v0 == (i32)b) ? (i16)v0 : (i16)v0);
  { u8 n = (u8)((v0 & 7) + 1); do { v1 = v1 * 3 + (i32)b + n; } while (--n); }
  i16 v3 = (i16)(((u32)b < (u32)a) ? (i16)b : (i16)a);
  i64 v4 = (i64)((i64)v1 - (i64)a);
  { u64 n = (u64)((v0 & 7) + 1); do { v0 = v0 * 3 + (i32)v1 + n; } while (--n); }
  return (u64)(v0 + v1 + v3 + v4);
}
u64 f124(u64 a, u64 b) {
  u8 v0 = (u8)(((u64)a == (u64)127ul) ? (u8)a : (u8)b);
  i8 v1 = (i8)((i8)a * (i8)a);
  { u32 n = (u32)((v0 & 7) + 1); do { v1 = v1 * 3 + (u32)a + n; } while (--n); }
  return (u8)((u8)v1 - (u8)b);
}
u64 f125(u64 a, u64 b) {
  u64 v0 = (u64)((u64)1ul ^ (u64)b);
  u16 v1 = (u16)sign(b);
  i16 v2 = (i16)((i16)v1 ^ (i16)3);
  return (u32)((u32)v1 ^ (u32)v2);
}
u64 f126(u64 a, u64 b) {
  i8 v0 = (i8)((i8)100 << 5);
  i64 v1 = (i64)low(a, v0);
  if ((u8)3u < (u8)48u) v0 += a; else v0 ^= b;
  i8 v3 = (i8)((i8)v0 - (i8)1);
  u32 v4 = (u32)sign(v1);
  return (u64)(v0 + v1 + v3 + v4);
}
u64 f127(u64 a, u64 b) {
  u16 v0 = (u16)((u16)a % 3);
  i8 v1 = (i8)(((i64)4294967295ul >= (i64)a) ? (i8)127 : (i8)b);
  u32 v2 = (u32)((u32)v0 << 17);
  u8 v3 = (u8)((u8)v0 + (u8)1);
  return (i16)((i16)32767 | (i16)v2);
}
u64 f128(u64 a, u64 b) {
  i32 v0 = (i32)low(b, b);
  u64 v1 = (u64)((u64)a % 5);
  { u8 n = (u8)((v0 & 7) + 1); do { v1 = v1 * 3 + (i16)a + n; } while (--n); }
  u8 v3 = (u8)((u8)v0 - (u8)v1);
  return (u64)(v0 + v1 + v3);
}
u64 f129(u64 a, u64 b) {
  i64 v0 = (i64)(((i16)256 == (i16)b) ? (i64)a : (i64)a);
  u32 v1 = (u32)sign(a);
  { u64 n = (u64)((v0 & 7) + 1); do { v1 = v1 * 3 + (u64)b + n; } while (--n); }
  return (u16)((u16)v1 * (u16)200u);
}
u64 f130(u64 a, u64 b) {
  u32 v0 = (u32)low(a, b);
  i16 v1 = (i16)sign(a);
  u8 v2 = (u8)((u8)b - (u8)v0);
  u16 v3 = (u16)((u16)v2 % 3);
  u64 v4 = (u64)((u64)b + (u64)v1);
  return (u64)(v0 + v1 + v2 + v3 + v4);
}
u64 f131(u64 a, u64 b) {
  u64 v0 = (u64)((u64)b % 10);
  i64 v1 = (i64)sign(b);
  u64 v2 = (u64)((u64)v1 << 26);
  { u64 n = (u64)((v1 & 7) + 1); do { v2 = v2 * 3 + (u16)v0 + n; } while (--n); }
  u64 v4 = (u64)mix(b, v0);
  return (u8)((u8)v4 >> 5);
}
u64 f132(u64 a, u64 b) {
  u32 v0 = (u32)((u32)a - (u32)128u);
  i16 v1 = (i16)((i16)1 ^ (i16)a);
  if ((i16)a * (i16)a) v1 += v0; else v1 ^= b;
  i32 v3 = (i32)((i32)v0 & (i32)b);
  return (i64)(((u8)v1 > (u8)v1) ? (i64)2ul : (i64)v0);
}
u64 f133(u64 a, u64 b) {
  u32 v0 = (u32)((u32)32767u - (u32)a);
  i16 v1 = (i16)((i16)a / 7);
  i8 v2 = (i8)(((u64)v0 >= (u64)128ul) ? (i8)127 : (i8)b);
  u8 v3 = (u8)sign(v2);
  u32 v4 = (u32)((u32)32767u + (u32)b);
  i64 v5 = (i64)((i64)b << 11);
  return (u64)(v0 + v1 + v2 + v3 + v4 + v5);
}
u64 f134(u64 a, u64 b) {
  i16 v0 = (i16)((i16)a - (i16)b);
  i8 v1 = (i8)((i8)1 == (i8)58);
  { u64 n = (u64)((b & 7) + 1); do { v0 = v0 * 3 + (u16)v1 + n; } while (--n); }
  return (u64)(v0 + v1);
}
u64 f135(u64 a, u64 b) {
  i32 v0 = (i32)((i32)58 * (i32)a);
  u32 v1 = (u32)((u32)b & (u32)v0);
  i64 v2 = (i64)((i64)128ul >= (i64)v0);
  if ((i64)255ul - (i64)v2) v1 += b; else v1 ^= b;
  u64 v4 = (u64)((u64)a & (u64)v2);
  return (u64)((u64)100ul > (u64)7ul);
}
u64 f136(u64 a, u64 b) {
  u32 v0 = (u32)((u32)b % 10);
  i32 v1 = (i32)low(a, v0);
  u32 v2 = (u32)((u32)a - (u32)b);
  u32 v3 = (u32)((u32)a + (u32)10u);
  i64 v4 = (i64)((i64)b >> 21);
  { u64 n = (u64)((v4 & 7) + 1); do { v2 = v2 * 3 + (u16)v1 + n; } while (--n); }
  return (u64)(v0 + v1 + v2 + v3 + v4);
}
u64 f137(u64 a, u64 b) {
  i8 v0 = (i8)((i8)a <= (i8)a);
  i8 v1 = (i8)low(a, b);
  u8 v2 = (u8)((u8)255u + (u8)1u);
  return (u16)((u16)v0 - (u16)v0);
}
u64 f138(u64 a, u64 b) {
  i32 v0 = (i32)((i32)a | (i32)32767);
  i64 v1 = (i64)((i64)58ul << 27);
  { u8 n = (u8)((v1 & 7) + 1); do { v0 = v0 * 3 + (u8)b + n; } while (--n); }
  { u32 n = (u32)((a & 7) + 1); do { v0 = v0 * 3 + (i16)v1 + n; } while (--n); }
  return (u8)((u8)b >> 7);
}
u64 f139(u64 a, u64 b) {
  i8 v0 = (i8)(((u8)a > (u8)b) ? (i8)b : (i8)a);
  i16 v1 = (i16)mix(b, a);
  i8 v2 = (i8)((i8)a > (i8)v0);
  return (u64)(v0 + v1 + v2);
}
u64 f140(u64 a, u64 b) {
  i32 v0 = (i32)low(b, b);
  i64 v1 = (i64)((i64)127ul & (i64)b);
  i32 v2 = (i32)((i32)v1 > (i32)10);
  u32 v3 = (u32)((u32)v2 - (u32)v0);
  u64 v4 = (u64)mix(a, v2);
  if ((i64)5ul + (i64)v2) v4 += v3; else v4 ^= v4;
  return (u64)(v0 + v1 + v2 + v3 + v4);
}
u64 f141(u64 a, u64 b) {
  u32 v0 = (u32)mix(a, a);
  u16 v1 = (u16)((u16)b >> 8);
  i8 v2 = (i8)(((i32)a < (i32)a) ? (i8)a : (i8)b);
  if ((i8)v2 * (i8)v0) v2 += v2; else v2 ^= a;
  return (u64)(v0 + v1 + v2);
}
u64 f142(u64 a, u64 b) {
  i16 v0 = (i16)sign(b);
  i16 v1 = (i16)((i16)v0 << 7);
  i64 v2 = (i64)((i64)b << 3);
  { u8 n = (u8)((v1 & 7) + 1); do { v1 = v1 * 3 + (u64)v1 + n; } while (--n); }
  u32 v4 = (u32)sign(a);
  return (u64)(v0 + v1 + v2 + v4);
}
u64 f143(u64 a, u64 b) {
  i32 v0 = (i32)(((u64)b > (u64)b) ? (i32)b : (i32)a);
  i32 v1 = (i32)((i32)256 < (i32)48);
  if ((u16)v1 >= (u16)v0) v1 += b; else v1 ^= b;
  u32 v3 = (u32)((u32)a << 5);
  { u64 n = (u64)((b & 7) + 1); do { v1 = v1 * 3 + (u16)v0 + n; } while (--n); }
  { u64 n = (u64)((v1 & 7) + 1); do { v0 = v0 * 3 + (i64)a + n; } while (--n); }
  return (u64)(v0 + v1 + v3);
}
u64 f144(u64 a, u64 b) {
  u64 v0 = (u64)((u64)b << 8);
  i64 v1 = (i64)((i64)5ul | (i64)v0);
  return (i64)((i64)v1 >= (i64)v0);
}
u64 f145(u64 a, u64 b) {
  u64 v0 = (u64)((u64)b == (u64)a);
  i8 v1 = (i8)(((u8)v0 == (u8)b) ? (i8)a : (i8)1);
  i64 v2 = (i64)((i64)b + (i64)b);
  return (u64)((u64)v1 >> 16);
}
u64 f146(u64 a, u64 b) {
  u32 v0 = (u32)low(a, a);
  i64 v1 = (i64)((i64)a >= (i64)a);
  return (u8)((u8)v0 & (u8)v1);
}
u64 f147(u64 a, u64 b) {
  u8 v0 = (u8)(((u8)a > (u8)232u) ? (u8)b : (u8)b);
  u16 v1 = (u16)((u16)b & (u16)a);
  i64 v2 = (i64)((i64)a >> 24);
  { u8 n = (u8)((a & 7) + 1); do { v0 = v0 * 3 + (i64)v0 + n; } while (--n); }
  if ((i32)48 > (i32)v1) v0 += a; else v0 ^= v0;
  u8 v5 = (u8)(((u8)v2 >= (u8)v1) ? (u8)v2 : (u8)v2);
  return (u64)(v0 + v1 + v2 + v5);
}
u64 f148(u64 a, u64 b) {
  u32 v0 = (u32)((u32)1u ^ (u32)b);
  u64 v1 = (u64)((u64)v0 > (u64)a);
  return (u16)((u16)v0 << 13);
}
u64 f149(u64 a, u64 b) {
  u32 v0 = (u32)((u32)b & (u32)a);
  u32 v1 = (u32)sign(v0);
  u16 v2 = (u16)low(b, v0);
  u8 v3 = (u8)((u8)b >= (u8)5u);
  { u32 n = (u32)((v0 & 7) + 1); do { v2 = v2 * 3 + (u8)a + n; } while (--n); }
  return (u64)(v0 + v1 + v2 + v3);
}
