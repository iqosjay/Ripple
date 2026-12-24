# Restore the Windows x64 tools and ARM64 build inputs without running a build.
$ErrorActionPreference = 'Stop'
$android = Split-Path -Parent $PSScriptRoot
$archive = Join-Path $android 'third_party\native-deps-windows-x64-arm64.zip'
$local = Join-Path (Split-Path -Parent $android) '.local'
$deps = Join-Path $local 'native-deps'
$expected = '17bfcb793d4e6e18091841ab7a9dcdb1ea8e5809930ca1c396fa651a5b8ad0d7'
if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne $expected) {
    throw 'Native dependency archive failed SHA-256 verification. Restore it from Git.'
}

# Windows bsdtar keeps existing files, including any local SDK customizations.
[void][System.IO.Directory]::CreateDirectory($local)
& "$env:SystemRoot\System32\tar.exe" -xkf $archive -C $local
if ($LASTEXITCODE -ne 0) {
    throw 'Extraction failed. Check disk space and the checkout path.'
}

foreach ($file in @(
    'abseil-cpp-20250814.1\CMakeLists.txt',
    'protobuf-37.1\CMakeLists.txt',
    'protobuf-37.1\third_party\utf8_range\CMakeLists.txt',
    'openssl-3.5.10\arm64-v8a\include\openssl\ssl.h',
    'openssl-3.5.10\arm64-v8a\lib\libcrypto.a',
    'openssl-3.5.10\arm64-v8a\lib\libssl.a',
    'sqlite-amalgamation-3550000\sqlite3.c',
    'sqlite-amalgamation-3550000\sqlite3.h'
)) {
    if (!(Test-Path -LiteralPath (Join-Path $deps $file) -PathType Leaf)) {
        throw "Missing build input: $file"
    }
}

# Never execute a pre-existing host binary just because it has the expected name.
$protoc = Join-Path $deps 'bin\protoc.exe'
if ((Get-FileHash -LiteralPath $protoc -Algorithm SHA256).Hash -ne 'cbc01dc80d1e9435b2f1e9e4faafa89c1b001807b46eae5f3ebe0e876f7ef344') {
    throw 'Local protoc.exe differs from the bundled version. Existing files were preserved.'
}
Write-Host "Windows x64 / Android arm64-v8a build inputs are ready at $deps"
