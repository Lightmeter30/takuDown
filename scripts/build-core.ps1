param(
    [ValidateSet('windows','arm64-v8a','x86_64')][string]$Target = 'windows'
)
$ErrorActionPreference='Stop'
$Root=Split-Path $PSScriptRoot
Push-Location $Root
try {
    if($Target -eq 'windows'){
        if ((rustc -vV | Select-String 'host: .*windows-gnu')) {
            $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS='-C link-self-contained=yes'
        }
        cargo build --release --locked
    }else{
        if(!$env:ANDROID_NDK_HOME){throw 'Set ANDROID_NDK_HOME to your Android NDK r27+ directory'}
        $bin=Join-Path $env:ANDROID_NDK_HOME 'toolchains/llvm/prebuilt/windows-x86_64/bin'
        $triple=if($Target -eq 'arm64-v8a'){'aarch64-linux-android'}else{'x86_64-linux-android'}
        $key=$triple.Replace('-','_')
        $cc=Join-Path $bin "$($triple)29-clang.cmd"
        Set-Item "env:CC_$key" $cc
        Set-Item "env:AR_$key" (Join-Path $bin 'llvm-ar.exe')
        Set-Item "env:CARGO_TARGET_$($key.ToUpper())_LINKER" $cc
        Set-Item "env:CARGO_TARGET_$($key.ToUpper())_RUSTFLAGS" '-C link-arg=-Wl,-z,max-page-size=16384'
        cargo build --lib --release --locked --target $triple
    }
    if($LASTEXITCODE){throw "cargo build failed: $Target"}
} finally { Pop-Location }
