# xref — tests for the Windows release installer
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0

param([Parameter(Mandatory = $true)][string]$Archive, [Parameter(Mandatory = $true)][string]$Tag)
$ErrorActionPreference = 'Stop'
$env:XREF_INSTALL_TEST_SOURCE = '1'
. "$PSScriptRoot/../docs/install.ps1"
if ((Get-Target ([System.Runtime.InteropServices.Architecture]::Arm64)) -ne 'aarch64-pc-windows-msvc') { throw 'ARM64 target mismatch' }
if ((Get-Target ([System.Runtime.InteropServices.Architecture]::X64)) -ne 'x86_64-pc-windows-msvc') { throw 'x64 target mismatch' }
$refused = $false
try { Download-Https 'http://127.0.0.1/' '' } catch { $refused = $true }
if (-not $refused) { throw 'HTTP URL was accepted' }

$script:ArchivePath = (Resolve-Path $Archive).Path
$script:ExpectedTag = $Tag
$script:BadChecksum = $false
$script:PathAdded = $null
function Download-Https([string]$Url, [string]$Destination) {
    if ($Url.EndsWith('.sha256')) {
        $name = [System.IO.Path]::GetFileName($Url.Substring(0, $Url.Length - 7))
        $hash = if ($script:BadChecksum) { '0' * 64 } else { (Get-FileHash $script:ArchivePath -Algorithm SHA256).Hash.ToLowerInvariant() }
        [System.IO.File]::WriteAllText($Destination, "$hash  $name`n")
    } else {
        Copy-Item $script:ArchivePath $Destination
    }
    return $Url
}
function Add-UserPath([string]$Directory) { $script:PathAdded = $Directory }
function Get-LatestTag { return $script:ExpectedTag }

$temp = Join-Path ([System.IO.Path]::GetTempPath()) ("xref-installer-test-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory $temp | Out-Null
try {
    $env:XREF_INSTALL_DIR = Join-Path $temp 'install'
    $env:XREF_VERSION = $Tag
    Install-Xref
    $exe = Join-Path $env:XREF_INSTALL_DIR 'xref.exe'
    if (-not (Test-Path $exe) -or $script:PathAdded -ne $env:XREF_INSTALL_DIR) { throw 'Installer did not install and add the directory to PATH' }
    & $exe -b "$PSScriptRoot/../tests/fixtures/pe/app.exe" stats
    if ($LASTEXITCODE -ne 0) { throw 'Installed xref could not inspect the PE fixture' }
    $before = (Get-FileHash $exe -Algorithm SHA256).Hash
    $script:BadChecksum = $true
    $refused = $false
    try { Install-Xref } catch { $refused = $true }
    if (-not $refused -or (Get-FileHash $exe -Algorithm SHA256).Hash -ne $before) { throw 'Bad checksum did not preserve the installed executable' }
    $script:BadChecksum = $false
    Remove-Item Env:XREF_VERSION
    Install-Xref
    if (-not (Test-Path $exe)) { throw 'Latest release selection did not install xref' }
} finally {
    Remove-Item Env:XREF_INSTALL_TEST_SOURCE -ErrorAction SilentlyContinue
    Remove-Item Env:XREF_INSTALL_DIR -ErrorAction SilentlyContinue
    Remove-Item Env:XREF_VERSION -ErrorAction SilentlyContinue
    Remove-Item -Recurse -Force $temp
}
