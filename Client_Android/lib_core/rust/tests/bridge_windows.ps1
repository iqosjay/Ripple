# Run from Windows x64 with the MSVC toolchain, a host JDK and restored native inputs.
$ErrorActionPreference = 'Stop'
$core = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '../..')).Path
$workspace = (Resolve-Path -LiteralPath (Join-Path $core '../..')).Path
$java = Join-Path $core 'src/main/java/com/roy/android/ripple/core'
$build = Join-Path $core 'build/host-jni'
$target = Join-Path $workspace 'target'
$library = Join-Path $target 'debug/ripple.dll'
$jdkBin = "$env:JAVA_HOME/bin"
if (!$env:JAVA_HOME -or !(Test-Path -LiteralPath "$jdkBin/javac.exe" -PathType Leaf)) {
    # Windows may expose the JDK through a javapath directory rather than its actual bin.
    $compiler = Get-Command javac.exe -CommandType Application -ErrorAction SilentlyContinue
    if (!$compiler) {
        throw 'Set JAVA_HOME to a JDK 11 or later.'
    }
    $jdkBin = Split-Path -Parent $compiler.Source
}
if (!(Test-Path -LiteralPath "$jdkBin/java.exe" -PathType Leaf)) {
    throw 'Set JAVA_HOME to a JDK 11 or later.'
}

$previousDeps = $env:RIPPLE_NATIVE_DEPS
$previousProtoc = $env:PROTOC
$deps = if ($previousDeps) { $previousDeps } else { Join-Path $workspace '.local/native-deps' }
if (!(Test-Path -LiteralPath (Join-Path $deps 'sqlite-amalgamation-3550000/sqlite3.c') -PathType Leaf)) {
    throw 'Run Client_Android/tools/restore_native_deps.ps1 before testing the host JNI library.'
}
$deps = (Resolve-Path -LiteralPath $deps).Path
$protoc = if ($previousProtoc) { $previousProtoc } else { Join-Path $deps 'bin/protoc.exe' }
$protoc = (Resolve-Path -LiteralPath $protoc).Path
[void][IO.Directory]::CreateDirectory($build)
Push-Location -LiteralPath $workspace
try {
    $env:RIPPLE_NATIVE_DEPS = $deps
    $env:PROTOC = $protoc
    cargo build --locked -p ripple-android --features host-sqlite --target-dir $target
    if ($LASTEXITCODE -or !(Test-Path -LiteralPath $library -PathType Leaf)) {
        throw 'Rust JNI host build failed.'
    }
    $sources = Get-ChildItem -LiteralPath $java -Recurse -File -Filter '*.java' | ForEach-Object { $_.FullName }
    & "$jdkBin/javac.exe" --release 11 -encoding UTF-8 -d $build @sources "$PSScriptRoot/java/BridgeTest.java"
    if ($LASTEXITCODE) {
        throw 'Java host build failed.'
    }
    & "$jdkBin/java.exe" -Xcheck:jni -cp $build com.roy.android.ripple.core.BridgeTest $library
    if ($LASTEXITCODE) {
        throw 'JNI bridge checks failed.'
    }
} finally {
    $env:RIPPLE_NATIVE_DEPS = $previousDeps
    $env:PROTOC = $previousProtoc
    Pop-Location
}
