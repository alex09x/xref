/*
 * xref - fixture for the signs and widths of comparisons, shifts and divisions on arm64
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

struct sample {
  int level;
  unsigned count;
  unsigned bits;
  float weight;
};

int kind;

/* `sub w8, w8, #58; cmn w8, #11; b.hi` */
int digit(const signed char *s) {
  if ((unsigned)(*s - '0') > 9)
    kind = 1;
  return 0;
}

unsigned long graphs(const unsigned char *s) {
  unsigned long n = 0;
  while ((unsigned char)(s[n] - 32) <= 94)
    n++;
  return n;
}

/* Two fields of one type each way. */
int low(const struct sample *s) { return s->level < 5 ? kind : 2; }
int few(const struct sample *s) { return s->count < 5 ? kind : 2; }
int below(const struct sample *s) { return s->level < 0 ? kind : 2; }

int halve(const struct sample *s) { return s->level >> 3; }
unsigned divide(const struct sample *s, int by) { return s->level / by; }
unsigned share(const struct sample *s, unsigned by) { return s->count / by; }

/* `sbfx w0, w8, #4, #6` */
int field(const struct sample *s) { return (int)(s->bits << 22) >> 26; }

/* `ccmp`: one of three, and a fourth on top. */
int either(int a, int b, int c) { return (a == 1 || b == 2) && c > 7 ? kind : 2; }

/* A NaN goes the other way. */
int heavy(const struct sample *s, float limit) { return !(s->weight <= limit) ? kind : 2; }
int light(const struct sample *s, float limit) {
  if (s->weight < limit)
    kind = 3;
  return 0;
}
