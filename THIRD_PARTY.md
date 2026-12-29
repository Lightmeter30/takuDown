# 第三方组件

takuDown 本身使用 [GPL-3.0-or-later](LICENSE)。本仓库提供应用代码、构建脚本与上游许可文本。构建时会从相应上游获取原始组件并验证 SHA-256，具体文件名、版本与散列写在 [Windows 脚本](scripts/windows.ps1) 和 [Android 脚本](scripts/android.ps1) 中。以下组件保留各自的许可和版权声明。

| 组件 | 使用方式与许可 |
| --- | --- |
| Rust crates | 版本锁定于 [Cargo.lock](Cargo.lock)。包含 [Tokio](https://github.com/tokio-rs/tokio)、[reqwest](https://github.com/seanmonstar/reqwest)、[rustls](https://github.com/rustls/rustls)、[ring](https://github.com/briansmith/ring) 及 [librqbit 8.1.1](https://crates.io/crates/librqbit/8.1.1)。构建脚本按目标平台收集包名、版本、许可标识和包根目录可用的许可文件，输出 `Rust-notices.txt`，含测试和构建依赖。 |
| [Microsoft WebView2 SDK](https://www.nuget.org/packages/Microsoft.Web.WebView2/1.0.4443.33) | Windows 使用 SDK 的托管程序集和 x64 加载器。保留 SDK 的 `WebView2-LICENSE.txt` 与 `WebView2-NOTICE.txt`。另需系统安装 WebView2 运行时。 |
| [yt-dlp 2026.12.12](https://github.com/yt-dlp/yt-dlp/releases/tag/2026.12.12) | 独立进程。主项目使用 [Unlicense](third_party/yt-dlp-LICENSE.txt)。官方可执行包包含其他依赖，另见[上游许可和源码说明](https://github.com/yt-dlp/yt-dlp/tree/2026.12.12#licensing)，包括 Windows PyInstaller 发行文件的 GPL 条款。 |
| [CPython 3.14.11 Windows 嵌入版](https://www.python.org/downloads/release/python-31411/) | Windows 完整版使用官方 x64 嵌入包运行 yt-dlp 的 Python 归档，以便在独立进程内存中使用手动导入的 Cookie。保留原包中的许可及第三方声明，见 `tools/python/LICENSE.txt`。 |
| [Deno 2.9.10](https://github.com/denoland/deno/tree/v2.9.10) | Windows 媒体解析用的 JavaScript 运行时，附 [MIT 许可](third_party/deno-LICENSE.txt)。 |
| [Node.js 24.24.0](https://nodejs.org/dist/v24.24.0/) | Windows 完整版运行 Chrome DevTools CLI 所用的独立运行时。保留官方归档中的许可及第三方声明，见 `tools/chrome/LICENSE`。 |
| [Chrome DevTools CLI 1.16.0](https://developer.chrome.com/docs/devtools/agents/cli) | 来源为 [官方 npm 包](https://www.npmjs.com/package/chrome-devtools-mcp/v/1.16.0)。仅调用命令行入口。保留 Apache-2.0 许可文件 `tools/chrome/package/LICENSE` 和 `tools/chrome/package/out/Default/gen/src/third_party/THIRD_PARTY_NOTICES`。 |
| [FFmpeg](https://ffmpeg.org/) | Windows 采用 [FFmpeg-Builds](https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/tag/autobuild-2026-12-28-13-27) 的 n8.1.4-54-gc9f829d653 LGPL 动态库构建，保留 `FFmpeg-LICENSE.txt`，可查看[对应源码](https://github.com/FFmpeg/FFmpeg/tree/c9f829d653)与[构建脚本](https://github.com/FFmpeg-Builds/FFmpeg-Builds)。通过独立命令行进程运行，可在 tools 中替换为兼容构建。 |
| [youtubedl-android](https://github.com/JunkFood02/youtubedl-android) | Android 包使用 Maven Central 的 [library](https://repo.maven.apache.org/maven2/io/github/junkfood02/youtubedl-android/library/0.18.1/) 和 [ffmpeg](https://repo.maven.apache.org/maven2/io/github/junkfood02/youtubedl-android/ffmpeg/0.18.1/) 0.18.1 中的原生文件与运行库，附 [GPL v3](third_party/ytdl-android-LICENSE.txt)。其中包含 [CPython](https://github.com/python/cpython/tree/3.12)（[许可](third_party/python-LICENSE.txt)）、[QuickJS](https://bellard.org/quickjs/)（[许可](third_party/QuickJS-LICENSE.txt)）及 FFmpeg。 |

Windows 的许可清单在程序目录和 `tools` 下，Android 的许可清单位于 APK 的 `assets`。精简构建省略可选的媒体组件。部分依赖会另外携带自己的许可与声明。若自行重新发布二进制包，请先核对所选构建的完整依赖、再分发要求及对应源代码的提供方式。
