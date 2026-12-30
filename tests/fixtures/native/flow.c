/* xref - functions with nested control flow: scripts/roundtrip.py --flow --source 250 with the seeds 1 to 583; each of
   these functions showed a fault of a listing (#617 to #622, #624)
   Copyright (c) 2026 Alexander Panasenko
   Contact: alex@prod.codes
   Author: https://prod.codes/about/
   Project: https://github.com/alex09x/xref
   SPDX-License-Identifier: MIT OR Apache-2.0 */
#pragma clang diagnostic ignored "-Weverything"
typedef unsigned char u8; typedef unsigned short u16; typedef unsigned u32; typedef unsigned long u64;
typedef signed char i8; typedef short i16; typedef int i32; typedef long i64;
__attribute__((noinline)) u64 mix(u64 a, u64 b) { return a * 3 + (b ^ a >> 7); }
__attribute__((noinline)) u32 low(u32 a, i32 b) { return a / 3 - b; }
__attribute__((noinline)) u64 sign(i64 a) { return a < 0 ? -a : a >> 1; }
u64 t0(u64 a, u64 b) {
    i32 x = a ^ b;
    u8 y = b * 3;
    u32 z = a ^ b;
    if (255 <= (i32)b) {
        y -= z + y;
        y = (low(y, 255) > 11) ? x : (i16)b;
    } else {
        switch (z & 7) {
        case 7:
            x = x & y;
        case 2:
            x = low(x, (u32)a);
            break;
        case 3:
            z += low(11, y);
            y = 65535 >> 4;
            break;
        case 4:
            y = (u8)a << 2;
            z ^= y & z;
            break;
        case 0:
            x -= z & x;
            x = z - (i32)b;
        case 5:
            y ^= (z > z) ? y : z;
            break;
        default: break;
        }
        z = (100 >> 8) / 125;
    }
    z -= (z >> 2) / 3;
    x -= 4096 / 641;
    switch (z & 3) {
    case 1:
        if (z < z) {
            x += x % 10;
            x = low(y, 65535);
        }
        break;
    case 4:
        if (y > x) goto out;
        y /= 3;
    case 3:
        z = 3 * z;
        for (u32 i1 = 0; i1 < (y & 7); i1++) {
            x -= (low(x, x) == 3) ? z : z;
            y = 4096 & 11;
            if (low(x, x) == x) break;
            z ^= (x > z) ? y : z;
            x ^= x % -7;
        }
        break;
    case 6:
        y /= 3;
        x ^= x >> 1;
        break;
    case 5:
        z /= 7;
        for (u32 i2 = 0; i2 < (z & 3); i2++) {
            z = (low(255, 7) < z) ? z : x;
            if (x > y) continue;
            z += sign(y);
            y -= x & 7;
        }
        break;
    case 2:
        y /= 10;
        break;
    case 7:
        z = (i32)b + z;
        return y + 7;
    case 9:
        switch (z & 15) {
        case 0:
            z += z / 6;
            z -= (z == 65535) ? 11 : z;
            break;
        case 5:
            x -= x + z;
            x = 100 - x;
            break;
        case 4:
            x ^= (y >= z) ? 4096 : z;
            z = y + z;
            break;
        case 2:
            y = mix(4096, z);
            break;
        default: break;
        }
        x /= 10;
        return x + z;
    default: break;
    }
out:
    z = z - y;
    return x + y;
}
u64 t1(u64 a, u64 b) {
    u8 x = b;
    u8 y = b;
    i64 z = b;
    for (u32 i1 = 0; i1 < (y & 7); i1++) {
        z += 255 - z;
        switch (y & 15) {
        case 6:
            y = ((i16)b <= 255) ? x : y;
            break;
        case 3:
            x = (1 + z) / 3600;
            y += (11 >> 4) / 3600;
            break;
        case 5:
            x = (x >> 6) % 3600;
            break;
        case 2:
            x ^= 65535 * 255;
            x ^= (z == y) ? 11 : x;
            break;
        case 0:
            z += (x >> 8) % 7;
        case 1:
            y = y & 1;
        default: break;
        }
        if (low(x, 2) == y) continue;
        y -= (y <= y) ? x : z;
        z ^= sign(x);
    }
    switch (x & 7) {
    case 2:
        x /= 3;
        z = z ^ (i32)b;
        return y + (u32)a;
    case 6:
        switch (y & 15) {
        case 0:
            y = (x + y) / -7;
            y += (z >= (i32)b) ? z : 4096;
            break;
        case 3:
            y = 2 << 6;
            x = (x >> 5) / 11;
            break;
        case 4:
            x = low(y, 3);
            y += y & (i16)b;
        default:
            z ^= ((i32)b >> 1) / 3;
        }
        z /= 365;
    case 3:
        z ^= 11 >> 1;
        if ((i16)b > x) {
            y -= (1 >= 4096) ? 7 : x;
        }
    case 5:
        if (255 > z) goto out;
        if (x < z) {
            y ^= z - x;
        }
        break;
    case 1:
        if (low(z, x) < z) goto out;
        return z + y;
    default:
        if (z > x) goto out;
        x = (low(z, y) < y) ? y : z;
    }
    for (u32 i2 = 0; i2 < (z & 3); i2++) {
        y -= (z < 1) ? z : y;
        if (z < y) break;
        x = y | 4096;
        y += x / 10;
    }
    if (low(7, x) == z) {
        y += x + y;
        switch (z & 15) {
        case 9:
            y += x - z;
            break;
        case 8:
            y = x / 1000;
            y ^= mix(y, z);
            break;
        case 0:
            z += sign(x);
            y = 1 * 1;
        case 4:
            x = ((i32)b == x) ? y : x;
            break;
        case 7:
            z = y / 641;
            break;
        case 1:
            z -= z << 6;
            x -= low(x, z);
            break;
        case 6:
            z -= (y != (i16)b) ? x : x;
            x ^= z % 6;
            return x + 100;
        case 3:
            x = x % 11;
            z -= y / -7;
        default: break;
        }
    } else {
        if (x != x) {
            y = z | z;
            y += (y >> 1) % 3600;
        } else {
            z -= y / 13;
        }
    }
out:
    y = (i16)b & 3;
    return x;
}
u64 t2(u64 a, u64 b) {
    u64 x = a ^ b;
    i32 y = b * 3;
    i32 z = a;
    switch (z & 3) {
    case 1:
        y += z ^ x;
        switch (z & 15) {
        case 1:
            x = (u32)a + 7;
            return y + z;
        case 0:
            z = (i16)b >> 3;
            break;
        case 3:
            z = x << 3;
            z -= x - 255;
            break;
        case 2:
            z ^= y << 1;
            x += (x + y) / 3;
            break;
        case 6:
            z += (11 >> 6) / 11;
            z = z * (i16)b;
            break;
        default:
            x += y ^ z;
            x = x & x;
        }
    case 5:
        if (y != (i16)b) {
            y = (i16)b >> 2;
        }
    case 3:
        for (u32 i1 = 0; i1 < (z & 7); i1++) {
            z = (z >> 1) % 100;
            x += (x + y) % 125;
            if (z <= y) continue;
            x = z << 4;
        }
    case 9:
        z ^= ((u8)a != x) ? y : 1;
    case 6:
        if ((u32)a > x) {
            x = (255 == z) ? y : x;
            y = (y != y) ? 11 : z;
        } else {
            z = 100 / 641;
            y = mix(y, y);
        }
        if (z != y) {
            y = ((i16)b + y) / 641;
            z -= (x >> 6) / 16;
        } else {
            x = 2 ^ x;
            y += ((i32)b <= 2) ? z : x;
        }
    case 7:
        z = 2 ^ z;
        switch (x & 15) {
        case 2:
            z -= mix(y, z);
        case 0:
            y = ((u32)a + x) % 3600;
            y = x >> 6;
        case 3:
            y -= (u8)a & x;
        case 4:
            y = z / 13;
            break;
        case 8:
            x -= z + y;
            z = mix(y, 255);
            break;
        case 1:
            x = z ^ 4096;
            y ^= (y == z) ? z : x;
        case 5:
            y = y << 4;
            break;
        case 9:
            x = (4096 >> 8) / 6;
            break;
        default: break;
        }
    case 4:
        x /= 100;
        switch (x & 3) {
        case 2:
            x = y * x;
            break;
        case 1:
            y -= 1 * z;
            x ^= x << 5;
            break;
        case 3:
            z = 7 / 641;
            break;
        case 0:
            y = (65535 >> 7) % 3;
        case 4:
            x ^= (1 != 1) ? y : z;
            x -= z & 3;
            break;
        case 6:
            y += x % -7;
            break;
        case 5:
            y ^= sign(y);
            break;
        case 8:
            z = z % 100;
            x = y & 7;
            return z + z;
        default:
            y -= sign(x);
            y -= z >> 2;
        }
        break;
    case 8:
        for (u32 i2 = 0; i2 < (y & 3); i2++) {
            x = 3 & z;
            if (z != 65535) continue;
            x = low((u8)a, y);
            y = (y + (u8)a) / 3;
        }
        return y + 3;
    default: break;
    }
    if (low(2, y) > 255) {
        if (y < 1) {
            x ^= (3 + (u32)a) / 641;
            x += z >> 1;
        } else {
            y = x >> 6;
        }
        y = z << 4;
    }
    y = x | x;
    x ^= (y <= z) ? x : x;
    return x ^ z;
}
u64 t3(u64 a, u64 b) {
    u8 x = b * 3;
    u32 y = a ^ b;
    u8 z = a >> 7;
    y ^= z / 3;
    switch (x & 3) {
    case 0:
        y -= sign(z);
        switch (z & 3) {
        case 4:
            x += ((i16)b < (u8)a) ? 4096 : x;
        case 6:
            y = (z <= x) ? z : x;
            break;
        case 5:
            z += (y == x) ? z : (u8)a;
            break;
        case 2:
            z += low(x, y);
            z = x & x;
            break;
        case 3:
            x = 4096 % 60;
            x += y - z;
            break;
        default:
            z ^= z & z;
        }
        break;
    case 4:
        x -= y / 3;
        break;
    case 6:
        if (y < y) goto out;
        y += y | (u32)a;
        break;
    case 2:
        y += (x >> 2) / 3600;
        for (u32 i1 = 0; i1 < (x & 7); i1++) {
            z ^= z * (u32)a;
            z = 65535 + y;
            if (low(4096, x) == z) continue;
            y = z + 100;
        }
    case 5:
        switch (z & 7) {
        case 3:
            y = (4096 + (i32)b) / 641;
            break;
        case 5:
            z = (u32)a / 1000;
        case 1:
            z += z ^ 255;
            break;
        case 2:
            y = (u8)a << 1;
            break;
        default:
            y += 2 * y;
        }
    default:
        y = sign(x);
    }
    if (255 < z) {
        if (7 >= 3) {
            x += y & 1;
            z ^= z - z;
        } else {
            x = sign(y);
        }
    } else {
        y -= (y + x) % 10;
    }
out:
    y = y / -7;
    return (u64)x * y + z;
}
u64 t4(u64 a, u64 b) {
    i32 x = a / 1000;
    u32 y = a;
    u32 z = b * 3;
    y += (i32)b << 1;
    if (z == z) {
        if (x > x) {
            x = z / 5;
            y = (100 >> 7) % 3600;
        }
        x ^= (y >> 6) % 60;
    }
    if (low(y, y) > z) {
        y = x + x;
    } else {
        if (2 == 4096) {
            x = sign(y);
            z -= (z + z) / 11;
        } else {
            x ^= 100 / 5;
            z = x % 641;
        }
        switch (z & 7) {
        case 3:
            x = z >> 1;
            z = x + 11;
        case 4:
            z = (i32)b & y;
            y = (x >> 2) / 13;
            break;
        case 0:
            y ^= 1 / 13;
            x = low(3, 65535);
            break;
        default:
            z -= y - 65535;
        }
    }
    z = low(65535, z);
    return (u64)x * y + z;
}
u64 t5(u64 a, u64 b) {
    u8 x = a >> 7;
    u32 y = a / 1000;
    i32 z = b * 3;
    y = x / 100;
    if (2 < 65535) {
        switch (y & 7) {
        case 2:
            y ^= low(z, y);
            z -= (3 == z) ? x : x;
            break;
        case 1:
            z = y / 13;
            z -= (7 + 255) / 16;
        case 0:
            z ^= 255 / 10;
            break;
        default: break;
        }
    } else {
        z = x / 1000;
    }
    y = (11 + x) / 1000;
    return y - z;
}
u64 t6(u64 a, u64 b) {
    i32 x = a / 1000;
    i32 y = a;
    u32 z = b;
    y = sign(1);
    for (u32 i1 = 0; i1 < (z & 7); i1++) {
        if (x < y) {
            x += (y != x) ? z : 255;
            x += (x >> 7) / 641;
        }
        if (low(z, y) < z) continue;
        z ^= (low(y, 255) < 2) ? y : y;
    }
    switch (z & 15) {
    case 4:
        z += (y + y) / -7;
        break;
    case 5:
        switch (z & 7) {
        case 7:
            y = 3 << 2;
            y ^= y & (u8)a;
        case 2:
            x ^= x / 641;
            z = x << 4;
            break;
        case 4:
            z = x / 7;
            break;
        case 3:
            x = (z >> 5) / 16;
            x = y / 10;
            break;
        case 0:
            z ^= (100 >> 6) % 125;
            break;
        case 5:
            y += (u8)a & y;
            return x + x;
        default:
            z ^= (y >> 5) % 10;
        }
        return y + (u32)a;
    case 1:
        switch (z & 3) {
        case 3:
            x ^= z << 2;
        case 2:
            y = x / 3600;
            break;
        case 5:
            y -= sign(y);
            y += x % 11;
        case 0:
            z = y - x;
            x = (low(x, y) < y) ? x : x;
        case 1:
            z = 3 >> 4;
        default: break;
        }
    case 3:
        x -= y ^ 65535;
        z /= 7;
        break;
    default: break;
    }
    x = (x + y) / 7;
    return (u64)x * y + z;
}
u64 t7(u64 a, u64 b) {
    i32 x = b * 3;
    i32 y = a >> 7;
    u32 z = a / 1000;
    for (u32 i1 = 0; i1 < (x & 7); i1++) {
        x -= x ^ z;
        y -= (y == z) ? x : x;
        if (11 >= x) continue;
        x ^= (y + z) / 125;
        x = 7 ^ x;
    }
    if (x >= z) {
        y = x >> 1;
    } else {
        switch (x & 7) {
        case 4:
            y ^= x + z;
            break;
        case 6:
            z += y - y;
            x ^= y & y;
            break;
        case 7:
            z += low(z, y);
            break;
        case 1:
            y = (y == x) ? z : z;
            x = y << 5;
            break;
        case 3:
            y ^= y | (u32)a;
            z ^= mix(4096, y);
            break;
        case 5:
            x -= (x >> 1) / 3600;
            x = y * z;
        default:
            x = mix(y, 4096);
        }
    }
    z = (7 + x) / 16;
    switch (z & 15) {
    case 9:
        x = sign(11);
        break;
    case 1:
        if (low(y, y) == x) goto out;
        if (x != (u32)a) {
            y ^= y - 255;
        } else {
            z ^= mix(4096, x);
            z -= 7 ^ x;
        }
    case 0:
        y = x % 125;
        break;
    case 4:
        x = sign(x);
        break;
    case 6:
        if (y <= z) goto out;
        z += z ^ x;
    case 8:
        x += low(x, z);
    case 2:
        switch (z & 15) {
        case 8:
            y = x >> 1;
            y ^= x - y;
            return z + 3;
        case 3:
            x = 7 + 11;
            break;
        case 2:
            x = (y >> 4) % 100;
            break;
        case 0:
            z += z / -7;
            z = x << 2;
            break;
        case 9:
            z = 3 ^ 255;
            y ^= z & z;
            return x + z;
        case 5:
            z ^= (z >> 5) / 16;
            break;
        case 7:
            x = 1 - 65535;
            break;
        case 4:
            z ^= mix(11, y);
            break;
        default:
            x = x | z;
        }
        z ^= y >> 2;
    case 3:
        x -= (z <= 4096) ? x : x;
        return y + y;
    default:
        switch (x & 7) {
        case 0:
            x ^= z | y;
            y ^= (z == y) ? z : z;
            break;
        case 4:
            z ^= (x <= x) ? 255 : z;
            x -= y / 3600;
            break;
        case 5:
            y = (x >> 7) % 125;
        case 8:
            z = x * z;
            break;
        case 7:
            y = (u32)a ^ y;
            x = (y >> 2) / 86400;
            return y + y;
        case 6:
            x ^= sign(z);
            x ^= y / -7;
            break;
        case 3:
            z += (y >> 5) / 5;
            return x + x;
        case 2:
            x += 100 / 10;
            x += 2 | (u32)a;
            break;
        default:
            x = (11 <= 1) ? y : 1;
            y = (7 >= x) ? (u8)a : x;
        }
    }
out:
    z = (4096 >> 6) / 13;
    return z / 10;
}
u64 t8(u64 a, u64 b) {
    u32 x = a ^ b;
    i32 y = b * 3;
    i16 z = a;
    z -= x / 7;
    x = (y >> 5) / 5;
    if (y == x) goto out;
    if (y < x) {
        if (y > x) {
            y += (x < 1) ? y : x;
        } else {
            y -= (x + x) % 11;
        }
        if (4096 >= x) {
            x = (x >> 2) % 5;
        } else {
            x = (z >> 4) / 125;
            z += y / 10;
        }
    } else {
        z += x ^ z;
        if ((u32)a < x) {
            y = 3 % 641;
            x -= (z < x) ? x : z;
        } else {
            z = (100 >> 2) / 641;
            y -= y - z;
        }
    }
out:
    y = 11 ^ x;
    return x + y;
}
u64 t9(u64 a, u64 b) {
    u32 x = b;
    i32 y = a;
    i16 z = a / 1000;
    x /= 100;
    if (z >= y) {
        x = 11 ^ x;
        switch (x & 3) {
        case 7:
            x = y - x;
            x = x - y;
            return y + x;
        case 4:
            y = 4096 * 100;
            z -= (255 == z) ? x : z;
            break;
        case 1:
            y = 100 >> 5;
        case 5:
            z = 11 | x;
            y += (i16)b / 10;
            break;
        case 2:
            y -= x % 125;
            x -= x + x;
            break;
        case 6:
            x = y | y;
            z = z / 7;
            break;
        default:
            y += (y + x) / -7;
        }
    } else {
        if ((i16)b > 1) {
            y ^= z & (i32)b;
        }
        z -= sign((i16)b);
    }
    return (u64)x * y + z;
}
u64 t10(u64 a, u64 b) {
    i64 x = a >> 7;
    u32 y = a / 1000;
    i32 z = a;
    for (u32 i1 = 0; i1 < (y & 3); i1++) {
        if (y > (u8)a) goto out;
        switch (y & 3) {
        case 3:
            y = (low(1, x) > 2) ? 4096 : 100;
            break;
        case 2:
            x -= x ^ y;
            z = sign(65535);
            return z + y;
        case 1:
            y = (z == (i16)b) ? y : z;
            z += z / 10;
            break;
        case 4:
            x += 7 % 6;
            break;
        default: break;
        }
        if (x >= 1) continue;
        z += (3 > x) ? z : 255;
        y += z / 86400;
    }
    if (low(z, y) == y) {
        for (u32 i2 = 0; i2 < (x & 3); i2++) {
            z = y / 5;
            if (x > y) continue;
            x = z * x;
            y ^= y - z;
        }
        if (x != z) goto out;
    }
    x ^= z + (u8)a;
    y /= 7;
out:
    z = z >> 6;
    return z / 10;
}
u64 t11(u64 a, u64 b) {
    i64 x = b;
    u32 y = a / 1000;
    i16 z = a ^ b;
    z += y | 1;
    switch (z & 3) {
    case 0:
        y = (u8)a << 6;
        y = 255 ^ z;
        break;
    case 5:
        switch (y & 7) {
        case 1:
            y ^= mix(7, z);
            z = x * x;
            return x + x;
        case 0:
            z -= y & (i32)b;
            break;
        case 3:
            z += (x + 255) / 10;
            z = (11 + (u8)a) % 6;
        case 2:
            z = x + y;
            break;
        case 5:
            y = (x + x) % 7;
        case 4:
            x -= z % 11;
            break;
        default:
            y ^= (4096 != x) ? y : x;
        }
    case 2:
        z -= z - (i16)b;
        z -= (z >> 6) / 60;
        break;
    case 4:
        y /= 7;
        return x + y;
    default:
        y = y | 255;
        switch (y & 3) {
        case 9:
            x += (low(z, 255) < z) ? y : 3;
            z = low(1, 65535);
        case 4:
            y = y + z;
            break;
        case 7:
            y = z / 3;
            y ^= (y + y) % 7;
            break;
        case 0:
            z ^= y - 4096;
            break;
        case 6:
            z -= mix(y, 7);
            break;
        case 5:
            y = mix(z, 11);
            x = y | y;
            break;
        case 3:
            z = y - z;
            z = 100 & x;
        case 1:
            z -= y % 1000;
            break;
        default:
            x = 100 / 16;
        }
    }
    x = (y >> 3) / 60;
    return x + y;
}
u64 t12(u64 a, u64 b) {
    i32 x = b * 3;
    u8 y = a >> 7;
    u32 z = a / 1000;
    for (u32 i1 = 0; i1 < (y & 7); i1++) {
        switch (z & 3) {
        case 2:
            y = x - x;
            break;
        case 0:
            x -= (1 >= y) ? 11 : z;
        case 1:
            y ^= (2 < y) ? z : x;
            x += (x != y) ? 4096 : x;
            break;
        case 4:
            z += z * z;
            z ^= z << 4;
            break;
        default:
            y = 3 >> 3;
            x = (y + y) % -7;
        }
        if (low(y, y) > y) break;
        x -= low((u32)a, z);
    }
    switch (z & 7) {
    case 0:
        x = 100 << 1;
        if (x != x) goto out;
        break;
    case 3:
        switch (z & 15) {
        case 5:
            x = (x >> 1) % 13;
            y = y | y;
            break;
        case 4:
            x += 3 * y;
            x = z % -7;
        case 0:
            x = mix((u8)a, (u32)a);
            y = z % 5;
            break;
        case 3:
            y += x | 255;
            y += z << 6;
            break;
        case 1:
            x += (low(y, x) < 100) ? y : z;
            y = y ^ y;
        default:
            z = (low(65535, x) == z) ? 4096 : x;
            z ^= y / 13;
        }
        if (z > 7) {
            y ^= (i16)b / 60;
            y -= (low((u32)a, 255) > 7) ? (u32)a : z;
        } else {
            z -= (z == x) ? y : z;
            z = (z <= y) ? (i32)b : 65535;
        }
        break;
    case 4:
        switch (y & 7) {
        case 3:
            x = ((u8)a != 2) ? y : z;
            y = (x + 255) / 641;
        case 2:
            x += ((i16)b == x) ? x : x;
            y = (x + y) / 86400;
            break;
        case 5:
            z = z * y;
            break;
        case 1:
            z = (3 >> 5) / 3;
            break;
        case 0:
            x ^= low(x, z);
            break;
        case 6:
            z = (z + z) / 3600;
            y = (u32)a << 6;
            break;
        default:
            x = z % 7;
        }
        x += x >> 6;
        break;
    default: break;
    }
out:
    z = (x >= 100) ? z : y;
    return y - z;
}
u64 t13(u64 a, u64 b) {
    u32 x = a;
    u32 y = b;
    i64 z = a >> 7;
    for (u32 i1 = 0; i1 < (x & 3); i1++) {
        switch (y & 7) {
        case 4:
            x = x * 7;
            z ^= 4096 - 255;
            return x + x;
        case 1:
            z -= x / 6;
            z = x / 100;
        case 2:
            x = y / 60;
        default:
            z += 3 + z;
            z = sign(y);
        }
        if (y <= x) break;
        z = (x >> 4) / 11;
    }
    for (u32 i2 = 0; i2 < (z & 3); i2++) {
        z -= (z < x) ? 3 : z;
        if (low(255, (u8)a) == (u8)a) continue;
        x = x + x;
    }
    if (x <= x) {
        x /= 10;
        if (low(65535, z) > (i32)b) goto out;
    }
out:
    y = (x >> 4) % 16;
    return x ^ z;
}
u64 t14(u64 a, u64 b) {
    i32 x = b * 3;
    i16 y = a;
    i32 z = a ^ b;
    for (u32 i1 = 0; i1 < (y & 3); i1++) {
        z = z / 13;
        if (low(z, y) < x) goto out;
        if (z != z) break;
        y += y ^ y;
        z -= x | 4096;
    }
    switch (z & 7) {
    case 5:
        x += low(x, y);
        if (x > y) {
            y += (u32)a >> 4;
        } else {
            z ^= x << 3;
            z = (low(255, y) > x) ? 7 : y;
        }
        break;
    case 6:
        z += z / 3;
        break;
    case 1:
        y = y / 60;
        y = (z <= x) ? z : x;
    case 2:
        y /= 365;
        z = x - 4096;
        break;
    case 4:
        x = y + x;
        break;
    case 0:
        switch (x & 7) {
        case 1:
            z ^= (z >> 3) / 3;
            break;
        case 4:
            y = (low(z, x) < y) ? 1 : z;
            y -= y * (i16)b;
            break;
        case 5:
            y = (z > 4096) ? y : x;
            return x + z;
        case 3:
            x = y - z;
            y = sign(z);
        case 6:
            z = y * x;
            break;
        default:
            y ^= y ^ 4096;
        }
        break;
    default:
        if (low(x, y) == x) {
            x = x ^ z;
            z = z / 6;
        }
        if (x <= x) {
            x += x ^ (i16)b;
        } else {
            x -= (z + z) / 5;
        }
    }
    switch (z & 3) {
    case 0:
        switch (x & 3) {
        case 6:
            x -= (i16)b + z;
            break;
        case 4:
            z = 3 ^ y;
            y += (z + y) / 5;
        case 5:
            y = sign(1);
            x = (y >> 7) / -7;
            break;
        case 1:
            x = x / 5;
        case 0:
            y = 4096 * z;
        case 3:
            x = z + y;
        default: break;
        }
        if (y >= x) goto out;
        return y + y;
    case 1:
        if (z <= z) {
            y = (low(3, 65535) == z) ? z : 65535;
            x = (low(y, (u32)a) < z) ? x : 100;
        }
        break;
    case 3:
        switch (x & 3) {
        case 3:
            z ^= y >> 4;
            y = (x >> 8) / 3600;
            break;
        case 6:
            z += y * 255;
        case 5:
            y -= z / 125;
        case 4:
            z = x ^ 255;
            z = 65535 ^ 65535;
        case 7:
            x = x / 7;
            y = x % 16;
            break;
        case 1:
            z = x / 125;
            break;
        default: break;
        }
        return y + x;
    case 4:
        if (low(z, x) < z) goto out;
        if (low((i16)b, z) == (u8)a) {
            z += mix(z, x);
            x -= (y >> 4) / 13;
        } else {
            x = z << 1;
        }
        break;
    case 2:
        if (low(y, y) > y) goto out;
        break;
    default:
        x += low(x, y);
    }
    switch (x & 15) {
    case 1:
        y = mix((i32)b, y);
        break;
    case 3:
        z /= 365;
        switch (z & 3) {
        case 0:
            x ^= 255 % 86400;
            return z + 65535;
        case 4:
            x = y / 86400;
            break;
        case 1:
            x ^= (3 >= y) ? x : z;
            z = z - y;
            break;
        case 5:
            y = (11 != x) ? x : x;
            break;
        default:
            z = y / 13;
        }
    case 2:
        z += 100 ^ 2;
    case 5:
        if (y != x) {
            y += (z + x) % 641;
            y = low(z, y);
        }
    default: break;
    }
out:
    z = x >> 2;
    return y - z;
}
u64 t15(u64 a, u64 b) {
    i32 x = b * 3;
    i32 y = a >> 7;
    i16 z = a / 1000;
    switch (y & 3) {
    case 0:
        z ^= 65535 / 3600;
        switch (z & 7) {
        case 0:
            y = z >> 1;
            break;
        case 2:
            x = x - 11;
            break;
        case 5:
            z = (x >= x) ? x : z;
            break;
        case 4:
            x += (i16)b / 16;
            y ^= x / 641;
            break;
        default: break;
        }
        break;
    case 3:
        switch (y & 7) {
        case 5:
            x = x / 86400;
        case 8:
            z -= 3 >> 2;
        case 4:
            x -= z * 4096;
            y = (z + x) / 100;
            break;
        case 9:
            z -= y << 4;
        case 1:
            x -= y & y;
        case 0:
            x -= mix(1, z);
            y = y * 1;
            break;
        case 2:
            z ^= sign(x);
            x = (y != z) ? x : (i32)b;
        case 7:
            y += 100 * 255;
            break;
        default: break;
        }
        break;
    case 1:
        if (y == y) goto out;
        break;
    case 5:
        switch (y & 15) {
        case 1:
            x = (low(y, x) > y) ? z : x;
            break;
        case 7:
            z = (u8)a | z;
            break;
        case 9:
            z ^= x >> 1;
        case 6:
            x += x + z;
            break;
        case 8:
            z = (y + x) / 3;
            z = (x >> 1) % 100;
            break;
        case 0:
            z += z >> 1;
            x ^= x | (i16)b;
        case 4:
            y += 3 / 86400;
            y = x & 1;
            return z + z;
        case 2:
            y += 255 / 3600;
            break;
        default: break;
        }
        break;
    default: break;
    }
    x = (z >> 8) / 16;
out:
    y = 7 - z;
    return (u64)x * y + z;
}
u64 t16(u64 a, u64 b) {
    i32 x = a / 1000;
    u32 y = b;
    i16 z = b;
    switch (x & 3) {
    case 2:
        y += (z >= z) ? 65535 : y;
        z = low(z, 2);
    case 1:
        if (100 >= x) {
            z ^= 255 & x;
        }
        if (1 >= y) {
            z = y ^ z;
            z -= (y >> 7) / -7;
        } else {
            x += low(y, z);
            z = (x + z) / 11;
        }
        break;
    case 3:
        for (u32 i1 = 0; i1 < (x & 7); i1++) {
            x = y % 641;
            y = (z <= 7) ? z : y;
            if (7 >= (u8)a) continue;
            x += (x >= (i32)b) ? y : 65535;
        }
        break;
    case 7:
        x += x & 7;
    case 5:
        x -= y / 6;
        z += (x < x) ? z : z;
    case 4:
        if (z == z) goto out;
        break;
    case 6:
        z ^= mix(y, y);
        for (u32 i2 = 0; i2 < (x & 7); i2++) {
            x = z % 100;
            if (z != x) break;
            y -= x << 5;
        }
        return z + 255;
    case 0:
        x = 11 | x;
    default: break;
    }
    if (x < z) {
        x ^= y % -7;
    }
    for (u32 i3 = 0; i3 < (x & 7); i3++) {
        switch (z & 15) {
        case 3:
            z -= (x > y) ? 255 : x;
            y -= y / 60;
            break;
        case 1:
            z ^= (y == z) ? 100 : y;
            y = (x >> 6) / 641;
        case 4:
            z -= 4096 << 4;
        case 5:
            y = sign((i16)b);
        default:
            y -= (i32)b << 6;
            x = (y + 3) % 3600;
        }
        if (low(y, x) < x) goto out;
        if (low(255, x) < z) continue;
        z = (y + x) / 3600;
        z = x ^ 4096;
    }
    x = (z == y) ? y : y;
out:
    x = low(y, z);
    return z / 10;
}
u64 t17(u64 a, u64 b) {
    u32 x = a >> 7;
    i64 y = a / 1000;
    u32 z = a ^ b;
    x /= 11;
    y /= 365;
    x ^= (z >> 5) / 3600;
    switch (y & 3) {
    case 2:
        z -= 11 | x;
        y = z - y;
        break;
    case 6:
        y += x + z;
        y = z >> 1;
        break;
    case 0:
        x /= 7;
        if ((i16)b == y) {
            z = z % 3600;
            z += ((u8)a >> 4) / 5;
        } else {
            x += (x > z) ? y : x;
            y -= y + x;
        }
        break;
    case 3:
        if (z < z) {
            x = z % 3600;
            z ^= (x + x) % 3;
        }
        break;
    case 1:
        switch (x & 7) {
        case 6:
            z += z % 100;
            break;
        case 5:
            z = x ^ y;
            y ^= 4096 << 3;
            break;
        case 0:
            z ^= z | y;
        case 4:
            x ^= (low((i16)b, z) > y) ? y : x;
            x ^= z ^ z;
            break;
        case 3:
            x ^= (7 < 2) ? 1 : 3;
            z = 7 << 6;
            return x + 3;
        case 2:
            y = (x >= y) ? (i32)b : z;
            x = z / 10;
            break;
        default:
            y += y | z;
            y = (x + z) / 13;
        }
        break;
    default:
        x += (y < y) ? x : x;
    }
    return y - z;
}
u64 t18(u64 a, u64 b) {
    i32 x = b;
    u32 y = b * 3;
    u32 z = a ^ b;
    for (u32 i1 = 0; i1 < (y & 7); i1++) {
        switch (y & 3) {
        case 7:
            y = z / 125;
            return x + z;
        case 6:
            y = (z + z) / 10;
            x += 100 & y;
            break;
        case 3:
            z ^= (z + y) / 86400;
            break;
        case 1:
            z += z % 5;
            x += low(y, x);
            break;
        case 2:
            x = (y + z) / 100;
            z += x ^ x;
            break;
        case 0:
            x += 2 - x;
            x = 65535 >> 2;
            break;
        default: break;
        }
        if (y >= (i32)b) break;
        z = x / 7;
        x = x % 60;
    }
    z += (z <= 1) ? (u8)a : 1;
    return x;
}
u64 t19(u64 a, u64 b) {
    u32 x = a;
    u32 y = b * 3;
    i16 z = b;
    y /= 100;
    switch (y & 15) {
    case 1:
        switch (y & 15) {
        case 6:
            y = y ^ 11;
            z ^= 100 / 16;
            break;
        case 0:
            z += (z >> 3) / 6;
            break;
        case 8:
            x += z - x;
            y -= x / 5;
            break;
        case 7:
            z ^= 7 / -7;
            break;
        case 9:
            y = (y < y) ? z : y;
            break;
        case 1:
            y = sign(z);
            y += mix(100, (i16)b);
        case 4:
            x = 2 >> 5;
            break;
        case 3:
            x = 2 << 1;
            break;
        default: break;
        }
        return z + 1;
    case 6:
        switch (z & 3) {
        case 0:
            x ^= z & y;
        case 1:
            z += mix(3, y);
        case 4:
            x = 255 / 100;
            x -= z + x;
        case 5:
            z += x << 1;
            break;
        case 3:
            z = 3 * 3;
            break;
        default:
            z = (i16)b % 16;
            x -= (y + y) / 10;
        }
        for (u32 i1 = 0; i1 < (z & 7); i1++) {
            y = x - x;
            y += x * x;
            if (z <= 255) break;
            y = y >> 5;
            x += (3 >> 5) % 86400;
        }
    case 3:
        for (u32 i2 = 0; i2 < (y & 3); i2++) {
            x += (low(x, x) > 255) ? z : x;
            y ^= z % 11;
            if (x != y) break;
            z ^= z * z;
        }
        break;
    case 7:
        switch (z & 7) {
        case 4:
            x += low(y, 7);
            break;
        case 2:
            x = y ^ y;
            y -= low(x, x);
            break;
        case 3:
            y ^= z << 6;
            z = mix((i16)b, (u8)a);
            break;
        case 5:
            z -= z - y;
            y -= x / 16;
        case 0:
            x = 255 / 60;
            break;
        default: break;
        }
        break;
    case 2:
        switch (y & 3) {
        case 4:
            x += (x + z) % 100;
            break;
        case 6:
            x = low(y, y);
            z = (i16)b & x;
            break;
        case 1:
            x = 65535 * x;
        case 5:
            z ^= z + (i16)b;
            x = (y > x) ? y : z;
        case 0:
            y = (z + (i16)b) / 13;
            break;
        default: break;
        }
        break;
    case 5:
        z ^= z >> 1;
        break;
    default:
        x ^= (i32)b / 13;
    }
    y = x + y;
    if (1 > 100) {
        switch (z & 7) {
        case 0:
            z = 255 >> 3;
            break;
        case 1:
            x = mix(y, z);
            return z + z;
        case 2:
            y = y % 60;
            z = y / 11;
            return x + 3;
        case 4:
            y = (x > y) ? x : 3;
            y ^= (z + y) % 86400;
            return y + z;
        case 8:
            y = x >> 5;
            x ^= 255 ^ z;
            return x + x;
        case 9:
            y ^= z * z;
            z = (z >> 8) / -7;
        case 3:
            z ^= (z >= 100) ? z : y;
            y -= (low(x, x) == y) ? y : z;
            break;
        case 7:
            x += z << 3;
            z -= (z >> 3) % 10;
            break;
        default: break;
        }
        switch (z & 3) {
        case 4:
            x ^= z * 4096;
            break;
        case 8:
            y -= (z >> 1) / 3;
            z = sign(x);
            break;
        case 3:
            y -= (y >= z) ? z : 7;
            z += (x >> 8) / 6;
            break;
        case 7:
            y += x / 16;
            break;
        case 0:
            x -= (z <= z) ? x : y;
            x = mix((u8)a, x);
            break;
        case 2:
            z = 2 | y;
            y += 2 + x;
            break;
        case 5:
            x ^= (x + 255) % 7;
            x -= (x > z) ? z : x;
            break;
        case 1:
            x -= (u8)a & (i32)b;
            z += (low(x, x) < z) ? x : x;
            break;
        default:
            z = (z + z) / 13;
            y += (y >> 1) % 3;
        }
    } else {
        x /= 3;
    }
    return y - z;
}
u64 t20(u64 a, u64 b) {
    i32 x = a;
    i16 y = a / 1000;
    u32 z = a;
    if (x <= y) {
        z -= sign(y);
    }
    switch (z & 15) {
    case 1:
        if (low(11, x) < y) {
            z -= (u8)a - z;
        } else {
            y -= x / 125;
            z = (65535 >> 5) / 60;
        }
    case 0:
        x -= y >> 6;
        y = z + (u8)a;
        break;
    case 5:
        switch (x & 3) {
        case 2:
            x -= z | y;
            return x + y;
        case 1:
            x = 11 ^ x;
            y = x << 6;
        case 4:
            y = z << 5;
            y = 4096 % 3600;
            break;
        default: break;
        }
        return x + 2;
    case 2:
        switch (y & 3) {
        case 4:
            z = y | y;
            y += (low(y, y) == y) ? z : z;
        case 3:
            y = low(x, y);
            y ^= (x >> 7) % 125;
            return y + x;
        case 0:
            y ^= (11 >= 255) ? y : x;
            z -= mix(x, (i16)b);
            break;
        case 1:
            z = y << 6;
            x -= mix(z, x);
        case 7:
            z += sign(x);
            x = 2 | y;
            break;
        case 6:
            x ^= 7 - z;
            z ^= (x + 255) / -7;
            break;
        default:
            z = (z + 3) % 13;
            y ^= z << 4;
        }
        switch (y & 15) {
        case 0:
            x = (2 < x) ? z : y;
            z -= y - y;
            break;
        case 8:
            x = x / 3600;
            break;
        case 3:
            y -= low(z, y);
            z = low(65535, x);
            break;
        case 1:
            y ^= x % -7;
            x = low(x, y);
            break;
        case 5:
            y += y / 6;
            y += ((u8)a + 1) % 86400;
        case 6:
            x ^= 3 / 13;
            y = x % 5;
        case 9:
            x ^= 100 << 2;
            break;
        case 2:
            y ^= (x >> 4) % 16;
            break;
        default:
            y = x / 16;
            y -= x >> 6;
        }
    default:
        z = (x <= z) ? y : (u32)a;
        x = ((u32)a != z) ? z : y;
    }
    switch (y & 7) {
    case 6:
        switch (z & 7) {
        case 1:
            z = x / 10;
            z = mix(z, (i32)b);
        case 0:
            z = x & x;
            z += (11 + y) / 641;
            break;
        case 3:
            y += (low((u32)a, z) > z) ? x : z;
            break;
        case 6:
            y = z | x;
            break;
        case 2:
            y = (i32)b >> 5;
            y -= mix(100, x);
        case 5:
            x = y ^ z;
            break;
        default:
            z += x ^ x;
            z ^= low(x, 7);
        }
        y /= 100;
    case 3:
        for (u32 i1 = 0; i1 < (x & 3); i1++) {
            z = y + z;
            if (low(z, x) > x) continue;
            z ^= sign(y);
            y += (z > (i32)b) ? 65535 : z;
        }
        y ^= (z >> 7) / 3;
        break;
    case 1:
        y -= z % 125;
    case 9:
        y = 2 & 4096;
        break;
    case 4:
        x = (255 > y) ? y : z;
        break;
    case 2:
        switch (y & 7) {
        case 5:
            z = x % 3;
        case 2:
            y ^= z / 1000;
        case 8:
            z = y * z;
        case 6:
            z = (i16)b ^ x;
            y = z & y;
            break;
        case 0:
            y = y | y;
            y = z + 4096;
            break;
        case 3:
            y += mix(7, z);
            x ^= x / 7;
        case 9:
            y = x % 5;
        case 1:
            z ^= (3 >> 8) % 86400;
            y -= (y != y) ? x : z;
            break;
        default:
            x = y >> 3;
        }
    case 5:
        switch (z & 3) {
        case 5:
            y -= z << 6;
            break;
        case 3:
            y -= y + y;
            z = z - y;
        case 1:
            x = x | z;
            break;
        case 4:
            y = 255 - 2;
            x ^= (y > y) ? x : 65535;
            break;
        default: break;
        }
        if (low(x, 1) > 3) goto out;
        break;
    case 0:
        if (x > x) {
            y = x / 3600;
            x ^= x | 100;
        }
        break;
    default: break;
    }
    switch (z & 15) {
    case 3:
        switch (z & 15) {
        case 3:
            x = x / 11;
            x -= (x >> 8) / 100;
            return z + x;
        case 0:
            y -= y & 65535;
            break;
        case 7:
            z -= sign(y);
            break;
        case 2:
            y += (y + z) / 10;
            return x + (u32)a;
        case 4:
            x = (y >> 5) / 3;
            x = (x <= z) ? y : x;
            break;
        case 5:
            x = (x <= x) ? x : z;
            z = x | z;
            break;
        default:
            y ^= (u8)a - 2;
        }
        break;
    case 8:
        for (u32 i2 = 0; i2 < (z & 7); i2++) {
            x = (y + x) / 11;
            if (y == x) continue;
            x = 2 - y;
        }
        y += mix(x, z);
        break;
    case 7:
        x /= 100;
        if (y < 100) {
            x -= y % 100;
            y += y / 60;
        } else {
            z -= 7 * y;
        }
        return z + z;
    case 9:
        x /= 10;
    case 6:
        y /= 3;
        switch (x & 7) {
        case 5:
            x = (z == x) ? z : 1;
            return x + y;
        case 1:
            x ^= (y <= y) ? 100 : x;
            z ^= mix((i32)b, y);
            break;
        case 0:
            y ^= z / 86400;
        case 2:
            y += 3 ^ y;
            x += y + x;
            break;
        case 4:
            z = x ^ z;
            return y + 65535;
        default:
            z ^= ((u32)a + (i32)b) / 641;
            z -= x >> 4;
        }
    case 2:
        y = z / 13;
        break;
    case 5:
        y = (3 > y) ? y : x;
        return z + z;
    case 1:
        if ((u32)a < (u8)a) goto out;
        break;
    default: break;
    }
out:
    z = mix(255, 3);
    return z / 10;
}
u64 t21(u64 a, u64 b) {
    u32 x = a ^ b;
    u64 y = b;
    i32 z = b;
    if (low(y, y) == x) {
        z /= 365;
    }
    switch (x & 3) {
    case 4:
        y += x * 7;
        if (z > z) {
            y ^= (y >> 1) % -7;
        } else {
            z ^= (65535 + y) % 3600;
        }
    case 3:
        switch (y & 3) {
        case 0:
            z = 4096 | 100;
            x -= x & 3;
            break;
        case 2:
            y += (z >> 2) % 7;
            y ^= (z >> 1) % 7;
        case 1:
            y ^= 2 & z;
            z = (y >> 3) / 5;
        default: break;
        }
        if (low(x, x) > 7) goto out;
    case 5:
        switch (x & 15) {
        case 3:
            y += 2 % 16;
            x = z * z;
            break;
        case 1:
            z = (x + x) / 86400;
            y += y % 16;
            break;
        case 5:
            y ^= (11 >> 5) / 6;
            z = 65535 >> 6;
            break;
        case 0:
            z = (y + x) / 16;
            y -= x | 3;
        default: break;
        }
    case 2:
        if (low(y, 100) == 100) {
            z = y + y;
            y = z / 6;
        }
        for (u32 i1 = 0; i1 < (z & 3); i1++) {
            z += z + z;
            x += (x >> 8) / 3600;
            if (z < y) break;
            z = y + x;
            z = z * y;
        }
        break;
    default:
        for (u32 i2 = 0; i2 < (y & 3); i2++) {
            y ^= (x + y) % 10;
            y ^= ((u8)a == x) ? 65535 : x;
            if (x != (i32)b) continue;
            z += low(65535, x);
        }
    }
    x /= 365;
    for (u32 i3 = 0; i3 < (z & 7); i3++) {
        for (u32 i4 = 0; i4 < (y & 3); i4++) {
            z -= (low((i16)b, z) < 11) ? y : (i16)b;
            if (255 >= 1) break;
            z = 3 / 3600;
            x += (z + y) / 100;
        }
        switch (y & 7) {
        case 3:
            y = (y != y) ? 11 : z;
            break;
        case 1:
            x = (x >> 2) % 86400;
            return x + x;
        case 2:
            y = low((u8)a, 7);
            break;
        case 4:
            x += y & x;
            break;
        default:
            z -= low(y, 4096);
            z += x + z;
        }
        if (y != z) continue;
        z ^= sign(x);
        y -= (i16)b >> 3;
    }
out:
    z = sign(65535);
    return (u64)x * y + z;
}
u64 t22(u64 a, u64 b) {
    i16 x = a;
    i16 y = a / 1000;
    i32 z = b;
    y = low(x, y);
    x += x + 4096;
    switch (z & 15) {
    case 2:
        if (x >= y) {
            x -= x / 16;
        } else {
            x = z << 2;
            x = ((i32)b >> 1) % 6;
        }
    case 4:
        y /= 11;
        break;
    case 0:
        switch (y & 7) {
        case 3:
            y += (i32)b + z;
            y -= x << 3;
            break;
        case 6:
            x = x >> 5;
            x += (z >= (i32)b) ? x : (u8)a;
            break;
        case 2:
            x += z + x;
            z = x & x;
            break;
        case 1:
            z = (z > y) ? x : z;
        case 0:
            y = mix((i32)b, 2);
            break;
        default:
            y = (z == x) ? x : x;
            y ^= x + z;
        }
        break;
    case 3:
        switch (x & 3) {
        case 7:
            y += x >> 2;
            break;
        case 4:
            x = (x >= z) ? 65535 : 65535;
            break;
        case 0:
            z -= z + x;
            break;
        case 1:
            z = (low(y, z) > y) ? 2 : y;
            break;
        case 3:
            x = 11 << 1;
            return y + y;
        case 2:
            x = x >> 2;
            y = z ^ z;
            break;
        default:
            x += low(y, x);
        }
        x = (z >> 2) / 1000;
        break;
    default:
        x = y % 13;
    }
    return x + y;
}
u64 t23(u64 a, u64 b) {
    u32 x = a / 1000;
    i32 y = a;
    i16 z = b * 3;
    for (u32 i1 = 0; i1 < (z & 7); i1++) {
        if (low(z, 100) > z) {
            x -= (z >> 2) / 86400;
            y += (2 >> 1) / 16;
        }
        switch (z & 15) {
        case 8:
            z ^= mix(x, y);
        case 0:
            z = (x < z) ? z : x;
        case 5:
            y = (y >> 5) / 125;
            z += (z >> 4) / 3600;
        case 7:
            z += z >> 4;
            return z + z;
        case 6:
            y = z & x;
            x = 7 + x;
        case 3:
            z ^= x + y;
            break;
        case 9:
            x ^= (z == 4096) ? y : 4096;
            break;
        case 4:
            z -= x % 1000;
            y += low(x, z);
            break;
        default:
            y = y + y;
        }
        if (low(z, x) == x) continue;
        y = 255 & 65535;
        y = (low(z, y) < z) ? x : (i16)b;
    }
    if (y == y) {
        switch (x & 7) {
        case 4:
            x = (255 >= x) ? z : y;
            break;
        case 1:
            y = x >> 2;
            break;
        case 5:
            z = ((u32)a == z) ? 100 : x;
            z += z / 13;
            break;
        case 0:
            x = y / 13;
        case 2:
            x -= y ^ y;
            return y + y;
        case 7:
            x = (y >> 6) % 13;
            y = mix(z, z);
            break;
        case 8:
            x = ((u32)a + y) / 7;
            break;
        case 6:
            x ^= (y >= 3) ? (u8)a : x;
            x = x & x;
        default:
            x = 11 / 13;
            z -= y >> 4;
        }
    } else {
        z += y | (i32)b;
        z /= 3;
    }
    if (7 > x) {
        y = y / -7;
        y ^= mix(y, x);
    }
    z -= (x <= x) ? x : y;
    return y - z;
}
u64 t24(u64 a, u64 b) {
    i64 x = b;
    u64 y = b;
    u32 z = b * 3;
    for (u32 i1 = 0; i1 < (y & 3); i1++) {
        switch (z & 7) {
        case 3:
            y = sign(y);
            x = (u8)a * 4096;
            return z + x;
        case 5:
            z = 100 | x;
            break;
        case 7:
            y = low(1, 100);
            break;
        case 0:
            z = x + x;
            x = z * z;
            break;
        case 4:
            y ^= (z <= z) ? 3 : x;
            x = (z < (i16)b) ? 65535 : z;
            break;
        case 1:
            z += x | x;
            x ^= (y + y) % 6;
        case 2:
            z ^= 2 - y;
            x = 100 / -7;
            break;
        case 6:
            y -= sign(x);
            y ^= z / 10;
            break;
        default: break;
        }
        if (z < z) continue;
        y = (y >> 3) % 5;
    }
    switch (y & 7) {
    case 1:
        y ^= (4096 + x) / 641;
        break;
    case 0:
        y ^= 1 + x;
        x ^= z >> 5;
        break;
    case 2:
        z = mix(x, (i32)b);
        if (y >= y) {
            z = (u8)a % 5;
        }
    default:
        x /= 7;
        for (u32 i2 = 0; i2 < (y & 7); i2++) {
            y = mix(x, z);
            if (z != y) continue;
            x = y | y;
        }
    }
    z = y | 2;
    x -= (3 >= 7) ? 100 : z;
    return x;
}
u64 t25(u64 a, u64 b) {
    i32 x = a / 1000;
    i16 y = a / 1000;
    u8 z = a / 1000;
    if (y > x) goto out;
    if (x > x) {
        if (low(z, y) > z) {
            y ^= (x >> 3) % 13;
            z -= 7 - z;
        } else {
            z = y & (u32)a;
        }
    }
    for (u32 i1 = 0; i1 < (y & 7); i1++) {
        switch (x & 7) {
        case 3:
            z = 11 % 125;
            break;
        case 9:
            x = z ^ 255;
            x = (y > 2) ? 2 : y;
            break;
        case 7:
            x = x | z;
            break;
        case 4:
            z ^= low(z, y);
            y ^= x - y;
            break;
        case 0:
            x = ((u8)a >= y) ? y : 3;
            y -= x & y;
            return z + x;
        case 6:
            x += (y + x) % 60;
            z ^= (u8)a / -7;
        case 8:
            x = (y < z) ? y : y;
            z = 1 * x;
            break;
        case 2:
            y = (65535 <= x) ? 2 : 4096;
            z += z / 11;
        default: break;
        }
        y /= 3;
        if (low(x, 255) > z) continue;
        z -= y / 7;
    }
    if (3 > 255) goto out;
out:
    x = (x >> 4) / 125;
    return x;
}
u64 t26(u64 a, u64 b) {
    i64 x = a ^ b;
    i16 y = a / 1000;
    i64 z = a;
    switch (z & 3) {
    case 5:
        y -= y % 100;
        if (z < 4096) goto out;
        break;
    case 7:
        for (u32 i1 = 0; i1 < (x & 7); i1++) {
            y = (z >= x) ? z : z;
            x = (y < 1) ? 3 : y;
            if (z <= z) break;
            z = (y <= z) ? (u8)a : x;
            z = 2 ^ 2;
        }
        y -= mix(3, 3);
        break;
    case 2:
        x = x ^ 11;
        switch (y & 15) {
        case 2:
            x ^= 3 * 3;
            x = low(z, x);
            break;
        case 0:
            z += 65535 | z;
            break;
        case 4:
            y ^= y + z;
            x += z >> 6;
        case 6:
            x = mix(y, z);
        case 1:
            z = 4096 * y;
            y -= (x != x) ? x : x;
        default:
            z = mix(x, (u8)a);
            z = (y == x) ? y : x;
        }
        break;
    case 3:
        if ((u32)a >= x) goto out;
        x /= 11;
        break;
    case 0:
        if (z <= 4096) {
            y -= mix(x, 100);
            x -= z * (u8)a;
        } else {
            y ^= y << 1;
            y ^= 4096 ^ x;
        }
    case 6:
        if (x <= x) {
            x -= (u8)a + y;
            x -= 7 * x;
        }
    case 4:
        x = (2 >> 6) / 125;
        switch (y & 3) {
        case 0:
            x ^= x >> 5;
            return y + 11;
        case 6:
            z = x >> 3;
            x -= (i32)b >> 6;
            break;
        case 2:
            y = (3 >> 7) % 7;
            z += (3 >= 65535) ? y : z;
            break;
        case 3:
            z -= mix(z, z);
        case 5:
            z = z | 7;
            y = x << 4;
            break;
        case 7:
            x = z + 11;
        case 8:
            x += (z + (i32)b) / 86400;
            y -= y & y;
            break;
        case 1:
            y = x >> 6;
            x -= (100 + x) % 60;
        default:
            y = (y <= y) ? (i32)b : 255;
        }
        break;
    case 1:
        if (1 >= (i16)b) goto out;
    default: break;
    }
    if (x != z) goto out;
    switch (z & 3) {
    case 3:
        switch (z & 3) {
        case 5:
            y += 3 / 60;
            break;
        case 7:
            x = x * 7;
        case 3:
            x ^= y | z;
        case 6:
            x = z / -7;
            y -= (z >> 4) / 7;
            break;
        case 2:
            y = ((u32)a < y) ? 65535 : y;
            x ^= x & z;
            break;
        case 0:
            x = (u32)a - x;
            break;
        default: break;
        }
        switch (z & 7) {
        case 4:
            y = z * y;
            break;
        case 5:
            x ^= 1 | (u32)a;
            break;
        case 6:
            y ^= y | 2;
            x = (y + (u32)a) / 100;
            break;
        case 0:
            z -= (z >> 1) % -7;
            x = y % 13;
        case 1:
            z = (7 == 3) ? z : 255;
            break;
        default:
            x ^= z % 16;
            x = z - x;
        }
        break;
    case 4:
        switch (x & 3) {
        case 5:
            y = 2 << 6;
            x = (low(255, 100) > y) ? x : z;
            break;
        case 1:
            x = z + x;
            x += (x + y) % 6;
        case 0:
            y = y % 16;
            x ^= y + z;
            break;
        case 4:
            y = x % 125;
            break;
        default:
            x += z + x;
        }
        if (x <= 3) {
            x = 100 << 2;
        }
        break;
    case 7:
        x ^= x - z;
        for (u32 i2 = 0; i2 < (y & 7); i2++) {
            y = (y >> 5) % 641;
            if (low(x, z) < (u8)a) break;
            y ^= z % 6;
            z = sign(x);
        }
        break;
    case 8:
        y -= y + (i32)b;
        break;
    case 2:
        y = y * 100;
        if (z != z) {
            y = z & 3;
        }
        break;
    case 1:
        if (255 > z) {
            y = sign(z);
            z = sign(65535);
        }
        break;
    case 6:
        y /= 10;
        switch (x & 15) {
        case 3:
            y = (1 >> 3) / 10;
            break;
        case 2:
            z ^= z / 125;
            y = (low(y, y) > z) ? (i16)b : z;
        case 4:
            z = 1 ^ x;
            y += y * 1;
        default:
            x = z / 100;
            x += mix(y, y);
        }
        return x + z;
    case 9:
        y += x & x;
        break;
    default:
        y = (u8)a << 4;
    }
out:
    z = z / 86400;
    return x + y;
}
u64 t27(u64 a, u64 b) {
    u8 x = b * 3;
    u8 y = b * 3;
    i64 z = a / 1000;
    y = 3 ^ x;
    switch (x & 7) {
    case 3:
        for (u32 i1 = 0; i1 < (y & 3); i1++) {
            y += (y != y) ? 65535 : y;
            x -= (u8)a >> 2;
            if (1 > y) break;
            z = x | z;
            z ^= (low(x, y) > 100) ? 3 : z;
        }
    case 7:
        if (y > z) {
            x = (z != x) ? 7 : x;
        }
        if (65535 == x) {
            z = y - 65535;
            x = 3 / 125;
        } else {
            x = (z < z) ? y : (u8)a;
            z -= y / 5;
        }
    case 1:
        if (x >= y) {
            x = y + y;
            z = (z <= x) ? y : z;
        }
        if (y < 11) {
            z ^= 100 + 2;
        }
        break;
    case 4:
        y += low(4096, 3);
        if (65535 <= x) {
            y ^= x / 1000;
            z = low(z, x);
        }
        return y + y;
    case 0:
        y += sign(y);
        break;
    case 8:
        if (z != y) goto out;
        if (z < y) {
            x -= (x + z) / 11;
            z -= y - x;
        } else {
            z ^= 2 - 100;
            z -= (y >> 6) / 16;
        }
    case 9:
        z += sign(65535);
        break;
    case 2:
        x /= 365;
        break;
    default: break;
    }
    if (y < 11) {
        y /= 10;
        if (y > x) {
            y ^= z / 60;
            x = z & (i16)b;
        }
    }
out:
    x = ((u8)a + z) % 60;
    return z / 10;
}
u64 t28(u64 a, u64 b) {
    u32 x = a;
    u32 y = a >> 7;
    u32 z = a ^ b;
    for (u32 i1 = 0; i1 < (z & 3); i1++) {
        for (u32 i2 = 0; i2 < (y & 3); i2++) {
            y = (u32)a & z;
            if (x > x) break;
            z = (x == (i16)b) ? x : z;
        }
        if (11 <= (i32)b) continue;
        x = low((u8)a, x);
    }
    z = 100 | y;
    if (y != z) {
        x = mix(y, 1);
    }
    x -= 3 & z;
    return x ^ z;
}
u64 t29(u64 a, u64 b) {
    u32 x = a / 1000;
    i64 y = a / 1000;
    i32 z = b;
    y /= 100;
    x = (y + y) % 11;
    y /= 100;
    switch (x & 7) {
    case 3:
        for (u32 i1 = 0; i1 < (x & 7); i1++) {
            y = sign(y);
            if (low(z, z) < 65535) continue;
            z = low(z, y);
        }
    case 1:
        for (u32 i2 = 0; i2 < (x & 7); i2++) {
            y -= low(y, x);
            x -= x / 6;
            if (x > y) continue;
            z = 2 + 255;
        }
    case 4:
        y /= 11;
        break;
    case 5:
        y ^= z | y;
        z /= 100;
        break;
    default:
        z += z / 3;
    }
    return (u64)x * y + z;
}
u64 t30(u64 a, u64 b) {
    i32 x = b;
    i16 y = a >> 7;
    i16 z = a >> 7;
    for (u32 i1 = 0; i1 < (y & 3); i1++) {
        for (u32 i2 = 0; i2 < (y & 7); i2++) {
            y ^= mix((i32)b, 255);
            if (255 == 1) break;
            x = ((u8)a >> 6) % 6;
            x = 7 | x;
        }
        if (x >= 3) continue;
        y += z ^ z;
        x = mix(y, 11);
    }
    y = (low(x, y) > x) ? x : x;
    switch (z & 3) {
    case 3:
        x = 3 >> 5;
        x -= x & y;
    case 5:
        y ^= (z <= 11) ? 4096 : x;
        y = low(z, 7);
        break;
    case 2:
        z -= x | y;
        break;
    case 0:
        y /= 7;
        break;
    default:
        x -= x << 1;
        if (x != x) {
            z = (x > y) ? 255 : z;
            y = sign(x);
        }
    }
    for (u32 i3 = 0; i3 < (z & 7); i3++) {
        y /= 100;
        x = (z == z) ? y : z;
        if (z > y) continue;
        y = z << 3;
        z -= mix(z, z);
    }
    return x ^ z;
}
u64 t31(u64 a, u64 b) {
    i32 x = a ^ b;
    i32 y = a;
    u32 z = a >> 7;
    switch (x & 7) {
    case 4:
        x = (u32)a ^ 11;
        y = z / 60;
    case 1:
        z = sign(x);
        break;
    case 6:
        y ^= 2 / 10;
        z = 3 % 5;
        break;
    case 0:
        x -= ((i16)b == z) ? 7 : y;
        if (y >= 3) {
            z = low(7, 255);
        }
        break;
    case 5:
        x /= 100;
        switch (y & 15) {
        case 1:
            y = low(3, x);
            break;
        case 5:
            z = (100 < y) ? 2 : z;
            return x + (i32)b;
        case 2:
            x = z * 3;
            break;
        case 4:
            z = mix(y, y);
        case 0:
            z = x % 100;
        default: break;
        }
        break;
    default: break;
    }
    switch (y & 3) {
    case 7:
        x = mix(z, y);
        break;
    case 0:
        for (u32 i1 = 0; i1 < (x & 7); i1++) {
            y ^= 1 / 5;
            x -= y << 1;
            if (x == z) continue;
            x -= 7 / 60;
        }
    case 1:
        x /= 7;
        break;
    case 3:
        if (y == 3) goto out;
        return z + 2;
    case 5:
        x += (y + (i32)b) % 11;
        return y + x;
    case 6:
        y = (1 >> 8) / 11;
        switch (x & 15) {
        case 0:
            z ^= z << 5;
            x = (i16)b + 65535;
            break;
        case 3:
            x ^= (z >> 5) / 100;
            return z + 4096;
        case 4:
            x = (z <= z) ? x : x;
            x += low((u8)a, x);
            break;
        case 7:
            x = 3 * 11;
            z -= z >> 5;
            break;
        case 1:
            z -= y & z;
            x += y * y;
            break;
        case 5:
            z -= (4096 >> 3) / 3;
        default: break;
        }
        return x + (u32)a;
    default: break;
    }
    z /= 10;
out:
    z = y / 641;
    return x;
}
u64 t32(u64 a, u64 b) {
    u32 x = a ^ b;
    u32 y = a / 1000;
    u32 z = a / 1000;
    if (x != y) {
        x = (z + x) / 86400;
        if (x >= z) {
            y ^= y - z;
            z = (y < x) ? z : 2;
        }
    }
    switch (z & 3) {
    case 3:
        switch (y & 3) {
        case 1:
            x -= 4096 ^ (u32)a;
            x = (x >> 8) / 3;
            break;
        case 4:
            y = y >> 1;
            x = low((u32)a, 7);
        case 5:
            y = sign(x);
            z -= (y < x) ? 255 : 1;
            break;
        case 3:
            x ^= (y + z) % 3;
            break;
        case 0:
            y += z % 7;
            x = z ^ z;
            break;
        default: break;
        }
    case 0:
        z = (u32)a >> 4;
        z += 65535 ^ (i32)b;
        break;
    case 5:
        x = (y >> 4) % 3600;
        if (y != x) {
            x += (i32)b ^ x;
        } else {
            y = mix(z, x);
        }
        return y + 4096;
    case 4:
        if (low(2, x) == 100) {
            z -= mix(65535, x);
            z -= 1 % 6;
        }
    case 1:
        if (y != 7) {
            x += z * (u8)a;
        }
        switch (z & 7) {
        case 4:
            y = z - y;
            x += y & x;
        case 0:
            x -= sign(y);
            y = ((i32)b + 3) % 125;
        case 3:
            x -= (1 >> 3) / 3600;
        case 2:
            x -= y - x;
            break;
        default: break;
        }
        break;
    default:
        z = 255 & y;
    }
    switch (y & 15) {
    case 3:
        switch (z & 7) {
        case 4:
            z = (65535 + x) / 125;
            break;
        case 1:
            x -= z / 3;
        case 7:
            x -= (u8)a / 6;
            break;
        case 5:
            y += low(y, x);
            break;
        case 0:
            x ^= (11 != x) ? z : z;
            break;
        case 3:
            z = mix((u32)a, z);
            z = x / 7;
        default:
            x ^= mix(z, x);
            z = low(z, z);
        }
        break;
    case 6:
        switch (z & 3) {
        case 2:
            y ^= (i32)b ^ y;
            y -= 2 | y;
            break;
        case 0:
            y -= y - x;
            break;
        case 4:
            x ^= x * z;
            y = (z + 7) / 6;
            break;
        default:
            z = sign(255);
        }
        if (x > 7) goto out;
        break;
    case 5:
        y = (y >= x) ? y : y;
        break;
    case 7:
        switch (y & 15) {
        case 0:
            x += mix(x, y);
            z ^= (u8)a << 5;
            break;
        case 4:
            y = sign(y);
            y += 255 | (i16)b;
            break;
        case 2:
            y = 255 / 100;
            x -= low(x, 4096);
            break;
        default:
            x += sign(65535);
            z = y >> 2;
        }
    case 1:
        x -= low(1, x);
        x = (x >= x) ? (u8)a : z;
        break;
    case 2:
        y /= 100;
        switch (x & 3) {
        case 7:
            x -= z / 60;
            break;
        case 3:
            y = (4096 >> 3) / 6;
            return z + z;
        case 6:
            x = (low(z, y) < z) ? z : 100;
            break;
        case 2:
            y = 7 - x;
        case 1:
            z = y / 1000;
            break;
        case 0:
            x ^= x >> 5;
            z ^= (z != x) ? y : z;
            break;
        default:
            z ^= (z < (u32)a) ? y : z;
            z -= x + x;
        }
        break;
    default: break;
    }
out:
    y = (y > (i32)b) ? y : x;
    return x;
}
u64 t33(u64 a, u64 b) {
    u32 x = b * 3;
    u32 y = a ^ b;
    i32 z = b;
    y ^= 65535 / 1000;
    switch (y & 7) {
    case 0:
        if (y <= 4096) {
            x ^= mix(x, 3);
        } else {
            y = (y + z) / 11;
        }
        break;
    case 4:
        switch (x & 15) {
        case 3:
            y -= y / 3;
            break;
        case 4:
            y ^= (y <= x) ? 7 : x;
        case 6:
            z += (i16)b / 3600;
            y = x * z;
            return y + z;
        case 7:
            y += 100 >> 2;
            y = (u32)a / 60;
        case 8:
            y = z >> 3;
            break;
        case 5:
            x = (low(7, y) == x) ? y : 2;
            y ^= (z < 11) ? x : y;
            return x + x;
        case 2:
            y -= x - y;
            y ^= (x >> 6) / 3;
            return x + 1;
        case 0:
            z = 4096 / 13;
            break;
        default:
            y = low((u32)a, z);
        }
    case 2:
        if (low(y, z) > z) {
            x += z ^ x;
        } else {
            y ^= x << 3;
            z -= y * z;
        }
        if (y <= y) {
            z += ((u32)a > y) ? 2 : z;
            y -= (y + y) / 1000;
        }
        return z + x;
    default: break;
    }
    y ^= z + 3;
    if (11 <= x) {
        if (low(y, x) < y) goto out;
        switch (z & 3) {
        case 1:
            y -= (y <= x) ? z : 3;
            break;
        case 0:
            y += (z >= 11) ? x : y;
            break;
        case 6:
            z = (low(z, (u32)a) < 3) ? x : 65535;
            x += x * 65535;
            break;
        case 7:
            x = y / 10;
            break;
        case 4:
            y ^= 2 << 3;
            z = 65535 - z;
        case 3:
            x ^= 7 >> 2;
            break;
        default:
            x += x / 3600;
        }
    } else {
        switch (x & 15) {
        case 3:
            x += x * 11;
            return y + 1;
        case 0:
            x = mix(y, y);
            z = (low(x, x) < y) ? z : y;
            break;
        case 5:
            z += (255 + x) / 7;
            break;
        case 2:
            y ^= mix(y, 7);
            y ^= 1 / 86400;
            break;
        default: break;
        }
        for (u32 i1 = 0; i1 < (y & 7); i1++) {
            x = sign(x);
            z = low(z, 3);
            if (y >= 11) continue;
            y = 11 % 3;
            y -= 2 % 86400;
        }
    }
out:
    y = (x == 255) ? y : x;
    return x ^ z;
}
u64 t34(u64 a, u64 b) {
    i32 x = a ^ b;
    i32 y = a >> 7;
    i32 z = a ^ b;
    for (u32 i1 = 0; i1 < (x & 7); i1++) {
        switch (x & 15) {
        case 1:
            y = sign(y);
            y ^= mix(z, x);
            break;
        case 5:
            y = mix(y, y);
            z -= z * y;
        case 2:
            x = z % 16;
            return z + 2;
        case 4:
            y = (y == 1) ? (u8)a : z;
            y = (1 > y) ? y : 7;
            break;
        case 3:
            x = (z != z) ? 7 : 11;
            break;
        case 0:
            x ^= sign((i16)b);
            x ^= (255 >> 1) / 100;
        default:
            x = y * y;
            z ^= z & y;
        }
        z = y >> 4;
        if (255 < x) continue;
        z = (4096 != z) ? 255 : y;
    }
    x ^= (3 != (u32)a) ? y : 3;
    x = (y >> 4) / 11;
    z -= x - x;
    return z / 10;
}
u64 t35(u64 a, u64 b) {
    i32 x = a ^ b;
    u64 y = a / 1000;
    i64 z = b * 3;
    y = x % 11;
    for (u32 i1 = 0; i1 < (z & 7); i1++) {
        switch (y & 15) {
        case 7:
            z = (y != (u8)a) ? x : y;
            return y + z;
        case 0:
            y = 100 % 1000;
            break;
        case 4:
            y = ((i32)b >> 3) / 641;
        case 2:
            x = x / -7;
            break;
        case 6:
            y = low(11, 3);
            break;
        case 3:
            x = (u8)a | x;
            return z + (i16)b;
        default:
            z += (3 >> 6) / 6;
            z -= (x == y) ? (i16)b : z;
        }
        y /= 10;
        if (z < y) break;
        x -= mix(z, x);
        z ^= (z + y) % 641;
    }
    x /= 365;
    switch (y & 15) {
    case 2:
        switch (z & 7) {
        case 5:
            y = (y >> 5) / 100;
            x = mix(x, y);
        case 1:
            y = mix(11, 100);
            x += 255 >> 5;
        case 3:
            x = mix(y, y);
            x += y * z;
            break;
        case 0:
            x = low(z, y);
        case 4:
            x = (z >> 3) / 60;
        default:
            x -= y * y;
        }
    case 0:
        if (low(3, 7) > z) {
            z = z << 2;
            z -= z - y;
        }
        break;
    case 5:
        switch (y & 3) {
        case 2:
            y = 255 & y;
            break;
        case 4:
            y ^= (y < z) ? z : z;
            y = 65535 & z;
            break;
        case 0:
            z -= (1 == (u8)a) ? x : 255;
        default: break;
        }
    case 3:
        if (x != 65535) goto out;
        y /= 11;
        break;
    default: break;
    }
out:
    y = z * x;
    return z / 10;
}
u64 t36(u64 a, u64 b) {
    u8 x = a / 1000;
    i32 y = b;
    u32 z = a / 1000;
    y /= 7;
    x -= x - y;
    switch (y & 7) {
    case 3:
        if (low(7, 4096) > 255) {
            y += y + y;
            z ^= (x + (u8)a) % -7;
        } else {
            z ^= 100 & 11;
        }
        break;
    case 0:
        z ^= (z > 7) ? x : z;
        break;
    case 5:
        z = (i16)b | y;
    case 6:
        z = (i32)b & 3;
        for (u32 i1 = 0; i1 < (z & 3); i1++) {
            x -= 3 >> 3;
            z = y / 86400;
            if (x <= 65535) break;
            x = y << 1;
            x += z / 1000;
        }
        break;
    case 2:
        y ^= x & 2;
        x /= 100;
        break;
    default: break;
    }
    return z / 10;
}
u64 t37(u64 a, u64 b) {
    u64 x = a ^ b;
    i32 y = b;
    u64 z = a / 1000;
    z -= (x + x) / 1000;
    switch (z & 15) {
    case 1:
        y /= 3;
        break;
    case 7:
        switch (z & 15) {
        case 2:
            y -= ((i32)b >> 4) / 10;
            x = z | y;
            break;
        case 3:
            z ^= ((u32)a + 11) % 3600;
            x += (y == x) ? 3 : y;
            break;
        case 5:
            x = 1 - 65535;
        case 1:
            y = 11 ^ 4096;
            break;
        default:
            y += z / 10;
            x = (255 >= x) ? x : x;
        }
        return y + z;
    case 4:
        switch (x & 7) {
        case 4:
            y ^= (z + 7) / 1000;
            y ^= (100 >> 4) / 125;
        case 5:
            z = (y > (u32)a) ? y : 100;
            break;
        case 0:
            z = y * z;
            y = z & z;
            return x + 100;
        case 7:
            x = y << 2;
            z += x | 4096;
            break;
        case 3:
            x = (y >> 6) / 16;
            x ^= (i32)b >> 2;
            break;
        case 6:
            y ^= (z >> 6) % 5;
            break;
        default: break;
        }
        z = (z + y) / 3600;
    case 2:
        z = 4096 + 255;
        break;
    case 6:
        z -= mix(z, z);
        break;
    case 9:
        if ((i32)b == 255) {
            z -= y - (i16)b;
            y -= low(x, 4096);
        } else {
            z = (65535 >> 8) / 1000;
            x = (low(x, z) == x) ? x : z;
        }
        y /= 365;
        break;
    case 5:
        x ^= low(x, 3);
        x += (y != y) ? 255 : x;
    case 8:
        z -= x * 7;
        switch (x & 15) {
        case 4:
            x = (3 + y) / 6;
            break;
        case 3:
            y = (4096 <= z) ? y : (i32)b;
        case 6:
            y = y << 2;
            y = 7 | x;
        case 0:
            z ^= x | z;
        case 1:
            z += sign(x);
        default:
            y += (z >> 1) % -7;
            x ^= x / 11;
        }
        break;
    default:
        for (u32 i1 = 0; i1 < (y & 7); i1++) {
            z = (2 + y) % 100;
            if (z != 65535) break;
            x = (y >> 4) % -7;
        }
        x = x / 6;
    }
    return (u64)x * y + z;
}
u64 t38(u64 a, u64 b) {
    i32 x = b * 3;
    i64 y = a / 1000;
    i32 z = b * 3;
    if (y == x) goto out;
    if (y >= x) {
        z /= 100;
    } else {
        y += (x > z) ? y : y;
        if (z <= y) {
            x = z % 125;
            x = sign(z);
        } else {
            y = y ^ x;
            z ^= y % 1000;
        }
    }
    x -= sign(y);
    switch (y & 3) {
    case 6:
        z /= 3;
        return y + x;
    case 5:
        for (u32 i1 = 0; i1 < (x & 3); i1++) {
            z = low(y, z);
            x = y % 3600;
            if (y <= 3) continue;
            y = y << 3;
            x = y - y;
        }
        break;
    case 3:
        x -= (u32)a % 5;
        z /= 7;
        break;
    case 0:
        switch (z & 3) {
        case 1:
            y += x + y;
            x = (x >> 4) % 13;
        case 3:
            z = 100 & z;
            break;
        case 0:
            x = (i16)b + 4096;
            break;
        case 5:
            y = (z == x) ? y : y;
            break;
        default: break;
        }
        y /= 11;
        break;
    case 2:
        switch (z & 3) {
        case 2:
            x = (1 + z) / 86400;
            break;
        case 3:
            z = (65535 >> 6) / 641;
            z ^= (x >> 4) / 10;
            break;
        case 0:
            y -= (7 + 2) % 641;
            z -= z % 16;
        default: break;
        }
        break;
    case 7:
        for (u32 i2 = 0; i2 < (y & 7); i2++) {
            x -= mix(x, 255);
            y = low(x, x);
            if (x != y) continue;
            x = sign(y);
            z = 11 * y;
        }
        break;
    default: break;
    }
out:
    y = y >> 6;
    return y - z;
}
u64 t39(u64 a, u64 b) {
    i32 x = a ^ b;
    u32 y = a ^ b;
    u64 z = a >> 7;
    switch (x & 15) {
    case 4:
        for (u32 i1 = 0; i1 < (x & 7); i1++) {
            z ^= (y >> 8) / 641;
            x = x * y;
            if (y >= z) continue;
            x = (3 >= 100) ? y : x;
        }
        z = (z >> 5) % 60;
        break;
    case 5:
        z += x & z;
        for (u32 i2 = 0; i2 < (y & 7); i2++) {
            y ^= (2 + 255) / 86400;
            z ^= x & 4096;
            if (7 == y) break;
            y = x + z;
            x = ((i16)b + x) / 3;
        }
        break;
    case 1:
        switch (z & 7) {
        case 5:
            x = 7 & y;
            break;
        case 2:
            y = (x == (u32)a) ? y : (i16)b;
        case 0:
            y += 3 ^ (i16)b;
            break;
        case 4:
            x = (255 >> 2) / 100;
            z = (z >> 7) % 3;
            return y + x;
        default: break;
        }
        x = sign(z);
    case 2:
        if (y >= y) {
            x -= (z >> 5) / 5;
            x ^= 11 % 6;
        }
        if (255 == y) {
            z -= mix(y, (u8)a);
            z = (y >> 2) % 13;
        } else {
            x = (i16)b * 255;
        }
        return z + z;
    default:
        if (y == y) {
            y = z & 7;
            y += 255 ^ z;
        }
        if (low(z, x) < x) {
            z = y / 16;
            y = mix(z, 255);
        }
    }
    if (y != x) {
        x /= 7;
    } else {
        switch (x & 7) {
        case 2:
            y += z | x;
        case 0:
            x -= (x >> 6) / 7;
            break;
        case 1:
            x = (low(11, y) > x) ? 2 : z;
            break;
        case 5:
            y = 65535 | 11;
            z = y << 3;
            break;
        case 3:
            x ^= low(y, x);
            break;
        default: break;
        }
    }
    return z / 10;
}
u64 t40(u64 a, u64 b) {
    u8 x = a / 1000;
    u8 y = a >> 7;
    u64 z = a;
    if (4096 <= z) {
        y = (low(x, z) < x) ? x : 4096;
    } else {
        for (u32 i1 = 0; i1 < (y & 3); i1++) {
            x -= ((u8)a <= z) ? z : z;
            if (y >= y) break;
            z = z << 3;
        }
    }
    switch (x & 3) {
    case 9:
        switch (x & 7) {
        case 2:
            y = low(y, x);
            z ^= sign(y);
            break;
        case 3:
            y += ((i32)b > y) ? z : z;
            z -= z + y;
            break;
        case 1:
            y -= y << 6;
            z -= y & x;
        default: break;
        }
        break;
    case 3:
        switch (y & 7) {
        case 2:
            z ^= 255 % 1000;
            return x + 65535;
        case 4:
            y += (255 == y) ? y : z;
            z ^= (7 + y) / 13;
            break;
        case 5:
            z += y & z;
            break;
        case 1:
            y = y | x;
            return z + (u32)a;
        case 7:
            y = (low(y, (u8)a) == x) ? x : x;
            z = (i32)b - y;
        case 3:
            x = mix(x, x);
            break;
        default: break;
        }
        for (u32 i2 = 0; i2 < (x & 7); i2++) {
            x = (x < z) ? x : (i16)b;
            if ((i32)b >= y) break;
            x = x >> 1;
            y = y + z;
        }
        return x + y;
    case 5:
        for (u32 i3 = 0; i3 < (z & 7); i3++) {
            z = 65535 + (u8)a;
            if (x == x) break;
            y -= low(y, 2);
            y ^= (1 + x) % 86400;
        }
        break;
    case 1:
        for (u32 i4 = 0; i4 < (x & 3); i4++) {
            z = y * x;
            if (x == 2) continue;
            y = y + 4096;
            z += ((i16)b >> 5) / 11;
        }
        x -= y / 641;
        break;
    case 8:
        y ^= (low(z, z) < x) ? x : y;
    case 0:
        if (z != (u8)a) goto out;
        break;
    case 2:
        switch (y & 15) {
        case 3:
            z = y / 86400;
            z += low(z, x);
        case 0:
            x = y ^ y;
            break;
        case 4:
            y = (u8)a / 7;
            x ^= z + (u8)a;
        default: break;
        }
        if (low(7, x) == y) {
            z -= (11 + z) % 100;
            y = (z >> 4) / 3600;
        }
        break;
    case 4:
        z /= 3;
        if (y != y) {
            z -= sign(x);
        }
        break;
    default: break;
    }
    switch (y & 7) {
    case 3:
        switch (y & 15) {
        case 3:
            y = x >> 6;
            break;
        case 0:
            x = y & x;
            return z + y;
        case 2:
            x ^= y << 6;
            break;
        default: break;
        }
        x /= 10;
    case 2:
        z ^= z & y;
    case 4:
        x /= 7;
        y += 4096 >> 1;
        break;
    default:
        if (11 != z) {
            x = 7 ^ (u32)a;
            x = mix(z, x);
        }
        z += sign(z);
    }
out:
    x = (u32)a % 1000;
    return x;
}
u64 t41(u64 a, u64 b) {
    u8 x = b * 3;
    i32 y = a / 1000;
    i32 z = a >> 7;
    if (z < y) {
        x = x / 6;
        switch (x & 3) {
        case 1:
            x += (z >> 1) / 100;
            x = x ^ 7;
        case 5:
            x = y / 13;
            break;
        case 6:
            z = y << 2;
            y -= low(100, y);
            break;
        case 7:
            z = y + x;
            z -= (y + y) % 3;
        case 4:
            x = (u32)a * y;
            z = low(x, x);
        case 0:
            y += y / 7;
            break;
        case 8:
            z = low(z, 1);
        case 9:
            y = y / 641;
        default: break;
        }
    }
    for (u32 i1 = 0; i1 < (z & 7); i1++) {
        x ^= z * z;
        switch (x & 3) {
        case 3:
            z += 7 ^ 7;
            x = 11 / 1000;
        case 4:
            x = z | z;
            y = ((u8)a >> 6) / 16;
            break;
        case 1:
            y += (i32)b / 641;
            break;
        case 0:
            x += x + x;
            y = low(x, y);
            break;
        case 2:
            z = 255 + 11;
            y ^= z >> 3;
            break;
        default:
            y -= (i32)b / 100;
            y ^= ((u32)a > x) ? x : y;
        }
        if (100 < 65535) continue;
        y = 4096 >> 2;
    }
    switch (z & 7) {
    case 0:
        if (x == 255) {
            x = (1 + x) / 7;
        }
        return z + x;
    case 2:
        z = sign(z);
    case 3:
        x += (z >> 6) % 5;
        break;
    case 5:
        y = (z >> 1) % 10;
        switch (x & 7) {
        case 0:
            z += (z >= z) ? y : 1;
            y += (y > 3) ? x : 7;
            break;
        case 3:
            x += x - y;
        case 1:
            x = 100 * 1;
            break;
        case 5:
            x = y * y;
        default: break;
        }
    default: break;
    }
    y = y ^ (u8)a;
    return x;
}
u64 t42(u64 a, u64 b) {
    i32 x = a >> 7;
    u64 y = a >> 7;
    i32 z = a >> 7;
    z ^= 255 + x;
    switch (z & 7) {
    case 3:
        x += (x + 3) % 60;
        break;
    case 4:
        x /= 3;
        break;
    case 5:
        for (u32 i1 = 0; i1 < (z & 3); i1++) {
            y = sign(x);
            z = low(11, y);
            if (y > x) continue;
            z -= (z >> 8) / 11;
        }
        y += y - z;
    case 6:
        if (1 == x) {
            z += sign(x);
        }
    case 0:
        if (y < z) goto out;
    case 7:
        z /= 10;
        z += 1 | y;
        break;
    default:
        if (x < 100) {
            y -= sign(x);
            x -= x & 100;
        } else {
            x = z + 7;
        }
        switch (x & 3) {
        case 9:
            z -= ((i32)b >> 6) / 6;
            z += low(z, (u32)a);
            break;
        case 0:
            z = mix(y, z);
            y += sign(1);
            break;
        case 1:
            x = 7 + x;
            z = (y + 1) / 6;
            break;
        case 3:
            x = sign(4096);
        case 8:
            x = (y >> 8) / 641;
            break;
        case 6:
            y = 65535 << 1;
        case 7:
            y = (1 >= 65535) ? x : (u32)a;
            return y + x;
        case 5:
            y ^= z << 4;
            break;
        default:
            x = z % 6;
            y ^= low(x, y);
        }
    }
    switch (z & 7) {
    case 0:
        x ^= 65535 / 16;
        x -= 3 / 125;
        break;
    case 2:
        y = z | x;
        z = z ^ z;
        break;
    case 1:
        for (u32 i2 = 0; i2 < (y & 7); i2++) {
            x = x / 86400;
            if (7 < (u32)a) break;
            y = sign(2);
        }
    case 3:
        for (u32 i3 = 0; i3 < (y & 3); i3++) {
            z += x >> 4;
            z = z % 16;
            if (z != 100) break;
            x = low((i16)b, y);
        }
        if (11 <= z) {
            y -= (u32)a >> 4;
        }
        break;
    case 6:
        y /= 11;
        for (u32 i4 = 0; i4 < (z & 3); i4++) {
            x = (x + x) / 11;
            if (z <= z) continue;
            y ^= low((i16)b, x);
        }
    default:
        x /= 7;
    }
    x -= y << 2;
out:
    x = z * z;
    return z / 10;
}
u64 t43(u64 a, u64 b) {
    i32 x = b;
    i32 y = a;
    i16 z = a;
    switch (x & 3) {
    case 5:
        y /= 10;
        if (z != x) {
            z = x - y;
        }
    case 1:
        x /= 365;
        x += x ^ 65535;
    case 6:
        switch (x & 7) {
        case 0:
            y -= mix(11, y);
            break;
        case 2:
            y = 7 & z;
            break;
        case 5:
            z = (x < x) ? (i16)b : 65535;
            x = y ^ 1;
            break;
        case 4:
            x -= 65535 << 5;
        default:
            z = (u32)a * 65535;
            x += z << 4;
        }
        z += z | 255;
    case 0:
        if (x > x) {
            z = x | z;
        }
        x /= 10;
    case 4:
        y = (4096 + y) / 3600;
    case 3:
        if (x != z) {
            z = x + z;
        }
        if (z <= 2) goto out;
    default: break;
    }
    if (z < x) {
        for (u32 i1 = 0; i1 < (z & 3); i1++) {
            z = sign(y);
            if (y <= 2) continue;
            z -= z % -7;
            x ^= 11 - z;
        }
        y -= 3 + z;
    } else {
        switch (x & 7) {
        case 6:
            y = low(z, z);
            break;
        case 2:
            x -= (low(y, 2) < z) ? x : 100;
            z += sign(x);
        case 0:
            y -= (y < 100) ? z : 2;
            y += y & x;
            break;
        case 3:
            y ^= z + (u8)a;
            break;
        case 4:
            x = (u32)a % 10;
        default:
            z += x / 5;
            y ^= low(y, z);
        }
        z = (1 + (i16)b) % 7;
    }
    for (u32 i2 = 0; i2 < (x & 3); i2++) {
        x ^= y << 4;
        x /= 11;
        if (low(1, z) == 2) break;
        x += (low(x, x) > 65535) ? 4096 : y;
        y ^= 3 / 11;
    }
    switch (y & 15) {
    case 2:
        y /= 11;
    case 0:
        if (2 < z) {
            z -= 11 % 641;
        } else {
            z -= (x + 7) / 7;
        }
        x += (z + x) / 11;
        break;
    case 1:
        z -= (y == z) ? x : y;
    case 7:
        if (low(y, 100) == 255) {
            z += z / 10;
        } else {
            z += (low(z, z) == x) ? 100 : y;
            y ^= (x >> 7) % 5;
        }
        switch (x & 15) {
        case 4:
            z = 1 + y;
            break;
        case 3:
            z = mix(4096, z);
            z = x / 5;
            break;
        case 0:
            y ^= x % 125;
            x = (y + x) / 3;
            break;
        default:
            y = x ^ z;
        }
        return x + x;
    case 6:
        for (u32 i3 = 0; i3 < (y & 7); i3++) {
            z = z << 1;
            if (x < 3) break;
            z += (4096 + y) / 641;
            y = 11 + z;
        }
        break;
    case 3:
        z += (z + z) / 125;
        break;
    default: break;
    }
out:
    y = y * x;
    return x ^ z;
}
u64 t44(u64 a, u64 b) {
    i32 x = a >> 7;
    u8 y = b;
    i32 z = a ^ b;
    switch (y & 15) {
    case 4:
        y /= 100;
    case 0:
        x = y << 5;
        break;
    case 7:
        z /= 100;
        break;
    case 5:
        y /= 7;
        x /= 3;
    case 3:
        z += y >> 3;
        return x + y;
    case 2:
        switch (y & 7) {
        case 3:
            z ^= (3 >> 4) / 16;
            x -= (1 >> 2) / 641;
            break;
        case 8:
            y += z & x;
            y = mix(11, 2);
            return x + x;
        case 2:
            y -= x | 1;
        case 4:
            x = y % 10;
            x += (low(z, 2) > z) ? 1 : y;
            return x + 1;
        case 7:
            y = (z + 1) / 641;
            x = y << 5;
            break;
        case 6:
            y -= (u8)a & x;
            break;
        case 1:
            z = z << 4;
            x -= y + y;
        case 0:
            x = y / -7;
        default:
            y = 3 & y;
            z = (y + (u8)a) % 1000;
        }
        z = y / -7;
        break;
    default:
        if (100 >= x) {
            z = (y > z) ? (i16)b : z;
        } else {
            z = (low(x, z) > y) ? x : z;
        }
    }
    if (y != y) {
        switch (y & 3) {
        case 4:
            y = y << 1;
            z ^= low(100, y);
            break;
        case 3:
            x = (x >> 6) % 641;
            z -= (y > y) ? x : y;
            break;
        case 0:
            z -= mix(z, z);
            y += (z < x) ? z : y;
            break;
        case 1:
            y -= (x <= x) ? y : z;
            y = (y + y) / 5;
        case 6:
            z = (z <= x) ? 2 : x;
            z -= x ^ x;
            break;
        default: break;
        }
    } else {
        for (u32 i1 = 0; i1 < (y & 7); i1++) {
            x += (u8)a & x;
            y = (y < x) ? z : z;
            if (y == (i32)b) break;
            y -= x - y;
        }
        if (x > x) {
            y += x % -7;
            y += 4096 / -7;
        } else {
            z += (z >> 1) % 10;
        }
    }
    switch (x & 15) {
    case 4:
        if (x < y) goto out;
        z ^= (u8)a / 86400;
        break;
    case 2:
        if (x < 3) goto out;
        y = z - 100;
        break;
    case 0:
        z = y >> 5;
        break;
    default: break;
    }
    switch (z & 7) {
    case 5:
        x /= 10;
        break;
    case 8:
        z = low(z, 1);
        break;
    case 9:
        for (u32 i2 = 0; i2 < (x & 7); i2++) {
            x += 1 / 100;
            if (y > x) continue;
            x ^= 3 * x;
            z += y & y;
        }
        z += z | y;
        break;
    case 3:
        switch (x & 3) {
        case 4:
            z = (z + y) / 13;
            x = (x >= 7) ? (i16)b : 1;
            break;
        case 3:
            z += x & 7;
            break;
        case 2:
            x = 4096 | x;
        case 9:
            x = x + 4096;
            x = x | z;
            break;
        case 1:
            z -= (z < (i32)b) ? 1 : x;
            y = (z != z) ? x : x;
            return y + z;
        case 7:
            x = 3 ^ y;
            z -= x ^ x;
            break;
        case 0:
            y = y % 1000;
            y = low(z, x);
        case 5:
            z = x / 11;
            break;
        default: break;
        }
        z = mix(z, 65535);
        return x + y;
    case 1:
        switch (y & 15) {
        case 4:
            x = 65535 / 11;
            y = (i32)b ^ 4096;
            break;
        case 1:
            x = 65535 / 1000;
        case 0:
            z = (i16)b % 10;
            y = z * y;
            break;
        case 2:
            y += x * 65535;
            z = (y == 255) ? 3 : x;
        default:
            x = z / 13;
        }
        switch (x & 7) {
        case 0:
            y ^= (i32)b * z;
            z = z / 60;
            break;
        case 1:
            z = 1 + x;
        case 2:
            x ^= (low(z, (i32)b) > y) ? 65535 : x;
        case 5:
            y -= (low(255, 2) == y) ? x : z;
            z = ((i32)b + y) / 3;
            break;
        default: break;
        }
        break;
    case 6:
        if (z >= 2) {
            y -= 65535 << 1;
        } else {
            y = sign(z);
            x ^= low(z, y);
        }
    case 4:
        y = (z + y) / 6;
        x = x ^ y;
    case 2:
        if (y < x) goto out;
        y ^= mix(z, y);
    default: break;
    }
out:
    y = 65535 / 60;
    return (u64)x * y + z;
}
u64 t45(u64 a, u64 b) {
    u32 x = b * 3;
    i32 y = a ^ b;
    i32 z = a >> 7;
    for (u32 i1 = 0; i1 < (x & 3); i1++) {
        if ((i16)b != y) {
            z = x + y;
        } else {
            y ^= y & y;
        }
        x += (7 < 100) ? (u8)a : y;
        if (y < x) continue;
        z += x - z;
    }
    y += y * y;
    return y - z;
}
u64 t46(u64 a, u64 b) {
    i32 x = b * 3;
    u32 y = b * 3;
    u8 z = a / 1000;
    x ^= (u32)a & y;
    x -= x - x;
    y = 2 - z;
    z /= 11;
    return (u64)x * y + z;
}
u64 t47(u64 a, u64 b) {
    u32 x = a >> 7;
    i32 y = a >> 7;
    u64 z = a ^ b;
    x = (255 <= z) ? x : z;
    y ^= y << 3;
    switch (x & 7) {
    case 3:
        switch (y & 15) {
        case 0:
            x += sign(y);
        case 3:
            z ^= (y >= y) ? z : x;
            y = low(z, x);
            break;
        case 4:
            y = low(y, 100);
            return y + 4096;
        case 1:
            y += mix(z, z);
            y = y % 86400;
            return y + (i16)b;
        default: break;
        }
        return y + x;
    case 0:
        y = y % 641;
        break;
    case 2:
        y = (65535 >> 8) / -7;
        break;
    default: break;
    }
    switch (y & 15) {
    case 0:
        for (u32 i1 = 0; i1 < (z & 3); i1++) {
            x += y % 10;
            if (z != y) break;
            x ^= x + y;
            z ^= (z >> 6) / 125;
        }
        break;
    case 4:
        x /= 7;
        break;
    case 5:
        y += x | x;
        if (z != (i32)b) {
            x = z + 11;
            z -= x | 100;
        }
        break;
    case 1:
        if (x > z) {
            y = x ^ 65535;
        }
        return x + (u32)a;
    case 6:
        switch (x & 15) {
        case 7:
            y = (z == (u8)a) ? z : 11;
            x = y * z;
            break;
        case 9:
            y = x | 3;
        case 2:
            y ^= 7 & z;
            y += low(255, x);
            break;
        case 3:
            y ^= low(x, (u8)a);
            break;
        case 5:
            y = x ^ z;
            z ^= (low(3, z) < 11) ? x : x;
            break;
        case 1:
            y = (x > x) ? y : 2;
        case 0:
            x = y / 13;
            z = sign(x);
            break;
        case 4:
            y = z + (u8)a;
            y = 4096 / 13;
            break;
        default: break;
        }
    default:
        y = (z == z) ? 65535 : y;
    }
    return x ^ z;
}
u64 t48(u64 a, u64 b) {
    u64 x = a;
    u32 y = a >> 7;
    u64 z = a;
    switch (z & 15) {
    case 4:
        y = (y + x) / 6;
        y = 11 % 16;
        break;
    case 3:
        switch (x & 15) {
        case 5:
            x = y * x;
        case 2:
            x += y >> 3;
        case 1:
            z = y / 1000;
            break;
        case 4:
            z += (i16)b - z;
            break;
        default: break;
        }
        break;
    case 0:
        z = ((i16)b != x) ? x : z;
    case 5:
        x = (x >= x) ? 11 : 65535;
        z = ((i32)b >= z) ? x : 2;
        break;
    case 2:
        y /= 3;
        break;
    default:
        switch (x & 15) {
        case 1:
            y = mix(y, y);
            break;
        case 5:
            y = (u8)a % 16;
        case 4:
            z = y ^ 4096;
            break;
        case 0:
            x = x + y;
            break;
        case 3:
            z = z % 3;
            y = sign(4096);
            break;
        default: break;
        }
    }
    y = (y + (i16)b) / 6;
    return x;
}
u64 t49(u64 a, u64 b) {
    i32 x = b * 3;
    i16 y = b * 3;
    i64 z = a / 1000;
    switch (y & 15) {
    case 3:
        if (low(255, y) == x) goto out;
        x = x + x;
    case 5:
        for (u32 i1 = 0; i1 < (z & 3); i1++) {
            y += sign((i16)b);
            if (y == x) break;
            z -= 7 / 11;
        }
        y = (low(y, y) > 3) ? z : z;
    case 6:
        switch (z & 7) {
        case 2:
            x = mix(y, y);
            break;
        case 3:
            z ^= mix(z, x);
            z ^= 11 / 13;
            return y + 7;
        case 4:
            y ^= z % 16;
            break;
        default:
            z = y / 16;
        }
        switch (z & 7) {
        case 2:
            x = low(2, y);
            break;
        case 4:
            y = (low(z, (i16)b) < y) ? z : y;
        case 5:
            y = y / -7;
            z ^= z + z;
            break;
        case 7:
            y = mix(z, 100);
        case 3:
            z += low(z, z);
            break;
        case 6:
            z ^= (u32)a << 3;
            x += 4096 * z;
            return x + 100;
        default:
            z = y * x;
            x ^= 2 >> 2;
        }
    case 1:
        x = x ^ 1;
        break;
    case 4:
        if ((i16)b >= x) {
            y ^= x << 3;
        }
    case 7:
        if ((u32)a >= z) {
            z = (x == x) ? 2 : 2;
            z -= z >> 4;
        } else {
            y = y * x;
        }
        z ^= (y == (i16)b) ? z : x;
    default:
        if (z < x) {
            z ^= (z + z) / 1000;
        }
        switch (y & 15) {
        case 1:
            x = x & y;
            break;
        case 4:
            y = (z + z) % 5;
            z ^= (z == z) ? x : z;
            return x + z;
        case 2:
            x += (u8)a + x;
            break;
        case 5:
            y ^= mix(y, z);
            z ^= (z >= z) ? (u8)a : (u8)a;
            return x + x;
        default: break;
        }
    }
    z /= 7;
    switch (z & 3) {
    case 9:
        z /= 100;
        y += z | x;
        break;
    case 7:
        switch (y & 3) {
        case 4:
            x = (low(x, x) < y) ? 1 : z;
        case 2:
            z = (low(x, (u32)a) < y) ? 1 : z;
            return x + 2;
        case 1:
            z = y + y;
            y -= (z >> 6) % 7;
            break;
        case 0:
            y -= x * x;
            y = 11 / 3;
            break;
        default:
            x -= y / 13;
        }
        break;
    case 4:
        x = 7 % 641;
    case 3:
        if (x != x) {
            y = x >> 4;
        }
        switch (x & 15) {
        case 1:
            z = (1 >> 4) / 60;
            z = 255 << 2;
        case 6:
            x = z >> 3;
            x = y % 60;
            break;
        case 7:
            z ^= 65535 % 3;
            x -= ((u8)a != y) ? y : z;
        case 4:
            x = 1 >> 3;
            break;
        case 5:
            z = 4096 | y;
            z -= (z == z) ? z : x;
            break;
        case 3:
            z ^= mix(y, 4096);
        default: break;
        }
        return x + y;
    case 0:
        if (z == z) {
            z = 3 * z;
        }
        z /= 7;
    case 5:
        if (z != y) goto out;
        y = z ^ y;
        return y + y;
    case 2:
        z = y << 3;
        break;
    case 8:
        z = ((u32)a + x) / 6;
        break;
    default: break;
    }
    if (z > y) {
        if ((i16)b < y) goto out;
        y = y ^ z;
    }
out:
    y = (2 >> 6) % 16;
    return x;
}
u64 t50(u64 a, u64 b) {
    u32 x = a ^ b;
    u32 y = a ^ b;
    i32 z = b * 3;
    switch (y & 3) {
    case 6:
        x = y % 3;
        x += low(z, x);
        break;
    case 0:
        y = (y >> 7) / 6;
        x -= sign(x);
    case 5:
        if (low(x, x) > 2) {
            x = y >> 6;
            z = z & y;
        }
        y ^= x ^ 2;
    case 1:
        switch (y & 7) {
        case 6:
            x = sign(z);
        case 0:
            x ^= z + x;
            y += 1 * 11;
            break;
        case 9:
            x ^= 2 / 60;
            y = y - y;
            break;
        case 1:
            x ^= 1 | z;
            y ^= z << 5;
            break;
        case 3:
            y = y >> 4;
            y ^= mix(255, 11);
        case 7:
            z = (x >> 2) / 3600;
            return y + y;
        case 8:
            x = sign(z);
            break;
        case 2:
            z ^= 7 << 4;
            z = z + (i16)b;
            break;
        default: break;
        }
        x /= 100;
        break;
    case 2:
        z /= 365;
        x = y >> 3;
    case 4:
        if (low(x, y) > 7) goto out;
        break;
    default:
        if (4096 >= x) {
            y = (100 == x) ? 7 : z;
        }
        x /= 11;
    }
    if ((i16)b >= 11) {
        if (z < 3) {
            y ^= (y > x) ? y : y;
            z -= z / 100;
        }
    }
    z -= x << 6;
    switch (y & 7) {
    case 2:
        z ^= (z + y) / 10;
        z ^= z | y;
        break;
    case 4:
        if (x > y) {
            x = x ^ x;
            z = low(y, x);
        }
        for (u32 i1 = 0; i1 < (y & 3); i1++) {
            x ^= 2 | z;
            z -= x | 65535;
            if (x < (i16)b) break;
            y = mix(y, (u32)a);
            x = 65535 * x;
        }
        return y + (u32)a;
    case 3:
        y -= mix(x, x);
        switch (z & 7) {
        case 1:
            z = (11 >> 3) / 86400;
            break;
        case 0:
            z ^= 65535 - y;
            y = y + y;
            break;
        case 4:
            x ^= z / 60;
            break;
        default: break;
        }
        break;
    case 1:
        switch (z & 7) {
        case 2:
            z += x + 2;
            z ^= z ^ 4096;
            break;
        case 5:
            y ^= (i32)b | 7;
            x = y & y;
            break;
        case 3:
            z ^= mix(y, x);
            break;
        case 4:
            z -= (y >= x) ? x : x;
            break;
        default:
            x += ((u8)a + x) / 3;
        }
        break;
    case 0:
        y = (x + z) / 3;
        switch (x & 15) {
        case 7:
            y += y % 3;
            break;
        case 5:
            y -= (x >> 6) / 641;
            x ^= ((u32)a >= z) ? x : y;
        case 2:
            y = (2 + x) / 100;
            y = z - x;
            break;
        case 0:
            x = y % 86400;
            x = low(z, 7);
            return z + (i32)b;
        case 4:
            x ^= z / 10;
        case 1:
            z = (z >= x) ? z : x;
            z = (u8)a + (i16)b;
        default: break;
        }
        break;
    default: break;
    }
out:
    x = (y <= 7) ? x : 100;
    return z / 10;
}
u64 t51(u64 a, u64 b) {
    u32 x = a;
    i64 y = a >> 7;
    u32 z = a / 1000;
    switch (x & 7) {
    case 6:
        switch (x & 7) {
        case 5:
            z ^= 1 % -7;
            x ^= (u32)a % 86400;
            break;
        case 0:
            z = (low(x, 2) > y) ? 4096 : x;
            x = (x != 2) ? z : 100;
        case 4:
            z = ((i32)b + x) % -7;
            break;
        case 2:
            z += y ^ y;
            x = sign(z);
            break;
        default: break;
        }
        if (z <= y) {
            x = 255 / 5;
            y = x + y;
        }
    case 3:
        z ^= y - y;
    case 4:
        if (low(x, x) == z) {
            z = x << 4;
        }
    case 2:
        switch (z & 7) {
        case 3:
            x -= 1 << 5;
            y ^= (low(z, (i16)b) < z) ? x : 2;
            break;
        case 9:
            y = sign(y);
        case 4:
            x = (i16)b ^ z;
        case 5:
            z += z | x;
            break;
        case 7:
            z -= (low(y, 4096) > (i16)b) ? y : x;
        case 6:
            z = sign(z);
        case 8:
            z = (z != z) ? x : x;
            z = 1 / 16;
        case 0:
            z = mix(z, y);
            x = (i32)b >> 6;
            break;
        default: break;
        }
        if (y < x) goto out;
    case 0:
        switch (y & 7) {
        case 5:
            x -= z / 16;
            x -= x ^ (i32)b;
            return x + 2;
        case 0:
            x += y ^ y;
            y = low(7, x);
        case 3:
            y = y ^ 11;
            break;
        case 7:
            y = z ^ x;
            x += y / 7;
        case 6:
            x = (z < y) ? 7 : 3;
            z ^= (x < x) ? 2 : z;
            break;
        case 2:
            z ^= (2 >= y) ? y : x;
            y -= (low(255, 65535) < 7) ? z : x;
        default:
            y -= y << 3;
            y ^= x << 3;
        }
        break;
    case 5:
        switch (y & 7) {
        case 4:
            y = z * (i16)b;
            break;
        case 2:
            z = (i32)b | z;
        case 5:
            z = y + z;
            break;
        case 6:
            x = (3 < z) ? z : y;
            break;
        case 3:
            x += 1 / 641;
        default:
            x = (i16)b ^ (i16)b;
            z = sign(z);
        }
        y ^= (z < x) ? y : (u8)a;
    default:
        x = mix(z, (i16)b);
        for (u32 i1 = 0; i1 < (y & 7); i1++) {
            x = (y > x) ? 255 : x;
            y = 255 & z;
            if (low(y, x) > 2) continue;
            z += 3 >> 4;
        }
    }
    y ^= 65535 + 7;
    z = sign(y);
    switch (z & 15) {
    case 0:
        y = x + 1;
        y += z ^ y;
        return y + x;
    case 1:
        for (u32 i2 = 0; i2 < (z & 3); i2++) {
            z ^= z - 11;
            if (y == y) continue;
            x = z + x;
        }
        if (y == y) goto out;
        break;
    case 5:
        y /= 3;
        return z + 65535;
    case 2:
        z = x >> 3;
        return z + y;
    case 6:
        for (u32 i3 = 0; i3 < (z & 3); i3++) {
            x ^= y - z;
            z = mix(z, 3);
            if (z <= y) break;
            y += y << 4;
        }
        x /= 7;
    default:
        if (z > z) {
            x += mix((u32)a, y);
            y = y >> 5;
        } else {
            z -= sign(y);
        }
        z -= (x <= y) ? 1 : x;
    }
out:
    y = mix(z, z);
    return (u64)x * y + z;
}
u64 t52(u64 a, u64 b) {
    u32 x = a;
    i32 y = a >> 7;
    u32 z = b * 3;
    if (y < z) goto out;
    switch (x & 15) {
    case 0:
        y += (65535 < z) ? y : y;
        z += y * z;
        break;
    case 4:
        switch (y & 15) {
        case 4:
            y += (x >= z) ? z : y;
            x += (2 + 65535) % 3;
            break;
        case 2:
            x += low(y, 100);
            return y + 4096;
        case 5:
            y -= (x > 11) ? (u8)a : 11;
            z += mix(y, x);
            break;
        case 1:
            z = y % -7;
            break;
        case 6:
            y += y ^ y;
            z = x - y;
            break;
        default: break;
        }
        z -= (65535 == z) ? x : y;
    case 3:
        if (low(1, (u8)a) == (i32)b) {
            x = (low(y, y) == y) ? 3 : y;
            y += x | z;
        } else {
            y ^= (2 >> 5) % 5;
        }
        x = z >> 4;
        break;
    case 1:
        for (u32 i1 = 0; i1 < (z & 7); i1++) {
            z = (y + z) % 86400;
            if (z > z) break;
            y -= (low(y, 255) > 100) ? 7 : x;
        }
        break;
    default:
        z = x - z;
    }
    if (y == x) {
        y /= 11;
        if (low(z, x) == y) goto out;
    } else {
        if (x != z) {
            x = (z > x) ? x : 11;
            z = (i16)b + 255;
        }
        y /= 365;
    }
out:
    y = y + z;
    return (u64)x * y + z;
}
u64 t53(u64 a, u64 b) {
    u32 x = a ^ b;
    i64 y = b;
    i32 z = a ^ b;
    z /= 100;
    switch (z & 7) {
    case 0:
        switch (y & 3) {
        case 8:
            x = (100 + y) % 13;
            y -= z * z;
        case 2:
            x += y ^ y;
            return x + y;
        case 3:
            y = x / 3;
            x = (y > z) ? (i32)b : x;
            break;
        case 4:
            z += ((u32)a >> 4) / 100;
            break;
        case 1:
            y -= y % 10;
            y -= z * x;
            break;
        case 0:
            x ^= y + x;
            y = sign((u32)a);
            return x + y;
        case 5:
            x = z / 5;
            z += y / 5;
            return z + x;
        case 9:
            x ^= ((u8)a > z) ? z : 1;
            break;
        default: break;
        }
    case 1:
        y -= (y >> 5) / 11;
        break;
    case 4:
        x /= 3;
        for (u32 i1 = 0; i1 < (x & 7); i1++) {
            x ^= (u8)a / 641;
            if (y == (u32)a) break;
            x ^= x | (u8)a;
            x = ((i32)b < 4096) ? x : x;
        }
        break;
    default: break;
    }
    return x + y;
}
u64 t54(u64 a, u64 b) {
    u32 x = a / 1000;
    u32 y = a;
    i16 z = a >> 7;
    for (u32 i1 = 0; i1 < (z & 7); i1++) {
        switch (x & 3) {
        case 8:
            z += y >> 1;
            y -= low(z, 7);
            break;
        case 7:
            x -= z + x;
        case 0:
            y = (z <= 11) ? y : z;
            y = sign(x);
            break;
        case 6:
            x = mix((i32)b, (i32)b);
            break;
        case 1:
            y -= x >> 6;
        case 3:
            y = (z > x) ? x : y;
            return z + y;
        case 4:
            z += (z != 3) ? z : x;
        case 2:
            z = 1 % 5;
        default: break;
        }
        if (low(z, y) < 1) goto out;
        if (z < x) continue;
        z -= 4096 / 125;
    }
    switch (y & 3) {
    case 1:
        y = (x < x) ? z : z;
        z /= 3;
        break;
    case 0:
        y ^= (z + 4096) / 100;
        for (u32 i2 = 0; i2 < (z & 3); i2++) {
            z -= sign(z);
            y = sign(z);
            if (low(y, x) == y) continue;
            z = (x >> 6) % 125;
        }
    case 3:
        switch (z & 15) {
        case 3:
            x += y + 4096;
            z = y - 1;
        case 1:
            z = x / 86400;
        case 0:
            z += mix(255, y);
        default: break;
        }
        break;
    default: break;
    }
out:
    x = x ^ z;
    return x;
}
u64 t55(u64 a, u64 b) {
    i64 x = a ^ b;
    i64 y = a / 1000;
    i32 z = b * 3;
    if (x < y) goto out;
    x = (low(x, x) < y) ? y : y;
    x /= 365;
out:
    x = mix(4096, (i32)b);
    return x;
}
u64 t56(u64 a, u64 b) {
    u32 x = a;
    u8 y = a >> 7;
    u64 z = a ^ b;
    z -= ((i32)b + x) % 1000;
    for (u32 i1 = 0; i1 < (x & 3); i1++) {
        if (low(255, 11) < z) {
            z ^= 3 >> 1;
            z = low(z, x);
        } else {
            z = y ^ (i32)b;
        }
        switch (y & 3) {
        case 2:
            z ^= x / 10;
        case 6:
            x += (y + 3) / 60;
        case 3:
            y += z ^ 255;
            x = y * x;
            break;
        case 1:
            x = x - 11;
            return z + 7;
        case 7:
            z = (i32)b - z;
        case 0:
            x ^= 7 >> 2;
            return y + z;
        case 9:
            z = sign((i32)b);
            y = (u32)a & y;
            break;
        case 8:
            x -= (y + x) / 125;
            x -= (x == 65535) ? y : z;
        default:
            x = z & z;
            z -= (x >> 2) / 13;
        }
        if (3 == x) continue;
        z += x - 3;
    }
    for (u32 i2 = 0; i2 < (z & 7); i2++) {
        switch (x & 15) {
        case 0:
            x = (y >> 5) % 6;
            y = y << 6;
            break;
        case 3:
            y -= y - x;
        case 2:
            x = (z == 1) ? 3 : z;
            break;
        default:
            y -= mix(y, x);
        }
        if (z == z) continue;
        y ^= z * z;
        z = (x + y) / 3600;
    }
    return y - z;
}
u64 t57(u64 a, u64 b) {
    i32 x = a;
    u32 y = a / 1000;
    u8 z = a / 1000;
    switch (x & 15) {
    case 3:
        for (u32 i1 = 0; i1 < (x & 7); i1++) {
            y += y & (u32)a;
            if (low(y, 3) < y) continue;
            z += x ^ y;
        }
        y = (i16)b * y;
        break;
    case 6:
        z = z | x;
        if (low(x, z) == x) {
            x = z & x;
        }
    case 4:
        y += (x + y) / 125;
        y /= 3;
        break;
    case 0:
        z = z ^ 255;
        if (1 == z) goto out;
        break;
    case 1:
        y -= y ^ y;
    default:
        x /= 365;
        if (y <= y) goto out;
    }
    switch (z & 3) {
    case 2:
        x ^= ((u32)a >= 1) ? z : y;
        switch (x & 15) {
        case 1:
            x = z & y;
            break;
        case 5:
            y = sign(z);
            break;
        case 3:
            z -= 1 << 2;
            break;
        case 2:
            x -= x << 2;
            return y + z;
        case 6:
            x ^= (1 + 11) / 13;
            z = x / 11;
            break;
        case 0:
            z = y / 1000;
            x = sign(z);
        default:
            y += 7 * 3;
        }
        break;
    case 5:
        x = y - 1;
        y = (3 >> 3) / -7;
        return x + 1;
    case 1:
        switch (y & 7) {
        case 4:
            x -= (x < z) ? x : 2;
            y = x / 13;
        case 0:
            x = z & x;
            return z + x;
        case 2:
            y -= (y + z) / 641;
            return z + y;
        default: break;
        }
        y ^= y & x;
    case 3:
        if (low(y, x) == 2) {
            x += (z >> 1) / 125;
        } else {
            x = (low(y, 2) > z) ? y : z;
            x = z << 2;
        }
        x = z * z;
    case 6:
        z /= 3;
    default:
        switch (y & 3) {
        case 0:
            z -= (low(z, y) == y) ? z : 7;
        case 5:
            z = (y >> 5) / 60;
            x -= 2 << 2;
            return z + 11;
        case 3:
            z = x >> 1;
            break;
        case 1:
            y = (1 + y) / 10;
            x ^= x & x;
        case 4:
            z -= low(x, y);
            z += 65535 | z;
        case 7:
            y = x + y;
            z ^= 11 / 10;
            break;
        default:
            x ^= 255 / 3600;
            x = (z + (i16)b) % 16;
        }
    }
    switch (x & 7) {
    case 2:
        y = y / 13;
        y = (y <= 3) ? 1 : x;
        break;
    case 6:
        z = z / 60;
        if (y != y) {
            z = y ^ y;
            z = y << 1;
        }
    case 0:
        if (low(7, z) > x) {
            z -= z + z;
            x ^= (y >> 3) / 100;
        } else {
            y += y / 7;
            z = (z <= z) ? z : (u32)a;
        }
        x += y ^ y;
        break;
    case 3:
        z = 2 >> 6;
        for (u32 i2 = 0; i2 < (y & 7); i2++) {
            y ^= mix(x, z);
            if (low(x, y) == 4096) continue;
            z = z ^ z;
        }
        break;
    case 8:
        if (z != y) goto out;
        if (4096 > z) goto out;
        break;
    case 1:
        z = mix(x, y);
        if (x != y) goto out;
    case 9:
        z = sign(3);
    case 4:
        x = x / 10;
        return z + z;
    default: break;
    }
out:
    x = (x + y) / 6;
    return x ^ z;
}
u64 t58(u64 a, u64 b) {
    i64 x = b * 3;
    u32 y = a ^ b;
    u8 z = b * 3;
    x = 100 & z;
    if (low(y, z) == z) {
        if (y <= (u32)a) {
            y += 1 - z;
        } else {
            y += z & (i16)b;
            y = z / 10;
        }
    } else {
        switch (y & 15) {
        case 9:
            z = sign(y);
            return y + 65535;
        case 2:
            z = (z >> 1) / 1000;
            z = (i16)b << 6;
        case 0:
            x -= (z + x) % 100;
            break;
        case 6:
            x += x % 3;
            x ^= x % 3600;
            break;
        case 7:
            z = x & y;
            y = (z >> 1) / 641;
            break;
        case 8:
            z = y / 5;
            break;
        case 4:
            x -= z + x;
            z = (11 != 255) ? y : y;
            break;
        case 5:
            x = (y >> 5) / 13;
            x -= y / 5;
            break;
        default: break;
        }
    }
    switch (y & 15) {
    case 1:
        switch (y & 3) {
        case 1:
            z = (u32)a << 2;
            break;
        case 5:
            z = (z >> 8) % 1000;
            x += (y + z) / -7;
            break;
        case 2:
            x ^= y * (i16)b;
            y = 1 % 3;
            break;
        case 6:
            z = x / 10;
            x += low(100, x);
            break;
        case 3:
            y += low(z, x);
            y += z - y;
            break;
        default:
            z = y * 100;
            z = 65535 | y;
        }
        break;
    case 6:
        x = z >> 5;
        break;
    case 4:
        x = mix(y, z);
        z ^= low(x, x);
        return y + z;
    case 3:
        x -= (x + y) / 3600;
        switch (y & 15) {
        case 2:
            y = y * y;
            break;
        case 4:
            z = mix(x, z);
            y += (u8)a | x;
            break;
        case 3:
            y = (x >> 3) / 86400;
            break;
        case 0:
            x ^= (low(x, 7) > x) ? x : 3;
            z = 4096 / 641;
            break;
        default:
            z = 2 & 65535;
            y = (65535 < z) ? 7 : y;
        }
        break;
    case 0:
        for (u32 i1 = 0; i1 < (x & 7); i1++) {
            x = y | 4096;
            if (low(7, y) == x) break;
            y = x - x;
            x -= (z >> 8) / 1000;
        }
        if (255 == 3) {
            y = low(y, y);
        }
        break;
    default:
        y = low(z, x);
    }
    return x ^ z;
}
u64 t59(u64 a, u64 b) {
    i32 x = b;
    u32 y = b * 3;
    i32 z = a ^ b;
    switch (z & 15) {
    case 4:
        switch (z & 3) {
        case 0:
            x = 11 + z;
            y ^= x << 4;
        case 4:
            y = (low(y, x) > x) ? z : x;
            x ^= low(y, y);
        case 2:
            z ^= z - 65535;
            return z + 2;
        case 5:
            x ^= low(255, y);
            x ^= (x >= (i32)b) ? 7 : y;
        default: break;
        }
    case 6:
        y = y << 4;
        switch (y & 7) {
        case 3:
            y = sign(z);
            x -= y * 2;
            break;
        case 2:
            z = (3 > z) ? y : z;
        case 5:
            x += (y + y) / 3;
            break;
        case 6:
            z = (z > z) ? 3 : z;
            x = y / 641;
            break;
        case 7:
            y ^= 7 | z;
            x += (z + y) / 86400;
            break;
        case 1:
            y ^= 7 / 3;
            z ^= x - x;
            break;
        default:
            z = (z + z) / 5;
            y = mix(x, x);
        }
        break;
    case 7:
        if (low(x, x) > 11) goto out;
        switch (x & 15) {
        case 3:
            x -= x - 4096;
            y = 7 & z;
            break;
        case 2:
            x -= 100 / 11;
        case 0:
            x = low(255, y);
            y = (11 == y) ? 4096 : x;
        case 5:
            z -= (x != 3) ? z : x;
        default: break;
        }
        break;
    case 5:
        switch (y & 3) {
        case 0:
            x = (y >= 2) ? y : x;
            break;
        case 5:
            z -= low(z, z);
            z = z + x;
            break;
        case 6:
            x -= (x > 4096) ? 255 : z;
        case 1:
            z ^= (z + z) / 7;
            break;
        case 2:
            z -= (x < x) ? z : z;
            break;
        default:
            x = ((i16)b >> 1) / 60;
            z ^= 65535 / 11;
        }
    case 3:
        z /= 3;
    case 0:
        x /= 365;
        return x + x;
    default: break;
    }
    y += (low(x, (i16)b) == x) ? y : y;
    for (u32 i1 = 0; i1 < (y & 7); i1++) {
        x = z >> 6;
        switch (y & 7) {
        case 4:
            x = 65535 * x;
            y ^= y << 4;
            break;
        case 8:
            x -= 3 + x;
        case 6:
            z ^= (z == 4096) ? y : x;
            break;
        case 0:
            x -= (z != x) ? x : y;
            z += (low(z, y) < z) ? y : y;
        case 9:
            z = (x < x) ? y : x;
        case 7:
            y -= y ^ x;
            y -= z % 1000;
            return y + 255;
        case 3:
            x = (i32)b >> 2;
            y = x + x;
        case 5:
            y = (low(z, z) == (u32)a) ? (u8)a : x;
            y = 100 & z;
        default:
            x = (y >> 8) / 100;
        }
        if (y < 2) break;
        x = (y > 1) ? 4096 : y;
        y ^= (z >> 4) % 5;
    }
out:
    z = sign(y);
    return (u64)x * y + z;
}
u64 t60(u64 a, u64 b) {
    u64 x = a;
    u32 y = b * 3;
    u32 z = a / 1000;
    for (u32 i1 = 0; i1 < (y & 3); i1++) {
        z = (z == z) ? x : z;
        if (3 > y) {
            x = 65535 << 5;
            x = y >> 6;
        } else {
            x = sign(z);
        }
        if (low(z, x) == (u32)a) continue;
        z += x * z;
        z = (2 >> 4) / 125;
    }
    z += y / 3;
    z ^= x - y;
    return x;
}
u64 t61(u64 a, u64 b) {
    i32 x = a ^ b;
    u32 y = a >> 7;
    i32 z = a;
    y += z - x;
    if (100 >= 65535) {
        y /= 10;
    }
    y = mix((u8)a, (i32)b);
    switch (y & 7) {
    case 4:
        y = y | (u8)a;
        if (7 <= y) {
            y ^= z - 255;
            y += (7 >= 65535) ? x : z;
        } else {
            y ^= (y >> 5) % 86400;
            x += (4096 == y) ? z : x;
        }
        break;
    case 1:
        for (u32 i1 = 0; i1 < (z & 3); i1++) {
            x += z | (i16)b;
            if (y < y) continue;
            z = (x >> 4) / 100;
            y -= (x >= (u8)a) ? z : y;
        }
        break;
    case 3:
        y -= x >> 3;
        break;
    default:
        y += x & 4096;
        switch (y & 7) {
        case 4:
            y = sign(y);
            break;
        case 7:
            z ^= (i16)b ^ y;
            x += x * z;
            break;
        case 6:
            x += (y < z) ? (i32)b : y;
            break;
        case 8:
            y = (z < y) ? 100 : z;
            z = 100 / 3600;
            break;
        case 0:
            y ^= (u32)a << 1;
            y ^= y * y;
            return y + z;
        case 2:
            x = low(y, x);
            break;
        case 5:
            y = z / 3600;
            y = sign(y);
        case 1:
            x = (y >> 1) / 60;
            break;
        default:
            z -= (65535 + x) % 3600;
            x += y | z;
        }
    }
    return x;
}
u64 t62(u64 a, u64 b) {
    u64 x = a;
    i16 y = a / 1000;
    i64 z = a >> 7;
    for (u32 i1 = 0; i1 < (z & 3); i1++) {
        switch (x & 3) {
        case 6:
            y ^= (z >> 7) / 3;
            y = mix(y, (u8)a);
            break;
        case 3:
            z ^= (z >= z) ? (u8)a : 2;
            break;
        case 5:
            x ^= (z + z) % 16;
        case 7:
            y -= x / -7;
            z = (low(z, 65535) == z) ? x : 4096;
            break;
        case 0:
            z -= z % 16;
            z += z ^ x;
            break;
        case 1:
            z = y % 86400;
            break;
        default: break;
        }
        if (y <= y) continue;
        y ^= (65535 > z) ? (i16)b : y;
        z = 255 - 7;
    }
    if ((i32)b > x) {
        if (z == x) goto out;
        if (z != (i16)b) {
            x -= 3 % 125;
        } else {
            y = y % 11;
            z += (y > z) ? (u32)a : y;
        }
    } else {
        y = (11 >> 6) % 60;
        y = z * 7;
    }
out:
    z = 2 >> 6;
    return (u64)x * y + z;
}
u64 t63(u64 a, u64 b) {
    i32 x = a >> 7;
    u32 y = a;
    u64 z = a;
    x /= 10;
    for (u32 i1 = 0; i1 < (y & 3); i1++) {
        switch (y & 15) {
        case 0:
            y -= (x + y) / 641;
            break;
        case 1:
            z ^= low(y, x);
            y -= 65535 / 13;
        case 4:
            z = mix(7, y);
            return y + y;
        case 2:
            z -= z << 2;
            y = (x + y) % 60;
        default: break;
        }
        if (11 == 100) break;
        y = ((i16)b < x) ? z : y;
        x -= (i32)b | y;
    }
    for (u32 i2 = 0; i2 < (y & 7); i2++) {
        z = (low(z, z) > z) ? 100 : z;
        x /= 100;
        if ((u8)a == z) break;
        y = 255 * x;
        z += (x >> 1) % -7;
    }
    return z / 10;
}
u64 t64(u64 a, u64 b) {
    i64 x = a;
    u32 y = b;
    u8 z = b;
    z ^= (u8)a / 13;
    for (u32 i1 = 0; i1 < (x & 7); i1++) {
        z /= 11;
        y /= 11;
        if (low(z, z) == y) continue;
        y = z - x;
    }
    if (3 == x) {
        if (11 > x) {
            z ^= 4096 * y;
        }
        if (255 <= (u32)a) {
            y = (z >> 1) % 60;
            x -= z & x;
        }
    }
    switch (x & 7) {
    case 0:
        if (y < x) {
            x += z & z;
        }
        if (y >= (u8)a) {
            z += y & 11;
        }
    case 2:
        switch (x & 3) {
        case 3:
            x -= mix(4096, y);
            return z + x;
        case 0:
            z = x / 86400;
            break;
        case 7:
            y ^= (7 == y) ? z : x;
            break;
        case 2:
            y = (x > z) ? y : x;
            break;
        case 4:
            x = x ^ 7;
            x = 100 ^ y;
            break;
        case 5:
            z ^= mix(z, z);
            x ^= sign(z);
            break;
        default:
            y -= z >> 2;
        }
        if (x <= (i32)b) {
            x -= (z == y) ? z : z;
        } else {
            y ^= (255 + y) % 125;
            y = y >> 6;
        }
        break;
    case 6:
        switch (x & 7) {
        case 6:
            z = (2 >= x) ? z : y;
            break;
        case 2:
            z = z ^ y;
            x = (y < y) ? 100 : 65535;
            break;
        case 3:
            y += y + z;
            break;
        case 5:
            y = (z >> 5) / 3;
            return z + z;
        case 1:
            y -= (y + x) / 60;
            y ^= 255 | z;
            break;
        default:
            y += (i32)b % 60;
            y = x - x;
        }
        y /= 11;
        break;
    case 3:
        if (z < y) goto out;
    case 1:
        y /= 3;
        y = sign(y);
        break;
    default: break;
    }
out:
    y = z | x;
    return z / 10;
}
u64 t65(u64 a, u64 b) {
    u32 x = a ^ b;
    u64 y = b * 3;
    i32 z = a ^ b;
    if (low(y, y) < x) goto out;
    switch (z & 15) {
    case 0:
        switch (x & 7) {
        case 4:
            z -= 100 | 7;
            break;
        case 2:
            y = (z + y) / 86400;
            y ^= (low(z, 255) > y) ? z : y;
            break;
        case 1:
            x -= (low(x, x) < (i32)b) ? z : x;
            z = x - (i32)b;
            return y + y;
        case 0:
            z += (x + y) / 100;
            y += (x >> 8) / 5;
            break;
        default: break;
        }
        switch (y & 7) {
        case 0:
            y -= (x + y) % 11;
        case 1:
            y = 65535 % -7;
            x += (y >= (u8)a) ? z : z;
            break;
        case 4:
            y = mix(y, z);
            z ^= (i32)b | x;
        default: break;
        }
        break;
    case 5:
        x = low((u32)a, z);
        y /= 7;
    case 6:
        y += z * z;
        break;
    case 4:
        z ^= sign(y);
        if (z <= y) goto out;
        return z + z;
    case 1:
        if (z < y) goto out;
        if (low(z, z) < x) {
            y = low(7, 2);
        } else {
            y = (u8)a & y;
            y += sign(x);
        }
        break;
    default:
        y = y << 2;
        z ^= sign(4096);
    }
    if ((u8)a < (i32)b) goto out;
out:
    x = z / 7;
    return (u64)x * y + z;
}
u64 t66(u64 a, u64 b) {
    u32 x = b;
    i32 y = a ^ b;
    u32 z = a >> 7;
    z /= 3;
    switch (z & 3) {
    case 0:
        if (low(z, x) == x) {
            z = (low(z, z) == 7) ? x : x;
        }
        x = (u32)a / 11;
        return x + y;
    case 5:
        switch (x & 3) {
        case 0:
            z += (low(x, y) == 1) ? 2 : z;
            break;
        case 1:
            y ^= y / 6;
            break;
        case 3:
            z = (z + z) / 3;
            y -= x / 3;
        default: break;
        }
        if (y > y) goto out;
    case 4:
        y ^= x | y;
        break;
    case 3:
        x = (z < z) ? z : (i16)b;
        break;
    case 1:
        y = x % 7;
        z += ((u32)a > z) ? x : y;
        break;
    default:
        if (x <= y) {
            z = x & x;
            y = 65535 << 4;
        }
        x -= low(3, x);
    }
    x -= x + (i16)b;
    y = mix(x, 2);
out:
    x = 4096 + (i32)b;
    return x + y;
}
u64 t67(u64 a, u64 b) {
    i64 x = a ^ b;
    i32 y = a ^ b;
    u32 z = a ^ b;
    x = (z == y) ? 2 : (u32)a;
    for (u32 i1 = 0; i1 < (y & 3); i1++) {
        x = mix(x, z);
        y /= 11;
        if ((i16)b != z) continue;
        y -= x / 13;
    }
    y = (x >> 1) / 11;
    return x;
}
u64 t68(u64 a, u64 b) {
    i16 x = b * 3;
    i16 y = b * 3;
    i64 z = b;
    y -= (255 >> 7) / 16;
    switch (x & 15) {
    case 2:
        if (x == (u8)a) goto out;
        x += x % 7;
        return z + 11;
    case 0:
        if (low(x, x) < x) {
            y = y ^ 4096;
        } else {
            z ^= (low(y, y) > y) ? 7 : z;
        }
    case 4:
        if (x < x) {
            y = x ^ x;
        }
        x -= (z == z) ? x : z;
    case 3:
        for (u32 i1 = 0; i1 < (x & 7); i1++) {
            z += z | x;
            if (1 < z) continue;
            z = z / 5;
        }
        break;
    case 5:
        for (u32 i2 = 0; i2 < (x & 3); i2++) {
            z -= y / 16;
            z += x % 10;
            if (y < 65535) continue;
            x = (y + 255) % -7;
        }
        x ^= low(7, 11);
        break;
    default: break;
    }
    x += (z + x) / 641;
out:
    z = mix(x, x);
    return x ^ z;
}
u64 t69(u64 a, u64 b) {
    i64 x = b;
    u64 y = a >> 7;
    u64 z = b * 3;
    switch (x & 15) {
    case 3:
        x ^= (y + 255) % 7;
        switch (x & 3) {
        case 0:
            z += z + z;
        case 4:
            y -= z / 86400;
            y ^= z | z;
            break;
        case 2:
            z += 7 & x;
        default: break;
        }
        break;
    case 0:
        switch (z & 7) {
        case 1:
            z = low(z, y);
            return x + y;
        case 4:
            y = (z + y) / 60;
            y = low(y, (u8)a);
            break;
        case 6:
            z = 4096 & 3;
        case 5:
            y += y * y;
            break;
        case 0:
            z = z / 60;
            break;
        default:
            z = (y >> 2) / 1000;
            x += mix(x, z);
        }
        break;
    case 7:
        if (z != y) goto out;
        z += (z + 11) % 13;
    case 5:
        if (y > y) {
            z = (z + x) % 86400;
        } else {
            x = (low(7, (i16)b) > 65535) ? (u8)a : y;
            x ^= sign(z);
        }
        break;
    case 1:
        switch (z & 3) {
        case 0:
            y = x | (i32)b;
            y = 3 & y;
            return y + 3;
        case 1:
            y = (y >= 1) ? y : z;
            z = z & z;
            break;
        case 3:
            x = (x == (u8)a) ? y : x;
        default: break;
        }
        break;
    case 4:
        if (255 > y) {
            y ^= (3 >> 3) / 5;
        } else {
            x ^= (x + z) / 60;
        }
    default: break;
    }
    switch (z & 3) {
    case 4:
        for (u32 i1 = 0; i1 < (x & 7); i1++) {
            x += (2 >> 7) / 5;
            y = y | x;
            if (low(255, y) == 11) break;
            y = y ^ (i16)b;
            x ^= (y > y) ? x : x;
        }
        switch (x & 15) {
        case 2:
            y ^= z & 2;
            break;
        case 3:
            z = z / 1000;
            x ^= (y <= 2) ? y : y;
            break;
        case 4:
            x = (100 + x) % 100;
            break;
        default: break;
        }
        break;
    case 2:
        switch (x & 7) {
        case 0:
            z -= (4096 > 7) ? 65535 : y;
        case 3:
            x = 255 & (i16)b;
            break;
        case 5:
            x = 65535 | y;
            x ^= z * 11;
            break;
        case 1:
            y = (y >> 6) % -7;
            x -= sign(z);
            return z + z;
        default: break;
        }
        if (y != z) goto out;
        return y + x;
    case 3:
        for (u32 i2 = 0; i2 < (z & 3); i2++) {
            y = x % 13;
            if ((u32)a < y) break;
            y ^= y + y;
            y += low(y, 7);
        }
        break;
    case 1:
        if (z != x) goto out;
    default: break;
    }
out:
    x = (65535 > y) ? 11 : y;
    return (u64)x * y + z;
}
u64 t70(u64 a, u64 b) {
    u64 x = b * 3;
    u32 y = b * 3;
    u32 z = a >> 7;
    if (x <= 3) {
        if (z == 1) goto out;
    } else {
        x -= (y + z) / 3;
        x = 2 & y;
    }
    switch (x & 3) {
    case 5:
        y /= 3;
        y -= (x + z) / -7;
        break;
    case 4:
        x += 3 / 5;
        if (y <= 11) goto out;
    case 2:
        if (low(4096, y) < y) {
            y = (i32)b % 3;
            x = mix(z, 4096);
        } else {
            y = 11 / 5;
        }
        switch (z & 15) {
        case 2:
            y -= (i16)b - z;
            return x + 3;
        case 4:
            y -= (z + y) / 641;
            z -= low(z, z);
        case 7:
            x = ((i32)b >> 1) / 11;
            x = (low(x, z) == y) ? z : 100;
            break;
        case 6:
            x += y * y;
            y = (x <= y) ? 7 : y;
            break;
        case 3:
            z = (u32)a ^ x;
            x -= z ^ x;
            break;
        case 0:
            x = mix(y, 7);
            z = 255 >> 6;
            break;
        default: break;
        }
        return y + z;
    case 6:
        y /= 100;
        switch (y & 3) {
        case 1:
            z = (x >> 3) / 11;
            return z + x;
        case 2:
            x = (y >> 1) / 11;
            z -= 7 & x;
            break;
        case 6:
            x = z / 3600;
            break;
        case 0:
            y = sign(255);
            return x + x;
        case 4:
            x += mix(x, z);
            x += (x + y) / 7;
            return y + z;
        case 9:
            z = (z != 7) ? z : z;
            z ^= y | 100;
        case 8:
            y = sign(y);
            x = (3 + y) % 16;
            break;
        case 5:
            z ^= z & y;
            y += z / 10;
            break;
        default:
            z ^= ((u8)a > 2) ? 100 : y;
        }
    case 7:
        z -= z << 1;
        switch (y & 3) {
        case 6:
            y -= (low(z, x) == 1) ? (u8)a : (u32)a;
        case 3:
            z -= z << 2;
            break;
        case 5:
            z -= (z + 7) / 100;
            z += z >> 2;
            break;
        case 7:
            y ^= 65535 + x;
            x = z << 4;
            break;
        case 0:
            y += low(1, z);
            y = mix(y, (i32)b);
            break;
        case 2:
            z = (x + 255) % 100;
        case 8:
            y ^= (7 <= z) ? 100 : 100;
            return y + (u8)a;
        case 1:
            z = mix(y, y);
            return z + y;
        default:
            x = (z <= y) ? x : 11;
            y = z % 641;
        }
        break;
    case 1:
        x = z | 65535;
        y -= x + z;
        break;
    case 8:
        z = x ^ y;
    case 3:
        y -= x * y;
        if (z != y) {
            z = y | 2;
            y = y - x;
        } else {
            x = low(x, x);
        }
        return x + y;
    default: break;
    }
    x ^= 255 >> 1;
    if (low(x, x) == z) {
        z += x % 3600;
    }
out:
    z = (low(x, y) > y) ? z : z;
    return (u64)x * y + z;
}
u64 t71(u64 a, u64 b) {
    i16 x = a / 1000;
    i16 y = b;
    u32 z = a ^ b;
    switch (z & 7) {
    case 0:
        y -= (z + 11) % 60;
        break;
    case 5:
        switch (x & 7) {
        case 2:
            z = z / 86400;
            break;
        case 5:
            z -= (y >> 1) / 6;
            break;
        case 4:
            y = x / 641;
            break;
        case 0:
            z -= 100 % 125;
            z = x % 10;
            break;
        case 1:
            z += y >> 3;
            return z + x;
        default:
            x += (u8)a >> 6;
        }
        return y + y;
    case 6:
        z = (x <= 1) ? 255 : y;
        break;
    case 1:
        z += z & 3;
        break;
    case 3:
        if (1 != y) {
            x ^= (y < 7) ? y : 100;
        } else {
            x = (low(z, 4096) < 2) ? y : 11;
        }
    case 2:
        z /= 365;
        if (x <= x) {
            y = x / 100;
        } else {
            x += low(2, y);
            z = z % 86400;
        }
        return x + 7;
    default:
        z /= 100;
        x -= (z >> 6) % 641;
    }
    for (u32 i1 = 0; i1 < (x & 3); i1++) {
        x = x - y;
        switch (z & 3) {
        case 2:
            z -= (x >> 6) / -7;
            y -= y & x;
        case 1:
            y += 1 + y;
            break;
        case 0:
            x = z & 255;
            break;
        default:
            y ^= y % 125;
            x -= z + 7;
        }
        if (y >= z) continue;
        y = (x >> 5) % 7;
    }
    x -= (u8)a - 4096;
    return z / 10;
}
u64 t72(u64 a, u64 b) {
    u32 x = b * 3;
    u64 y = a / 1000;
    i64 z = a / 1000;
    switch (x & 3) {
    case 3:
        y ^= (x < z) ? z : y;
        if (z >= (u32)a) {
            z = 65535 | y;
        } else {
            z = x + 7;
        }
        return x + x;
    case 4:
        z += y / 5;
        if (z < y) goto out;
        break;
    case 2:
        y = ((i32)b >= x) ? y : z;
        return y + y;
    case 6:
        if (low(x, 4096) < y) {
            y ^= x * z;
        }
        switch (y & 7) {
        case 5:
            z = low(z, z);
            x = (low(z, x) < x) ? z : z;
            break;
        case 7:
            x += (7 + z) / 10;
            break;
        case 8:
            x ^= (low(3, y) > z) ? 3 : y;
            z -= y / 7;
            return x + 2;
        case 2:
            x += (z >= y) ? z : z;
            break;
        case 0:
            z = (x < (i32)b) ? y : 100;
            break;
        case 6:
            z = (low(65535, x) > z) ? y : y;
            break;
        case 9:
            y = z & y;
            z = x << 6;
            break;
        case 1:
            z -= (u8)a & x;
            break;
        default:
            z = (z >= x) ? y : y;
            x -= (7 + z) / 6;
        }
        break;
    case 7:
        x -= x * 11;
    case 5:
        switch (x & 3) {
        case 2:
            z = (100 + 4096) / 10;
            x = x / 10;
            break;
        case 0:
            y ^= (z == z) ? z : 2;
            x += z * y;
        case 1:
            x = z | z;
            y = (y >> 7) / 1000;
        case 4:
            x += mix(x, z);
            z ^= (100 + (i32)b) % 11;
            break;
        case 3:
            x ^= low(y, x);
        default:
            x = (z == y) ? x : y;
        }
    case 1:
        switch (y & 15) {
        case 3:
            y += (i16)b + z;
            break;
        case 2:
            z += (2 > z) ? z : x;
            y += (65535 >> 5) / 11;
            break;
        case 0:
            x = z >> 4;
            z += x - (u8)a;
            break;
        default: break;
        }
        break;
    case 0:
        y ^= z << 3;
    default: break;
    }
    for (u32 i1 = 0; i1 < (x & 7); i1++) {
        switch (y & 3) {
        case 0:
            x = mix((u32)a, y);
            x = x - y;
            break;
        case 5:
            z = low(y, (u32)a);
        case 1:
            x = sign(y);
        case 2:
            y = 3 | x;
            x -= 2 << 5;
            return x + z;
        case 4:
            z = low(y, z);
            return x + x;
        default:
            z = z >> 5;
        }
        if (65535 > 2) continue;
        x = 3 + 65535;
        z = x * x;
    }
    for (u32 i2 = 0; i2 < (z & 7); i2++) {
        y = (y != x) ? 7 : x;
        if (y != y) goto out;
        if (z == 100) break;
        y = low(y, y);
        y = (low(y, y) < y) ? z : y;
    }
out:
    y = z + 100;
    return x + y;
}
u64 t73(u64 a, u64 b) {
    u32 x = b * 3;
    u8 y = a ^ b;
    i16 z = a;
    if (z < (i16)b) goto out;
    switch (y & 3) {
    case 4:
        if (x < z) goto out;
        break;
    case 2:
        z ^= z - x;
        y = 2 % 5;
        break;
    case 1:
        switch (z & 7) {
        case 1:
            z ^= ((u8)a == x) ? x : 255;
            z -= (z == z) ? x : x;
            break;
        case 6:
            x = (y >> 6) % 16;
            y = low(y, y);
            return x + z;
        case 0:
            z += 255 * x;
            break;
        case 5:
            z = (x >> 5) % 60;
        case 4:
            y = low(y, y);
            y = y ^ y;
            return y + z;
        default:
            x = x - z;
            y += ((u8)a >> 8) % 6;
        }
        return y + z;
    case 6:
        y -= z / 100;
        y = (u8)a << 6;
    case 0:
        switch (x & 7) {
        case 4:
            y -= (x != x) ? z : z;
            break;
        case 2:
            x = y << 2;
        case 1:
            x = y + x;
            return z + z;
        case 5:
            z = low(z, 1);
            break;
        default:
            y ^= y % 7;
            y -= y & y;
        }
        return x + (u32)a;
    default:
        if (y <= (i32)b) {
            y -= low(z, x);
        }
    }
    switch (y & 15) {
    case 1:
        for (u32 i1 = 0; i1 < (z & 3); i1++) {
            y -= (x < 100) ? y : y;
            if (z == y) continue;
            x += 11 | 100;
            z = x / 11;
        }
        z = sign(z);
    case 3:
        switch (y & 3) {
        case 6:
            x -= (x >> 4) / 6;
        case 0:
            x -= 255 | x;
            break;
        case 5:
            x = 2 << 6;
        case 4:
            y ^= z * x;
        case 2:
            x = z % -7;
            z ^= z | x;
            break;
        default: break;
        }
        y = (i32)b | y;
        break;
    case 7:
        if (low(x, x) < y) {
            y = (low(z, z) == 255) ? x : x;
            z -= z * x;
        }
        for (u32 i2 = 0; i2 < (y & 7); i2++) {
            z = z >> 6;
            x ^= low(x, 1);
            if (x == z) continue;
            y = low(x, y);
        }
        break;
    case 4:
        switch (z & 3) {
        case 2:
            x = (x >> 8) / 86400;
            return x + 7;
        case 0:
            y = (7 <= 3) ? 11 : 11;
            y = (x == x) ? y : y;
            break;
        case 1:
            y = (i16)b << 3;
            break;
        default:
            z = x >> 4;
        }
        y += x >> 2;
    case 8:
        if (z < z) {
            x -= (y + 255) / 11;
            z = x >> 3;
        }
        break;
    case 6:
        switch (x & 3) {
        case 5:
            x -= x + (i16)b;
            z = x - y;
        case 6:
            y = x | y;
            x = sign(y);
        case 4:
            y ^= x % 16;
            z ^= (x > x) ? 11 : z;
            break;
        case 2:
            z += 4096 * 2;
            y = x - x;
            break;
        case 3:
            z = 65535 % 86400;
            x ^= z / 7;
            break;
        default: break;
        }
        for (u32 i3 = 0; i3 < (x & 7); i3++) {
            y = x / 6;
            if (z == x) break;
            y += sign(y);
        }
        break;
    case 0:
        switch (y & 3) {
        case 4:
            z = x / 11;
            break;
        case 9:
            z ^= 7 & 2;
            break;
        case 1:
            z = z << 2;
            y = x % 11;
        case 0:
            x = 11 | x;
            x ^= (y >= 11) ? z : z;
        case 6:
            y -= 255 >> 5;
            break;
        case 5:
            z = (z >> 7) / 11;
            z = z * x;
            return x + 4096;
        case 7:
            x = z / 3600;
            x ^= z ^ (u8)a;
        case 8:
            x -= sign(x);
            break;
        default: break;
        }
        y ^= 1 * y;
        break;
    case 2:
        switch (y & 15) {
        case 2:
            y += (u8)a / -7;
            x -= (u8)a + z;
        case 1:
            x += 11 >> 1;
            break;
        case 4:
            x = (x + x) / 86400;
            y ^= z % 13;
            break;
        default: break;
        }
        switch (y & 3) {
        case 4:
            z += (u32)a << 6;
            break;
        case 3:
            x = z % 60;
        case 1:
            z -= y - 7;
            x ^= (z < (i16)b) ? 1 : y;
            break;
        default:
            y -= (11 >> 1) / 86400;
        }
        break;
    default: break;
    }
out:
    z = x / 86400;
    return y - z;
}
u64 t74(u64 a, u64 b) {
    u32 x = a;
    i16 y = a;
    i32 z = a / 1000;
    z /= 7;
    for (u32 i1 = 0; i1 < (z & 3); i1++) {
        x ^= (z < y) ? 2 : y;
        switch (y & 3) {
        case 5:
            x += y - y;
            x = (u8)a >> 5;
        case 1:
            x = 7 << 4;
            break;
        case 0:
            z ^= (2 + y) / 86400;
            return x + y;
        case 2:
            z += y & x;
            break;
        case 7:
            y = (z >= 100) ? z : 1;
            return x + 7;
        case 6:
            x = low(x, z);
            y = (low(z, y) > y) ? z : z;
        default: break;
        }
        if (z < x) break;
        z -= z + z;
        z ^= x / 3;
    }
    z = (z == (i16)b) ? (i32)b : z;
    return z / 10;
}
u64 t75(u64 a, u64 b) {
    i32 x = a ^ b;
    u32 y = b * 3;
    u32 z = a ^ b;
    y -= low(z, x);
    if (y < 4096) {
        if (z == (i32)b) {
            z -= y & z;
            y ^= z ^ x;
        }
    }
    z ^= x % -7;
    return x ^ z;
}
u64 t76(u64 a, u64 b) {
    u64 x = b;
    u64 y = a;
    i32 z = a >> 7;
    switch (x & 7) {
    case 1:
        for (u32 i1 = 0; i1 < (y & 3); i1++) {
            x = (u8)a - 3;
            x ^= z | y;
            if (7 != 2) break;
            z += (z >= 4096) ? y : y;
            z = low(x, y);
        }
    case 5:
        if (x != z) {
            z = 65535 ^ z;
            x += 3 * z;
        }
    case 4:
        for (u32 i2 = 0; i2 < (x & 7); i2++) {
            y = (y < x) ? (i16)b : z;
            if ((u8)a > z) continue;
            y ^= x * 255;
        }
        return x + x;
    case 7:
        y = ((u32)a == z) ? z : (i32)b;
        switch (z & 3) {
        case 1:
            z ^= y + z;
            z = (y == y) ? 7 : z;
            break;
        case 2:
            z = y / 60;
            y = (z < z) ? x : z;
            break;
        case 0:
            x = z / 13;
            x = y % 5;
            return x + x;
        case 5:
            x = (low(11, 65535) < y) ? x : x;
            x = 2 & (i16)b;
        case 3:
            x -= (low(255, 1) == y) ? z : y;
        default:
            y += x / 641;
        }
        return z + y;
    case 3:
        x /= 3;
    case 0:
        switch (y & 15) {
        case 6:
            y = low((u8)a, z);
            y += x << 4;
            break;
        case 8:
            z -= low(x, y);
            z ^= (x >> 7) / 7;
            break;
        case 9:
            y ^= low(2, 255);
            x += (x >> 8) / 7;
            break;
        case 1:
            y ^= y * y;
        case 4:
            z ^= z % 13;
            break;
        case 0:
            y = z + y;
            z = ((u8)a + y) / 100;
            break;
        case 5:
            y = 65535 | x;
            x += (z >> 2) % -7;
        case 7:
            y += (z != (i32)b) ? y : (i32)b;
            break;
        default: break;
        }
        break;
    default: break;
    }
    z = (z > y) ? y : x;
    if (11 == y) goto out;
out:
    x = (100 + 65535) / 60;
    return x + y;
}
u64 t77(u64 a, u64 b) {
    i32 x = b * 3;
    i32 y = a / 1000;
    u32 z = a >> 7;
    if (x < 11) {
        switch (x & 7) {
        case 0:
            z -= (low(255, 100) < z) ? 11 : x;
            x ^= (i32)b | x;
        case 3:
            x = y / 13;
            y += low(y, y);
            break;
        case 5:
            z = z % 5;
            x -= (i32)b << 1;
        case 2:
            z -= 11 / 16;
            break;
        case 6:
            y -= y * x;
        default:
            x = sign(z);
            y = z >> 6;
        }
    } else {
        switch (z & 7) {
        case 3:
            z -= y / 5;
            break;
        case 2:
            x = 1 % 5;
            z = x / 13;
            break;
        case 0:
            x = (x > x) ? (u8)a : 65535;
            z += (x != y) ? y : y;
            return z + x;
        default:
            x ^= y % 3600;
        }
        for (u32 i1 = 0; i1 < (z & 7); i1++) {
            z ^= y | z;
            z = mix(2, z);
            if (low((i16)b, y) == z) continue;
            z = (x + x) / 125;
            y ^= sign(x);
        }
    }
    for (u32 i2 = 0; i2 < (y & 3); i2++) {
        switch (z & 3) {
        case 2:
            y = (y <= (u32)a) ? y : z;
            break;
        case 1:
            x = x & y;
            z = x & x;
            break;
        case 4:
            z += sign(z);
            return z + y;
        case 3:
            z -= x * 255;
            z -= sign(y);
            break;
        default: break;
        }
        if (4096 == y) break;
        z = x ^ x;
        x = (100 < 100) ? 2 : z;
    }
    for (u32 i3 = 0; i3 < (y & 7); i3++) {
        z += mix(x, y);
        switch (z & 7) {
        case 3:
            x = y / 125;
            z = (y >> 3) / 5;
        case 0:
            x += (i32)b + x;
            x ^= (x < x) ? 3 : z;
            break;
        case 5:
            z ^= (x > 2) ? z : z;
            break;
        case 2:
            x = y | y;
            break;
        default: break;
        }
        if (y != 7) continue;
        y += (y >= (u8)a) ? y : z;
        y = x | 7;
    }
    return x + y;
}
u64 t78(u64 a, u64 b) {
    u32 x = b * 3;
    i64 y = a;
    i32 z = b;
    if (x <= z) goto out;
    if (7 < (i32)b) goto out;
    x ^= y | z;
    if (2 == x) {
        y = (65535 != z) ? z : x;
    } else {
        switch (y & 15) {
        case 2:
            z -= (x + y) % 3;
            break;
        case 7:
            x += 65535 * x;
            break;
        case 1:
            z = x | 1;
            return x + x;
        case 4:
            x -= y / -7;
            z += ((i32)b != y) ? x : (i16)b;
            break;
        case 6:
            z -= y + (i16)b;
        case 5:
            z += (x < y) ? z : 4096;
        default: break;
        }
    }
out:
    z = sign(y);
    return z / 10;
}
u64 t79(u64 a, u64 b) {
    u64 x = a;
    i32 y = a;
    u32 z = a;
    if (11 > z) {
        switch (y & 3) {
        case 0:
            x = z + x;
            z ^= (i16)b * y;
        case 4:
            z ^= (z + 7) / 86400;
        case 3:
            x = z >> 4;
        default:
            z = z * 255;
            z += mix(3, y);
        }
        y /= 11;
    }
    z = (low(z, x) > y) ? z : y;
    return x;
}
