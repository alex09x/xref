#!/bin/sh
# XRef - rebuild the PE32+ fixtures (app.exe, lib.dll) with clang and lld-link, no Windows SDK
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Built on Ubuntu 24.04 with clang 18 and lld 18. The build runs in /tmp/pe.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p /tmp/pe
cd /tmp/pe
cp "$here/app.c" "$here/lib.c" .
clang --target=x86_64-pc-windows-msvc -O2 -fno-stack-protector -c lib.c -o lib.obj
lld-link /dll /nodefaultlib /noentry /out:lib.dll /implib:lib.lib lib.obj
clang --target=x86_64-pc-windows-msvc -O2 -fno-stack-protector -c app.c -o app.obj
lld-link /nodefaultlib /entry:mainCRTStartup /subsystem:console /dynamicbase /out:app.exe app.obj lib.lib
cp app.exe lib.dll "$here/"
