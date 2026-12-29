param([switch]$SkipCore,[switch]$Preview,[switch]$Lite,
      [ValidatePattern('^[A-Za-z0-9][A-Za-z0-9._-]*$')][string]$WindowsDir='windows')
. "$PSScriptRoot/common.ps1"
. "$PSScriptRoot/icon.ps1"
. "$PSScriptRoot/chrome-bundle.ps1"
. "$PSScriptRoot/cookie-runtime.ps1"
if(!$SkipCore){& "$PSScriptRoot/build-core.ps1" windows}
$Out=if($Preview){"$Cache/preview-bin"}elseif($Lite){"$Dist/windows-lite"}else{"$Dist/$WindowsDir"}
New-Item -ItemType Directory -Force $Out | Out-Null
$package=Get-Dependency 'webview.zip' 'https://api.nuget.org/v3-flatcontainer/microsoft.web.webview2/1.0.4443.33/microsoft.web.webview2.1.0.4443.33.nupkg' 'A570CB0767DB31C525040C4F889AA32CEDBD71FF92D5FC2E0E98B85F9530D44B'
$web="$Cache/webview"
Expand-Dependency $package $web
foreach($kind in 'Core','WinForms'){Copy-Item "$web/lib/net462/Microsoft.Web.WebView2.$kind.dll" $Out -Force}
Copy-Item "$web/runtimes/win-x64/native/WebView2Loader.dll" $Out -Force
Copy-Item "$web/LICENSE.txt" "$Out/WebView2-LICENSE.txt" -Force
Copy-Item "$web/NOTICE.txt" "$Out/WebView2-NOTICE.txt" -Force
Copy-Item "$Root/target/release/takudown.dll" $Out -Force
if(!$Preview){
    $triple=((rustc -vV | Select-String '^host: ').Line -split ' ')[1]
    if($triple -notlike 'x86_64-pc-windows-*'){throw 'The desktop host requires a Windows x64 Rust toolchain'}
    Write-Notices $Out $triple
}
Write-UI "$Cache/index.html"
Write-AppIcon "$Cache/taku.ico"
$exe=if($Preview){'Preview.exe'}else{'takuDown.exe'}
$params=@('/nologo','/target:winexe','/platform:x64','/optimize+','/codepage:65001',
    "/out:$Out/$exe","/win32icon:$Cache/taku.ico","/resource:$Cache/index.html,ui.html","/resource:$Root/ui/inspect.js,inspect.js",
    '/reference:System.Web.Extensions.dll','/reference:System.Windows.Forms.dll','/reference:System.Drawing.dll',
    "/reference:$Out/Microsoft.Web.WebView2.Core.dll","/reference:$Out/Microsoft.Web.WebView2.WinForms.dll")
if($Preview){$params+='/define:PREVIEW'}
$params+=(Get-ChildItem "$Root/windows/*.cs").FullName
Invoke-Checked "$env:WINDIR/Microsoft.NET/Framework64/v4.0.30319/csc.exe" $params
if(!$Lite -and !$Preview){
    $tools="$Out/tools"
    New-Item -ItemType Directory -Force $tools | Out-Null
    Install-ChromeCliBundle $tools
    Install-CookieRuntime $tools
    Copy-Item "$Root/third_party/yt-dlp-LICENSE.txt","$Root/third_party/deno-LICENSE.txt" $tools -Force
    $yt=Get-Dependency 'yt-dlp.exe' 'https://github.com/yt-dlp/yt-dlp/releases/download/2026.12.12/yt-dlp.exe' '4ecf269cf8d492df9a1e5c8b52658a2b531bb18cb7739045229707fa3d8c76b6'
    Copy-Item $yt $tools -Force
    $deno=Get-Dependency 'deno-x86_64-pc-windows-msvc.zip' 'https://github.com/denoland/deno/releases/download/v2.9.10/deno-x86_64-pc-windows-msvc.zip' 'a450f28de01bcad49005eb4a1963883e871c19a0a1f642292882e5d079f3482d'
    Expand-Dependency $deno $tools
    $ff='ffmpeg-n8.1.4-54-gc9f829d653-win64-lgpl-shared-8.1'
    $zip=Get-Dependency "$ff.zip" "https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/autobuild-2026-12-28-13-27/$ff.zip" '8f8d44699b566bdf60826ed4d30a14712f74eb28abce76cc8e7b2f7395f468f4'
    Expand-Dependency $zip $Cache
    Copy-Item "$Cache/$ff/bin/*.dll","$Cache/$ff/bin/ffmpeg.exe","$Cache/$ff/bin/ffprobe.exe" $tools -Force
    Copy-Item "$Cache/$ff/LICENSE.txt" "$tools/FFmpeg-LICENSE.txt" -Force
}
Write-Output "$Out/$exe"
