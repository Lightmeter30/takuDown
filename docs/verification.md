# v0.1.1 验证记录

验证日期为 2026-12-29。v0.1.1 重新执行了 Windows 自动化回归和两个架构的 Android 构建。离线回归使用本机生成的两秒静音视频。Chrome 真实站点与 Android 模拟器运行记录沿用 v0.1.0 的实测结果，手动导入 Cookie 的新增路径使用模拟凭据和本地服务。外部网站会变更接口、地址和权限。测试不发布用户会话、分享参数或下载的媒体。

## 应用和引擎

| 项目 | 结果 |
| --- | --- |
| Rust | Windows x64 release 构建通过。格式检查和 Clippy `-D warnings` 通过。22 项单元测试及 10 项集成测试通过，包含通常需要额外工具的媒体用例 |
| 导入与删除 | Windows 界面测试使用模拟文件检查导入、提示、取消删除和删除。引擎测试覆盖 Netscape TXT、JSON、过期时间、路径边界、域名隔离、损坏记录、错误文件不覆盖、暂停对应站点任务和队列脱敏 |
| 关闭浏览器后复用 | [本地回归](../scripts/cookie-smoke.py) 在独立进程中导入模拟 Cookie，删除原文件并退出。另一个进程在不带浏览器工具的测试目录中重新打开 DPAPI 副本并创建 YouTube 任务。测试替换了远程视频解析环节，核对随包 yt-dlp 接收的站点、HTTPS 限制和规范化链接，再由原媒体工具下载回环 MP4。另验证只有携带正确模拟 Cookie 才能下载的回环视频。两份文件与源文件逐字节一致 |
| 小红书导入模式 | 使用本地 HTML 样本核对目标笔记 ID、图集顺序、HTTPS 媒体域名、视频清晰度及受限流过滤。没有使用真实导出文件验证任一平台的账号可用性 |
| HTTP 分段与恢复 | 在 3,200,000 字节测试文件传输过程中暂停，销毁引擎后重新载入队列，从非零偏移继续下载。检查了请求范围、中文文件名、最终内容及 SHA-256 |
| 错误处理 | 验证了无 Range 支持的回退、同名自动改名、错误校验值、登录页、错误 Content-Range、强制压缩、已完成历史清理 |
| BT 与迅雷 | 本机生成测试种子并运行仅回环可用的 Tracker 和做种端，关闭两端 DHT。分别从本地 .torrent 及带 Tracker 的 magnet 获取 1,110,000 字节，均与源文件相同。迅雷封装的 HTTP 链接也通过了文件内容检查 |
| Windows 应用 | WebView2 测试宿主实际添加任务，从网页识别视频和无后缀图片，比较单个文件与整组图集的下载内容。390 像素测试布局没有横向溢出。另在本机完成 HLS 合并和纯音频提取，并用 FFprobe 验证流类型 |
| Chrome 连接 | Windows 测试宿主在独立目录从设置页分别连接两个站点。重启宿主后粘贴 YouTube 短链，「自动识别」选中了 Chrome。实测断开连接会暂停进行中的任务，重新连接后能从头下载。历史版登录状态快照不会自动授权 |
| Chrome 隔离与隐私 | 测试了站点独立授权、旧任务切换、阻止域名伪装、队列剔除分享参数。用本地页面样本验证笔记编号、视频选择、图片顺序、分片边界、标签页切换和收到加密事件时停止。用本机静音 MP4 核对小红书媒体保存逻辑的完整输出，确认错误页面、跳转和部分响应均被拒绝 |
| Android 构建 | ARM64 与 x86_64 均编译并通过 apksigner 的 APK v3 签名校验。测试包使用本机开发密钥，未做商店发布 |
| Android 运行 | Android 11 / API 30 x86_64 模拟器完成安装、分享文本导入、六路分段、媒体处理、网页嗅探、系统目录导出及覆盖安装后历史恢复。没有在 ARM64 真机上运行 |
| Android 文件核对 | 3,840,192 字节的测试文件在系统下载目录中的 SHA-256 与源文件一致。媒体下载与嗅探下载得到的 MP4 均与源文件一致。导出的 M4A 含一条 2 秒 AAC 音轨 |
| Android BT | 从系统文件选择器导入测试种子，经本地 Tracker 和测试节点下载 1,198,862 字节。应用显示完成后，导出至系统下载目录，SHA-256 与原文件相同 |
| 隐私与续传 | 测试队列没有持久化会话 Cookie，跨端口重定向没有发送原站 Cookie。源文件长度相同而 ETag 发生变化时旧分片被丢弃。网盘任务记录使用文件编号，已验证无登录态时的失败路径、文件编号精度和临时链接域名检查 |

自动化测试详见 [tests/transfers.rs](../tests/transfers.rs) 和 [scripts/test.ps1](../scripts/test.ps1)。外部站点没有加入常规测试，避免依赖账号或不断变化的网络环境。

## 公开样例

| 来源 | 实际检查到的结果 |
| --- | --- |
| GitHub | 通过 [Releases API](https://docs.github.com/en/rest/releases/releases) 列出 [yt-dlp 2026.12.12](https://github.com/yt-dlp/yt-dlp/releases/tag/2026.12.12) 的 24 个附件，下载 SHA2-256SUMS 并校验 GitHub 返回的 SHA-256。另下载了本项目的 Cargo.toml 和默认分支 ZIP |
| 抖音 | [短链](https://v.douyin.com/iFhnwsKY/)和[作品页](https://www.douyin.com/video/7342886863876721920)通过 Rust 分享解析器获得同一个视频地址。跟随重定向后 HEAD 为 200、video/mp4、18,571,723 字节。单独使用 yt-dlp 时该样例要求新 Cookie |
| 快手 | [图集样例](https://github.com/wujunwei928/parse-video-py/issues/4)得到 16 个图片地址，下载其中一张并检查 JPEG 文件头。另一条[分享链接](https://v.kuaishou.com/nGmUFX)得到 MP4 地址，HEAD 为 200、video/mp4、17,743,898 字节 |
| B 站 | [公开视频页](https://www.bilibili.com/video/BV1xx411c7mD)返回视频和音频格式组合 100023+30232 |
| X | [公开回放](https://x.com/SpaceX/status/2077785645645209727)由 TwitterBroadcast 解析器取得 replay-16000 格式。另一个指向旧外部平台的帖子未解析成功 |
| YouTube | 使用 Chrome 打开 NASA/JPL 的[火星全景样片](https://www.youtube.com/watch?v=HceiCCUJTe0)，[原片说明](https://www.jpl.nasa.gov/videos/perseverance-rover-panorama-of-mars-jezero-crater/)标注无声。最佳画质生成 1920×1080 的 AV1 + Opus 文件，时长 45.881 秒。另从应用界面指定 720p，得到 1280×720 的 H.264 + Opus 文件，全片解码通过。仅音频模式生成 45.859 秒的 AAC 音轨。普通媒体解析仍可能触发登录验证 |
| 小红书 | 经 Chrome 读取完整公开笔记链接，保存单张 541×541 JPEG 和一组 5 张 1080×1440 JPEG。检查了所有文件的实际尺寸。视频笔记解析出多档清晰度，媒体地址的 HEAD 请求返回 HTTP 200、video/mp4、48,925,787 字节。未验证真实站点的完整视频传输。部分旧分享短链跳转到失效页 |
| 微信视频号 | [公开分享页样例](https://github.com/ltaoo/wx_channels_download/issues/639)只能读到网页，没有验证可下载的完整视频 |
| 夸克与百度网盘 | 访问了公开项目提供的[分享页样例](https://github.com/l930203811/ZenFile/blob/main/README_zh.md)，仅确认落地页或提示。未登录个人账号，也未进行转存或验证真实账号下载。百度网盘下载请求参考[官方 SDK](https://github.com/baidu-netdisk/baidu-drive-sdk-go/blob/main/baidudriver/api/download_meta.go)及[百度帮助](https://help.baidu.com/question?class=0&id=1002118&prod_id=257) |
| 迅雷云盘 | 提供网页访问与资源嗅探路径。未验证已登录云盘下载 |

媒体工具能处理的站点随版本变化，可查阅 [yt-dlp 站点列表](https://github.com/yt-dlp/yt-dlp/blob/master/supportedsites.md)。对于播放地址会失效的资源，请重新打开分享页获取新的链接。请勿将私有地址、账号凭据或带签名的临时 URL 粘贴到公开 Issue。
