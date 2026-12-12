# xref — Windows release installer
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0

$ErrorActionPreference = 'Stop'
$Repository = 'alex09x/xref'

function Get-Target([System.Runtime.InteropServices.Architecture]$Architecture = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture) {
    switch ($Architecture.ToString()) {
        'Arm64' { 'aarch64-pc-windows-msvc' }
        'X64' { 'x86_64-pc-windows-msvc' }
        default { throw "Unsupported Windows architecture: $Architecture" }
    }
}

function Download-Https([string]$Url, [string]$Destination) {
    Add-Type -AssemblyName System.Net.Http
    $handler = [System.Net.Http.HttpClientHandler]::new()
    $handler.AllowAutoRedirect = $false
    $client = [System.Net.Http.HttpClient]::new($handler)
    $client.DefaultRequestHeaders.UserAgent.ParseAdd('xref-installer/1.0')
    $uri = [Uri]$Url
    try {
        for ($redirects = 0; $redirects -le 10; $redirects++) {
            if ($uri.Scheme -ne 'https') { throw "Refusing non-HTTPS URL: $uri" }
            $response = $client.GetAsync($uri).GetAwaiter().GetResult()
            try {
                $status = [int]$response.StatusCode
                if ($status -ge 300 -and $status -lt 400) {
                    if (-not $response.Headers.Location) { throw "Redirect without a location: $uri" }
                    $uri = [Uri]::new($uri, $response.Headers.Location)
                    continue
                }
                $response.EnsureSuccessStatusCode() | Out-Null
                if ($Destination) {
                    $sourceStream = $response.Content.ReadAsStreamAsync().GetAwaiter().GetResult()
                    $destinationStream = [System.IO.File]::Create($Destination)
                    try { $sourceStream.CopyTo($destinationStream) } finally { $destinationStream.Dispose(); $sourceStream.Dispose() }
                }
                return $uri.AbsoluteUri
            } finally { $response.Dispose() }
        }
        throw 'Too many redirects'
    } finally { $client.Dispose(); $handler.Dispose() }
}

function Get-LatestTag {
    $final = Download-Https "https://github.com/$Repository/releases/latest" ''
    return ([Uri]$final).Segments[-1].TrimEnd('/')
}

function Add-UserPath([string]$Directory) {
    $current = [Environment]::GetEnvironmentVariable('Path', 'User')
    $items = @($current -split ';' | Where-Object { $_ })
    $normalized = $Directory.TrimEnd('\', '/')
    if (-not ($items | Where-Object { [Environment]::ExpandEnvironmentVariables($_).TrimEnd('\', '/') -ieq $normalized })) {
        [Environment]::SetEnvironmentVariable('Path', (($items + $Directory) -join ';'), 'User')
    }
    if (-not (($env:Path -split ';') | Where-Object { [Environment]::ExpandEnvironmentVariables($_).TrimEnd('\', '/') -ieq $normalized })) {
        $env:Path = "$Directory;$env:Path"
    }
}

function Install-Xref {
    $tag = if ($env:XREF_VERSION) { $env:XREF_VERSION } else { Get-LatestTag }
    if ($tag -notmatch '^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$') { throw "Invalid release tag: $tag" }
    $target = Get-Target
    $name = "xref-$tag-$target.zip"
    $base = "https://github.com/$Repository/releases/download/$tag"
    $temp = Join-Path ([System.IO.Path]::GetTempPath()) ("xref-install-" + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory $temp | Out-Null
    try {
        $archive = Join-Path $temp $name
        $checksum = "$archive.sha256"
        Download-Https "$base/$name" $archive | Out-Null
        Download-Https "$base/$name.sha256" $checksum | Out-Null
        $line = (Get-Content $checksum -Raw).Trim()
        if ($line -notmatch ('^([0-9a-fA-F]{64})\s+\*?' + [regex]::Escape($name) + '$')) { throw 'Invalid SHA-256 sidecar' }
        $expected = $Matches[1]
        if ((Get-FileHash $archive -Algorithm SHA256).Hash -ine $expected) { throw 'SHA-256 mismatch' }
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $zip = [System.IO.Compression.ZipFile]::OpenRead($archive)
        try {
            $entries = @($zip.Entries | Where-Object { $_.FullName -ceq 'xref.exe' })
            if ($entries.Count -ne 1) { throw 'Archive must contain exactly one xref.exe' }
            $extracted = Join-Path $temp 'xref.exe'
            $sourceStream = $entries[0].Open()
            $destinationStream = [System.IO.File]::Open($extracted, [System.IO.FileMode]::CreateNew)
            try { $sourceStream.CopyTo($destinationStream) } finally { $destinationStream.Dispose(); $sourceStream.Dispose() }
        } finally { $zip.Dispose() }
        $directory = if ($env:XREF_INSTALL_DIR) { $env:XREF_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA 'Programs\xref' }
        New-Item -ItemType Directory -Force $directory | Out-Null
        $destination = Join-Path $directory 'xref.exe'
        $pending = Join-Path $directory ('.xref-' + [guid]::NewGuid().ToString('N') + '.tmp')
        try {
            Copy-Item $extracted $pending
            Move-Item -Force $pending $destination
        } finally { if (Test-Path $pending) { Remove-Item -Force $pending } }
        Add-UserPath $directory
        & $destination -V
        if ($LASTEXITCODE -ne 0) { throw 'Installed xref did not run successfully' }
    } finally { Remove-Item -Recurse -Force $temp }
}

if ($env:XREF_INSTALL_TEST_SOURCE -ne '1') { Install-Xref }
