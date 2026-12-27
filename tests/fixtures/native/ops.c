// xref - the fixture ops.x86_64.so and ops.aarch64.so: calls through tables of functions and to other libraries
// Copyright (c) 2026 Alexander Panasenko
//
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//
// #484 and #489.

struct stream;
struct stream_ops {
    long (*close)(struct stream *s);
    long (*read)(struct stream *s, void *buffer, long size);
    long (*seek)(struct stream *s, long offset);
};
struct stream { const struct stream_ops *ops; };

long read_pair(struct stream *s, void *first, void *second) {
    long n = s->ops->read(s, first, 8);
    return n + s->ops->read(s, second, 8);
}

long rewind(struct stream *s) { return s->ops->seek(s, 0) == 0; }

long finish(struct stream *s) { return s->ops->close(s) == 0; }

long load(long file, void *buffer, long size);    /* from another library */

long load_header(long file, void *buffer) { return load(file, buffer, 16) == 16; }

struct player;
struct player_ops {
    void (*mix)(struct player *p, double left, double right);
    double (*level)(struct player *p, long channel);
};
struct player { const struct player_ops *ops; };
struct room { struct player *player; double peak; };

void set(struct room *r, double volume, double balance) {
    struct player *p = r->player;
    p->ops->mix(p, volume * balance, volume * (1 - balance));
    r->peak = 0;
}

void meter(struct room *r) {
    struct player *p = r->player;
    r->peak = p->ops->level(p, 2);
}

double convert(double value, long unit);    /* from another library */

double peak_in(const struct room *r) { return convert(r->peak, 3) + 1; }
