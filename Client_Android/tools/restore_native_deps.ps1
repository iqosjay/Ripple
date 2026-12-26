# Restore only the SQLite amalgamation and Windows x64 protoc, without running a build.
param(
    [string]$Destination = $env:RIPPLE_NATIVE_DEPS,
    [switch]$UseOfficialArchives,
    [string]$ArchiveDirectory,
    [switch]$Download
)
$ErrorActionPreference = 'Stop'
$android = Split-Path -Parent $PSScriptRoot
$local = Join-Path (Split-Path -Parent $android) '.local'
if (!$Destination) {
    $Destination = Join-Path $local 'native-deps'
}
$deps = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Destination)

function Assert-RippleHash([string]$Path, [string]$Expected) {
    if ((Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash -ne $Expected) {
        throw "SHA-256 verification failed for $Path. Existing files were preserved."
    }
}

function Get-RippleArchive([string]$Name, [string]$URL, [string]$Hash) {
    $path = Join-Path $ArchiveDirectory $Name
    if (![IO.File]::Exists($path)) {
        if (!$Download) {
            throw "Missing $path. Supply the official archive or use -Download."
        }
        [void][IO.Directory]::CreateDirectory($ArchiveDirectory)
        $temp = Join-Path $ArchiveDirectory ([IO.Path]::GetRandomFileName())
        try {
            & curl.exe --disable --fail --location --proto '=https' --proto-redir '=https' --output $temp $URL
            if ($LASTEXITCODE) {
                throw "Failed to download $Name"
            }
            Assert-RippleHash $temp $Hash
            [IO.File]::Move($temp, $path)
        } finally {
            if ([IO.File]::Exists($temp)) {
                Remove-Item -LiteralPath $temp
            }
        }
    }
    Assert-RippleHash $path $Hash
    return $path
}

# Check both the archive and its contents, including files left by earlier restores.
$inputs = [ordered]@{
    'bin/protoc.exe' = 'cbc01dc80d1e9435b2f1e9e4faafa89c1b001807b46eae5f3ebe0e876f7ef344'
    'sqlite-amalgamation-3550000/sqlite3.c' = 'd16663a4682aed21b2e595c68d94758b94c1efba655636093cf18f12b4c1df5a'
    'sqlite-amalgamation-3550000/sqlite3.h' = '40f64c4288bb9ec835d5f8926bfcbb610e715af625d4041a4d82beaaa3945ed6'
}
if ($UseOfficialArchives -or $ArchiveDirectory -or $Download) {
    if (!$ArchiveDirectory) {
        $ArchiveDirectory = Join-Path $local 'native-archives'
    }
    $ArchiveDirectory = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($ArchiveDirectory)
    $sqlite = Get-RippleArchive 'sqlite-amalgamation-3550000.zip' 'https://www.sqlite.org/2026/sqlite-amalgamation-3550000.zip' 'c3408626159420e3096ff78825648787eb92e3e1250ecbae1ea096cfeb1fd782'
    $protoc = Get-RippleArchive 'protoc-37.1-win64.zip' 'https://github.com/protocolbuffers/protobuf/releases/download/v37.1/protoc-37.1-win64.zip' '45c8ba4bd45cee831504da9a1bd410e5c50e3a48bf658553de5586071e7640c0'
    $prefix = ''
} else {
    $sqlite = Join-Path $android 'third_party/native-deps-windows-x64.zip'
    if (![IO.File]::Exists($sqlite)) {
        throw "Missing $sqlite. Restore it from Git or use -Download for the official archives."
    }
    Assert-RippleHash $sqlite 'cf92e1ad1ee58f54bef0fed00336a6c6f05fbd61e8dedaa5f84bf3f41e693880'
    $protoc = $sqlite
    $prefix = 'native-deps/'
}

# Stage missing files before installing any. Keep timestamps for incremental builds.
Add-Type -AssemblyName System.IO.Compression.FileSystem
$pending = @{}
try {
    foreach ($relative in $inputs.Keys) {
        $path = Join-Path $deps $relative
        if ([IO.File]::Exists($path)) {
            Assert-RippleHash $path $inputs[$relative]
            continue
        }
        $source = if ($relative -eq 'bin/protoc.exe') { $protoc } else { $sqlite }
        $archive = [IO.Compression.ZipFile]::OpenRead($source)
        try {
            # Resolve only these exact entries, never paths supplied by the archive.
            $entry = $archive.GetEntry($prefix + $relative)
            if (!$entry) {
                throw "Missing $relative in $source"
            }
            $parent = [IO.Path]::GetDirectoryName($path)
            [void][IO.Directory]::CreateDirectory($parent)
            $temp = Join-Path $parent ([IO.Path]::GetRandomFileName())
            $pending[$path] = $temp
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $temp, $false)
            Assert-RippleHash $temp $inputs[$relative]
        } finally {
            $archive.Dispose()
        }
    }
    foreach ($path in $pending.Keys) {
        [IO.File]::Move($pending[$path], $path)
    }
} finally {
    foreach ($temp in $pending.Values) {
        if ([IO.File]::Exists($temp)) {
            Remove-Item -LiteralPath $temp
        }
    }
}
Write-Host "Windows x64 protoc and SQLite inputs are ready at $deps"
