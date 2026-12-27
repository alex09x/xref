// xref - the ELF fixture queue.x86_64.elf: a loop that sets the value for its next pass at its end
// Copyright (c) 2026 Alexander Panasenko
//
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//
// `xref slice` to a call in a loop (#477). build.sh builds it; the tests read it and never run it.

struct job { long id, size; struct job *next; };

long sent, bytes;

void send(long id, long size) { sent += id; bytes += size; }
void report(long count) { sent = count; }

struct job *take(struct job *last) { return last->size > 9 ? last->next : last->next->next; }

void drain(struct job *job) {
    long count = 0;
    while (job) {
        send(job->id, job->size);
        count += job->size;
        job = take(job);
    }
    report(count);
}
