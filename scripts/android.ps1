param(
    [ValidateSet('arm64-v8a','x86_64')][string]$Abi='arm64-v8a',
    [switch]$SkipCore,
    [switch]$Debuggable,
    [switch]$Lite,
    [string]$Sdk=$env:ANDROID_HOME,
    [string]$BuildTools,
    [string]$KeyStore=$env:TD_KEYSTORE,
    [string]$KeyAlias='takudown'
)
. "$PSScriptRoot/common.ps1"
if(!$BuildTools){$BuildTools="$Sdk/build-tools/36.0.0"}
$api="$Sdk/platforms/android-36/android.jar"
if(!(Test-Path $api)){throw 'Install platforms;android-36 and set ANDROID_HOME'}
if(!$SkipCore){& "$PSScriptRoot/build-core.ps1" $Abi}
$java="$env:JAVA_HOME/bin/java.exe"
$triple=if($Abi -eq 'arm64-v8a'){'aarch64-linux-android'}else{'x86_64-linux-android'}
$build=Join-Path $Cache ("apk-"+[guid]::NewGuid().ToString('N'))
$assets="$build/assets"
$lib="$build/lib/$Abi"
$classes="$build/classes"
$dest="$Dist/takuDown-$Abi"
if($Lite){$dest+='-lite'}
if($Debuggable){$dest+='-debug'}
$dest+='.apk'
New-Item -ItemType Directory -Force $assets,$lib,$classes | Out-Null
Write-UI "$assets/index.html"
Copy-Item "$Root/ui/inspect.js" $assets
Write-Notices $assets $triple
Copy-Item "$Root/target/$triple/release/libtakudown.so" $lib
Add-Type -AssemblyName System.IO.Compression.FileSystem
if(!$Lite){
    Copy-Item "$Root/third_party/*.txt" $assets -Exclude 'deno-LICENSE.txt'
    $maven='https://repo.maven.apache.org/maven2/io/github/junkfood02/youtubedl-android'
    $python=Get-Dependency 'library.aar' "$maven/library/0.18.1/library-0.18.1.aar" '579B5FB480892B1ABC2B218C2089699D52759CC8D7BA256BF876453F0365FAEF'
    $ff=Get-Dependency 'ffmpeg.aar' "$maven/ffmpeg/0.18.1/ffmpeg-0.18.1.aar" '0A87FFA6CF912B0FE76C1A99B9107F543EE2F247935FAE2C71F0822EB7BC5F49'
    $yt=Get-Dependency 'yt-dlp' 'https://github.com/yt-dlp/yt-dlp/releases/download/2026.12.12/yt-dlp' '64dc23fcd1838b1c085d20b4e60c63add7d8847f93348f58f28dc91ddf9a07cf'
    Copy-Item $yt $assets
    foreach($package in $python,$ff){
        $archive=[IO.Compression.ZipFile]::OpenRead($package)
        try {
            foreach($entry in $archive.Entries){
                if($entry.FullName -notlike "jni/$Abi/*.so"){continue}
                $path=switch($entry.Name){
                    'libpython.zip.so' {"$assets/python.zip"}
                    'libffmpeg.zip.so' {"$assets/ffmpeg.zip"}
                    default {"$lib/$($entry.Name)"}
                }
                [IO.Compression.ZipFileExtensions]::ExtractToFile($entry,$path,$true)
            }
        } finally { $archive.Dispose() }
    }
    # Java ZipInputStream doesn't expose Unix link bits. Retain them in a manifest.
    foreach($pkg in 'python','ffmpeg'){
        $bundle=[IO.Compression.ZipFile]::OpenRead("$assets/$pkg.zip")
        try{
            $links=@($bundle.Entries | Where-Object { (($_.ExternalAttributes -shr 16) -band 61440) -eq 40960 } | ForEach-Object FullName)
            if(!$links.Count){throw "Missing shared library links for $pkg"}
            [IO.File]::WriteAllLines("$assets/$pkg.links",[string[]]$links,[Text.UTF8Encoding]::new($false))
        }finally{$bundle.Dispose()}
    }
}
$src=(Get-ChildItem "$Root/android/src/*.java").FullName
Invoke-Checked "$env:JAVA_HOME/bin/javac.exe" (@('-encoding','UTF-8','-source','8','-target','8','-bootclasspath',"$api;$BuildTools/core-lambda-stubs.jar",'-d',$classes)+$src)
Invoke-Checked "$env:JAVA_HOME/bin/jar.exe" @('cf',"$build/classes.jar",'-C',$classes,'.')
Invoke-Checked $java @('-cp',"$BuildTools/lib/d8.jar",'com.android.tools.r8.D8','--min-api','29','--lib',$api,'--output',$build,"$build/classes.jar")
Invoke-Checked "$BuildTools/aapt2.exe" @('compile','--dir',"$Root/android/res",'-o',"$build/resources.zip")
$linkOptions=@('link','-I',$api,'--manifest',"$Root/android/AndroidManifest.xml",'-A',$assets,'-o',"$build/base.apk","$build/resources.zip")
if($Debuggable){$linkOptions+='--debug-mode'}
Invoke-Checked "$BuildTools/aapt2.exe" $linkOptions
$apk=[IO.Compression.ZipFile]::Open("$build/base.apk",[IO.Compression.ZipArchiveMode]::Update)
try {
    [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($apk,"$build/classes.dex",'classes.dex') | Out-Null
    foreach($f in (Get-ChildItem "$lib/*.so")){
        [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($apk,$f.FullName,"lib/$Abi/$($f.Name)") | Out-Null
    }
} finally { $apk.Dispose() }
Invoke-Checked "$BuildTools/zipalign.exe" @('-f','-P','16','4',"$build/base.apk","$build/aligned.apk")
if(!$KeyStore){
    $KeyStore="$Cache/debug.keystore"
    $KeyAlias='androiddebugkey'
    $env:TD_STORE_PASS='android'
    $env:TD_KEY_PASS='android'
    if(!(Test-Path $KeyStore)){
        Invoke-Checked "$env:JAVA_HOME/bin/keytool.exe" @('-genkeypair','-keystore',$KeyStore,'-alias',$KeyAlias,'-keyalg','RSA','-keysize','3072','-validity','10000','-dname','CN=Android Debug,O=Android,C=US','-storepass:env','TD_STORE_PASS','-keypass:env','TD_KEY_PASS')
    }
}
if(!$env:TD_KEY_PASS){$env:TD_KEY_PASS=$env:TD_STORE_PASS}
Invoke-Checked $java @('-jar',"$BuildTools/lib/apksigner.jar",'sign','--ks',$KeyStore,'--ks-key-alias',$KeyAlias,'--ks-pass','env:TD_STORE_PASS','--key-pass','env:TD_KEY_PASS','--out',$dest,"$build/aligned.apk")
Invoke-Checked $java @('-jar',"$BuildTools/lib/apksigner.jar",'verify','--verbose',$dest)
# Only remove the private staging directory created for this invocation.
$resolved=(Resolve-Path -LiteralPath $build).Path
if((Split-Path $resolved -Parent) -eq (Resolve-Path -LiteralPath $Cache).Path -and
    (Split-Path $resolved -Leaf) -match '^apk-[0-9a-f]{32}$'){
    Remove-Item -LiteralPath $resolved -Recurse -Force
}
Write-Output $dest
