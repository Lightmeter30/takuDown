#Requires -Version 7.2
param([switch]$SkipBuild,[switch]$WindowsOnly,[ValidatePattern('^[A-Za-z0-9][A-Za-z0-9._-]*$')][string]$WindowsDir='windows')
. "$PSScriptRoot/common.ps1"
. "$PSScriptRoot/chrome-bundle.ps1"
. "$PSScriptRoot/cookie-runtime.ps1"
if(!$SkipBuild) {
    & "$PSScriptRoot/windows.ps1" -WindowsDir $WindowsDir
    if(!$WindowsOnly){ foreach($abi in 'arm64-v8a','x86_64') { & "$PSScriptRoot/android.ps1" -Abi $abi } }
}

Add-Type -AssemblyName System.IO.Compression.FileSystem
$version = (Select-String -Path "$Root/Cargo.toml" -Pattern '^version = "([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
if(!$version){throw 'Missing app version'}
$name="takuDown-v$version-Windows-x64"
$windows=Join-Path $Dist $WindowsDir
$zipPath=Join-Path $Dist "$name.zip"
$tmp=Join-Path $Cache ("package-"+[guid]::NewGuid().ToString('N')+'.zip')
# Never publish other files that happen to be in the build directory.
$files=@(
    'takuDown.exe','takudown.dll','Microsoft.Web.WebView2.Core.dll','Microsoft.Web.WebView2.WinForms.dll',
    'WebView2Loader.dll','WebView2-LICENSE.txt','WebView2-NOTICE.txt','LICENSE','THIRD_PARTY.md','Rust-notices.txt',
    'tools/yt-dlp.exe','tools/deno.exe','tools/ffmpeg.exe','tools/ffprobe.exe',
    'tools/yt-dlp-LICENSE.txt','tools/deno-LICENSE.txt','tools/FFmpeg-LICENSE.txt',
    'tools/avcodec-62.dll','tools/avdevice-62.dll','tools/avfilter-11.dll','tools/avformat-62.dll',
    'tools/avutil-60.dll','tools/swresample-6.dll','tools/swscale-9.dll'
)
$files+=@(Get-ChromeBundleFiles)
$files+=@(Get-CookieBundleFiles)
$archive=[IO.Compression.ZipFile]::Open($tmp,[IO.Compression.ZipArchiveMode]::Create)
try {
    foreach($relative in $files){
        $file=Join-Path $windows $relative
        [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive,$file,"$name/$relative") | Out-Null
    }
} finally { $archive.Dispose() }
Move-Item -LiteralPath $tmp -Destination $zipPath -Force
if($WindowsOnly){ return }
$products=@($zipPath, "$Dist/takuDown-arm64-v8a.apk", "$Dist/takuDown-x86_64.apk")
$lines=foreach($f in $products){
    $hash=(Get-FileHash -Algorithm SHA256 -LiteralPath $f).Hash.ToLowerInvariant()
    "$hash  $(Split-Path $f -Leaf)"
}
[IO.File]::WriteAllText("$Dist/SHA256SUMS",($lines -join [char]10)+[char]10,[Text.UTF8Encoding]::new($false))
$lines
