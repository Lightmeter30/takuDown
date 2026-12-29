//! Windows-only, per-site opt-in for downloads using an existing Chrome session.
//! Persist permissions, never a browser session or its authentication material.
mod cli;
pub(crate) mod input;
pub(crate) mod rednote;
mod youtube;

use crate::{engine::Job, source::Source};
use anyhow::{bail, ensure, Context, Result};
use cli::Cli;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};
use tokio::{process::Command, time::timeout};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Site {
    Youtube,
    Xiaohongshu,
}
impl Site {
    pub fn from_source(source: &Source) -> Option<Self> {
        match source.site.as_str() {
            "YouTube" => Some(Self::Youtube),
            "小红书" => Some(Self::Xiaohongshu),
            _ => None,
        }
    }
    pub fn key(key: &str) -> Result<Self> {
        match key {
            "youtube" => Ok(Self::Youtube),
            "xiaohongshu" => Ok(Self::Xiaohongshu),
            _ => bail!("该网站不支持此登录方式"),
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Youtube => "YouTube",
            Self::Xiaohongshu => "小红书",
        }
    }
    fn origin(self) -> &'static str {
        match self {
            Self::Youtube => "https://www.youtube.com",
            Self::Xiaohongshu => "https://www.xiaohongshu.com",
        }
    }
}
#[derive(Default, Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Access {
    youtube: bool,
    xiaohongshu: bool,
}
impl Access {
    pub fn enabled(self, site: Site) -> bool {
        match site {
            Site::Youtube => self.youtube,
            Site::Xiaohongshu => self.xiaohongshu,
        }
    }
}

pub(crate) struct Connections {
    file: PathBuf,
    access: Mutex<Access>,
    player: tokio::sync::Mutex<()>,
}
impl Connections {
    pub fn new(root: &Path) -> Self {
        let file = root.join("chrome-sites.json");
        let state = fs::read(&file)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            file,
            access: Mutex::new(state),
            player: tokio::sync::Mutex::new(()),
        }
    }
    pub fn get(&self) -> Access {
        *self.access.lock().unwrap()
    }
    pub fn set(&self, site: Site, on: bool) -> Result<Access> {
        let mut current = self.access.lock().unwrap();
        let mut new = *current;
        match site {
            Site::Youtube => new.youtube = on,
            Site::Xiaohongshu => new.xiaohongshu = on,
        }
        let tmp = self.file.with_extension("tmp");
        fs::write(&tmp, serde_json::to_vec(&new)?)?;
        fs::rename(tmp, &self.file).context("无法保存 Chrome 连接设置")?;
        *current = new;
        Ok(new)
    }
    pub fn route(&self, source: &Source, mode: &str, in_app: bool) -> Result<bool> {
        if source.kind != crate::source::Kind::Media || in_app || !matches!(mode, "auto" | "") {
            return Ok(false);
        }
        let Some(site) = Site::from_source(source) else {
            return Ok(false);
        };
        if !self.get().enabled(site) {
            return Ok(false);
        }
        input::check(site, &source.url)?;
        Ok(true)
    }
}
pub(crate) async fn verify(site: Site, tools: &Path, access: Access) -> Result<()> {
    Cli::connect(tools)
        .await?
        .authorized_page(site, None, access)
        .await?;
    Ok(())
}
pub(crate) async fn download(j: &Job) -> Result<PathBuf> {
    let site = Site::from_source(&j.task.source).context("不支持的 Chrome 站点")?;
    input::check(site, &j.task.source.url)?;
    let connections = &j.engine.chrome;
    ensure!(
        connections.get().enabled(site),
        "请在设置中重新连接 Chrome 中的 {}",
        site.name()
    );
    j.update(|task| {
        task.message = "正在连接已登录的 Chrome".into();
        task.done = 0;
        task.total = None;
        task.buffered_percent = None;
    });
    match site {
        Site::Youtube => {
            j.message("等待 Chrome 播放窗口");
            let _slot = tokio::select! {
                _=j.cancel.cancelled()=>bail!("已暂停"),
                slot=connections.player.lock()=>slot
            };
            youtube::download(j).await
        }
        Site::Xiaohongshu => tokio::select! {
            _=j.cancel.cancelled()=>bail!("已暂停"),
            result=rednote::download(j)=>result
        },
    }
}

fn tool(j: &Job, name: &str) -> Result<Command> {
    let exe = j.engine.config.tools.join(name);
    ensure!(exe.is_file(), "此任务需要带 FFmpeg 的 Windows 完整版");
    let mut cmd = Command::new(exe);
    cmd.creation_flags(0x08000000)
        .kill_on_drop(true)
        .stdin(std::process::Stdio::null())
        .current_dir(j.dir())
        .stderr(std::process::Stdio::null());
    Ok(cmd)
}

async fn verify_media(
    j: &Job,
    path: &Path,
    duration: Option<f64>,
    audio: bool,
    video: bool,
) -> Result<u64> {
    let mut cmd = tool(j, "ffprobe.exe")?;
    // Validate the final stream inventory and timeline, not just process exit.
    let resp = timeout(
        Duration::from_secs(60),
        cmd.args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
            "-format_whitelist",
            "matroska,webm,mov,mp4,m4a,3gp,3g2,mj2",
            "-show_entries",
            "stream=codec_type,width,height:format=duration",
            "-of",
            "json",
        ])
        .arg(path)
        .output(),
    )
    .await
    .context("媒体校验超时")??;
    ensure!(resp.status.success(), "下载的媒体无法解码");
    let data: Value = serde_json::from_slice(&resp.stdout).context("无法校验音视频轨道")?;
    let streams = data["streams"].as_array().context("下载文件没有媒体轨道")?;
    let present = |name: &str| streams.iter().any(|stream| stream["codec_type"] == name);
    ensure!(!video || present("video"), "下载内容缺少视频轨道");
    ensure!(!audio || present("audio"), "下载内容缺少音频轨道");
    if let Some(expected) = duration {
        let actual = data["format"]["duration"]
            .as_str()
            .and_then(|n| n.parse::<f64>().ok())
            .unwrap_or(0.);
        ensure!(
            actual > 0. && (actual - expected).abs() <= 0.65,
            "媒体时长与播放器不符，请保持播放不中断后重试"
        );
    }
    let short_edge = streams
        .iter()
        .find(|s| s["codec_type"] == "video")
        .and_then(|s| Some(s["width"].as_u64()?.min(s["height"].as_u64()?)))
        .unwrap_or(0);
    ensure!(!video || short_edge > 0, "媒体轨道缺少画面尺寸");
    Ok(short_edge)
}
async fn mux(
    j: &Job,
    video: &Path,
    audio: Option<&Path>,
    duration: Option<f64>,
) -> Result<PathBuf> {
    let audio_only = j.task.quality == "audio";
    let max_edge = match j.task.quality.as_str() {
        "720" => 720,
        "1080" => 1080,
        _ => 0,
    };
    let scale = max_edge > 0 && verify_media(j, video, None, false, true).await? > max_edge;
    let file = j.dir().join(if audio_only {
        "result.m4a"
    } else {
        "result.mkv"
    });
    let mut cmd = tool(j, "ffmpeg.exe")?;
    cmd.args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y"]);
    let mut input = |path: &Path| {
        cmd.args([
            "-protocol_whitelist",
            "file",
            "-format_whitelist",
            "matroska,webm,mov,mp4,m4a,3gp,3g2,mj2",
            "-i",
        ])
        .arg(path);
    };
    if !audio_only || audio.is_none() {
        input(video);
    }
    if let Some(a) = audio {
        input(a);
    }
    if audio_only {
        cmd.args(["-map", "0:a:0", "-vn", "-c:a", "aac", "-b:a", "192k"]);
    } else {
        cmd.args(["-map", "0:v:0"]);
        if audio.is_some() {
            cmd.args(["-map", "1:a:0"]);
        } else {
            cmd.args(["-map", "0:a?"]);
        }
        if scale {
            let filter=format!("scale=w='if(gte(iw,ih),-2,{max_edge})':h='if(gte(iw,ih),{max_edge},-2)':flags=lanczos,format=yuv420p");
            let bitrate = if max_edge == 720 { "4500k" } else { "8000k" };
            cmd.args([
                "-vf",
                &filter,
                "-c:v",
                "libopenh264",
                "-b:v",
                bitrate,
                "-c:a",
                "copy",
            ]);
        } else {
            cmd.args(["-c", "copy"]);
        }
    }
    j.message(if audio_only {
        "正在提取音频"
    } else if scale {
        "正在按所选画质上限转换视频"
    } else {
        "正在合并 Chrome 返回的音视频"
    });
    let ok = cmd
        .args(["-map_metadata", "-1"])
        .arg(&file)
        .stdout(std::process::Stdio::null())
        .status()
        .await?;
    ensure!(
        ok.success(),
        "音视频处理失败，请检查媒体是否完整，或改用「媒体解析」"
    );
    let edge = verify_media(
        j,
        &file,
        duration,
        audio_only || audio.is_some(),
        !audio_only,
    )
    .await?;
    ensure!(
        max_edge == 0 || edge <= max_edge,
        "输出视频超出所选画质上限"
    );
    Ok(file)
}

fn finish(j: &Job, path: &Path, name: &str, bytes: u64) -> Result<PathBuf> {
    ensure!(!j.cancel.is_cancelled(), "已暂停");
    j.update(|task| {
        task.done = bytes;
        task.total = Some(bytes);
    });
    j.publish(path, name)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn consent_is_per_site_and_persistent() {
        let dir = tempfile::tempdir().unwrap();
        let c = Connections::new(dir.path());
        let item = crate::source::parse("https://youtu.be/abcdefghijk", "auto").unwrap();
        assert!(!c.route(&item, "auto", false).unwrap());
        c.set(Site::Youtube, true).unwrap();
        let restored = Connections::new(dir.path());
        assert!(restored.route(&item, "auto", false).unwrap());
        assert!(!restored.route(&item, "media", false).unwrap());
        assert!(!restored.route(&item, "auto", true).unwrap());
        assert!(!restored.get().enabled(Site::Xiaohongshu));
        restored.set(Site::Youtube, false).unwrap();
        assert!(!Connections::new(dir.path()).get().enabled(Site::Youtube));
    }
}
