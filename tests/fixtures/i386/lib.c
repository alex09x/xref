/* XRef - a 32-bit DLL whose export the PE32 fixture imports (#349).
 * Copyright (c) 2026 Alexander Panasenko. SPDX-License-Identifier: MIT OR Apache-2.0 */
__declspec(dllexport) int scale_by(int value, int factor) { return value * factor + 1; }
/* Exported undecorated by lib.def, as Win32 exports its stdcall APIs (#374). */
int __stdcall mix_in(int left, int right) { return left ^ right; }

int __stdcall _DllMainCRTStartup(void *instance, unsigned reason, void *reserved) {
    (void)instance;
    (void)reason;
    (void)reserved;
    return 1;
}
