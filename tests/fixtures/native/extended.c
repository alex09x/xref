/* xref - functions that compute with a long double: scripts/roundtrip.py --extended --source 50 2
   Copyright (c) 2026 Alexander Panasenko
   Contact: alex@prod.codes
   Author: https://prod.codes/about/
   Project: https://github.com/alex09x/xref
   SPDX-License-Identifier: MIT OR Apache-2.0 */
typedef unsigned char u8; typedef unsigned short u16; typedef unsigned u32; typedef unsigned long u64;
typedef signed char i8; typedef short i16; typedef int i32; typedef long i64;
struct numbers { float f; double d; long double e; i16 s; i32 i; i64 l; };
__attribute__((noinline)) long double third(long double x) { return x / 3.0L; }
__attribute__((noinline)) long double most(const long double *x, long double y) { return *x > y ? *x : y; }
long double t0(struct numbers *r, long double x, long double y) {
  long double v0 = (long double)x - (long double)-3.0;
  for (i32 n = r->i & 7; n > 0; n--) x = y * 1.5 + (long double)r->i;
  r->d = v0;
  return x + y + v0;
}
long double t1(struct numbers *r, long double x, long double y) {
  long double v0 = (long double)r->d == (long double)x ? (long double)x : (long double)x;
  long double v1 = __builtin_sqrtl((long double)r->l);
  long double v2 = (long double)r->s / (long double)v1;
  long double v3 = (long double)v2 * (long double)r->e;
  long double v4 = __builtin_sqrtl((long double)r->l);
  r->d = v4;
  return v2 + v3 + v4;
}
long double t2(struct numbers *r, long double x, long double y) {
  r->i = (x > -1e4L && x < 1e4L ? x : 7.75L);
  long double v1 = (long double)x < (long double)r->e ? (long double)1.0 : (long double)r->f;
  long double v2 = -((long double)v1);
  for (i32 n = r->i & 7; n > 0; n--) x = x * 0.75f + n;
  r->d = v2;
  return y + v1 + v2;
}
long double t3(struct numbers *r, long double x, long double y) {
  long double v0 = (long double)r->d - (long double)0.1f;
  for (i32 n = r->i & 7; n > 0; n--) v0 = v0 * 0.75f + n;
  for (i32 n = r->i & 7; n > 0; n--) x = x * 1.5 + n;
  long double v3 = __builtin_fabsl((long double)r->s);
  r->d = v3;
  return y + v0 + v3;
}
long double t4(struct numbers *r, long double x, long double y) {
  long double v0 = (long double)x - (long double)-3.0;
  long double v1 = -((long double)r->f);
  long double v2 = most(&r->e, (long double)r->l);
  long double v3 = (long double)x / (long double)x;
  long double v4 = (long double)v1 == (long double)y ? (long double)3.14159265358979323846L : (long double)x;
  long double v5 = third((long double)r->i);
  long double v6 = most(&r->e, (long double)v3);
  r->d = v6;
  return v4 + v5 + v6;
}
long double t5(struct numbers *r, long double x, long double y) {
  long double v0 = (long double)x != (long double)r->i ? (long double)y : (long double)y;
  long double v1 = (long double)r->d / (long double)y;
  r->d = v1;
  return y + v0 + v1;
}
long double t6(struct numbers *r, long double x, long double y) {
  long double v0 = (long double)y + (long double)1.0;
  r->l = (v0 > -1e4L && v0 < 1e4L ? v0 : 7.75L);
  r->d = v0;
  return x + y + v0;
}
long double t7(struct numbers *r, long double x, long double y) {
  if ((long double)r->e < (long double)x) x = (long double)y * (long double)x;
  long double v1 = (long double)y + (long double)r->f;
  long double v2 = (long double)x / (long double)0.1L;
  long double v3 = (long double)v1 - (long double)y;
  long double v4 = (long double)1e30L <= (long double)y ? (long double)x : (long double)v2;
  r->d = v4;
  return v2 + v3 + v4;
}
long double t8(struct numbers *r, long double x, long double y) {
  r->s = (x > -1e4L && x < 1e4L ? x : 7.75L);
  long double v1 = (long double)0.5 != (long double)y ? (long double)2.0 : (long double)x;
  long double v2 = __builtin_fabsl((long double)x);
  r->i = (y > -1e4L && y < 1e4L ? y : 7.75L);
  for (i32 n = r->i & 7; n > 0; n--) v1 = v2 * 1.5 + (long double)v2;
  long double v5 = (long double)v1 / (long double)v2;
  for (i32 n = r->i & 7; n > 0; n--) v2 = v5 * 1.5 + n;
  r->d = v5;
  return v1 + v2 + v5;
}
long double t9(struct numbers *r, long double x, long double y) {
  long double v0 = (long double)1e-3L / (long double)-3.0;
  long double v1 = -((long double)r->i);
  long double v2 = (long double)v1 * (long double)v0;
  long double v3 = (long double)v0 / (long double)y;
  for (i32 n = r->i & 7; n > 0; n--) v0 = y * 1.5 + n;
  r->l = (v2 > -1e4L && v2 < 1e4L ? v2 : 7.75L);
  long double v6 = most(&r->e, (long double)0.1L);
  r->d = v6;
  return v2 + v3 + v6;
}
long double t10(struct numbers *r, long double x, long double y) {
  long double v0 = (long double)y > (long double)x ? (long double)r->d : (long double)y;
  for (i32 n = r->i & 7; n > 0; n--) x = v0 * 1.5 + (long double)v0;
  long double v2 = (long double)r->e <= (long double)y ? (long double)x : (long double)r->e;
  long double v3 = (long double)x + (long double)y;
  if ((long double)x <= (long double)v0) v3 = (long double)v3 * (long double)x;
  r->d = v3;
  return v0 + v2 + v3;
}
long double t11(struct numbers *r, long double x, long double y) {
  if ((long double)y >= (long double)y) y = (long double)x + (long double)y;
  long double v1 = (long double)x < (long double)r->s ? (long double)r->d : (long double)x;
  long double v2 = (long double)v1 / (long double)x;
  r->d = v2;
  return y + v1 + v2;
}
long double t12(struct numbers *r, long double x, long double y) {
  if ((long double)y > (long double)y) x = (long double)y + (long double)x;
  long double v1 = (long double)r->i - (long double)x;
  long double v2 = (long double)x - (long double)3.14159265358979323846L;
  long double v3 = -((long double)r->d);
  long double v4 = (long double)v1 <= (long double)r->i ? (long double)v1 : (long double)v2;
  long double v5 = (long double)0.1f + (long double)0.5;
  r->f = v5;
  r->d = v5;
  return v3 + v4 + v5;
}
long double t13(struct numbers *r, long double x, long double y) {
  long double v0 = (long double)2.0 * (long double)x;
  for (i32 n = r->i & 7; n > 0; n--) y = v0 * 0.75f + n;
  long double v2 = (long double)2.0 <= (long double)-3.0 ? (long double)r->f : (long double)y;
  long double v3 = __builtin_fabsl((long double)y);
  long double v4 = (long double)y <= (long double)v2 ? (long double)v2 : (long double)r->e;
  long double v5 = (long double)v4 * (long double)r->d;
  r->d = v5;
  return v3 + v4 + v5;
}
long double t14(struct numbers *r, long double x, long double y) {
  long double v0 = __builtin_sqrtl((long double)r->f);
  r->f = x;
  long double v2 = third((long double)x);
  r->d = v2;
  return y + v0 + v2;
}
long double t15(struct numbers *r, long double x, long double y) {
  long double v0 = __builtin_sqrtl((long double)r->d);
  long double v1 = (long double)v0 / (long double)v0;
  long double v2 = (long double)r->e + (long double)y;
  r->d = v2;
  return v0 + v1 + v2;
}
long double t16(struct numbers *r, long double x, long double y) {
  long double v0 = (long double)x + (long double)x;
  r->f = y;
  r->d = v0;
  return x + y + v0;
}
long double t17(struct numbers *r, long double x, long double y) {
  long double v0 = (long double)y / (long double)r->f;
  r->f = v0;
  long double v2 = third((long double)y);
  long double v3 = (long double)x / (long double)x;
  long double v4 = (long double)y < (long double)x ? (long double)v0 : (long double)-3.0;
  for (i32 n = r->i & 7; n > 0; n--) x = y * 0.5L + n;
  r->d = v4;
  return v2 + v3 + v4;
}
long double t18(struct numbers *r, long double x, long double y) {
  long double v0 = (long double)y - (long double)x;
  long double v1 = (long double)y != (long double)v0 ? (long double)y : (long double)r->i;
  r->d = v1;
  return y + v0 + v1;
}
long double t19(struct numbers *r, long double x, long double y) {
  long double v0 = (long double)x / (long double)r->d;
  long double v1 = __builtin_sqrtl((long double)y);
  for (i32 n = r->i & 7; n > 0; n--) v1 = v0 * 0.75f + (long double)r->s;
  long double v3 = (long double)0.1L / (long double)v1;
  long double v4 = (long double)r->e + (long double)v3;
  r->d = v4;
  return v1 + v3 + v4;
}
long double t20(struct numbers *r, long double x, long double y) {
  long double v0 = most(&r->e, (long double)1e-3L);
  long double v1 = (long double)v0 * (long double)y;
  for (i32 n = r->i & 7; n > 0; n--) y = v1 * 0.5L + n;
  long double v3 = (long double)r->e / (long double)3.14159265358979323846L;
  long double v4 = (long double)r->s != (long double)r->i ? (long double)x : (long double)y;
  r->d = v4;
  return v1 + v3 + v4;
}
long double t21(struct numbers *r, long double x, long double y) {
  long double v0 = (long double)y - (long double)1e30L;
  long double v1 = (long double)0.1 + (long double)y;
  long double v2 = __builtin_sqrtl((long double)y);
  r->s = (v1 > -1e4L && v1 < 1e4L ? v1 : 7.75L);
  r->s = (y > -1e4L && y < 1e4L ? y : 7.75L);
  long double v5 = (long double)y * (long double)-3.0;
  long double v6 = (long double)v1 + (long double)v1;
  r->d = v6;
  return v2 + v5 + v6;
}
long double t22(struct numbers *r, long double x, long double y) {
  long double v0 = (long double)x - (long double)r->i;
  long double v1 = (long double)r->d + (long double)y;
  long double v2 = (long double)v0 + (long double)2.0;
  long double v3 = (long double)v0 - (long double)r->i;
  r->d = v3;
  return v1 + v2 + v3;
}
long double t23(struct numbers *r, long double x, long double y) {
  r->s = (y > -1e4L && y < 1e4L ? y : 7.75L);
  if ((long double)1e-3L < (long double)-3.0) x = (long double)x + (long double)r->f;
  long double v2 = (long double)r->d - (long double)r->i;
  if ((long double)r->d >= (long double)1.0) y = (long double)v2 * (long double)y;
  for (i32 n = r->i & 7; n > 0; n--) x = v2 * 1.5 + n;
  r->d = v2;
  return x + y + v2;
}
long double t24(struct numbers *r, long double x, long double y) {
  long double v0 = -((long double)x);
  r->e = x;
  r->d = v0;
  return x + y + v0;
}
long double t25(struct numbers *r, long double x, long double y) {
  long double v0 = (long double)y / (long double)x;
  long double v1 = (long double)y + (long double)r->s;
  long double v2 = (long double)v1 - (long double)r->d;
  for (i32 n = r->i & 7; n > 0; n--) y = v1 * 1.5 + (long double)v1;
  r->d = v2;
  return v0 + v1 + v2;
}
long double t26(struct numbers *r, long double x, long double y) {
  long double v0 = (long double)0.1f != (long double)x ? (long double)y : (long double)r->s;
  long double v1 = (long double)r->i + (long double)v0;
  r->i = (y > -1e4L && y < 1e4L ? y : 7.75L);
  r->i = (v0 > -1e4L && v0 < 1e4L ? v0 : 7.75L);
  long double v4 = (long double)v1 * (long double)r->d;
  long double v5 = third((long double)v4);
  r->d = v5;
  return v1 + v4 + v5;
}
long double t27(struct numbers *r, long double x, long double y) {
  long double v0 = (long double)x * (long double)x;
  r->d = v0;
  long double v2 = (long double)-3.0 - (long double)x;
  long double v3 = (long double)v2 + (long double)v0;
  long double v4 = (long double)x / (long double)v3;
  r->e = v2;
  r->d = v4;
  return v2 + v3 + v4;
}
long double t28(struct numbers *r, long double x, long double y) {
  long double v0 = -((long double)x);
  for (i32 n = r->i & 7; n > 0; n--) x = x * 1.5 + (long double)y;
  r->d = v0;
  return x + y + v0;
}
long double t29(struct numbers *r, long double x, long double y) {
  long double v0 = (long double)y * (long double)x;
  long double v1 = __builtin_sqrtl((long double)r->e);
  long double v2 = (long double)v0 - (long double)r->i;
  r->d = y;
  long double v4 = (long double)y - (long double)y;
  long double v5 = most(&r->e, (long double)v0);
  long double v6 = (long double)v2 / (long double)r->d;
  r->d = v6;
  return v4 + v5 + v6;
}
long double t30(struct numbers *r, long double x, long double y) {
  long double v0 = (long double)r->s > (long double)0.5 ? (long double)r->l : (long double)x;
  if ((long double)v0 <= (long double)v0) x = (long double)r->f + (long double)r->d;
  r->d = v0;
  return x + y + v0;
}
long double t31(struct numbers *r, long double x, long double y) {
  r->e = y;
  long double v1 = (long double)r->e / (long double)r->f;
  for (i32 n = r->i & 7; n > 0; n--) y = y * 0.5L + (long double)y;
  r->d = v1;
  return x + y + v1;
}
long double t32(struct numbers *r, long double x, long double y) {
  r->e = x;
  if ((long double)r->e > (long double)y) x = (long double)y + (long double)r->l;
  r->l = (x > -1e4L && x < 1e4L ? x : 7.75L);
  long double v3 = (long double)y - (long double)x;
  long double v4 = (long double)x / (long double)-3.0;
  r->d = v4;
  return y + v3 + v4;
}
long double t33(struct numbers *r, long double x, long double y) {
  r->s = (y > -1e4L && y < 1e4L ? y : 7.75L);
  long double v1 = (long double)x - (long double)y;
  long double v2 = (long double)0.5 - (long double)1e30L;
  long double v3 = (long double)v1 - (long double)0.5;
  long double v4 = (long double)v2 * (long double)y;
  long double v5 = (long double)x / (long double)v1;
  r->d = v5;
  return v3 + v4 + v5;
}
long double t34(struct numbers *r, long double x, long double y) {
  r->i = (y > -1e4L && y < 1e4L ? y : 7.75L);
  long double v1 = most(&r->e, (long double)r->e);
  long double v2 = (long double)r->f * (long double)r->i;
  long double v3 = (long double)0.1 / (long double)v2;
  long double v4 = (long double)v2 < (long double)v3 ? (long double)v1 : (long double)v3;
  r->l = (v1 > -1e4L && v1 < 1e4L ? v1 : 7.75L);
  long double v6 = most(&r->e, (long double)r->d);
  r->d = v6;
  return v3 + v4 + v6;
}
long double t35(struct numbers *r, long double x, long double y) {
  r->f = y;
  long double v1 = (long double)r->f / (long double)x;
  r->d = v1;
  return x + y + v1;
}
long double t36(struct numbers *r, long double x, long double y) {
  long double v0 = (long double)x + (long double)x;
  r->d = y;
  r->d = v0;
  if ((long double)r->s >= (long double)v0) x = (long double)y + (long double)v0;
  long double v4 = (long double)x + (long double)v0;
  long double v5 = (long double)v4 / (long double)y;
  r->d = v5;
  return v0 + v4 + v5;
}
long double t37(struct numbers *r, long double x, long double y) {
  long double v0 = most(&r->e, (long double)r->e);
  long double v1 = (long double)r->i / (long double)y;
  r->e = y;
  long double v3 = __builtin_sqrtl((long double)y);
  long double v4 = -((long double)v3);
  r->d = v4;
  return v1 + v3 + v4;
}
long double t38(struct numbers *r, long double x, long double y) {
  r->f = y;
  long double v1 = (long double)0.1 + (long double)x;
  long double v2 = (long double)v1 / (long double)v1;
  long double v3 = most(&r->e, (long double)y);
  if ((long double)r->s > (long double)r->i) v1 = (long double)v3 + (long double)r->f;
  long double v5 = (long double)v2 / (long double)-3.0;
  r->d = v5;
  return v2 + v3 + v5;
}
long double t39(struct numbers *r, long double x, long double y) {
  if ((long double)x >= (long double)r->i) y = (long double)3.14159265358979323846L * (long double)x;
  if ((long double)r->f > (long double)y) x = (long double)x * (long double)r->l;
  long double v2 = (long double)r->i / (long double)y;
  r->d = v2;
  return x + y + v2;
}
long double t40(struct numbers *r, long double x, long double y) {
  r->s = (x > -1e4L && x < 1e4L ? x : 7.75L);
  long double v1 = (long double)y == (long double)y ? (long double)x : (long double)y;
  long double v2 = (long double)r->e + (long double)r->f;
  long double v3 = (long double)r->e - (long double)y;
  long double v4 = (long double)y + (long double)r->s;
  long double v5 = (long double)x - (long double)v2;
  long double v6 = (long double)1e-3L - (long double)v2;
  r->d = v6;
  return v4 + v5 + v6;
}
long double t41(struct numbers *r, long double x, long double y) {
  long double v0 = (long double)y / (long double)1e-3L;
  long double v1 = (long double)x - (long double)r->s;
  long double v2 = __builtin_sqrtl((long double)v0);
  r->d = v2;
  return v0 + v1 + v2;
}
long double t42(struct numbers *r, long double x, long double y) {
  long double v0 = (long double)r->e - (long double)x;
  r->s = (v0 > -1e4L && v0 < 1e4L ? v0 : 7.75L);
  for (i32 n = r->i & 7; n > 0; n--) v0 = y * 0.75f + n;
  r->d = v0;
  return x + y + v0;
}
long double t43(struct numbers *r, long double x, long double y) {
  long double v0 = (long double)y - (long double)r->i;
  long double v1 = (long double)r->d + (long double)0.5;
  for (i32 n = r->i & 7; n > 0; n--) x = x * 0.75f + (long double)v0;
  long double v3 = (long double)r->f + (long double)r->i;
  long double v4 = third((long double)0.5);
  if ((long double)v4 <= (long double)1.0) v3 = (long double)0.1f + (long double)2.0;
  long double v6 = (long double)r->s + (long double)v0;
  r->d = v6;
  return v3 + v4 + v6;
}
long double t44(struct numbers *r, long double x, long double y) {
  long double v0 = (long double)x - (long double)y;
  long double v1 = (long double)y + (long double)v0;
  r->d = v0;
  r->d = v1;
  return y + v0 + v1;
}
long double t45(struct numbers *r, long double x, long double y) {
  r->e = y;
  long double v1 = (long double)r->l / (long double)y;
  long double v2 = (long double)1e30L + (long double)r->e;
  r->d = v2;
  return y + v1 + v2;
}
long double t46(struct numbers *r, long double x, long double y) {
  long double v0 = (long double)r->l > (long double)r->f ? (long double)r->s : (long double)0.1L;
  for (i32 n = r->i & 7; n > 0; n--) v0 = v0 * 0.75f + (long double)1e-3L;
  long double v2 = (long double)1.0 - (long double)0.1f;
  long double v3 = (long double)y / (long double)v2;
  long double v4 = (long double)v0 != (long double)v3 ? (long double)r->e : (long double)x;
  long double v5 = (long double)v0 - (long double)r->e;
  r->d = v5;
  return v3 + v4 + v5;
}
long double t47(struct numbers *r, long double x, long double y) {
  r->s = (x > -1e4L && x < 1e4L ? x : 7.75L);
  long double v1 = (long double)y < (long double)y ? (long double)x : (long double)1.0;
  r->i = (y > -1e4L && y < 1e4L ? y : 7.75L);
  r->d = v1;
  return x + y + v1;
}
long double t48(struct numbers *r, long double x, long double y) {
  long double v0 = (long double)y < (long double)x ? (long double)r->s : (long double)r->i;
  long double v1 = (long double)y / (long double)0.1L;
  long double v2 = (long double)r->d * (long double)r->i;
  for (i32 n = r->i & 7; n > 0; n--) y = v1 * 1.5 + (long double)x;
  r->s = (y > -1e4L && y < 1e4L ? y : 7.75L);
  for (i32 n = r->i & 7; n > 0; n--) v2 = v2 * 0.5L + (long double)r->d;
  r->d = v2;
  return v0 + v1 + v2;
}
long double t49(struct numbers *r, long double x, long double y) {
  long double v0 = (long double)y - (long double)r->l;
  long double v1 = (long double)2.0 / (long double)r->s;
  r->d = v1;
  return y + v0 + v1;
}
