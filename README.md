# takuDown

基于 Rust 的中文下载器。Windows 和 Android 共用下载引擎、任务队列和界面，支持 HTTP 分段下载、断点续传、磁力链接、网站资源嗅探、媒体处理和网盘文件列表。

[上手指南](#开始使用) · [站点支持](#站点支持) · [从源码构建](docs/build.md) · [验证记录](docs/verification.md) · [第三方组件](THIRD_PARTY.md)

<p align="center">
  <img src="docs/windows.png" alt="Windows 桌面端的下载任务页" width="71%">
  <img src="docs/android-tasks.png" alt="Android 上的媒体与文件下载任务" width="23%">
</p>

## 开始使用

从 [GitHub Releases 下载最新版](https://github.com/Lightmeter30/takuDown/releases/latest)。Windows 可直接运行 `takuDown-Windows-x64-Setup.exe` 安装，或使用免安装 ZIP。Windows 包未做 Authenticode 签名。Android 调试版用户请先备份文件并卸载旧版，再安装正式签名的 APK。

| 系统 | 使用方式 |
| --- | --- |
| Windows 10 / 11 x64 | 将 `takuDown-v0.1.1-Windows-x64.zip` 完整解压，保留 DLL 和 `tools` 目录，运行 `takuDown.exe`。缺少运行时可安装 [Microsoft WebView2](https://developer.microsoft.com/microsoft-edge/webview2/)。 |
| Android 10 及以上 | ARM64 手机安装 `takuDown-arm64-v8a.apk`，x86_64 模拟器使用 `takuDown-x86_64.apk`。首次启动需要解压媒体组件。 |

1. 将网址、分享口令中的链接或磁力链接粘贴到「全部任务」，按回车或点下载按钮。Android 也可以从其他应用选择「分享 → takuDown」。
2. 默认按链接类型分流。一个输入框可粘贴多条直链或媒体链接，最多识别 100 条。需要交互的网页建议逐个打开。
3. 「高级选项」可以调整分段连接数，并为单个直链设置文件名或 SHA-256。校验失败的文件不会移入成品目录。若网站持续返回错误分片，可把连接数改为 1，重新添加任务，从头请求完整文件。
4. 对于需要登录或播放后才出现地址的网页，选择「网页嗅探」。在内置浏览器打开页面，播放视频、查看图片或点网页的下载按钮，然后选「查看资源」。找不到完整媒体地址时，可试「解析此页」。
5. Windows 可在「设置」中选择下载位置，已建立的任务沿用原位置。Android 完成后点任务右侧的导出图标，复制到系统的 `Download/takuDown`。**卸载或清除应用数据前，请先导出需要保留的文件。**

## 下载功能

- **任务队列**。可并行运行 1–6 个任务，支持暂停、继续、重试、搜索、实时速度和深色模式。重启后未完成任务等待手动继续。
- **HTTP(S)**。每个文件支持 1–16 路分段，默认 6 路。实际连接数取决于文件大小和服务器行为。服务器不支持 Range 时改用单连接。恢复分片前重新核对长度、强 ETag 或 Last-Modified，缺少可靠标识时重新下载。合并期间请预留接近两倍文件大小的可用空间。
- **BitTorrent**。支持带 BTIH 的 v1 磁力链接、本地种子与在线 `.torrent`，通过 Tracker 或 DHT 寻找节点，恢复时校验已有数据。按完整种子下载到独立目录，暂不提供文件勾选。下载期间可能向其他节点上传分片并公开 IP，下载完成后停止该任务的会话。
- **媒体解析**。完整版调用 yt-dlp 和 FFmpeg 处理可访问的音视频、HLS 和 DASH。可选最佳、最高 1080p、最高 720p 或仅提取 M4A 音频，实际格式取决于来源。默认按单个作品处理。
- **资源嗅探**。检查用户打开的页面、媒体标签、下载事件、资源请求和页面公开的结构化数据。可以按类型或域名筛选资源。Android WebView 提供的响应信息有限，部分项目会显示「大小未知」。

## 站点支持

解析能力与站点的公开页面、账号权限、地区及工具版本有关。下表区分了可执行路径和已经验证的范围，样例及环境详见[验证记录](docs/verification.md)。

| 来源 | 入口 | 验证与限制 |
| --- | --- | --- |
| 抖音 | 自动识别分享短链或作品页，读取公开分享页中的视频和图集。也可选媒体解析 | 实测短链和作品页均返回 MP4 地址，确认了响应头。部分作品要求登录 |
| 快手 | 自动识别移动分享页。图集可逐个下载或点「全部下载」 | 实测取得视频响应头及 16 张图的列表，下载并检查了其中一张 JPEG |
| 小红书 | Windows 可[导入 Cookie](#windows-导入-cookie)或[连接 Chrome](#windows-连接-chrome-下载)。也可用媒体解析、内置浏览器嗅探 | Chrome 模式已下载单图和 5 张图片组成的图集。视频验证了 MP4 响应头，分享链接可能过期 |
| B 站 | 视频页或 b23.tv 短链，媒体解析 | 实测解析出分离的音视频格式。清晰度和会员内容受账号权限限制 |
| 微信视频号 | 在内置浏览器打开能正常访问的网页，选择可用资源 | 仅验证了公开分享落地页。只在微信客户端可用、加密或需要专用播放器的内容无法直接下载 |
| YouTube | Windows 可[导入 Cookie](#windows-导入-cookie)或[连接 Chrome](#windows-连接-chrome-下载)，也可用媒体解析 | Chrome 实测下载 1080p 视频并合并音轨，另验证仅导出音频。平台可能要求重新验证 |
| X / Twitter | 带媒体的帖子，媒体解析 | 实测解析出一个公开直播回放的格式，外部跳转不一定受支持 |
| 迅雷 | 解包 `thunder://` 内的 HTTP(S) 或磁力地址。迅雷云盘分享页走网页嗅探 | 已验证迅雷封装的 HTTP 文件。无专有加速、离线下载或云盘代取功能 |
| 夸克网盘 | 分享页走网页嗅探。在内置浏览器登录后可选「夸克 · 我的文件」 | 查看个人目录、请求所选文件下载地址的功能为实验性，依赖网页接口，尚未用已登录账号验证 |
| GitHub | 仓库地址下载默认分支 ZIP，blob 链接下载单文件，Releases 页面列出附件 | 已验证以上三条路径。附件有 SHA-256 摘要时自动校验。仅测试了公开仓库 |
| 百度网盘 | 分享页走网页嗅探。「连接百度网盘 API」使用用户自行取得的开放平台 Access Token | 只访问令牌允许的目录和文件。已测试目录数据与临时链接处理，尚未用真实令牌下载 |

<details>
<summary>查看资源嗅探和 Android 界面</summary>

![网页嗅探、站点入口与文件目录](docs/sniffer.png)

<img src="docs/android.png" width="32%" alt="Android 粘贴链接与导入种子入口">
<img src="docs/android-bt.png" width="32%" alt="Android 完成 BT 下载">

</details>

## 数据与权限

- 下载任务在本机执行。Windows 的队列和设置位于 `%LOCALAPPDATA%\takuDown`，默认下载到 `%USERPROFILE%\Downloads\takuDown`。Android 的队列和工具位于应用私有空间，下载文件先写入应用专属外部目录。
- 续传需要在本地保存未完成任务的原始链接、路径及分片，链接可能带有临时签名。完成后队列移除源地址。清除历史记录会保留已下载文件，移除未完成任务会清理其临时分片。
- 网页与应用控制界面使用不同的 WebView。只会为用户选择的嗅探资源请求相应网址的会话 Cookie，可在设置中禁用。内置浏览器自身会保存登录状态，设置中可清除。通过内置浏览器嗅探后交给媒体工具的会话可能使用临时文件，任务退出或下次启动时清理。手动导入的 Cookie 单独加密管理。网盘令牌和会话不写入任务 JSON。
- 只下载你有权保存的内容。应用不提供 DRM 解密、付费限制绕过、账号验证绕过或任何站点会员权益。不要在 Issue 中提交 Cookie、令牌、私有链接或带签名的完整网址。

### Windows 导入 Cookie

Windows 完整版支持 YouTube 和小红书。导入后可以关闭 Chrome，也可退出并重新打开 takuDown。无需开启浏览器调试。

1. 进入「设置 → 导入 Cookie」，在对应网站旁点击「导入文件」。也可以先粘贴作品链接，再从输入框下方进入导入设置。
2. 选择自己导出的 UTF-8 文件。支持 [Netscape cookies.txt](https://curl.se/docs/http-cookies.html)、JSON 数组和包含 `cookies` 数组的 JSON 对象。文件最大 8 MiB，每站最多 512 条有效记录。一次只导入所选网站。如文件含有两个网站，可分别选择同一份文件。
3. 出现「已导入」后，在「全部任务」粘贴视频、Shorts 或笔记分享链接，保留「自动识别」。提示和任务行会标出 Cookie。选择「媒体解析」可跳过本机导入记录及 Chrome 连接。

新建自动识别任务优先使用已导入的 Cookie。该网站没有导入记录时，才使用已启用的 Chrome 连接或普通解析。导入数量表示文件中符合条件的条数，无法证明网站仍接受这次登录。网站可使会话过期、撤销登录或要求重新验证。此时请自行登录网站，重新导出并导入。导入模式不会在失败时自动启动或连接 Chrome。仅凭 Cookie 无法保证下载所有资源。

**本机保存与删除**。下载器只读取你选择的文件，按站点筛选适用于 `www.youtube.com` 或 `www.xiaohongshu.com` 的记录，跳过其他域、已过期和不支持的分区记录。加密副本放在 `%LOCALAPPDATA%\takuDown\credentials` 下，使用 [Windows DPAPI](https://learn.microsoft.com/en-us/windows/win32/api/dpapi/nf-dpapi-cryptprotectdata) 的当前用户范围。它不能防止有权以同一 Windows 身份运行的恶意程序访问数据。下载时不把导入的 Cookie 写入命令行、队列或明文临时文件。YouTube 媒体工具通过标准输入接收该站的记录，小红书只向指定笔记页附带 Cookie，短链与媒体文件请求不附带。

导出原文件仍是明文，请妥善保管或自行删除。使用「重新导入」仅替换该站点的加密副本。「删除」会移除该站点副本并暂停使用它的任务，不影响网站账号、原导出文件或另一站点。清除内置浏览器数据不会删除手动导入的 Cookie。不要把导出文件发给他人或提交到 Git。

### Windows 连接 Chrome 下载

完整解压 Windows 版后，在「设置 → 使用 Chrome 登录下载」选择要连接的站点。完整版包含 [Chrome DevTools CLI](https://developer.chrome.com/docs/devtools/agents/cli) 及运行环境，无需另装 Node.js 或运行脚本。此功能只适用于 Windows，默认关闭。

1. 在当前 Chrome 中打开 YouTube 或小红书，登录自己的账号。使用 Chrome 144 或更高版本。
2. 按照 [Chrome 自动连接说明](https://developer.chrome.com/docs/devtools/agents/get-started/configuration/) 打开 `chrome://inspect/#remote-debugging`，允许本机调试。应用的「连接帮助」可以复制地址。调试权限可访问整个浏览器，仅向可信的本机程序授权。
3. 点击「连接 YouTube」或「连接小红书」，在 Chrome 出现连接提示时确认。未导入该站 Cookie 时，粘贴链接并保留「自动识别」即可。任务行会标出 Chrome。
4. 保持 Chrome 运行，至少打开一个已连接网站的页面。若目标网站未打开，应用可从另一个已授权站点打开它的首页。若提示登录过期，先在 Chrome 里登录，再重试。需要使用普通解析器时选择「媒体解析」。

<details>
<summary>查看连接设置和首次授权步骤</summary>

![在 Windows 设置里分别连接 YouTube 和小红书](docs/chrome.png)

</details>

| 站点 | 文件和操作 |
| --- | --- |
| YouTube | 支持单条视频、Shorts 和短链接。会临时打开播放页，可能留下观看记录。请勿拖动进度条或关闭临时页面。应用接收该页正常播放的未加密媒体分片，通过 FFmpeg 合并为 MKV。画质取决于播放器，选择了分辨率上限且视频过大时才缩小转码，也支持仅导出 M4A。一次处理一个播放窗口，不支持直播、DRM 和播放列表批量下载。 |
| 小红书 | 支持笔记完整地址与有效的 `xhslink.com`、`xhslink.cn` 短链。由浏览器读取指定笔记，应用从小红书媒体域名保存视频或图片。图集按顺序保存到同一文件夹。部分笔记必须重新复制完整分享链接。 |

**本机授权与退出**。应用在 `%LOCALAPPDATA%\takuDown\chrome-sites.json` 保存两个站点的使用开关。每次处理任务都重新连接当前 Chrome，登录凭据留在浏览器中。更换 Chrome 账号会改变后续下载使用的账号。用于下载的临时媒体地址不会写入队列。暂停或重启后，Chrome 任务需要从头读取作品。

「断开连接」会暂停该站点的 Chrome 任务，停止应用后续使用该站点的会话。它不会退出网站账号，也不会关闭其他工具使用的调试连接。要撤销浏览器层面的权限，可在 Chrome 的远程调试页关闭授权。

## 开发

共享下载核心在 [src](src)，桌面端通过 [C# 与 WebView2](windows) 调用 Rust DLL，移动端通过 [Java 与 JNI](android) 调用同一核心。界面与页面扫描脚本在 [ui](ui)，构建时直接嵌入，无需 Node.js 构建前端。

```powershell
cargo test --locked --release
pwsh -File ./scripts/windows.ps1
pwsh -File ./scripts/android.ps1 -Abi arm64-v8a
```

工具链、签名、精简构建与端到端测试见[构建指南](docs/build.md)。欢迎提交可复现的错误报告和改进。请标明系统版本、处理模式、预期行为、实际结果和可公开的最小样例。

## 许可

takuDown 采用 [GNU GPL v3 或更高版本](LICENSE)。附带组件各自的授权和源码链接见[第三方组件说明](THIRD_PARTY.md)。
