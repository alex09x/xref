/* xref - functions with nested control flow and a structure behind a pointer: scripts/roundtrip.py --flow-memory
   --source 250 with the seeds 1 to 25; each of these functions showed a fault of a listing (#624)
   Copyright (c) 2026 Alexander Panasenko
   Contact: alex@prod.codes
   Author: https://prod.codes/about/
   Project: https://github.com/alex09x/xref
   SPDX-License-Identifier: MIT OR Apache-2.0 */
#pragma clang diagnostic ignored "-Weverything"
typedef unsigned char u8; typedef unsigned short u16; typedef unsigned u32; typedef unsigned long u64;
typedef signed char i8; typedef short i16; typedef int i32; typedef long i64;
struct pair { u64 f; i64 g; };
struct record { u8 a; i8 b; i16 c; u32 d; i32 e; struct pair p; u32 h[4]; };
__attribute__((noinline)) u64 total(const struct record *r) { return r->a + r->d * 3ul + r->p.f + r->p.g + r->h[3]; }
__attribute__((noinline)) u64 mix(u64 a, u64 b) { return a * 3 + (b ^ a >> 7); }
__attribute__((noinline)) u32 low(u32 a, i32 b) { return a / 3 - b; }
__attribute__((noinline)) u64 sign(i64 a) { return a < 0 ? -a : a >> 1; }
u64 t0(struct record *r, u64 a) {
    u8 x = r->p.f;
    i32 y = r->c;
    u64 z = r->b;
    switch (z & 7) {
    case 4:
        switch (x & 7) {
        case 4:
            y = z - z;
            z += y & z;
            break;
        case 5:
            r->e /= 100;
        case 0:
            z ^= (i16)r->b & (u32)a;
            x += r->p.f;
            break;
        case 7:
            z = mix(z, x);
            x -= ((u32)r->h[y & 3] <= (u32)r->h[0]) ? (u8)a : z;
            break;
        case 3:
            y += z | z;
            break;
        case 6:
            x = ((i16)a + 7) / 125;
            y ^= (100 >> 2) % 86400;
            return y + z;
        default: break;
        }
        r->d = (z + y) % 60;
        break;
    case 1:
        x += r->h[2];
        y += (u32)r->h[z & 3] ^ 255;
        break;
    case 2:
        y += (u32)r->h[0] | y;
        switch (x & 15) {
        case 2:
            r->h[x & 3] = (u8)r->h[1] / 641;
            break;
        case 0:
            x = low((i64)r->h[1], 11);
            z = ((u8)r->a == 255) ? (u32)r->h[0] : (u32)r->h[3];
            break;
        case 3:
            x += x - (i16)r->h[0];
            break;
        case 5:
            z += (i32)r->p.g & (u32)r->d;
            y = 65535 / 5;
            break;
        default: break;
        }
        break;
    default: break;
    }
    r->a += ((i16)a != (u32)r->h[z & 3]) ? 7 : (i32)r->a;
    y = (i16)r->d / 86400;
    if (11 < (i16)r->h[1]) {
        r->h[1] = (y + (u8)r->e) / 3;
        if ((u8)r->h[1] != 1) {
            y = y * x;
            r->b = 255 - (u32)r->e;
        }
    } else {
        r->b -= low((u8)r->c, 11);
    }
    return x + y;
}
u64 t1(struct record *r, u64 a) {
    i16 x = r->d;
    i32 y = r->d;
    i16 z = a;
    switch (x & 7) {
    case 8:
        y = 11 / 641;
    case 9:
        if (low((u8)r->d, 11) < x) {
            y = mix(65535, x);
            z = x & (u8)r->a;
        } else {
            x += x & 65535;
        }
        switch (z & 15) {
        case 0:
            y -= x & 3;
            z = (y + (u32)r->c) % 13;
        case 2:
            y = ((u32)r->b == y) ? z : (u8)r->h[z & 3];
            break;
        case 4:
            z -= (i32)r->h[3] | 1;
            return x + (u32)r->h[x & 3];
        default: break;
        }
        break;
    case 4:
        switch (x & 15) {
        case 6:
            x -= x + x;
            r->h[3] = (100 + 3) / 10;
        case 2:
            y += r->p.f;
        case 3:
            x += r->p.f;
            break;
        case 5:
            y ^= (255 + z) / 100;
        case 8:
            r->h[0] -= (y >= (u32)r->d) ? y : x;
            break;
        case 0:
            y += low((u8)r->c, x);
            z ^= (y < y) ? (i16)r->h[z & 3] : y;
            break;
        case 9:
            y += y - y;
            x = ((u32)a >> 2) % 7;
            break;
        case 7:
            x = ((i32)r->d == x) ? 2 : z;
            y = (x + x) / -7;
        default: break;
        }
        switch (z & 15) {
        case 0:
            z = 1 / 11;
            break;
        case 6:
            z = (x < (u32)r->h[3]) ? x : z;
            break;
        case 5:
            x ^= (u32)r->h[z & 3] * y;
            break;
        case 7:
            r->e += (i32)r->c % 11;
            break;
        case 3:
            x ^= (i16)r->c % 5;
            break;
        case 1:
            z += 7 | (i64)r->e;
        default:
            x += sign(z);
            y = (i32)r->h[0] & x;
        }
        break;
    case 5:
        switch (x & 7) {
        case 0:
            y ^= z % 3;
            x ^= x ^ 65535;
            break;
        case 6:
            z ^= ((u8)r->h[0] < x) ? y : (u32)r->h[3];
            z += (low(x, (u32)r->h[1]) == y) ? z : x;
        case 7:
            z ^= (u32)r->p.f / 60;
            return y + x;
        case 3:
            z ^= 3 | y;
            x = (i16)r->a - y;
            break;
        case 1:
            y -= mix((u8)r->p.f, x);
        case 8:
            x = x - (u32)r->p.f;
            break;
        case 2:
            x = 100 % 13;
        case 5:
            r->p.f -= mix((i32)r->p.f, 4096);
            break;
        default:
            y = z / 641;
        }
        switch (x & 15) {
        case 3:
            z += r->h[2];
            break;
        case 0:
            z += (i16)r->h[0] << 6;
            break;
        case 1:
            r->b = x * x;
            break;
        default:
            y -= ((u32)r->c >> 3) % -7;
            r->h[x & 3] += z >> 2;
        }
        break;
    case 1:
        r->e += low(x, (i32)r->e);
        x -= x + (u32)r->h[0];
        break;
    case 0:
        if ((i64)r->h[1] != y) {
            y += (u32)r->p.f % 11;
        } else {
            z = (z + (u8)r->c) / 60;
        }
        break;
    case 2:
        if ((u8)r->h[0] == x) {
            x ^= (i64)r->h[x & 3] / -7;
        }
    case 7:
        x /= 3;
        r->a -= x << 5;
        break;
    default: break;
    }
    if ((u32)r->d == 3) {
        r->p.f ^= (i16)r->h[0] / 13;
        r->h[z & 3] = (100 + x) / 6;
    }
    return x + y;
}
u64 t2(struct record *r, u64 a) {
    i32 x = r->p.f;
    u64 y = r->b;
    u32 z = a;
    for (u32 i1 = 0; i1 < (x & 3); i1++) {
        y = (y >> 4) / 86400;
        if (2 < 1) {
            x = (u32)r->e >> 3;
        } else {
            r->h[z & 3] ^= low((u8)a, (i32)r->p.f);
            r->p.f /= 3;
        }
        if ((u32)r->p.f == (u32)r->h[x & 3]) break;
        y -= y << 3;
    }
    for (u32 i2 = 0; i2 < (z & 7); i2++) {
        if (z >= (i64)r->e) goto out;
        x ^= y - z;
        if ((i16)r->a < x) continue;
        x = (x + 4096) / 3;
        x = sign(x);
    }
    y = low((u32)r->h[3], (i32)r->h[y & 3]);
    y ^= x - x;
out:
    x = (i32)r->p.f - x;
    return x + y;
}
u64 t3(struct record *r, u64 a) {
    i64 x = r->e;
    i32 y = r->p.f;
    i32 z = r->p.f;
    if ((u8)r->c > z) {
        x = mix((u32)r->d, (u32)r->b);
    } else {
        r->p.f = sign(z);
    }
    x /= 7;
    return x + y;
}
u64 t4(struct record *r, u64 a) {
    i32 x = r->p.f;
    u8 y = r->e;
    i64 z = r->p.f;
    switch (y & 15) {
    case 3:
        switch (x & 7) {
        case 2:
            y -= ((u32)r->h[x & 3] <= x) ? (i16)r->a : y;
            y = mix(255, z);
            break;
        case 5:
            y += z ^ z;
            break;
        case 0:
            r->p.g += y - 11;
            y -= mix(z, z);
            break;
        case 1:
            z = y / 125;
            break;
        default:
            x -= ((u32)r->c > 1) ? 3 : y;
            r->a += z / 3600;
        }
        z -= mix(x, z);
        return x + z;
    case 2:
        r->a /= 3;
        break;
    case 1:
        switch (x & 7) {
        case 2:
            y ^= (x > 100) ? 65535 : y;
            break;
        case 3:
            y -= z + y;
            break;
        case 1:
            y = (i16)r->d - 2;
            y = 1 & z;
            break;
        default: break;
        }
        break;
    case 4:
        y += r->p.f;
        r->h[0] -= 7 / 6;
        break;
    default: break;
    }
    if (x < x) {
        r->p.f ^= ((u32)r->h[x & 3] == z) ? (u32)r->h[1] : z;
    }
    return z / 10;
}
u64 t5(struct record *r, u64 a) {
    u32 x = a >> 7;
    i16 y = r->d;
    u32 z = r->c;
    x += total(r);
    y += r->p.f;
    if (y != (u32)r->h[1]) goto out;
    r->d += (y < x) ? y : y;
out:
    x = (2 > (u32)r->h[3]) ? (i64)r->h[x & 3] : (i16)r->e;
    return (u64)x * y + z;
}
u64 t6(struct record *r, u64 a) {
    i32 x = r->b;
    u64 y = a >> 7;
    i32 z = r->d;
    switch (x & 3) {
    case 2:
        r->h[1] = (2 >> 8) / 60;
        z += y % 16;
        break;
    case 5:
        y = ((u8)a >> 6) / 6;
        break;
    case 3:
        r->h[0] /= 10;
        r->d = ((i32)r->a <= z) ? (i64)r->e : (i16)r->p.f;
        break;
    case 1:
        if (z <= x) {
            x = (i64)r->h[x & 3] + x;
            z ^= (y <= z) ? (u8)a : (i64)r->p.g;
        } else {
            y ^= 1 / 7;
            r->h[z & 3] ^= (x <= (i16)a) ? (i64)r->e : 2;
        }
        break;
    default: break;
    }
    r->p.f -= sign(z);
    return (u64)x * y + z;
}
u64 t7(struct record *r, u64 a) {
    u64 x = r->p.f;
    i64 y = r->p.f;
    u32 z = a;
    for (u32 i1 = 0; i1 < (x & 3); i1++) {
        y -= (z == (i32)a) ? (u8)r->h[z & 3] : 11;
        switch (x & 7) {
        case 6:
            z += (low(x, (i16)a) > x) ? (i32)r->h[0] : 4096;
            break;
        case 7:
            z ^= ((i64)r->b >> 3) / 10;
            return z + y;
        case 0:
            z = mix(x, z);
            break;
        case 4:
            r->d = (i64)r->e | (u32)r->h[x & 3];
            break;
        case 3:
            y ^= (u32)r->b / 5;
            y = ((i16)r->h[1] >> 3) % 6;
            break;
        case 1:
            z += total(r);
            z -= z / 3;
        case 2:
            z = z % 16;
            break;
        case 8:
            r->p.g /= 7;
            break;
        default:
            r->b /= 10;
        }
        if (low(x, y) == y) continue;
        z += (u32)r->h[3] & (u32)r->h[3];
    }
    if (255 <= (u32)r->h[x & 3]) {
        if ((i64)r->h[x & 3] > (i64)r->p.g) {
            z ^= x + 255;
        } else {
            z = ((i16)r->h[y & 3] + (i16)r->h[z & 3]) / 125;
        }
        r->h[x & 3] /= 11;
    }
    return x ^ z;
}
u64 t8(struct record *r, u64 a) {
    i32 x = r->c;
    u64 y = r->c;
    u64 z = a >> 7;
    r->c = (i32)r->d % 6;
    for (u32 i1 = 0; i1 < (y & 3); i1++) {
        z += total(r);
        if (y > (u8)r->p.g) {
            x ^= z + 4096;
        } else {
            z = z << 1;
        }
        if ((i32)r->h[z & 3] != (i32)r->e) continue;
        x = 3 & (u32)r->d;
    }
    return x + y;
}
