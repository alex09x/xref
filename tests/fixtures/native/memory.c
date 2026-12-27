/* xref - functions that work with a structure behind a pointer: scripts/roundtrip.py --memory --source 80 7
   Copyright (c) 2026 Alexander Panasenko
   Contact: alex@prod.codes
   Author: https://prod.codes/about/
   Project: https://github.com/alex09x/xref
   SPDX-License-Identifier: MIT OR Apache-2.0 */
typedef unsigned char u8; typedef unsigned short u16; typedef unsigned u32; typedef unsigned long u64;
typedef signed char i8; typedef short i16; typedef int i32; typedef long i64;
struct pair { u64 f; i64 g; };
struct record { u8 a; i8 b; i16 c; u32 d; i32 e; struct pair p; u32 h[4]; };
__attribute__((noinline)) u64 total(const struct record *r) { return r->a + r->d * 3ul + r->p.f + r->p.g + r->h[3]; }
u64 t0(struct record *r, u64 x) {
  u32 v0 = (u32)(r->h[x & 3] * (u32)x);
  u64 v1 = (u64)(r->b | (u64)v0);
  for (u32 n = 0; n < 4; n++) r->h[n] ^= v1 + n;
  struct pair copy = r->p;
  i32 v4 = (i32)(copy.f - (i32)x);
  return (u64)(v0 + v1 + v4);
}
u64 t1(struct record *r, u64 x) {
  u64 v0 = (u64)(x | (u64)x);
  u64 v1 = (u64)(v0 & (u64)v0);
  i16 v2 = (i16)(v1 - (i16)x);
  r->b = (i8)x;
  i32 v4 = (i32)(r->h[v2 & 3] + (i32)x);
  i16 v5 = (i16)(r->h[0] + (i16)x);
  r->e = (i8)v5;
  return (u64)(v0 + v1 + v2 + v4 + v5);
}
u64 t2(struct record *r, u64 x) {
  i64 v0 = (i64)(r->a & (i64)x);
  u32 v1 = (u32)(r->e - (u32)x);
  i32 v2 = (i32)(x - (i32)v0);
  r->h[v1 & 3] = (i32)v2;
  r->d -= x;
  for (u32 n = 0; n < 4; n++) r->h[n] ^= v1 + n;
  r->h[1] |= v2;
  return (u64)(v0 + v1 + v2);
}
u64 t3(struct record *r, u64 x) {
  i32 v0 = (i32)(x - (i32)x);
  u64 v1 = (u64)(r->b + (u64)x);
  struct pair copy = r->p;
  r->h[0] += x;
  r->p = copy;
  if ((i16)r->h[1] < (i16)v0) r->h[v1 & 3] = v0; else v1 += r->h[1];
  return (u64)(v0 + v1);
}
u64 t4(struct record *r, u64 x) {
  i8 v0 = (i8)(x - (i8)x);
  u64 v1 = (u64)(x - (u64)v0);
  u64 v2 = (u64)(r->a * (u64)v0);
  return (u64)(v0 + v1 + v2);
}
u64 t5(struct record *r, u64 x) {
  u64 v0 = (u64)(x ^ (u64)x);
  i16 v1 = (i16)(r->p.f - (i16)v0);
  r->b = (u8)v0;
  r->p.g = (u64)v0;
  if ((i32)r->c < (i32)v0) r->h[3] = v0; else v1 += r->h[x & 3];
  return (u64)(v0 + v1);
}
u64 t6(struct record *r, u64 x) {
  u32 v0 = (u32)(r->b | (u32)x);
  i32 v1 = (i32)(r->h[x & 3] * (i32)x);
  r->p.g = (i8)x;
  struct pair copy = r->p;
  for (u32 n = 0; n < 4; n++) v0 += r->h[n];
  return (u64)(v0 + v1);
}
u64 t7(struct record *r, u64 x) {
  u32 v0 = (u32)(x - (u32)x);
  i64 v1 = (i64)(r->h[1] | (i64)v0);
  for (u32 n = 0; n < 4; n++) r->h[n] ^= v1 + n;
  if ((u8)v0 == (u8)100) r->h[0] = v1; else v0 += r->h[0];
  r->h[x & 3] |= x;
  i32 v5 = (i32)(r->d & (i32)x);
  return (u64)(v0 + v1 + v5);
}
u64 t8(struct record *r, u64 x) {
  i8 v0 = (i8)(x ^ (i8)x);
  u32 v1 = (u32)(r->b & (u32)v0);
  struct pair copy = r->p;
  r->p = copy;
  return (u64)(v0 + v1);
}
u64 t9(struct record *r, u64 x) {
  u8 v0 = (u8)(r->p.g * (u8)x);
  u16 v1 = (u16)(x + (u16)x);
  i8 v2 = (i8)(x * (i8)x);
  for (u32 n = 0; n < 4; n++) r->h[n] ^= v0 + n;
  i16 v4 = (i16)(r->p.g + (i16)v1);
  return (u64)(v0 + v1 + v2 + v4);
}
u64 t10(struct record *r, u64 x) {
  u16 v0 = (u16)(r->h[x & 3] * (u16)x);
  i64 v1 = (i64)(v0 * (i64)x);
  r->c = (u8)x;
  return (u64)(v0 + v1);
}
u64 t11(struct record *r, u64 x) {
  i8 v0 = (i8)(r->c * (i8)x);
  u8 v1 = (u8)(r->h[1] | (u8)x);
  i64 v2 = (i64)(r->p.g ^ (i64)v0);
  struct pair copy = r->p;
  i16 v4 = (i16)(v0 & (i16)v1);
  return (u64)(v0 + v1 + v2 + v4);
}
u64 t12(struct record *r, u64 x) {
  u32 v0 = (u32)(x & (u32)x);
  u8 v1 = (u8)(v0 | (u8)x);
  i8 v2 = (i8)(r->a * (i8)v0);
  return (u64)(v0 + v1 + v2);
}
u64 t13(struct record *r, u64 x) {
  i16 v0 = (i16)(x - (i16)x);
  u32 v1 = (u32)(r->h[1] ^ (u32)x);
  r->h[3] = (u64)x;
  i32 v3 = (i32)(r->h[3] | (i32)x);
  if ((i32)v3 > (i32)v1) r->h[1] = v3; else v3 += r->c;
  return (u64)(v0 + v1 + v3);
}
u64 t14(struct record *r, u64 x) {
  u32 v0 = (u32)(x ^ (u32)x);
  u16 v1 = (u16)(r->b & (u16)v0);
  r->e += v0;
  if ((u16)v1 < (u16)0) r->b = v0; else v0 += r->h[0];
  if ((u64)r->h[0] != (u64)7) r->h[3] = v1; else v0 += r->e;
  u64 v5 = (u64)(r->e | (u64)v1);
  u32 v6 = (u32)(r->b ^ (u32)v0);
  return (u64)(v0 + v1 + v5 + v6);
}
u64 t15(struct record *r, u64 x) {
  i8 v0 = (i8)(r->b | (i8)x);
  i8 v1 = (i8)(x * (i8)v0);
  if ((u16)v0 == (u16)7) r->b = x; else v0 += r->h[x & 3];
  struct pair copy = r->p;
  for (u32 n = 0; n < 4; n++) r->h[n] ^= v0 + n;
  u8 v5 = (u8)(v1 & (u8)v0);
  return (u64)(v0 + v1 + v5);
}
u64 t16(struct record *r, u64 x) {
  u32 v0 = (u32)(r->p.f + (u32)x);
  i16 v1 = (i16)(r->h[x & 3] ^ (i16)v0);
  i8 v2 = (i8)(r->h[v1 & 3] + (i8)v0);
  if ((i32)v1 < (i32)x) r->e = v2; else v2 += r->c;
  i16 v4 = (i16)(r->h[x & 3] ^ (i16)v2);
  return (u64)(v0 + v1 + v2 + v4);
}
u64 t17(struct record *r, u64 x) {
  u64 v0 = (u64)(r->h[0] | (u64)x);
  i8 v1 = (i8)(x - (i8)v0);
  i32 v2 = (i32)(r->e & (i32)v1);
  u64 v3 = (u64)(v2 + (u64)v0);
  u32 v4 = (u32)(v2 | (u32)v0);
  struct pair copy = r->p;
  i32 v6 = (i32)(r->p.f | (i32)x);
  return (u64)(v0 + v1 + v2 + v3 + v4 + v6);
}
u64 t18(struct record *r, u64 x) {
  u64 v0 = (u64)(x + (u64)x);
  i32 v1 = (i32)(v0 * (i32)v0);
  r->h[1] = (u8)v1;
  u64 v3 = (u64)(v0 & (u64)v1);
  r->p.g = (i64)v3;
  return (u64)(v0 + v1 + v3);
}
u64 t19(struct record *r, u64 x) {
  i64 v0 = (i64)(r->h[x & 3] & (i64)x);
  u16 v1 = (u16)(r->h[x & 3] ^ (u16)v0);
  r->a = (u16)v1;
  struct pair copy = r->p;
  r->h[x & 3] |= v0;
  if ((u64)r->h[0] == (u64)v1) r->a = v0; else v0 += r->d;
  i8 v6 = (i8)(r->h[v1 & 3] & (i8)x);
  return (u64)(v0 + v1 + v6);
}
u64 t20(struct record *r, u64 x) {
  u64 v0 = (u64)(x & (u64)x);
  i16 v1 = (i16)(r->a * (i16)x);
  r->d = (u64)v0;
  i8 v3 = (i8)(v1 - (i8)x);
  r->h[x & 3] = (i64)v0;
  return (u64)(v0 + v1 + v3);
}
u64 t21(struct record *r, u64 x) {
  u32 v0 = (u32)(x & (u32)x);
  i16 v1 = (i16)(x * (i16)x);
  r->p.g ^= v0;
  return (u64)(v0 + v1);
}
u64 t22(struct record *r, u64 x) {
  u32 v0 = (u32)(r->p.g + (u32)x);
  i32 v1 = (i32)(v0 + (i32)x);
  i64 v2 = (i64)(v0 - (i64)v0);
  if ((i16)r->d != (i16)x) r->h[x & 3] = v1; else v1 += r->b;
  if ((u64)v1 == (u64)v1) r->p.f = v1; else v1 += r->h[x & 3];
  i8 v5 = (i8)(x + (i8)v0);
  return (u64)(v0 + v1 + v2 + v5);
}
u64 t23(struct record *r, u64 x) {
  i64 v0 = (i64)(r->e & (i64)x);
  u32 v1 = (u32)(r->h[v0 & 3] ^ (u32)x);
  u64 v2 = (u64)(r->h[3] + (u64)v1);
  return (u64)(v0 + v1 + v2);
}
u64 t24(struct record *r, u64 x) {
  i32 v0 = (i32)(r->a & (i32)x);
  u32 v1 = (u32)(x * (u32)x);
  u64 v2 = (u64)(r->h[0] - (u64)x);
  r->b = (u32)v1;
  return (u64)(v0 + v1 + v2);
}
u64 t25(struct record *r, u64 x) {
  i8 v0 = (i8)(r->d & (i8)x);
  u32 v1 = (u32)(r->h[x & 3] * (u32)x);
  i32 v2 = (i32)(r->b ^ (i32)v0);
  u8 v3 = (u8)(r->h[v2 & 3] * (u8)x);
  i8 v4 = (i8)(r->h[3] - (i8)x);
  return (u64)(v0 + v1 + v2 + v3 + v4);
}
u64 t26(struct record *r, u64 x) {
  u32 v0 = (u32)(r->a + (u32)x);
  u64 v1 = (u64)(r->e + (u64)x);
  if ((u8)r->h[3] == (u8)x) r->b = v0; else v0 += r->h[0];
  if ((u16)x >= (u16)x) r->e = v1; else v0 += r->e;
  r->a = (i8)v0;
  return (u64)(v0 + v1);
}
u64 t27(struct record *r, u64 x) {
  i32 v0 = (i32)(r->c & (i32)x);
  u16 v1 = (u16)(v0 - (u16)x);
  u8 v2 = (u8)(r->h[v0 & 3] + (u8)v1);
  if ((i16)r->c >= (i16)v0) r->d = v1; else v0 += r->h[0];
  return (u64)(v0 + v1 + v2);
}
u64 t28(struct record *r, u64 x) {
  u8 v0 = (u8)(r->p.g + (u8)x);
  u64 v1 = (u64)(x & (u64)x);
  u64 v2 = (u64)(x & (u64)v0);
  u16 v3 = (u16)(v0 + (u16)x);
  return (u64)(v0 + v1 + v2 + v3);
}
u64 t29(struct record *r, u64 x) {
  u16 v0 = (u16)(r->h[x & 3] ^ (u16)x);
  i8 v1 = (i8)(r->h[0] | (i8)v0);
  u32 v2 = (u32)(v0 & (u32)x);
  if ((i64)v2 > (i64)0) r->p.g = v1; else v1 += r->b;
  if ((u16)x < (u16)100) r->h[1] = x; else v0 += r->p.f;
  return (u64)(v0 + v1 + v2);
}
u64 t30(struct record *r, u64 x) {
  i32 v0 = (i32)(x + (i32)x);
  u64 v1 = (u64)(v0 - (u64)x);
  for (u32 n = 0; n < 4; n++) r->h[n] ^= v0 + n;
  return (u64)(v0 + v1);
}
u64 t31(struct record *r, u64 x) {
  u32 v0 = (u32)(x - (u32)x);
  u64 v1 = (u64)(r->c ^ (u64)v0);
  for (u32 n = 0; n < 4; n++) r->h[n] ^= v1 + n;
  r->h[1] = (i64)v1;
  if ((i32)r->p.f >= (i32)v0) r->c = v1; else v1 += r->b;
  u8 v5 = (u8)(v0 ^ (u8)v1);
  return (u64)(v0 + v1 + v5);
}
u64 t32(struct record *r, u64 x) {
  u8 v0 = (u8)(r->p.g & (u8)x);
  u8 v1 = (u8)(r->a + (u8)x);
  i16 v2 = (i16)(v1 - (i16)v0);
  r->a = (i8)v0;
  r->e = (u32)x;
  return (u64)(v0 + v1 + v2);
}
u64 t33(struct record *r, u64 x) {
  i16 v0 = (i16)(x - (i16)x);
  u8 v1 = (u8)(v0 - (u8)x);
  u32 v2 = (u32)(x | (u32)v1);
  return (u64)(v0 + v1 + v2);
}
u64 t34(struct record *r, u64 x) {
  u32 v0 = (u32)(x | (u32)x);
  i8 v1 = (i8)(v0 ^ (i8)x);
  for (u32 n = 0; n < 4; n++) r->h[n] ^= v1 + n;
  u32 v3 = (u32)(r->a + (u32)v0);
  return (u64)(v0 + v1 + v3);
}
u64 t35(struct record *r, u64 x) {
  u8 v0 = (u8)(x ^ (u8)x);
  i8 v1 = (i8)(x + (i8)x);
  u32 v2 = (u32)(r->c ^ (u32)v0);
  for (u32 n = 0; n < 4; n++) v1 += r->h[n];
  r->p.g = (u8)x;
  return (u64)(v0 + v1 + v2);
}
u64 t36(struct record *r, u64 x) {
  u32 v0 = (u32)(r->c * (u32)x);
  u8 v1 = (u8)(r->a ^ (u8)x);
  u8 v2 = (u8)(v0 - (u8)v1);
  for (u32 n = 0; n < 4; n++) v0 += r->h[n];
  u64 v4 = (u64)(r->h[x & 3] ^ (u64)v1);
  i64 v5 = (i64)(r->d * (i64)v1);
  r->p.f = (i16)v1;
  return (u64)(v0 + v1 + v2 + v4 + v5);
}
u64 t37(struct record *r, u64 x) {
  i64 v0 = (i64)(x & (i64)x);
  i32 v1 = (i32)(r->a | (i32)x);
  r->a = (u16)x;
  r->h[v1 & 3] = (i16)v0;
  r->c = (i8)x;
  r->p.f = (u16)v0;
  r->a = (u16)v0;
  return (u64)(v0 + v1);
}
u64 t38(struct record *r, u64 x) {
  i8 v0 = (i8)(x & (i8)x);
  i64 v1 = (i64)(x * (i64)v0);
  for (u32 n = 0; n < 4; n++) r->h[n] ^= v0 + n;
  r->e = (i8)v0;
  return (u64)(v0 + v1);
}
u64 t39(struct record *r, u64 x) {
  u32 v0 = (u32)(x | (u32)x);
  u32 v1 = (u32)(v0 ^ (u32)x);
  struct pair copy = r->p;
  if ((i8)copy.f < (i8)v1) r->p.g = v0; else v0 += r->h[v0 & 3];
  r->e = (u64)v1;
  i32 v5 = (i32)(r->h[v1 & 3] | (i32)v1);
  for (u32 n = 0; n < 4; n++) v5 += r->h[n];
  return (u64)(v0 + v1 + v5);
}
u64 t40(struct record *r, u64 x) {
  i32 v0 = (i32)(x & (i32)x);
  i32 v1 = (i32)(v0 & (i32)v0);
  i64 v2 = (i64)(v1 ^ (i64)v1);
  for (u32 n = 0; n < 4; n++) r->h[n] ^= x + n;
  u64 v4 = (u64)(v0 | (u64)v1);
  for (u32 n = 0; n < 4; n++) r->h[n] ^= v1 + n;
  return (u64)(v0 + v1 + v2 + v4);
}
u64 t41(struct record *r, u64 x) {
  i64 v0 = (i64)(x | (i64)x);
  i16 v1 = (i16)(r->a + (i16)x);
  struct pair copy = r->p;
  r->h[v1 & 3] = (i16)x;
  r->h[v1 & 3] = (i32)x;
  copy.f |= v0;
  return (u64)(v0 + v1);
}
u64 t42(struct record *r, u64 x) {
  u32 v0 = (u32)(r->d * (u32)x);
  i8 v1 = (i8)(v0 + (i8)v0);
  i16 v2 = (i16)(r->p.g | (i16)v1);
  r->h[3] ^= v0;
  r->e += v0;
  return (u64)(v0 + v1 + v2);
}
u64 t43(struct record *r, u64 x) {
  u32 v0 = (u32)(r->p.g | (u32)x);
  u16 v1 = (u16)(v0 - (u16)v0);
  r->b = (u64)v1;
  u16 v3 = (u16)(r->h[0] | (u16)x);
  return (u64)(v0 + v1 + v3);
}
u64 t44(struct record *r, u64 x) {
  i64 v0 = (i64)(x & (i64)x);
  u8 v1 = (u8)(r->h[0] ^ (u8)v0);
  i64 v2 = (i64)(r->h[x & 3] - (i64)v1);
  r->h[x & 3] |= v2;
  u32 v4 = (u32)(v0 * (u32)x);
  i16 v5 = (i16)(v4 - (i16)v1);
  return (u64)(v0 + v1 + v2 + v4 + v5);
}
u64 t45(struct record *r, u64 x) {
  i16 v0 = (i16)(x * (i16)x);
  i64 v1 = (i64)(v0 | (i64)v0);
  r->e -= v1;
  if ((u16)r->p.g >= (u16)100) r->d = v0; else v0 += r->b;
  if ((u8)v1 != (u8)100) r->h[x & 3] = x; else v0 += r->h[3];
  r->a |= x;
  return (u64)(v0 + v1);
}
u64 t46(struct record *r, u64 x) {
  i16 v0 = (i16)(r->e * (i16)x);
  i32 v1 = (i32)(r->h[3] + (i32)v0);
  for (u32 n = 0; n < 4; n++) v1 += r->h[n];
  return (u64)(v0 + v1);
}
u64 t47(struct record *r, u64 x) {
  i32 v0 = (i32)(x & (i32)x);
  u16 v1 = (u16)(r->h[x & 3] & (u16)x);
  r->b -= v0;
  return (u64)(v0 + v1);
}
u64 t48(struct record *r, u64 x) {
  i8 v0 = (i8)(r->c + (i8)x);
  u32 v1 = (u32)(r->h[0] & (u32)v0);
  if ((u8)r->h[3] < (u8)7) r->h[0] = v1; else v1 += r->h[3];
  return (u64)(v0 + v1);
}
u64 t49(struct record *r, u64 x) {
  i16 v0 = (i16)(x & (i16)x);
  u32 v1 = (u32)(r->h[x & 3] ^ (u32)v0);
  i64 v2 = (i64)(v0 | (i64)v0);
  return (u64)(v0 + v1 + v2);
}
u64 t50(struct record *r, u64 x) {
  i8 v0 = (i8)(x | (i8)x);
  u32 v1 = (u32)(r->d & (u32)v0);
  r->a ^= v0;
  r->c = (i8)v1;
  u32 v4 = (u32)(v1 ^ (u32)v0);
  return (u64)(v0 + v1 + v4);
}
u64 t51(struct record *r, u64 x) {
  u16 v0 = (u16)(r->d * (u16)x);
  i32 v1 = (i32)(r->a & (i32)v0);
  r->e = (u16)v1;
  r->b = (i16)x;
  i8 v4 = (i8)(v0 | (i8)x);
  return (u64)(v0 + v1 + v4);
}
u64 t52(struct record *r, u64 x) {
  u8 v0 = (u8)(r->h[x & 3] ^ (u8)x);
  u16 v1 = (u16)(v0 * (u16)x);
  u16 v2 = (u16)(v1 & (u16)v1);
  u64 v3 = (u64)(v2 + (u64)v2);
  return (u64)(v0 + v1 + v2 + v3);
}
u64 t53(struct record *r, u64 x) {
  u32 v0 = (u32)(r->c & (u32)x);
  u8 v1 = (u8)(v0 & (u8)x);
  struct pair copy = r->p;
  i8 v3 = (i8)(copy.f | (i8)v0);
  r->e = (u32)v1;
  v1 += total(r);
  u8 v6 = (u8)(r->d ^ (u8)v1);
  return (u64)(v0 + v1 + v3 + v6);
}
u64 t54(struct record *r, u64 x) {
  i64 v0 = (i64)(r->e & (i64)x);
  i16 v1 = (i16)(r->c ^ (i16)x);
  if ((i64)r->d < (i64)100) r->b = v0; else v1 += r->h[x & 3];
  r->p.f -= v0;
  if ((u64)r->c != (u64)v0) r->e = v1; else v1 += r->d;
  i8 v5 = (i8)(r->p.f & (i8)v0);
  u16 v6 = (u16)(v0 | (u16)v5);
  return (u64)(v0 + v1 + v5 + v6);
}
u64 t55(struct record *r, u64 x) {
  u16 v0 = (u16)(r->e - (u16)x);
  u16 v1 = (u16)(r->e - (u16)x);
  if ((i64)r->a >= (i64)v1) r->h[x & 3] = v0; else v0 += r->a;
  u32 v3 = (u32)(r->c - (u32)v1);
  for (u32 n = 0; n < 4; n++) v1 += r->h[n];
  return (u64)(v0 + v1 + v3);
}
u64 t56(struct record *r, u64 x) {
  u64 v0 = (u64)(r->h[1] & (u64)x);
  i16 v1 = (i16)(v0 + (i16)x);
  struct pair copy = r->p;
  u64 v3 = (u64)(v0 + (u64)x);
  return (u64)(v0 + v1 + v3);
}
u64 t57(struct record *r, u64 x) {
  u8 v0 = (u8)(x + (u8)x);
  u64 v1 = (u64)(v0 ^ (u64)v0);
  u8 v2 = (u8)(r->h[0] | (u8)x);
  u32 v3 = (u32)(v0 | (u32)v0);
  u32 v4 = (u32)(r->h[x & 3] + (u32)x);
  return (u64)(v0 + v1 + v2 + v3 + v4);
}
u64 t58(struct record *r, u64 x) {
  i8 v0 = (i8)(x | (i8)x);
  i64 v1 = (i64)(x + (i64)v0);
  r->b = (u16)v0;
  r->p.g = (u32)x;
  return (u64)(v0 + v1);
}
u64 t59(struct record *r, u64 x) {
  i32 v0 = (i32)(x & (i32)x);
  i16 v1 = (i16)(r->p.g | (i16)v0);
  for (u32 n = 0; n < 4; n++) v0 += r->h[n];
  return (u64)(v0 + v1);
}
u64 t60(struct record *r, u64 x) {
  u16 v0 = (u16)(r->h[1] ^ (u16)x);
  u64 v1 = (u64)(v0 ^ (u64)x);
  u8 v2 = (u8)(v0 ^ (u8)v1);
  r->e += x;
  i32 v4 = (i32)(r->p.f ^ (i32)v0);
  return (u64)(v0 + v1 + v2 + v4);
}
u64 t61(struct record *r, u64 x) {
  u8 v0 = (u8)(x + (u8)x);
  u32 v1 = (u32)(v0 & (u32)v0);
  i8 v2 = (i8)(r->h[0] | (i8)v1);
  return (u64)(v0 + v1 + v2);
}
u64 t62(struct record *r, u64 x) {
  u64 v0 = (u64)(r->h[0] | (u64)x);
  i64 v1 = (i64)(r->d - (i64)v0);
  i32 v2 = (i32)(r->h[x & 3] * (i32)v1);
  r->a = (i16)v0;
  r->h[0] ^= x;
  struct pair copy = r->p;
  i32 v6 = (i32)(r->h[3] | (i32)v1);
  return (u64)(v0 + v1 + v2 + v6);
}
u64 t63(struct record *r, u64 x) {
  u16 v0 = (u16)(x * (u16)x);
  i32 v1 = (i32)(r->h[3] + (i32)v0);
  struct pair copy = r->p;
  for (u32 n = 0; n < 4; n++) r->h[n] ^= v1 + n;
  if ((i8)r->h[1] >= (i8)7) r->h[v0 & 3] = v0; else v1 += copy.g;
  i64 v5 = (i64)(x & (i64)v1);
  r->h[v0 & 3] = (i32)v1;
  return (u64)(v0 + v1 + v5);
}
u64 t64(struct record *r, u64 x) {
  i32 v0 = (i32)(x + (i32)x);
  i64 v1 = (i64)(v0 | (i64)v0);
  i32 v2 = (i32)(r->p.f & (i32)x);
  r->h[3] = (u16)v0;
  return (u64)(v0 + v1 + v2);
}
u64 t65(struct record *r, u64 x) {
  i32 v0 = (i32)(r->h[3] * (i32)x);
  u32 v1 = (u32)(r->e | (u32)x);
  r->h[v0 & 3] -= v1;
  if ((i8)r->h[v0 & 3] > (i8)x) r->a = x; else v0 += r->a;
  return (u64)(v0 + v1);
}
u64 t66(struct record *r, u64 x) {
  u8 v0 = (u8)(r->a ^ (u8)x);
  u64 v1 = (u64)(v0 ^ (u64)x);
  r->b = (u64)x;
  struct pair copy = r->p;
  copy.g -= v0;
  return (u64)(v0 + v1);
}
u64 t67(struct record *r, u64 x) {
  u32 v0 = (u32)(x * (u32)x);
  i64 v1 = (i64)(r->p.g | (i64)x);
  i64 v2 = (i64)(r->c | (i64)x);
  i16 v3 = (i16)(v2 * (i16)v2);
  struct pair copy = r->p;
  return (u64)(v0 + v1 + v2 + v3);
}
u64 t68(struct record *r, u64 x) {
  u64 v0 = (u64)(r->a - (u64)x);
  u32 v1 = (u32)(r->e & (u32)v0);
  u16 v2 = (u16)(v0 & (u16)v1);
  struct pair copy = r->p;
  i32 v4 = (i32)(r->a * (i32)x);
  if ((i16)r->d == (i16)v1) r->p.f = v0; else v4 += r->d;
  return (u64)(v0 + v1 + v2 + v4);
}
u64 t69(struct record *r, u64 x) {
  i32 v0 = (i32)(x & (i32)x);
  u64 v1 = (u64)(v0 | (u64)v0);
  r->h[x & 3] = (i16)v1;
  r->h[3] = (u16)x;
  i8 v4 = (i8)(v1 - (i8)x);
  i16 v5 = (i16)(x | (i16)v1);
  return (u64)(v0 + v1 + v4 + v5);
}
u64 t70(struct record *r, u64 x) {
  i8 v0 = (i8)(x - (i8)x);
  u32 v1 = (u32)(r->h[0] ^ (u32)x);
  i8 v2 = (i8)(r->p.f & (i8)x);
  i64 v3 = (i64)(v1 ^ (i64)x);
  u32 v4 = (u32)(r->d ^ (u32)x);
  i32 v5 = (i32)(r->e - (i32)v2);
  r->d = (u8)v3;
  return (u64)(v0 + v1 + v2 + v3 + v4 + v5);
}
u64 t71(struct record *r, u64 x) {
  i8 v0 = (i8)(x + (i8)x);
  i8 v1 = (i8)(x - (i8)x);
  if ((u8)r->h[v1 & 3] < (u8)7) r->h[v0 & 3] = v1; else v1 += r->h[v1 & 3];
  u16 v3 = (u16)(v0 * (u16)v1);
  r->h[1] = (i64)v0;
  if ((i64)r->h[1] == (i64)v0) r->d = x; else v3 += r->d;
  return (u64)(v0 + v1 + v3);
}
u64 t72(struct record *r, u64 x) {
  i16 v0 = (i16)(r->c - (i16)x);
  i64 v1 = (i64)(r->h[0] - (i64)v0);
  i8 v2 = (i8)(v1 | (i8)x);
  r->c |= v2;
  return (u64)(v0 + v1 + v2);
}
u64 t73(struct record *r, u64 x) {
  u16 v0 = (u16)(r->a + (u16)x);
  i8 v1 = (i8)(v0 + (i8)x);
  r->b = (i16)x;
  r->p.f = (u8)v1;
  return (u64)(v0 + v1);
}
u64 t74(struct record *r, u64 x) {
  i8 v0 = (i8)(r->d | (i8)x);
  u8 v1 = (u8)(r->h[3] ^ (u8)v0);
  u64 v2 = (u64)(x & (u64)x);
  i8 v3 = (i8)(v0 + (i8)v1);
  i16 v4 = (i16)(v1 * (i16)v0);
  i16 v5 = (i16)(v1 - (i16)x);
  u8 v6 = (u8)(v5 ^ (u8)v2);
  return (u64)(v0 + v1 + v2 + v3 + v4 + v5 + v6);
}
u64 t75(struct record *r, u64 x) {
  u64 v0 = (u64)(r->e | (u64)x);
  u32 v1 = (u32)(r->p.g + (u32)x);
  r->h[v1 & 3] = (i64)v0;
  return (u64)(v0 + v1);
}
u64 t76(struct record *r, u64 x) {
  i8 v0 = (i8)(r->p.f + (i8)x);
  u8 v1 = (u8)(x & (u8)v0);
  r->h[0] = (u8)x;
  r->h[v1 & 3] = (i16)v1;
  return (u64)(v0 + v1);
}
u64 t77(struct record *r, u64 x) {
  u8 v0 = (u8)(r->h[3] | (u8)x);
  i16 v1 = (i16)(v0 * (i16)x);
  u64 v2 = (u64)(v1 + (u64)x);
  return (u64)(v0 + v1 + v2);
}
u64 t78(struct record *r, u64 x) {
  i16 v0 = (i16)(x | (i16)x);
  i64 v1 = (i64)(r->d | (i64)x);
  for (u32 n = 0; n < 4; n++) r->h[n] ^= v1 + n;
  r->h[3] = (u64)v1;
  for (u32 n = 0; n < 4; n++) v0 += r->h[n];
  r->d = (u16)v1;
  if ((i64)r->a != (i64)v0) r->d = v0; else v0 += r->a;
  return (u64)(v0 + v1);
}
u64 t79(struct record *r, u64 x) {
  u16 v0 = (u16)(r->h[x & 3] | (u16)x);
  i16 v1 = (i16)(v0 ^ (i16)x);
  i8 v2 = (i8)(r->p.f ^ (i8)v0);
  if ((u8)r->p.f >= (u8)x) r->d = v2; else v0 += r->h[v0 & 3];
  for (u32 n = 0; n < 4; n++) v0 += r->h[n];
  return (u64)(v0 + v1 + v2);
}
