# Private, isolated Python distribution for yt-dlp's in-memory cookie jar.
function Get-CookiePythonArchive {
    Get-Dependency 'python-3.14.11-embed-amd64.zip' 'https://www.python.org/ftp/python/3.14.11/python-3.14.11-embed-amd64.zip' '52B9775FE08EB7344068FB2EA161482CD78FDCCBBE921603271CD60AAAEC5964'
}
function Install-CookieRuntime([string]$Tools) {
    $archive=Get-CookiePythonArchive
    Expand-Dependency $archive (Join-Path $Tools 'python')
    $library=Get-Dependency 'yt-dlp' 'https://github.com/yt-dlp/yt-dlp/releases/download/2026.12.12/yt-dlp' '64dc23fcd1838b1c085d20b4e60c63add7d8847f93348f58f28dc91ddf9a07cf'
    Copy-Item -LiteralPath $library -Destination "$Tools/yt-dlp" -Force
}
function Get-CookieBundleFiles {
    # Only include members of the pinned archive. No profile, user files,
    # caches or files added to the runtime directory may enter the package.
    $archive=Get-CookiePythonArchive
    $names=@(& "$env:WINDIR/System32/tar.exe" -tf $archive)
    if ($LASTEXITCODE -ne 0 -or $names.Count -lt 1) {throw 'Cannot read Python runtime archive'}
    'tools/yt-dlp'
    foreach ($name in $names) {
        if ($name -notmatch '^[a-zA-Z0-9_-]+[.][a-zA-Z0-9_]+$') {throw "Unexpected runtime path $name"}
        "tools/python/$name"
    }
}
