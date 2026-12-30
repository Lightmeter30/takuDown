# 构建与调试

当前提供 Windows x64 主机上的 PowerShell 构建脚本。仓库根目录是 Rust crate，桌面和移动宿主都通过 JSON 请求调用 Rust 动态库。构建脚本把 HTML、CSS 和 JavaScript 嵌入宿主，运行时不需要开发服务器。

## 环境

- Windows x64、PowerShell 7.2 或更新版本、Git、系统自带的 `curl.exe` 和 `tar.exe`。
- [Rust stable 与 Cargo](https://rustup.rs/)。推荐 MSVC 工具链，并安装 Visual Studio Build Tools 的「使用 C++ 的桌面开发」和 Windows SDK。也可使用完整的 MinGW-w64 工具链配合 Rust GNU 目标，本项目在 GNU 目标下启用自包含链接。
- Windows 宿主使用 .NET Framework 4.8 自带的 64 位 C# 编译器及 [WebView2 运行时](https://developer.microsoft.com/microsoft-edge/webview2/)。WebView2 SDK 由脚本获取。
- 构建 Android 还需 JDK 17–21、[Android SDK](https://developer.android.com/tools/sdkmanager)、Platform 36、Build Tools 36.0.0 和 NDK r27c 或兼容版本。设置 `JAVA_HOME`、`ANDROID_HOME` 和 `ANDROID_NDK_HOME`。脚本直接调用 javac、D8、aapt2、zipalign、apksigner，无需 Gradle。
- 首次运行需要访问 crates.io、NuGet、Maven Central、GitHub Releases、python.org、nodejs.org 和 registry.npmjs.org。媒体工具、Chrome 连接组件和 SDK 的归档会缓存在 `.local` 下，后续使用前检查散列。Rust 依赖版本由 `Cargo.lock` 锁定。源码仓库不存储下载组件和签名密钥。

## 构建应用

```powershell
git clone https://github.com/Lightmeter30/takuDown.git
Set-Location takuDown
rustup component add rustfmt clippy
pwsh -File ./scripts/windows.ps1
```

Windows 输出为 `dist/windows/takuDown.exe` 及相邻依赖。发布或移动时保留整个目录。系统 DLL 以外还需要同目录的 `takudown.dll`、WebView2 SDK 加载器和托管程序集。

Windows 完整版通过 [chrome-bundle.ps1](../scripts/chrome-bundle.ps1) 将 Node.js 和 Chrome DevTools CLI 放到 `tools/chrome`。构建不执行 npm 安装脚本，不修改系统 PATH。只调用 CLI 入口 `chrome-devtools.js`。缺少随包组件时可以使用 PATH 上的兼容 CLI。YouTube 合并和小红书视频校验还需要完整版中的 FFmpeg 和 FFprobe。

[cookie-runtime.ps1](../scripts/cookie-runtime.ps1) 校验并打包官方嵌入式 CPython 和 yt-dlp 的 Python 归档。Windows 版将 [cookie-media.py](../windows/cookie-media.py) 编入核心，通过隔离的 Python 进程和内存 Cookie 容器工作。使用下载器无需另外安装 Python。不要只复制 EXE。

若旧版正在运行，可给 `windows.ps1`、`test.ps1` 和 `package.ps1` 传入同一参数，例如 `-WindowsDir windows-0.1.1`，将完整桌面版输出到 `dist/windows-0.1.1`。同一 Windows 用户启动新版前，请先退出正在运行的旧版。

```powershell
rustup target add aarch64-linux-android x86_64-linux-android
pwsh -File ./scripts/android.ps1 -Abi arm64-v8a
pwsh -File ./scripts/android.ps1 -Abi x86_64
```

Android 输出为 `dist/takuDown-arm64-v8a.apk` 和 `dist/takuDown-x86_64.apk`。SDK 目录不标准时可向 `android.ps1` 传入 `-Sdk` 和 `-BuildTools`。默认的 minSdk 是 29，targetSdk 是 36。脚本要求 Android NDK 的 Windows x64 工具链，Rust 动态库以 16 KiB 最大页大小链接。

两个平台都接受 `-Lite`，仅保留文件下载、BT、内置网页和 Rust 实现的站点目录，不带 yt-dlp、FFmpeg 或 JS 运行时。指定 `-SkipCore` 可以复用当前 target 下已有的 release 动态库，适用于只修改界面和宿主的情况。Rust 代码变动后需重新构建核心。

## 签名和打包

Android 默认在 `.local/debug.keystore` 生成本机测试密钥，适合开发和自用。只有显式传入 `-Debuggable` 才会打开应用调试标记。**不要用默认密钥发布正式应用**。如需自行发行，在本机安全配置下列环境变量，避免在命令历史、仓库或日志中记录口令。

| 变量 | 含义 |
| --- | --- |
| `TD_KEYSTORE` | 指向开发者保管的签名文件 |
| `TD_STORE_PASS` | 密钥库密码，由 apksigner 直接从环境中读取 |
| `TD_KEY_PASS` | 私钥密码，未设置时沿用密钥库密码 |

默认密钥别名为 `takudown`，也可向 `android.ps1` 传入 `-KeyAlias`。更新安装要求签名一致，换签名前请先导出应用中的下载文件。脚本不对 Windows 程序执行 Authenticode 签名。

```powershell
pwsh -File ./scripts/package.ps1
```

该命令构建三个目标，生成 Windows ZIP、两个单架构 APK 和 `dist/SHA256SUMS`。已经分别构建三个目标时可以执行 `pwsh -File ./scripts/package.ps1 -SkipBuild`。Windows ZIP 只收录脚本列出的 24 个文件。可用 `Get-FileHash -Algorithm SHA256` 对照散列。需要正式发行时，请核对[第三方组件](../THIRD_PARTY.md)的授权、源码与声明。

## 自动发布

推送到 main 或在 Actions 中手动运行 Release 时，工作流并行构建三个目标。连续推送时仅发布最新提交。首次使用 `v版本号` 标签，同版本后续构建追加 `-build.运行号`。修改版本时同步更新 Cargo.toml、Cargo.lock 和 AndroidManifest.xml 的 versionName。CI 使用 10000 加工作流运行号作为 Android versionCode，迁移工作流时要确保编号继续递增。

仓库 Actions Secrets 中的 `TD_KEYSTORE_BASE64` 是正式签名文件的 Base64 编码，`TD_STORE_PASS` 为密码。别名为 `takudown`，私钥和密钥库使用相同密码。请离线备份原始密钥和密码。Windows 安装包由 Inno Setup 6 从完整 ZIP 生成。Release 附带四个文件的 SHA256SUMS。

## 测试

```powershell
cargo fmt --all -- --check
cargo clippy --locked --all-targets --release -- -D warnings
cargo test --locked --release
```

常规测试使用本地 HTTP 服务器和回环 BT Tracker，不需要用户账号或公网种子。有一项可选的媒体测试需额外工具。Windows 装有 Python 3.9+ 和 WebView2 时，运行下面的命令可以构建完整版、生成无音乐的本地测试视频，并执行包含可选用例的测试和界面冒烟检查。

```powershell
pwsh -File ./scripts/test.ps1
```

脚本会打开测试窗口，在单独的 `.local/smoke-*` 目录写入队列、截图和 WebView2 用户数据。内嵌测试只监听回环地址，并在测试结束时关闭。已有最新完整 Windows 构建时可加 `-SkipBuild`。预览程序位于 `.local/preview-bin`，仅供测试，不随发布包分发。

常规测试不会连接真实 Chrome。[页面测试](../tests/chrome-pages.mjs) 使用本地样本，[队列测试](../tests/transfers.rs) 在回环任务占用并发位置时验证授权和脱敏逻辑。[导入测试](../scripts/cookie-smoke.py) 使用模拟数据启动两个独立进程，验证原文件删除后仍可读取加密副本、按站点移除，以及媒体进程从本地服务器下载需要 Cookie 的测试视频。测试无需真实账户或导出文件。

手工验证导入模式时，在设置里为对应网站选择自己导出的文件，退出应用和 Chrome，重新运行 takuDown 并粘贴有权保存的链接。确认任务行标出 Cookie。验证 Chrome 模式时请使用没有导入记录的网站，重启应用后粘贴链接，确认任务行显示 Chrome。使用 FFprobe 核对轨道和时长。下载时断开该站点，应看到任务暂停且其他站点仍然启用。

Android 可以在测试设备中安装相应架构的 APK，通过系统分享菜单传入测试网址。验证分段下载时，使用能返回正确 `Content-Range` 和 `ETag` 的本地文件服务。使用 ADB 的 `reverse` 将设备回环端口映射到本机测试端口，测试完毕后移除对应映射。

## 代码入口

| 路径 | 作用 |
| --- | --- |
| [src/lib.rs](../src/lib.rs)、[src/engine.rs](../src/engine.rs) | Windows C ABI、Android JNI、Tokio 运行时、任务调度与状态存储 |
| [src/source.rs](../src/source.rs)、[src/http.rs](../src/http.rs) | 链接路由、文件名处理、分片传输、续传及 SHA-256 |
| [src/torrent.rs](../src/torrent.rs)、[crates/bt-digest](../crates/bt-digest) | librqbit 集成及基于 ring 的兼容摘要接口 |
| [src/media.rs](../src/media.rs) | 媒体工具子进程、格式选择、进度与进程组清理 |
| [src/imported](../src/imported)、[windows/cookie-media.py](../windows/cookie-media.py) | 站点筛选、DPAPI 存储、手动导入与媒体工具内存传输 |
| [src/chrome](../src/chrome)、[windows/chrome](../windows/chrome) | Windows 站点授权、Chrome CLI、笔记解析、临时播放页的媒体分片与音视频校验 |
| [src/catalog.rs](../src/catalog.rs)、[src/quark.rs](../src/quark.rs) | GitHub Release、百度网盘和夸克网盘目录及下载请求 |
| [src/share.rs](../src/share.rs)、[src/kuaishou.rs](../src/kuaishou.rs) | 解析公开分享页中提供的作品数据，限制重定向域名和页面大小 |
| [ui](../ui)、[windows](../windows)、[android](../android) | 内嵌应用界面、独立的网页嗅探窗口与系统集成 |
