# Package the official CLI and Node executable privately. No global npm install,
# policy changes, profile data, or post-install scripts.
function Get-ChromeCliArchive {
    Get-Dependency 'chrome-cli-1.16.0.tgz' 'https://registry.npmjs.org/chrome-devtools-mcp/-/chrome-devtools-mcp-1.16.0.tgz' 'B83831E37C504C01B1D64CA030F05D6A2858F6F8518807A134F0174EE791AAC5'
}

function Install-ChromeCliBundle([string]$Tools) {
    $version='node-v24.24.0-win-x64'
    $node=Get-Dependency "$version.zip" "https://nodejs.org/dist/v24.24.0/$version.zip" '97CDE0E6F2BFC44422CDB37EA507CA06F257B8BD70852EE532D44684E46561FC'
    $cli=Get-ChromeCliArchive
    $target=Join-Path $Tools 'chrome'
    New-Item -ItemType Directory -Force -Path $target | Out-Null
    Invoke-Checked "$env:WINDIR/System32/tar.exe" @('-xf',$node,'-C',$target,'--strip-components','1',"$version/node.exe","$version/LICENSE")
    Invoke-Checked "$env:WINDIR/System32/tar.exe" @('-xf',$cli,'-C',$target,'package/LICENSE','package/package.json','package/out')
}

function Get-ChromeBundleFiles {
    # Use the verified archive's own manifest, never the contents of a working
    # directory which could also hold user-created files.
    $cli=Get-ChromeCliArchive
    $names=@(& "$env:WINDIR/System32/tar.exe" -tf $cli)
    if($LASTEXITCODE -ne 0){throw 'Cannot read Chrome DevTools CLI archive'}
    'tools/chrome/node.exe'
    'tools/chrome/LICENSE'
    foreach($name in $names) {
        if($name -match '^package/(?:LICENSE$|package\.json$|out/.+[^/]$)' -and $name -notmatch '(?:^|/)\.\.(?:/|$)') {
            "tools/chrome/$name"
        }
    }
}
