/* xref - masks of the sign for two doubles and for four floats (tests/native_x87.rs, #576)
   Copyright (c) 2026 Alexander Panasenko
   Contact: alex@prod.codes
   Author: https://prod.codes/about/
   Project: https://github.com/alex09x/xref
   SPDX-License-Identifier: MIT OR Apache-2.0 */
void vabs(double *p) { for (int i = 0; i < 2; i++) p[i] = __builtin_fabs(p[i]); }
void vneg(double *p) { for (int i = 0; i < 2; i++) p[i] = -p[i]; }
void fabs4(float *p) { for (int i = 0; i < 4; i++) p[i] = __builtin_fabsf(p[i]); }
