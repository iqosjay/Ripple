# Restore the Windows x64 tools and all four Android ABIs without running a build.
$ErrorActionPreference = 'Stop'
$android = Split-Path -Parent $PSScriptRoot
$archives = [ordered]@{
    'native-deps-windows-x64-arm64.zip' = '17bfcb793d4e6e18091841ab7a9dcdb1ea8e5809930ca1c396fa651a5b8ad0d7'
    'openssl-3.5.10-android-extra.zip' = 'a5c8ef5ad189dbe7bd6bdf5bb5acd97e29d41a74413ee2956c2c9ec1a5dfc8e5'
}
$local = Join-Path (Split-Path -Parent $android) '.local'
$deps = Join-Path $local 'native-deps'
# Verify both inputs before changing the local dependency directory.
foreach ($name in $archives.Keys) {
    $archive = Join-Path $android "third_party\$name"
    if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne $archives[$name]) {
        throw "SHA-256 verification failed for $name. Restore it from Git."
    }
}

# Windows tar -k can still reset existing timestamps and invalidate incremental builds.
Add-Type -AssemblyName System.IO.Compression.FileSystem
$prefix = [IO.Path]::GetFullPath($deps) + '\'
foreach ($name in $archives.Keys) {
    $archive = [IO.Compression.ZipFile]::OpenRead((Join-Path $android "third_party\$name"))
    try {
        foreach ($entry in $archive.Entries) {
            if (!$entry.Name) {
                continue
            }
            # Rust only needs protoc. SQLite and the debug check still use native libraries.
            if ($entry.FullName -notmatch '^native-deps/(bin/protoc\.exe$|sqlite-amalgamation-3550000/|openssl-3\.5\.10/[^/]+/(include/|lib/libcrypto\.a$))') {
                continue
            }
            $path = [IO.Path]::GetFullPath([IO.Path]::Combine($local, $entry.FullName))
            if (!$path.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)) {
                throw "Unexpected dependency path in $name"
            }
            if (![IO.File]::Exists($path)) {
                [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($path))
                [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $path, $false)
            }
        }
    } finally {
        $archive.Dispose()
    }
}

foreach ($file in @(
    'sqlite-amalgamation-3550000\sqlite3.c',
    'sqlite-amalgamation-3550000\sqlite3.h'
)) {
    if (!(Test-Path -LiteralPath (Join-Path $deps $file) -PathType Leaf)) {
        throw "Missing build input: $file"
    }
}

foreach ($abi in @('armeabi-v7a', 'arm64-v8a', 'x86', 'x86_64')) {
    $openssl = Join-Path $deps "openssl-3.5.10\$abi"
    foreach ($file in @('include\openssl\crypto.h', 'include\openssl\configuration.h', 'lib\libcrypto.a')) {
        $path = Join-Path $openssl $file
        if (!(Test-Path -LiteralPath $path -PathType Leaf) -or (Get-Item -LiteralPath $path).Length -eq 0) {
            throw "Missing OpenSSL dependency for $abi at $path"
        }
    }
}

# Never execute a pre-existing host binary just because it has the expected name.
$protoc = Join-Path $deps 'bin\protoc.exe'
if ((Get-FileHash -LiteralPath $protoc -Algorithm SHA256).Hash -ne 'cbc01dc80d1e9435b2f1e9e4faafa89c1b001807b46eae5f3ebe0e876f7ef344') {
    throw 'Local protoc.exe differs from the bundled version. Existing files were preserved.'
}
Write-Host "Windows x64 / Android universal build inputs are ready at $deps"
