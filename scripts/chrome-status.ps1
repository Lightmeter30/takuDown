#Requires -Version 7.2
# Read visible sign-in controls in the user's already-open tabs. This script
# never reads profile files, page storage, account names or request headers.
$ErrorActionPreference = 'Stop'
if (!$IsWindows) { throw '该命令只适用于 Windows。' }
$daemon = chrome-devtools status 2>$null | Out-String
if ($daemon -match 'daemon is not running') {
    chrome-devtools start --autoConnect --no-usage-statistics 2>$null | Out-Null
    if ($LASTEXITCODE) { throw '无法连接现有 Chrome，已保留原状态记录。' }
    $daemon = chrome-devtools status 2>$null | Out-String
}
if ($daemon -notmatch 'daemon is running' -or $daemon -notmatch '--auto-?connect(?:=true)?[" ,\]]') {
    throw '请确认 Chrome DevTools CLI 正以 autoConnect 模式连接当前浏览器。'
}

# Return one of three values and discard all other CLI output.
$probe = @'
() => {
  const unknown = {state:'unknown'};
  if (location.origin !== 'https://__SITE__' || document.readyState !== 'complete') return unknown;
  const visible = e => e.getClientRects().length > 0 && getComputedStyle(e).visibility !== 'hidden';
  const any = (selector, test = () => true) =>
    Array.from(document.querySelectorAll(selector)).some(e => visible(e) && test(e));
  const label = e => (e.innerText || e.getAttribute('aria-label') || '').trim();
  const login = e => /^(sign in|log in|登\s*录|登錄|登入|立即登录)$/i.test(label(e));
  let yes, no;
  if (location.hostname === 'www.youtube.com') {
    yes = any('ytd-masthead #avatar-btn, #masthead button#avatar-btn, ytd-masthead button[aria-label="Account menu"]');
    no = any('ytd-masthead a, ytd-masthead button, #masthead [role="button"]', e =>
      login(e) || e.matches('a[href*="accounts.google.com/ServiceLogin"],a[href*="/signin"]'));
  } else if (location.hostname === 'www.xiaohongshu.com') {
    yes = any('.side-bar a[href*="/user/profile/"], .channel-list a[href*="/user/profile/"], .side-bar .user, aside a[href*="/user/profile/"]',
      e => /^(我|Me|我的主页|个人中心)$/i.test(label(e)));
    no = any('.side-bar .login-btn, .channel-list button, header .login-btn, .side-bar button', login);
  } else return unknown;
  return yes === no ? unknown : {state:yes ? 'signed_in' : 'signed_out'};
}
'@

function Read-SiteIndicator([string]$HostName, [object[]]$Pages) {
    $observations = foreach ($tab in $Pages) {
        if ($tab.url -notmatch ('^https://' + [regex]::Escape($HostName) + '(?:/|$)')) { continue }
        $response = chrome-devtools evaluate_script ($probe.Replace('__SITE__', $HostName)) --pageId ([int]$tab.id) --output-format=json 2>$null | Out-String
        if ($LASTEXITCODE -ne 0) { throw '无法检查标签页，已保留原状态记录。' }
        $message = ($response | ConvertFrom-Json).message
        if ($message -match '(?m)^\{"state":"(signed_in|signed_out|unknown)"\}\s*$') {
            if ($Matches[1] -ne 'unknown') { $Matches[1] }
        }
    }
    $unique = @($observations | Sort-Object -Unique)
    if ($unique.Count -eq 1) { return $unique[0] }
    return 'unknown'
}

$raw = chrome-devtools list_pages --output-format=json 2>$null | Out-String
if ($LASTEXITCODE -ne 0) { throw '无法访问已连接的 Chrome，已保留原状态记录。' }
$tabs = ($raw | ConvertFrom-Json -AsHashtable).pages
$youtube = Read-SiteIndicator 'www.youtube.com' $tabs
$rednote = Read-SiteIndicator 'www.xiaohongshu.com' $tabs
if ($youtube -eq 'unknown' -and $rednote -eq 'unknown') {
    throw '没有检测到明确的登录标志。请在 Chrome 中打开两个网站并等待加载完成，原记录未更改。'
}
$snapshot = [ordered]@{
    version = 1
    checkedAtUtc = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ssZ')
    youtube = $youtube
    xiaohongshu = $rednote
}
$root = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'takuDown'
[IO.Directory]::CreateDirectory($root) | Out-Null
$target = Join-Path $root 'chrome-login-status.json'
$temp = Join-Path $root ('status-' + [guid]::NewGuid().ToString('N') + '.tmp')
try {
    [IO.File]::WriteAllText($temp, ($snapshot | ConvertTo-Json), [Text.UTF8Encoding]::new($false))
    [IO.File]::Move($temp, $target, $true)
} finally {
    if (Test-Path -LiteralPath $temp) { Remove-Item -LiteralPath $temp }
}
[pscustomobject]$snapshot
