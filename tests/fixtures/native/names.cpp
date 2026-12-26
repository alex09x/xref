// xref - names that only the debug information has: templates, operators, destructors (#467)
// Copyright (c) 2026 Alexander Panasenko
//
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0

template <class T> struct List {
    T items[8]; long count;
    void add(T value) { items[count++] = value; }
    T sum() const { T s = 0; for (long i = 0; i < count; i++) s += items[i]; return s; }
    ~List() { count = 0; }
};
template <class T> T largest(const List<T> &list) {
    T best = list.items[0];
    for (long i = 1; i < list.count; i++) if (list.items[i] > best) best = list.items[i];
    return best;
}
struct Counter {
    long value;
    long twice() const { return value * 2; }
    Counter &operator+=(long n) { value += n; return *this; }
};

extern "C" long report(List<long> &numbers, Counter &counter, long n) {
    numbers.add(n);
    counter += numbers.sum();
    long r = largest(numbers) + counter.twice();
    numbers.~List();
    return r;
}
