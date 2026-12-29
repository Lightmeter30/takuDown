use super::{cli::Cli, finish, input::video_id, mux, Site};
use crate::{engine::Job, source::filename};
use anyhow::{bail, ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Deserialize;
use serde_json::Value;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use tokio::{fs, io::AsyncWriteExt, time::sleep};
use uuid::Uuid;

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Chunk {
    error: String,
    wait: String,
    video: String,
    audio: String,
    title: String,
    has_audio: bool,
    playing: bool,
    done: bool,
    through: f64,
    duration: f64,
}

fn error(code: &str) -> Result<()> {
    match code {
        "" => Ok(()),
        "drm" => bail!("不支持受 DRM 保护的视频"),
        "live" => bail!("Chrome 下载暂不支持正在直播的内容"),
        "login" => bail!("请在 Chrome 中登录并确认你可以播放这条视频"),
        "tab" | "changed" => bail!("Chrome 播放页已切换或关闭，请重试并保留下载标签页"),
        "backlog" => bail!("Chrome 暂存的媒体超过 64 MiB，请降低播放画质或关闭其他任务后重试"),
        _ => bail!("Chrome 未能播放这条视频，请在 YouTube 中确认可用性"),
    }
}
async fn write_track(file: &mut fs::File, data: &str, first: bool) -> Result<u64> {
    if data.is_empty() {
        return Ok(0);
    }
    let bytes = STANDARD
        .decode(data)
        .ok()
        .context("Chrome 返回的分片不完整")?;
    if first {
        ensure!(
            bytes.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) || bytes.get(4..8) == Some(b"ftyp"),
            "没有收到完整的媒体开头，请从视频起点重新下载"
        );
    }
    file.write_all(&bytes).await?;
    Ok(bytes.len() as u64)
}

// We only ever navigate the fresh, nonce-tagged tab opened by this request.
// No existing tab or unrelated origin is selected as a navigation target.
async fn disposable(cli: &Cli, from: u64, key: &str) -> Result<u64> {
    let marker = format!("https://www.youtube.com/robots.txt#{key}");
    let script=format!("()=>{{if(location.origin!=='https://www.youtube.com')return false;window.open('{marker}','_blank','noopener,noreferrer');return true;}}");
    ensure!(
        cli.evaluate::<bool>(from, &script).await?,
        "YouTube 标签页已切换"
    );
    for _ in 0..10 {
        sleep(Duration::from_millis(300)).await;
        if let Some(page) = cli.pages().await?.iter().find(|t| t.url == marker) {
            return Ok(page.id);
        }
    }
    bail!("未找到下载标签页。请允许 YouTube 在 Chrome 中打开新标签页")
}

async fn read(j: &Job, cli: &Cli, tab: u64, key: &str, id: &str) -> Result<(String, f64, bool)> {
    let mut video = fs::File::create(j.dir().join("video.bin")).await?;
    let mut audio = fs::File::create(j.dir().join("audio.bin")).await?;
    let mut video_bytes = 0;
    let mut audio_bytes = 0;
    let mut latest = Instant::now();
    let query = format!("()=>window['{key}']?.('read')||{{wait:'init'}}");
    loop {
        let data: Chunk = cli.evaluate(tab, &query).await?;
        error(&data.error)?;
        if !data.wait.is_empty() {
            let ad = data.wait == "ad";
            ensure!(
                latest.elapsed().as_secs() < if ad { 180 } else { 55 },
                "没有收到可用媒体。请确认 Chrome 中视频可以播放，并保持下载页打开"
            );
            j.message(if ad {
                "等待 YouTube 正片开始"
            } else {
                "正在等待 Chrome 播放与缓冲"
            });
            sleep(Duration::from_millis(850)).await;
            continue;
        }
        ensure!(
            data.duration.is_finite() && data.duration > 0.,
            "未取得有效的视频时长"
        );
        let v = write_track(&mut video, &data.video, video_bytes == 0).await?;
        let a = write_track(&mut audio, &data.audio, audio_bytes == 0).await?;
        if v + a > 0 {
            latest = Instant::now();
        }
        video_bytes += v;
        audio_bytes += a;
        ensure!(
            latest.elapsed().as_secs() < 95,
            "Chrome 播放长时间未返回分片，请检查网络或重新播放"
        );
        let title = filename(if data.title.trim().is_empty() {
            id
        } else {
            &data.title
        });
        j.update(|t| {
            t.source.name = title.clone();
            t.done = video_bytes + audio_bytes;
            let progress = (100. * data.through / data.duration).clamp(0., 99.9);
            t.buffered_percent = Some(t.buffered_percent.unwrap_or_default().max(progress));
            t.message = if !data.playing {
                "请在下载标签页点击播放".into()
            } else {
                format!(
                    "Chrome 已缓冲 {:.0} / {:.0} 秒",
                    t.buffered_percent.unwrap_or_default() * data.duration / 100.,
                    data.duration
                )
            };
        });
        if data.done {
            ensure!(
                video_bytes > 0 && (!data.has_audio || audio_bytes > 0),
                "浏览器未提供完整的音视频分片"
            );
            video.flush().await?;
            audio.flush().await?;
            return Ok((title, data.duration, audio_bytes > 0));
        }
        if v < 1_800_000 && a < 360_000 {
            sleep(Duration::from_millis(550)).await;
        }
    }
}

pub async fn download(j: &Job) -> Result<PathBuf> {
    let id = video_id(&j.task.source.url).context("需要具体的 YouTube 视频链接")?;
    super::tool(j, "ffmpeg.exe")?;
    super::tool(j, "ffprobe.exe")?;
    j.message("正在连接 YouTube");
    let (cli, from) = tokio::select! {
        _=j.cancel.cancelled()=>bail!("已暂停"),
        value=async{
            let cli=Cli::connect(&j.engine.config.tools).await?;
            let from=cli.authorized_page(Site::Youtube,None,j.engine.chrome.get()).await?;
            Ok::<_,anyhow::Error>((cli,from))
        }=>value?
    };
    let key = format!("td{}", Uuid::new_v4().simple());
    let url = format!("https://www.youtube.com/watch?v={id}");
    let script = include_str!("../../windows/chrome/youtube.js")
        .replace("__VIDEO_ID__", &id)
        .replace("__JOB_KEY__", &key);
    j.message("正在打开临时 YouTube 播放标签页");
    let tab = disposable(&cli, from, &key).await?;
    let response = tokio::select! {
        _=j.cancel.cancelled()=>Err(anyhow::anyhow!("已暂停")),
        result=async{
            cli.navigate(tab,&url,&script).await?;
            read(j,&cli,tab,&key,&id).await
        }=>result
    };
    let close=format!("()=>{{if(location.href==='https://www.youtube.com/robots.txt#{key}'){{setTimeout(()=>window.close(),35);return true;}}return window['{key}']?.('close')||false;}}");
    let _ = cli.evaluate::<Value>(tab, &close).await;
    let (title, duration, has_audio) = response?;
    let video = j.dir().join("video.bin");
    let audio = j.dir().join("audio.bin");
    let result = tokio::select! {
        _=j.cancel.cancelled()=>bail!("已暂停"),
        file=mux(j,&video,has_audio.then_some(audio.as_path()),Some(duration))=>file?
    };
    let size = fs::metadata(&result).await?.len();
    let ext = if j.task.quality == "audio" {
        "m4a"
    } else {
        "mkv"
    };
    finish(j, &result, &format!("{title} [{id}].{ext}"), size)
}
