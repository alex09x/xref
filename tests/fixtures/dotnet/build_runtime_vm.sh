#!/bin/sh
# XRef - rebuild the .NET fixture RuntimeVm.dll, whose string keys a module initializer's virtual machine builds (#371)
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Python writes the two resources in the clear (vm.bin: the bytecode that fills the keys;
# strings.bin: length-prefixed UTF-16 entries), openssl encrypts them with AES-128-CBC under the
# fixed key and IV RuntimeVm.cs decrypts them with, dotnet builds, and Python then renames the key
# holder type to <Module>{GUID} by overwriting its name, of the same length, in the #Strings heap.
# Every step is deterministic. Built with the .NET 7 SDK (7.0.317) in /tmp/xref-dotnet-runtime-vm,
# with source paths mapped to /src and no PDB. The tests read the file and never run it.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
export PATH="/usr/local/share/dotnet:$PATH"
export DOTNET_CLI_TELEMETRY_OPTOUT=1
work=/tmp/xref-dotnet-runtime-vm
key=52756e74696d65566d2d6b65792d3136
iv=1032547698badcfe0123456789abcdef
rm -rf "$work"
mkdir -p "$work"
cp "$here/RuntimeVm.cs" "$here/RuntimeVm.csproj" "$work/"
python3 - "$work" <<'EOF'
import struct, sys
work = sys.argv[1]
# The keys: A and B are two pushes xored, C goes through the union instruction (3) first.
code = b""
for first, second, field in [(0x13572468, 0x0BADF00D, b"A"), (0x2468ACE0, 0x5EED5EED, b"B")]:
    code += b"\x01" + struct.pack("<i", first) + b"\x01" + struct.pack("<i", second) + b"\x02"
    code += b"\x04" + bytes([len(field)]) + field
code += b"\x01" + struct.pack("<i", 0x7F31C0DE) + b"\x03"
code += b"\x01" + struct.pack("<i", 0x00003C3C) + b"\x02" + b"\x04\x01C"
open(work + "/vm.plain", "wb").write(code)
# The table: offsets 0, 32, 66 and 96, which RuntimeVm.cs spells with the keys.
table = b""
for text in ["open the vault", "close the vault", "counter reset", "vault status"]:
    data = text.encode("utf-16-le")
    table += struct.pack("<i", len(data)) + data
open(work + "/strings.plain", "wb").write(table)
EOF
openssl enc -aes-128-cbc -K "$key" -iv "$iv" -in "$work/vm.plain" -out "$work/vm.bin"
openssl enc -aes-128-cbc -K "$key" -iv "$iv" -in "$work/strings.plain" -out "$work/strings.bin"
(cd "$work" && dotnet build -c Release -nologo -v quiet -o out)
python3 - "$work/out/RuntimeVm.dll" "$here/RuntimeVm.dll" <<'EOF'
import sys
source, target = sys.argv[1], sys.argv[2]
old = b"RuntimeVmKeyHolderRenamedToModuleGuidByTheShXy"
new = b"<Module>{3F2504E0-4F89-11D3-9A0C-0305E82C3301}"
assert len(old) == len(new) == 46
data = open(source, "rb").read()
count = data.count(old)
if count != 1:
    sys.exit(f"the key holder's name occurs {count} times, not once")
at = data.index(old)
# A whole #Strings entry: no other name ends with it, so only the type is renamed.
if data[at - 1] != 0 or data[at + len(old)] != 0:
    sys.exit("the key holder's name shares its #Strings entry")
open(target, "wb").write(data[:at] + new + data[at + len(old):])
EOF
