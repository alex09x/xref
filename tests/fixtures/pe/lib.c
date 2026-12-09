/* XRef - a DLL whose export the PE fixture imports (#277).
 * Copyright (c) 2026 Alexander Panasenko. SPDX-License-Identifier: MIT OR Apache-2.0 */
__declspec(dllexport) int scale_by(int value, int factor) { return value * factor + 1; }

int _DllMainCRTStartup(void *instance, unsigned reason, void *reserved) {
    (void)instance;
    (void)reason;
    (void)reserved;
    return 1;
}
