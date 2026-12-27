/*
 * xref - fixture for instructions that read a part of a register (#523, #524)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

unsigned long total;
int kind;

/* `cmp edi, 5` and `cmp w0, #5` */
int low_half(unsigned long x) {
  total = x;
  return (unsigned)x < 5 ? 1 : 2;
}

/* `cmp cl, 7; setne al; inc eax` */
int low_byte(const unsigned *p) {
  unsigned v = *p;
  total = v;
  return (unsigned char)v == 7 ? 1 : 2;
}

/* The shift takes the low half, too. */
unsigned halve_low(unsigned long x) {
  total = x;
  return (unsigned)x >> 1;
}

unsigned divide_low(unsigned long x) {
  total = x;
  return (unsigned)x / 7;
}

/* A byte is no longer than the comparison. */
int byte(const unsigned char *p) {
  if (*p == 7)
    kind = *p;
  return 0;
}

extern int measure(const char *text);

/* Only the low half of the result is read. */
int long_text(const char *text) {
  int length = measure(text);
  if (length > 80)
    kind = length;
  return 0;
}

int measure(const char *text) {
  int n = 0;
  while (text[n])
    n++;
  return n;
}
