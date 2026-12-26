# Run in an x64 Developer PowerShell with JAVA_HOME pointing to a JDK including JNI headers.
$ErrorActionPreference = 'Stop'
$core = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$cpp = Join-Path $core 'src/main/cpp'
$java = Join-Path $core 'src/main/java/com/roy/android/ripple/core'
$build = Join-Path $core 'build/host-jni'
$target = Join-Path $core 'build/rust-host'
if (!(Test-Path -LiteralPath "$env:JAVA_HOME/include/jni.h")) {
    throw 'A JDK containing include/jni.h is required.'
}
[void][IO.Directory]::CreateDirectory($build)
Push-Location -LiteralPath $build
try {
    cargo build --locked -p ripple-android --manifest-path "$core/rust/Cargo.toml" --target-dir $target
    if ($LASTEXITCODE) {
        throw 'Rust host build failed.'
    }
    & cl.exe /nologo /MD /EHsc /std:c++17 /LD "/I$env:JAVA_HOME/include" "/I$env:JAVA_HOME/include/win32" `
        "$cpp/jni_session_controller.cpp" "$cpp/jni_ripple_client.cpp" "$target/debug/ripple_android.lib" `
        kernel32.lib ntdll.lib userenv.lib ws2_32.lib dbghelp.lib /link /out:ripple-jni.dll
    if ($LASTEXITCODE) {
        throw 'JNI export build failed.'
    }
    & "$env:JAVA_HOME/bin/javac.exe" --release 11 -encoding UTF-8 -d $build `
        "$java/RippleCore.java" "$java/RippleClient.java" "$java/SessionController.java" "$java/GroupReply.java" `
        "$java/DirectReply.java" "$java/DialogReply.java" "$java/ContactReply.java" "$PSScriptRoot/java/BridgeTest.java"
    if ($LASTEXITCODE) {
        throw 'Java host build failed.'
    }
    & "$env:JAVA_HOME/bin/java.exe" -Xcheck:jni -cp $build com.roy.android.ripple.core.BridgeTest "$build/ripple-jni.dll"
    if ($LASTEXITCODE) {
        throw 'JNI bridge checks failed.'
    }
} finally {
    Pop-Location
}
