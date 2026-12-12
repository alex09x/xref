# xref — Ultra blazing fast cross-references of an x86-64 ELF binary
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0

param(
    [Parameter(Mandatory = $true)][string]$ReleaseTag,
    [ValidateSet('x86_64-pc-windows-msvc', 'aarch64-pc-windows-msvc')]
    [string]$Target = 'x86_64-pc-windows-msvc',
    [string]$OutputDirectory = 'dist'
)

$ErrorActionPreference = 'Stop'
$target = $Target
$env:CARGO_INCREMENTAL = '0'
$sysroot = (rustc --print sysroot).Trim()
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
$env:RUSTFLAGS = "--remap-path-prefix=$PWD=. --remap-path-prefix=$cargoHome=/cargo --remap-path-prefix=$sysroot=/rustc --remap-path-prefix=$HOME=/build"
mitts build --release --locked --target $target
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$binary = "target/$target/release/xref.exe"
$actual = & $binary --version
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
if (($actual | Select-Object -First 1) -ne "xref $($ReleaseTag.Substring(1))") { throw "Unexpected binary version: $actual" }
$bytes = [System.IO.File]::ReadAllBytes((Resolve-Path $binary))
if ($bytes.Length -lt 64 -or $bytes[0] -ne 0x4d -or $bytes[1] -ne 0x5a) { throw 'Not a PE binary' }
$pe = [BitConverter]::ToInt32($bytes, 0x3c)
$machine = if ($target -eq 'aarch64-pc-windows-msvc') { 0xaa64 } else { 0x8664 }
if ($pe -lt 0 -or $pe + 6 -gt $bytes.Length -or [BitConverter]::ToUInt32($bytes, $pe) -ne 0x4550 -or [BitConverter]::ToUInt16($bytes, $pe + 4) -ne $machine) { throw "Not a $target PE binary" }
$text = [System.Text.Encoding]::ASCII.GetString($bytes)
if ($text -match '[A-Za-z]:[\\/][Uu]sers[\\/][^\\/\x00]+[\\/]') { throw 'Binary contains an unmapped Windows user path' }

New-Item -ItemType Directory -Force $OutputDirectory | Out-Null
$stage = Join-Path ([System.IO.Path]::GetTempPath()) ("xref-package-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory $stage | Out-Null
try {
    Copy-Item $binary, README.md, LICENSE-MIT, LICENSE-APACHE, CITATION.cff $stage
    $archive = "xref-$ReleaseTag-$target.zip"
    $output = Join-Path (Resolve-Path $OutputDirectory) $archive
    Compress-Archive -Path "$stage/*" -DestinationPath $output -Force
    $hash = (Get-FileHash $output -Algorithm SHA256).Hash.ToLowerInvariant()
    [System.IO.File]::WriteAllText("$output.sha256", "$hash  $archive`n", [System.Text.UTF8Encoding]::new($false))
} finally {
    Remove-Item -Recurse -Force $stage
}
