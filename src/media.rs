use crate::{
    engine::{Config, Job},
    source::web_url,
};
use anyhow::{bail, ensure, Context, Result};
use std::{path::PathBuf, process::Stdio};
use tokio::{
    fs,
    io::{AsyncBufReadExt, BufReader},
    process::Command,
};

pub fn available(c: &Config) -> bool {
    if cfg!(target_os = "android") {
        c.native.join("libpython.so").is_file() && c.tools.join("yt-dlp").is_file()
    } else {
        c.tools
            .join(if cfg!(windows) {
                "yt-dlp.exe"
            } else {
                "yt-dlp"
            })
            .is_file()
    }
}

#[cfg(target_os = "android")]
fn command(c: &Config, _imported: bool) -> Result<Command> {
    let py = c.tools.join("python/usr");
    let ff = c.tools.join("ffmpeg/usr/lib");
    let mut cmd = Command::new(c.native.join("libpython.so"));
    cmd.arg(c.tools.join("yt-dlp"))
        .env("PYTHONHOME", &py)
        .env("HOME", &c.state)
        .env("TMPDIR", &c.state)
        .env("PYTHONUTF8", "1")
        .env(
            "LD_LIBRARY_PATH",
            format!(
                "{}/lib:{}:{}",
                py.display(),
                ff.display(),
                c.native.display()
            ),
        )
        .env("SSL_CERT_FILE", py.join("etc/tls/cert.pem"))
        .arg("--ffmpeg-location")
        .arg(c.native.join("libffmpeg.so"))
        .arg("--js-runtimes")
        .arg(format!("quickjs:{}", c.native.join("libqjs.so").display()));
    cmd.process_group(0);
    Ok(cmd)
}
#[cfg(not(target_os = "android"))]
fn command(c: &Config, _imported: bool) -> Result<Command> {
    #[cfg(windows)]
    let mut cmd = if _imported {
        let python = c.tools.join("python/python.exe");
        let library = c.tools.join("yt-dlp");
        ensure!(
            python.is_file() && library.is_file(),
            "Cookie 下载需要新版 Windows 完整包，解压时请保留整个 tools 目录"
        );
        let mut cmd = Command::new(python);
        cmd.args([
            "-I",
            "-B",
            "-X",
            "utf8",
            "-c",
            include_str!("../windows/cookie-media.py"),
        ])
        .arg(library)
        .args(["--no-plugin-dirs", "--no-remote-components"]);
        cmd
    } else {
        Command::new(c.tools.join("yt-dlp.exe"))
    };
    #[cfg(not(windows))]
    let mut cmd = Command::new(c.tools.join("yt-dlp"));
    cmd.arg("--ffmpeg-location").arg(&c.tools);
    let deno = c
        .tools
        .join(if cfg!(windows) { "deno.exe" } else { "deno" });
    if deno.is_file() {
        cmd.arg("--js-runtimes")
            .arg(format!("deno:{}", deno.display()));
    }
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    Ok(cmd)
}

// PyInstaller starts a second process. Tie the entire process tree to the task.
#[cfg(windows)]
struct ProcessGroup(isize);
#[cfg(windows)]
impl ProcessGroup {
    fn attach(child: &tokio::process::Child) -> Result<Self> {
        use windows_sys::Win32::System::JobObjects::*;
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            ensure!(!job.is_null(), "无法创建媒体任务组");
            let guard = Self(job as isize);
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of_val(&info) as u32,
            );
            ensure!(
                ok != 0
                    && AssignProcessToJobObject(job, child.raw_handle().context("媒体进程已退出")?)
                        != 0,
                "无法管理媒体进程"
            );
            Ok(guard)
        }
    }
}
#[cfg(windows)]
impl Drop for ProcessGroup {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.0 as _);
        }
    }
}

struct Credentials(PathBuf);
impl Drop for Credentials {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
async fn cookies(j: &Job, cmd: &mut Command) -> Result<Option<Credentials>> {
    let s = &j.task.session;
    if !s.agent.is_empty() {
        cmd.arg("--user-agent").arg(&s.agent);
    }
    if !s.referer.is_empty() {
        cmd.arg("--referer").arg(web_url(&s.referer)?.as_str());
    }
    if s.cookie.is_empty() {
        return Ok(None);
    }
    let u = web_url(&j.task.source.url)?;
    let host = u.host_str().unwrap();
    let secure = if u.scheme() == "https" {
        "TRUE"
    } else {
        "FALSE"
    };
    let mut jar = String::from("# Netscape HTTP Cookie File\n");
    for pair in s.cookie.split(';') {
        if let Some((name, v)) = pair.trim().split_once('=') {
            if !pair.chars().any(char::is_control) {
                jar.push_str(&format!("{host}\tFALSE\t/\t{secure}\t0\t{name}\t{v}\n"));
            }
        }
    }
    let file = Credentials(
        j.engine
            .config
            .state
            .join(format!("session-{}.txt", j.task.id)),
    );
    fs::write(&file.0, jar).await?;
    cmd.arg("--cookies").arg(&file.0);
    Ok(Some(file))
}
fn progress(j: &Job, line: &str) {
    if let Some(p) = line.strip_prefix("TD_PROGRESS ") {
        let mut cols = p.split_whitespace();
        let n = cols.next().and_then(|s| s.parse().ok());
        let total = cols.take(2).find_map(|s| s.parse().ok());
        if let Some(n) = n {
            j.update(|t| {
                t.done = n;
                t.total = total;
                t.message = "正在下载媒体".into()
            })
        }
    } else if let Some(name) = line.strip_prefix("TD_TITLE ") {
        j.update(|t| t.source.name = crate::source::filename(name));
    } else if line.contains("[Merger]") || line.contains("[ExtractAudio]") {
        j.message("正在处理音视频")
    }
}
pub async fn download(j: &Job) -> Result<PathBuf> {
    let cfg = &j.engine.config;
    ensure!(available(cfg), "媒体工具尚未安装，请使用含媒体组件的版本");
    #[cfg(windows)]
    let imported = j.task.imported;
    #[cfg(not(windows))]
    let imported = false;
    let mut cmd = command(cfg, imported)?;
    let dir = j.dir().join("media");
    fs::create_dir_all(&dir).await?;
    let _creds = if imported {
        None
    } else {
        cookies(j, &mut cmd).await?
    };
    let url = web_url(&j.task.source.url)?;
    #[cfg(windows)]
    let (url, jar) = if imported {
        use crate::chrome::{input, Site};
        input::check(Site::Youtube, url.as_str())?;
        (
            web_url(&input::persisted(url.as_str()))?,
            Some(j.engine.imported.youtube_jar()?),
        )
    } else {
        (url, None)
    };
    let format = match j.task.quality.as_str() {
        "audio" => "ba/b",
        "720" => "bv*[height<=720]+ba/b[height<=720]",
        "1080" => "bv*[height<=1080]+ba/b[height<=1080]",
        _ => "bv*+ba/b",
    };
    cmd.args(["--ignore-config","--no-playlist","--no-simulate","--no-overwrites","--continue","--newline",
        "--no-colors","--no-cache-dir","--windows-filenames","--encoding","utf-8","--no-mtime",
        "--socket-timeout","25","--retries","3","--abort-on-unavailable-fragments",
        "--print","before_dl:TD_TITLE %(title)s","--progress","--progress-template",
        "download:TD_PROGRESS %(progress.downloaded_bytes)s %(progress.total_bytes)s %(progress.total_bytes_estimate)s",
        "--concurrent-fragments",&j.task.threads.to_string(),"-f",format,
        "-o","%(title).75s [%(id).20s].%(ext)s"]);
    if j.task.quality == "audio" {
        cmd.args(["-x", "--audio-format", "m4a"]);
    }
    cmd.arg("--")
        .arg(url.as_str())
        .current_dir(&dir)
        .stdin(if imported {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    j.message(if imported {
        "正在使用导入的 Cookie 解析 YouTube"
    } else {
        "正在解析媒体信息"
    });
    let mut child = cmd.spawn().context("无法启动媒体工具")?;
    #[cfg(windows)]
    let _group = ProcessGroup::attach(&child)?;
    #[cfg(windows)]
    if let Some(jar) = jar {
        use tokio::io::AsyncWriteExt;
        // Send to the library once, over a private inherited pipe. Dropping the
        // writer delivers EOF. Never expose these bytes in arguments or files.
        let mut stdin = child.stdin.take().context("无法初始化媒体进程输入")?;
        tokio::time::timeout(
            std::time::Duration::from_secs(30),
            stdin.write_all(jar.as_bytes()),
        )
        .await
        .context("等待媒体工具读取 Cookie 超时")?
        .context("媒体工具未能读取 Cookie")?;
    }
    let mut out = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut err = BufReader::new(child.stderr.take().unwrap()).lines();
    let (mut stdout, mut stderr) = (true, true);
    let mut reason = if imported {
        "YouTube 解析失败，请检查链接、网络和导入的 Cookie 是否有效"
    } else {
        "解析失败，请尝试在嗅探窗口中登录并播放视频"
    };
    while stdout || stderr {
        tokio::select! {
            _=j.cancel.cancelled()=>{
                #[cfg(target_os="android")]
                if let Some(pid)=child.id(){unsafe{libc::kill(-(pid as i32),libc::SIGKILL);}}
                #[cfg(windows)]
                drop(_group);
                let _=child.kill().await;
                bail!("暂停")
            }
            line=out.next_line(),if stdout=>match line?{Some(s)=>progress(j,&s),None=>stdout=false},
            line=err.next_line(),if stderr=>match line?{
                Some(s)=>{
                    progress(j,&s);
                    let s=s.to_lowercase();
                    if s.contains("sign in")||s.contains("cookie")||s.contains("login"){reason=if imported {"YouTube 要求重新验证，请登录网站后重新导出并导入 Cookie"}else{"平台需要登录，请在嗅探窗口中登录后重试"}}
                    else if s.contains("unsupported url"){reason="该网址无专用解析器，请改用网页嗅探"}
                    else if s.contains("requested format"){reason="没有匹配的清晰度，请选最佳画质"}
                    else if s.contains("drm"){reason="不支持受 DRM 保护的媒体"}
                    else if s.contains("timed out")||s.contains("connection"){reason="媒体站点连接失败，请检查网络"}
                }
                None=>stderr=false
            }
        }
    }
    ensure!(child.wait().await?.success(), "{reason}");
    let mut entries = fs::read_dir(&dir).await?;
    let mut files = Vec::new();
    let mut bytes = 0;
    while let Some(entry) = entries.next_entry().await? {
        if entry.file_type().await?.is_file() {
            let name = entry.file_name().to_string_lossy().into_owned();
            ensure!(
                !name.ends_with(".part") && !name.ends_with(".ytdl"),
                "媒体文件不完整"
            );
            bytes += entry.metadata().await?.len();
            files.push((entry.path(), name))
        }
    }
    ensure!(bytes > 0, "未找到下载的媒体文件");
    j.update(|t| {
        t.done = bytes;
        t.total = Some(bytes)
    });
    if files.len() == 1 {
        j.publish(&files[0].0, &files[0].1)
    } else {
        j.publish(&dir, &j.task.source.name)
    }
}
