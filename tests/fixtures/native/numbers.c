/* xref - functions that compute in floating point: scripts/roundtrip.py --numbers --source 80 7
   Copyright (c) 2026 Alexander Panasenko
   Contact: alex@prod.codes
   Author: https://prod.codes/about/
   Project: https://github.com/alex09x/xref
   SPDX-License-Identifier: MIT OR Apache-2.0 */
typedef unsigned char u8; typedef unsigned short u16; typedef unsigned u32; typedef unsigned long u64;
typedef signed char i8; typedef short i16; typedef int i32; typedef long i64;
__attribute__((noinline)) double half(double x) { return x * 0.5; }
__attribute__((noinline)) float least(float x, float y) { return x < y ? x : y; }
double t0(double x, double y) {
  double v0 = x / x;
  double v1 = x / 0.5;
  if (y < y) y = v0 * y;
  double v3 = x == v1 ? v1 : v1;
  return v0 + v1 + v3;
}
double t1(double x, double y) {
  double v0 = x + y;
  double v1 = y == y ? v0 : v0;
  double v2 = v1 + v1;
  double v3 = (i32)(v2 >= 0 && v2 < 1e6 ? v2 : 7) * 5;
  double v4 = y < y && v1 >= v1 ? y : v1;
  return v2 + v3 + v4;
}
double t2(double x, double y) {
  float v0 = (float)y - (float)3.0;
  double v1 = v0 - y;
  double v2 = v0 >= 1e-3 ? 100.0 : x;
  float v3 = (i64)((float)v1 >= 0 && (float)v1 < 1e6 ? (float)v1 : 3) + 5;
  double v4 = v2 >= x && 100.0 <= y ? v2 : y;
  return v2 + v3 + v4;
}
double t3(double x, double y) {
  float v0 = (float)y * (float)-1.25;
  float v1 = (float)2.0 + (float)x;
  float v2 = (float)x * (float)v0;
  float v3 = (float)0.0 - (float)0.0;
  return v1 + v2 + v3;
}
double t4(double x, double y) {
  double v0 = x * y;
  double v1 = x * y;
  float v2 = (float)v1 + (float)y;
  float v3 = (float)x - (float)y;
  float v4 = half((float)1e-3);
  float v5 = (i32)((float)v4 >= 0 && (float)v4 < 1e6 ? (float)v4 : 7) * 5;
  return v3 + v4 + v5;
}
double t5(double x, double y) {
  double v0 = half(y);
  float v1 = (float)y + (float)v0;
  float v2 = (float)v1 + (float)x;
  double v3 = x >= v2 ? 100.0 : v0;
  float v4 = (float)y >= (float)v0 ? (float)2.0 : (float)2.0;
  double v5 = v3 - x;
  return v3 + v4 + v5;
}
double t6(double x, double y) {
  double v0 = y - x;
  float v1 = (float)y == (float)y ? (float)v0 : (float)y;
  double v2 = v0 < v0 ? x : y;
  double v3 = y * y;
  return v1 + v2 + v3;
}
double t7(double x, double y) {
  double v0 = y <= x ? x : x;
  double v1 = __builtin_sqrt(0.5);
  if (y > y) v0 = 2.0 * y;
  float v3 = (u32)((float)y >= 0 && (float)y < 1e6 ? (float)y : 7) + 5;
  double v4 = -1.25 - v3;
  return v1 + v3 + v4;
}
double t8(double x, double y) {
  double v0 = 1e-3 + y;
  float v1 = (u32)((float)x >= 0 && (float)x < 1e6 ? (float)x : 3) ^ 5;
  double v2 = v0 * v0;
  return v0 + v1 + v2;
}
double t9(double x, double y) {
  if (y > y) x = y + x;
  double v1 = least(x, y);
  double v2 = (i64)(y >= 0 && y < 1e6 ? y : 3) ^ 5;
  return y + v1 + v2;
}
double t10(double x, double y) {
  float v0 = half((float)0.0);
  double v1 = half(v0);
  if ((float)0.5 <= (float)x) y = (float)v1 + (float)x;
  double v3 = (i32)(-1.25 >= 0 && -1.25 < 1e6 ? -1.25 : 3) * 5;
  double v4 = __builtin_sqrt(v3);
  double v5 = -(v3);
  return v3 + v4 + v5;
}
double t11(double x, double y) {
  if (y < y) x = -1.25 + x;
  float v1 = (float)2.0 >= (float)y ? (float)1e-3 : (float)y;
  double v2 = y * y;
  double v3 = least(v1, 0.5);
  return v1 + v2 + v3;
}
double t12(double x, double y) {
  double v0 = 100.0 * y;
  if ((float)y < (float)y) v0 = (float)y * (float)y;
  float v2 = (float)x >= (float)-1.25 ? (float)x : (float)y;
  if (y >= v0) y = v0 * v0;
  return y + v0 + v2;
}
double t13(double x, double y) {
  float v0 = __builtin_fabsf((float)x);
  double v1 = x - v0;
  double v2 = (i64)(v1 >= 0 && v1 < 1e6 ? v1 : 7) + 5;
  float v3 = (float)y < (float)y ? (float)v1 : (float)v0;
  double v4 = v1 / -1.25;
  return v2 + v3 + v4;
}
double t14(double x, double y) {
  double v0 = (i32)(x >= 0 && x < 1e6 ? x : 3) + 5;
  double v1 = 1e-3 + x;
  double v2 = y / y;
  if (y <= y) x = x + 1e-3;
  double v4 = v1 != y ? v0 : x;
  return v1 + v2 + v4;
}
double t15(double x, double y) {
  float v0 = (float)x <= (float)y ? (float)x : (float)x;
  double v1 = y / v0;
  float v2 = (float)v1 - (float)x;
  double v3 = v0 != x ? 3.0 : v2;
  return v1 + v2 + v3;
}
double t16(double x, double y) {
  double v0 = y * -1.25;
  if (x >= y) x = -1.25 * v0;
  if ((float)y >= (float)y) x = (float)y * (float)v0;
  double v3 = 0.5 <= v0 ? v0 : y;
  float v4 = (float)v0 + (float)3.0;
  return v0 + v3 + v4;
}
double t17(double x, double y) {
  if ((float)-1.25 < (float)y) y = (float)2.0 + (float)2.0;
  float v1 = (float)-1.25 / (float)x;
  double v2 = -(v1);
  double v3 = -1.25 <= y ? y : x;
  double v4 = v1 * y;
  return v2 + v3 + v4;
}
double t18(double x, double y) {
  double v0 = x + x;
  double v1 = 0.0 > y ? y : x;
  if ((float)x < (float)y) v0 = (float)v0 + (float)x;
  double v3 = y * 0.5;
  double v4 = -(v0);
  double v5 = __builtin_sqrt(v3);
  return v3 + v4 + v5;
}
double t19(double x, double y) {
  if (y >= x) y = 0.0 + x;
  double v1 = x > -1.25 ? y : x;
  double v2 = y * v1;
  double v3 = x / v2;
  return v1 + v2 + v3;
}
double t20(double x, double y) {
  double v0 = x >= 100.0 && x >= x ? x : x;
  double v1 = v0 > y && x < 0.0 ? v0 : 0.0;
  float v2 = least((float)v1, (float)v0);
  float v3 = (float)y / (float)v2;
  return v1 + v2 + v3;
}
double t21(double x, double y) {
  double v0 = y + x;
  float v1 = (float)3.0 - (float)v0;
  double v2 = half(1e-3);
  return v0 + v1 + v2;
}
double t22(double x, double y) {
  double v0 = y > 3.0 || -1.25 > y ? y : y;
  double v1 = y + y;
  return y + v0 + v1;
}
double t23(double x, double y) {
  double v0 = __builtin_fabs(y);
  if (y <= x) v0 = x * x;
  double v2 = __builtin_fabs(100.0);
  float v3 = __builtin_sqrtf((float)v0);
  double v4 = v3 / v3;
  double v5 = 2.0 * v2;
  return v3 + v4 + v5;
}
double t24(double x, double y) {
  if (y < y) x = y + x;
  double v1 = x - x;
  float v2 = (float)x / (float)1e-3;
  if ((float)v2 < (float)x) v1 = (float)x * (float)v1;
  float v4 = (u32)((float)v1 >= 0 && (float)v1 < 1e6 ? (float)v1 : 3) + 5;
  return v1 + v2 + v4;
}
double t25(double x, double y) {
  if (x > y) y = x + -1.25;
  double v1 = __builtin_sqrt(x);
  double v2 = v1 * v1;
  double v3 = half(1e-3);
  return v1 + v2 + v3;
}
double t26(double x, double y) {
  float v0 = __builtin_fabsf((float)x);
  if (y < 0.0) y = 100.0 + y;
  return x + y + v0;
}
double t27(double x, double y) {
  float v0 = (i32)((float)x >= 0 && (float)x < 1e6 ? (float)x : 7) + 5;
  float v1 = (float)x / (float)y;
  float v2 = (float)3.0 / (float)y;
  double v3 = x / v2;
  float v4 = (float)0.5 - (float)v0;
  return v2 + v3 + v4;
}
double t28(double x, double y) {
  double v0 = x > y ? y : y;
  double v1 = v0 <= y ? v0 : x;
  double v2 = (i32)(100.0 >= 0 && 100.0 < 1e6 ? 100.0 : 3) * 5;
  double v3 = 0.5 * x;
  float v4 = (float)x / (float)x;
  return v2 + v3 + v4;
}
double t29(double x, double y) {
  float v0 = (float)3.0 / (float)x;
  float v1 = (float)y > (float)1e-3 && (float)v0 >= (float)x ? (float)y : (float)x;
  double v2 = x / 2.0;
  double v3 = 100.0 / y;
  double v4 = y - y;
  return v2 + v3 + v4;
}
double t30(double x, double y) {
  float v0 = (float)y / (float)y;
  float v1 = (i32)((float)v0 >= 0 && (float)v0 < 1e6 ? (float)v0 : 7) * 5;
  float v2 = __builtin_fabsf((float)v0);
  double v3 = 0.5 * 1e-3;
  float v4 = __builtin_fabsf((float)0.0);
  return v2 + v3 + v4;
}
double t31(double x, double y) {
  double v0 = __builtin_fabs(y);
  double v1 = x < y ? y : 0.5;
  if ((float)y < (float)v0) v0 = (float)x * (float)y;
  return y + v0 + v1;
}
double t32(double x, double y) {
  double v0 = 2.0 > y && x <= 0.0 ? 2.0 : 0.0;
  double v1 = x >= y ? x : y;
  double v2 = half(x);
  double v3 = v0 != 3.0 ? x : v0;
  float v4 = (float)v3 - (float)v0;
  double v5 = y - v4;
  return v3 + v4 + v5;
}
double t33(double x, double y) {
  double v0 = x * 3.0;
  double v1 = -(y);
  double v2 = (u32)(100.0 >= 0 && 100.0 < 1e6 ? 100.0 : 3) ^ 5;
  float v3 = (float)v2 < (float)0.5 && (float)v1 < (float)y ? (float)v2 : (float)y;
  return v1 + v2 + v3;
}
double t34(double x, double y) {
  if (y >= 2.0) x = y * 2.0;
  double v1 = x != x ? 0.0 : 100.0;
  double v2 = y < v1 ? -1.25 : v1;
  double v3 = -(y);
  if (x > v3) x = y * 3.0;
  return v1 + v2 + v3;
}
double t35(double x, double y) {
  float v0 = (float)y >= (float)0.5 ? (float)x : (float)x;
  double v1 = y - y;
  if (y <= v1) v0 = v1 * 0.0;
  double v3 = __builtin_sqrt(v0);
  if (v1 < v3) v0 = y * 3.0;
  double v5 = x <= y ? 0.0 : 2.0;
  return v1 + v3 + v5;
}
double t36(double x, double y) {
  float v0 = (i64)((float)x >= 0 && (float)x < 1e6 ? (float)x : 3) ^ 5;
  double v1 = y <= x ? y : v0;
  double v2 = v0 + 100.0;
  double v3 = least(v2, v1);
  double v4 = x + v2;
  double v5 = 100.0 / v2;
  return v3 + v4 + v5;
}
double t37(double x, double y) {
  if ((float)x >= (float)x) y = (float)x + (float)y;
  float v1 = -((float)1e-3);
  double v2 = half(x);
  double v3 = v2 * y;
  float v4 = (float)x > (float)v1 || (float)x > (float)v2 ? (float)x : (float)v2;
  if (-1.25 < y) v3 = y * 2.0;
  return v2 + v3 + v4;
}
double t38(double x, double y) {
  if (-1.25 >= 1e-3) x = y * x;
  double v1 = x - x;
  double v2 = y + x;
  return y + v1 + v2;
}
double t39(double x, double y) {
  float v0 = (float)1e-3 * (float)100.0;
  if (2.0 <= y) x = x + v0;
  double v2 = half(x);
  return y + v0 + v2;
}
double t40(double x, double y) {
  float v0 = (float)100.0 / (float)x;
  double v1 = v0 / x;
  if ((float)v0 > (float)v1) v0 = (float)v1 + (float)-1.25;
  double v3 = 0.5 < v0 && x <= v1 ? 0.5 : v1;
  return v0 + v1 + v3;
}
double t41(double x, double y) {
  double v0 = (i64)(100.0 >= 0 && 100.0 < 1e6 ? 100.0 : 3) ^ 5;
  float v1 = (float)x + (float)x;
  if (v0 > v1) x = v1 * x;
  return y + v0 + v1;
}
double t42(double x, double y) {
  double v0 = y > x ? x : x;
  double v1 = __builtin_sqrt(y);
  return y + v0 + v1;
}
double t43(double x, double y) {
  double v0 = 0.0 / y;
  float v1 = (float)v0 + (float)2.0;
  float v2 = (float)y / (float)x;
  float v3 = (float)0.5 + (float)v2;
  float v4 = (float)x + (float)x;
  double v5 = 100.0 < 0.5 && v2 <= -1.25 ? 100.0 : -1.25;
  return v3 + v4 + v5;
}
double t44(double x, double y) {
  float v0 = (float)x / (float)y;
  double v1 = v0 > y ? y : y;
  double v2 = v1 >= v0 ? y : v0;
  double v3 = 3.0 / x;
  float v4 = (float)v1 / (float)x;
  return v2 + v3 + v4;
}
double t45(double x, double y) {
  float v0 = (float)y / (float)100.0;
  double v1 = v0 + y;
  double v2 = least(v0, v0);
  double v3 = v0 <= -1.25 ? v2 : v0;
  return v1 + v2 + v3;
}
double t46(double x, double y) {
  if (y <= 0.5) y = y * y;
  float v1 = half((float)y);
  float v2 = (float)v1 / (float)v1;
  double v3 = v1 <= x ? v1 : x;
  float v4 = (float)v1 * (float)v3;
  float v5 = (float)-1.25 + (float)v4;
  return v3 + v4 + v5;
}
double t47(double x, double y) {
  double v0 = (i32)(x >= 0 && x < 1e6 ? x : 3) * 5;
  float v1 = (float)100.0 > (float)x && (float)y < (float)x ? (float)100.0 : (float)x;
  double v2 = -1.25 - 100.0;
  float v3 = (float)x / (float)x;
  float v4 = (float)v1 + (float)x;
  return v2 + v3 + v4;
}
double t48(double x, double y) {
  float v0 = half((float)y);
  float v1 = (float)x + (float)y;
  double v2 = x * 3.0;
  return v0 + v1 + v2;
}
double t49(double x, double y) {
  float v0 = (float)y + (float)y;
  double v1 = __builtin_sqrt(x);
  double v2 = y <= v0 ? v1 : y;
  double v3 = v1 == v0 ? v1 : v0;
  double v4 = y / 0.5;
  return v2 + v3 + v4;
}
double t50(double x, double y) {
  float v0 = -((float)x);
  if ((float)0.0 >= (float)x) y = (float)x * (float)x;
  return x + y + v0;
}
double t51(double x, double y) {
  double v0 = (i64)(0.0 >= 0 && 0.0 < 1e6 ? 0.0 : 3) ^ 5;
  float v1 = __builtin_sqrtf((float)y);
  double v2 = __builtin_sqrt(x);
  double v3 = __builtin_sqrt(100.0);
  float v4 = (float)0.5 < (float)0.0 && (float)x < (float)100.0 ? (float)0.5 : (float)100.0;
  return v2 + v3 + v4;
}
double t52(double x, double y) {
  double v0 = 1e-3 - -1.25;
  double v1 = y != y ? v0 : v0;
  return y + v0 + v1;
}
double t53(double x, double y) {
  float v0 = (float)y - (float)x;
  float v1 = (float)x + (float)x;
  double v2 = -(v1);
  float v3 = (float)y - (float)y;
  if ((float)-1.25 < (float)0.5) x = (float)x * (float)y;
  return v1 + v2 + v3;
}
double t54(double x, double y) {
  double v0 = x + y;
  double v1 = -1.25 != v0 ? v0 : x;
  if (v0 > x) x = v0 + x;
  double v3 = least(y, 100.0);
  return v0 + v1 + v3;
}
double t55(double x, double y) {
  double v0 = -(x);
  float v1 = half((float)1e-3);
  double v2 = y >= y || v1 > x ? y : x;
  double v3 = (u32)(v2 >= 0 && v2 < 1e6 ? v2 : 7) * 5;
  double v4 = y != 2.0 ? x : v2;
  return v2 + v3 + v4;
}
double t56(double x, double y) {
  float v0 = (float)y + (float)y;
  double v1 = (i32)(v0 >= 0 && v0 < 1e6 ? v0 : 7) * 5;
  if ((float)y >= (float)v1) v0 = (float)y + (float)v0;
  float v3 = (float)y != (float)y ? (float)x : (float)v0;
  return v0 + v1 + v3;
}
double t57(double x, double y) {
  double v0 = y >= y ? x : x;
  float v1 = (float)v0 + (float)v0;
  return y + v0 + v1;
}
double t58(double x, double y) {
  float v0 = (float)x * (float)x;
  double v1 = x - x;
  float v2 = (float)v0 + (float)v0;
  double v3 = v0 * x;
  float v4 = (float)1e-3 / (float)v0;
  return v2 + v3 + v4;
}
double t59(double x, double y) {
  double v0 = y == y ? 1e-3 : x;
  double v1 = y < 0.5 ? x : y;
  return y + v0 + v1;
}
double t60(double x, double y) {
  double v0 = 1e-3 - y;
  float v1 = (float)v0 != (float)x ? (float)x : (float)y;
  return y + v0 + v1;
}
double t61(double x, double y) {
  double v0 = y >= y && y > x ? y : x;
  float v1 = __builtin_sqrtf((float)y);
  if (0.5 > 0.0) y = x + v0;
  if (v0 <= y) v1 = v1 * v0;
  double v4 = least(2.0, x);
  return v0 + v1 + v4;
}
double t62(double x, double y) {
  if (x < y) x = y * x;
  float v1 = (float)y * (float)x;
  float v2 = (float)y * (float)x;
  float v3 = __builtin_fabsf((float)x);
  float v4 = (float)v3 + (float)x;
  float v5 = (float)v1 >= (float)v2 ? (float)x : (float)v1;
  return v3 + v4 + v5;
}
double t63(double x, double y) {
  double v0 = x - y;
  double v1 = v0 - x;
  if ((float)y >= (float)v0) v0 = (float)-1.25 * (float)v0;
  float v3 = (float)v0 >= (float)v1 ? (float)v0 : (float)y;
  if (x <= v3) y = y + v3;
  float v5 = least((float)v3, (float)y);
  return v1 + v3 + v5;
}
double t64(double x, double y) {
  double v0 = 0.5 + x;
  double v1 = y >= 1e-3 && 0.5 > y ? y : y;
  double v2 = v0 - v1;
  double v3 = v1 - 2.0;
  float v4 = (float)v3 + (float)v1;
  return v2 + v3 + v4;
}
double t65(double x, double y) {
  if (y < y) y = x * y;
  if ((float)y < (float)0.5) x = (float)x + (float)x;
  return x + y;
}
double t66(double x, double y) {
  double v0 = -(x);
  float v1 = (float)v0 <= (float)v0 ? (float)v0 : (float)100.0;
  if (y <= 2.0) v0 = v0 + x;
  double v3 = v0 / v0;
  float v4 = -((float)v0);
  float v5 = (float)v0 + (float)v4;
  return v3 + v4 + v5;
}
double t67(double x, double y) {
  float v0 = (i64)((float)0.5 >= 0 && (float)0.5 < 1e6 ? (float)0.5 : 3) * 5;
  float v1 = __builtin_fabsf((float)y);
  return y + v0 + v1;
}
double t68(double x, double y) {
  if (y <= x) y = 0.0 + y;
  double v1 = y / x;
  return x + y + v1;
}
double t69(double x, double y) {
  if ((float)1e-3 >= (float)0.5) x = (float)y * (float)0.0;
  double v1 = __builtin_fabs(y);
  float v2 = (float)v1 - (float)v1;
  return y + v1 + v2;
}
double t70(double x, double y) {
  double v0 = 3.0 <= x ? y : x;
  float v1 = (float)3.0 > (float)y ? (float)v0 : (float)x;
  double v2 = v0 >= 1e-3 ? v0 : v0;
  double v3 = __builtin_fabs(3.0);
  double v4 = -(x);
  double v5 = v1 >= v1 || v1 >= x ? v1 : x;
  return v3 + v4 + v5;
}
double t71(double x, double y) {
  float v0 = (i64)((float)x >= 0 && (float)x < 1e6 ? (float)x : 3) + 5;
  double v1 = half(x);
  float v2 = (float)100.0 + (float)v1;
  return v0 + v1 + v2;
}
double t72(double x, double y) {
  double v0 = x * y;
  float v1 = (float)1e-3 * (float)y;
  double v2 = v0 - 1e-3;
  return v0 + v1 + v2;
}
double t73(double x, double y) {
  float v0 = (float)y >= (float)x ? (float)y : (float)x;
  double v1 = v0 + y;
  double v2 = x >= x ? -1.25 : y;
  double v3 = __builtin_sqrt(v0);
  double v4 = x != -1.25 ? v0 : v1;
  return v2 + v3 + v4;
}
double t74(double x, double y) {
  if (2.0 <= y) x = x * 0.0;
  double v1 = 2.0 / 1e-3;
  double v2 = __builtin_sqrt(v1);
  double v3 = 0.5 / y;
  double v4 = x - v1;
  return v2 + v3 + v4;
}
double t75(double x, double y) {
  double v0 = 0.0 + 100.0;
  double v1 = y * y;
  double v2 = 0.0 / v1;
  return v0 + v1 + v2;
}
double t76(double x, double y) {
  double v0 = y * x;
  double v1 = -(x);
  return y + v0 + v1;
}
double t77(double x, double y) {
  double v0 = x - x;
  double v1 = x + 1e-3;
  if (y < y) v1 = y * v0;
  return y + v0 + v1;
}
double t78(double x, double y) {
  float v0 = (float)x * (float)x;
  double v1 = v0 + y;
  if (v1 > y) y = y + v0;
  double v3 = -(x);
  float v4 = __builtin_sqrtf((float)x);
  float v5 = (float)v4 >= (float)0.5 ? (float)v4 : (float)v1;
  return v3 + v4 + v5;
}
double t79(double x, double y) {
  double v0 = (u32)(x >= 0 && x < 1e6 ? x : 3) * 5;
  if ((float)v0 >= (float)v0) y = (float)v0 + (float)y;
  double v2 = -(3.0);
  if (v2 >= v2) x = y * v2;
  double v4 = v2 / y;
  double v5 = y - v4;
  return v2 + v4 + v5;
}
