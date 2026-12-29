#Requires -Version 7.2
param([switch]$SkipBuild,[ValidatePattern('^[A-Za-z0-9][A-Za-z0-9._-]*$')][string]$WindowsDir='windows')
. "$PSScriptRoot/common.ps1"
Push-Location $Root
try {
    if(!$SkipBuild){ & "$PSScriptRoot/windows.ps1" -WindowsDir $WindowsDir }
    & "$PSScriptRoot/windows.ps1" -SkipCore -Preview
    $env:TD_TOOLS = "$Dist/$WindowsDir/tools"
    $env:TD_VIDEO = "$Cache/qa-silent.mp4"
    $env:NO_PROXY = "localhost,127.0.0.1,::1"
    if ((rustc -vV | Select-String 'host: .*windows-gnu')) {
        $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS='-C link-self-contained=yes'
    }
    Invoke-Checked "$env:TD_TOOLS/ffmpeg.exe" @(
        '-hide_banner','-loglevel','error','-f','lavfi','-i','testsrc2=s=320x180:r=24',
        '-f','lavfi','-i','anullsrc=r=44100:cl=stereo','-t','2','-c:v','libopenh264',
        '-b:v','240k','-c:a','aac','-movflags','+faststart','-y',$env:TD_VIDEO
    )
    Invoke-Checked 'cargo' @('fmt','--all','--','--check')
    Invoke-Checked 'cargo' @('clippy','--locked','--all-targets','--release','--','-D','warnings')
    Invoke-Checked 'cargo' @('test','--release','--locked','--','--include-ignored')
    Invoke-Checked "$env:TD_TOOLS/chrome/node.exe" @("$Root/tests/chrome-pages.mjs")
    Invoke-Checked 'python' @("$PSScriptRoot/cookie-smoke.py")
    Invoke-Checked 'python' @("$PSScriptRoot/smoke.py")
} finally { Pop-Location }
