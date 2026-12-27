// xref - the fixture instances.x86_64.elf: names of generic and of nested Free Pascal classes (#501)
// Copyright (c) 2026 Alexander Panasenko
//
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//

/* Symbols in the form that Free Pascal 3.2.2 writes, with a made-up checksum, for the methods of
     TItems = class
       type TCursor = class function Next: Boolean; end;
       function Total: Int64;
     end;
     generic TList<T> = class
       type TEnumerator = class function MoveNext: Boolean; end;
       procedure Add(n: T);
     end;
   in a program Demo that uses TList<Int64>. */
#define METHOD(name) __asm__("P$DEMO$_$" name)

__attribute__((section("fpc.resources"), used)) static long resources;

struct list { long count, items[8]; };
struct cursor { struct list *list; long at; };

long total(struct list *l) METHOD("TITEMS_$__$$_TOTAL$$INT64");
char next(struct cursor *c) METHOD("TITEMS_$_TCURSOR_$__$$_NEXT$$BOOLEAN");
void add(struct list *l, long n) METHOD("TLIST$1$CRC5A3C21F7_$__$$_ADD$INT64");
char move_next(struct cursor *c) METHOD("TLIST$1$CRC5A3C21F7_$_TENUMERATOR_$__$$_MOVENEXT$$BOOLEAN");

long total(struct list *l) { long t = 0; for (long i = 0; i < l->count; i++) t += l->items[i]; return t; }
char next(struct cursor *c) { return ++c->at < 8; }
void add(struct list *l, long n) { l->items[l->count++] = n; }
char move_next(struct cursor *c) { return ++c->at < c->list->count; }

long report(struct list *l, struct cursor *c) {
    add(l, 7);
    if (move_next(c) && next(c)) return total(l);
    return 0;
}
