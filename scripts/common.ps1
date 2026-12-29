#Requires -Version 7.2
$ErrorActionPreference='Stop'
. "$PSScriptRoot/notices.ps1"
$Root=Split-Path $PSScriptRoot
$Cache=Join-Path $Root '.local'
$Dist=Join-Path $Root 'dist'
New-Item -Force -ItemType Directory $Cache,$Dist | Out-Null
function Get-Dependency([string]$Name,[string]$Url,[string]$Sha){
    $dest=Join-Path $Cache $Name
    if(!(Test-Path -LiteralPath $dest) -or (Get-FileHash -LiteralPath $dest).Hash -ne $Sha){
        & curl.exe --fail --location --retry 3 $Url --output "$dest.tmp"
        if($LASTEXITCODE -or (Get-FileHash -LiteralPath "$dest.tmp").Hash -ne $Sha){throw "Cannot verify $Name"}
        Move-Item -Force -LiteralPath "$dest.tmp" -Destination $dest
    }
    return $dest
}
function Expand-Dependency([string]$File,[string]$Destination){
    New-Item -ItemType Directory -Force $Destination | Out-Null
    & "$env:SystemRoot\System32\tar.exe" -xf $File -C $Destination
    if($LASTEXITCODE){throw "Extraction failed: $File"}
}
function Write-UI([string]$Destination){
    $page=Get-Content -Encoding UTF8 -Raw "$Root/ui/index.html"
    $style=Get-Content -Encoding UTF8 -Raw "$Root/ui/style.css"
    $script=Get-Content -Encoding UTF8 -Raw "$Root/ui/app.js"
    [IO.File]::WriteAllText($Destination,$page.Replace('/* STYLE */',$style).Replace('/* SCRIPT */',$script),[Text.UTF8Encoding]::new($false))
}
function Invoke-Checked([string]$Exe,[string[]]$Arguments){
    & $Exe @Arguments
    if($LASTEXITCODE){throw "$Exe returned $LASTEXITCODE"}
}
