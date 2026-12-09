/* XRef - two builds with many hot functions, for profile diff --other (#313).
 * Copyright (c) 2026 Alexander Panasenko. SPDX-License-Identifier: MIT OR Apache-2.0
 *
 * 96 functions run in turn, each a little longer than the one before. Built with -DSLOWER=N,
 * function N does several times its work: the only change between the two builds. */
#include <stdio.h>

#ifndef SLOWER
#define SLOWER -1
#endif

static volatile long sink;

#define WORK(n)                                                                    \
    __attribute__((noinline)) long work_##n(long key) {                           \
        for (int i = 0; i < 300 + (n) * 8 + ((n) == SLOWER ? 4000 : 0); i++) { \
            key = key * 31 + i;                                                    \
        }                                                                          \
        return key;                                                                \
    }

WORK(0)
WORK(1)
WORK(2)
WORK(3)
WORK(4)
WORK(5)
WORK(6)
WORK(7)
WORK(8)
WORK(9)
WORK(10)
WORK(11)
WORK(12)
WORK(13)
WORK(14)
WORK(15)
WORK(16)
WORK(17)
WORK(18)
WORK(19)
WORK(20)
WORK(21)
WORK(22)
WORK(23)
WORK(24)
WORK(25)
WORK(26)
WORK(27)
WORK(28)
WORK(29)
WORK(30)
WORK(31)
WORK(32)
WORK(33)
WORK(34)
WORK(35)
WORK(36)
WORK(37)
WORK(38)
WORK(39)
WORK(40)
WORK(41)
WORK(42)
WORK(43)
WORK(44)
WORK(45)
WORK(46)
WORK(47)
WORK(48)
WORK(49)
WORK(50)
WORK(51)
WORK(52)
WORK(53)
WORK(54)
WORK(55)
WORK(56)
WORK(57)
WORK(58)
WORK(59)
WORK(60)
WORK(61)
WORK(62)
WORK(63)
WORK(64)
WORK(65)
WORK(66)
WORK(67)
WORK(68)
WORK(69)
WORK(70)
WORK(71)
WORK(72)
WORK(73)
WORK(74)
WORK(75)
WORK(76)
WORK(77)
WORK(78)
WORK(79)
WORK(80)
WORK(81)
WORK(82)
WORK(83)
WORK(84)
WORK(85)
WORK(86)
WORK(87)
WORK(88)
WORK(89)
WORK(90)
WORK(91)
WORK(92)
WORK(93)
WORK(94)
WORK(95)

static long (*const table[])(long) = {
    work_0,
    work_1,
    work_2,
    work_3,
    work_4,
    work_5,
    work_6,
    work_7,
    work_8,
    work_9,
    work_10,
    work_11,
    work_12,
    work_13,
    work_14,
    work_15,
    work_16,
    work_17,
    work_18,
    work_19,
    work_20,
    work_21,
    work_22,
    work_23,
    work_24,
    work_25,
    work_26,
    work_27,
    work_28,
    work_29,
    work_30,
    work_31,
    work_32,
    work_33,
    work_34,
    work_35,
    work_36,
    work_37,
    work_38,
    work_39,
    work_40,
    work_41,
    work_42,
    work_43,
    work_44,
    work_45,
    work_46,
    work_47,
    work_48,
    work_49,
    work_50,
    work_51,
    work_52,
    work_53,
    work_54,
    work_55,
    work_56,
    work_57,
    work_58,
    work_59,
    work_60,
    work_61,
    work_62,
    work_63,
    work_64,
    work_65,
    work_66,
    work_67,
    work_68,
    work_69,
    work_70,
    work_71,
    work_72,
    work_73,
    work_74,
    work_75,
    work_76,
    work_77,
    work_78,
    work_79,
    work_80,
    work_81,
    work_82,
    work_83,
    work_84,
    work_85,
    work_86,
    work_87,
    work_88,
    work_89,
    work_90,
    work_91,
    work_92,
    work_93,
    work_94,
    work_95,
};

int main(void) {
    printf("ready\n");
    fflush(stdout);
    for (long round = 0;; round++) {
        for (unsigned i = 0; i < sizeof table / sizeof *table; i++) {
            sink += table[i](round);
        }
    }
}
