# Assemble notices from the exact local Cargo packages for this target.
# The inventory includes build dependencies and test-only dependencies.
function Write-Notices([string]$Destination,[string]$Triple) {
    New-Item -ItemType Directory -Path $Destination -Force | Out-Null
    Copy-Item -LiteralPath "$Root/LICENSE","$Root/THIRD_PARTY.md" -Destination $Destination -Force
    $meta = & cargo metadata --manifest-path "$Root/Cargo.toml" --locked --format-version 1 --filter-platform $Triple
    if($LASTEXITCODE -ne 0){throw 'Cargo dependency inventory failed'}
    $packages = ($meta | ConvertFrom-Json -AsHashtable).packages
    $text = [Text.StringBuilder]::new()
    [void]$text.AppendLine("takuDown | Cargo dependencies for $Triple (including build and test packages)")
    foreach($pkg in ($packages | Where-Object source | Sort-Object name,version)){
        [void]$text.AppendLine()
        [void]$text.AppendLine("=== $($pkg.name) $($pkg.version) | $($pkg.license) ===")
        [void]$text.AppendLine("https://crates.io/crates/$($pkg.name)/$($pkg.version)")
        $folder = Split-Path -Parent $pkg.manifest_path
        $files = Get-ChildItem -LiteralPath $folder -File | Where-Object { $_.Name -match '^(LICEN[CS]E|COPYING|NOTICE)([-.].*)?$' } | Sort-Object Name
        foreach($file in $files) {
            [void]$text.AppendLine("--- $($file.Name) ---")
            [void]$text.AppendLine([IO.File]::ReadAllText($file.FullName))
        }
    }
    [IO.File]::WriteAllText("$Destination/Rust-notices.txt",$text.ToString(),[Text.UTF8Encoding]::new($false))
}
