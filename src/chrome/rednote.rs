mod imported;
use super::{cli::Cli, finish, input, mux, verify_media, Site};
use crate::{
    engine::Job,
    source::{filename, web_url},
};
use anyhow::{bail, ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use futures_util::StreamExt;
use reqwest::{header::REFERER, redirect::Policy, Client};
use serde::Deserialize;
use serde_json::json;
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::{fs, io::AsyncWriteExt};
use url::Url;

#[derive(Default, Deserialize)]
#[serde(default)]
struct Note {
    error: String,
    title: String,
    video: bool,
    items: Vec<Vec<String>>,
}
fn check(note: &Note) -> Result<()> {
    match note.error.as_str() {
        "" => {}
        "tab" => bail!("小红书标签页已切换，请打开小红书再重试"),
        "expired" => bail!("笔记不可访问或分享链接已过期。请在 Chrome 里打开笔记并复制完整链接"),
        "login" => bail!("请在 Chrome 中重新登录小红书"),
        "video" => bail!("未取得符合清晰度要求的公开视频流。请改选最佳画质或尝试网页嗅探"),
        "network" => bail!("Chrome 无法读取笔记，请检查网络或在浏览器中打开笔记后重试"),
        _ => bail!("页面未提供可保存的笔记资源。请用小红书的完整分享链接重试"),
    }
    ensure!(
        !note.items.is_empty()
            && note.items.len() <= 100
            && (!note.video || note.items.len() == 1)
            && note
                .items
                .iter()
                .all(|items| !items.is_empty() && items.len() <= 5),
        "小红书返回的资源列表不完整"
    );
    Ok(())
}
fn cdn(value: &str) -> Result<Url> {
    ensure!(value.len() <= 16384, "资源地址过长");
    let url = web_url(value)?;
    ensure!(
        url.scheme() == "https"
            && url.port().is_none()
            && url.host_str().is_some_and(|s| s.ends_with(".xhscdn.com")),
        "资源地址不属于小红书媒体站点"
    );
    Ok(url)
}

fn extension(bytes: &[u8], video: bool) -> Option<&'static str> {
    let ftyp = bytes.get(4..8) == Some(b"ftyp");
    if video {
        if bytes.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
            return Some("webm");
        }
        return ftyp.then_some("mp4");
    }
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("jpg")
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.starts_with(b"GIF89a") || bytes.starts_with(b"GIF87a") {
        Some("gif")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("webp")
    } else if ftyp && matches!(bytes.get(8..12), Some(b"avif" | b"avis")) {
        Some("avif")
    } else if ftyp && matches!(bytes.get(8..12), Some(b"heic" | b"heix" | b"mif1")) {
        Some("heic")
    } else {
        None
    }
}

// Each asset is fetched without account credentials. Do not follow a
// redirect even when its original address passed our CDN check.
async fn fetch(
    j: &Job,
    client: &Client,
    link: &str,
    path: &Path,
    video: bool,
    done: u64,
) -> Result<(u64, &'static str)> {
    let response = client
        .get(cdn(link)?)
        .header(REFERER, "https://www.xiaohongshu.com/")
        .send()
        .await?;
    save_asset(response, path, video, |written, expected| {
        j.update(|t| {
            t.done = done + written;
            t.total = if video { expected } else { None };
        })
    })
    .await
}

async fn save_asset(
    response: reqwest::Response,
    path: &Path,
    video: bool,
    progress: impl Fn(u64, Option<u64>),
) -> Result<(u64, &'static str)> {
    ensure!(
        response.status() == reqwest::StatusCode::OK,
        "小红书媒体地址已失效"
    );
    let expected = response.content_length();
    let mut body = response.bytes_stream();
    let mut output = fs::File::create(path).await?;
    let mut head = Vec::with_capacity(24);
    let mut written = 0;
    while let Some(chunk) = body.next().await {
        let chunk = chunk?;
        if head.len() < 24 {
            head.extend_from_slice(&chunk[..(24 - head.len()).min(chunk.len())]);
            if head.len() >= 12 {
                ensure!(extension(&head, video).is_some(), "无效的媒体格式");
            }
        }
        written += chunk.len() as u64;
        output.write_all(&chunk).await?;
        progress(written, expected);
    }
    ensure!(
        written > 12 && expected.is_none_or(|n| n == written),
        "文件大小与服务器返回的长度不一致"
    );
    output.flush().await?;
    let ext = extension(&head, video).context("未识别媒体文件")?;
    Ok((written, ext))
}
async fn from_browser(j: &Job, id: &str, path: &str) -> Result<Note> {
    let cli = Cli::connect(&j.engine.config.tools).await?;
    let page = cli
        .authorized_page(Site::Xiaohongshu, Some(id), j.engine.chrome.get())
        .await?;
    j.message("正在通过 Chrome 读取小红书笔记");
    let request = STANDARD.encode(serde_json::to_vec(
        &json!({"id":id,"path":path,"quality":j.task.quality}),
    )?);
    let script =
        include_str!("../../windows/chrome/xiaohongshu.js").replace("__REQUEST__", &request);
    cli.evaluate(page, &script).await
}
pub async fn download(j: &Job) -> Result<PathBuf> {
    let (id, path) = input::resolve(&j.task.source.url).await?;
    let note = if j.task.imported {
        j.message("正在使用导入的 Cookie 读取小红书笔记");
        imported::fetch(j, &id, &path).await?
    } else {
        from_browser(j, &id, &path).await?
    };
    check(&note)?;
    ensure!(
        note.video || j.task.quality != "audio",
        "这篇笔记只有图片，请使用最佳画质重新添加"
    );
    let title = filename(if note.title.is_empty() {
        &id
    } else {
        &note.title
    });
    j.update(|t| t.source.name = title.clone());
    let client = Client::builder()
        .redirect(Policy::none())
        .referer(false)
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(38))
        .build()?;
    let dir = j.dir().join("album");
    if dir.try_exists()? {
        fs::remove_dir_all(&dir).await?;
    }
    fs::create_dir_all(&dir).await?;
    let mut total = 0;
    let count = note.items.len();
    for (i, variants) in note.items.iter().enumerate() {
        j.message(if note.video {
            "正在下载小红书视频".into()
        } else {
            format!("正在下载小红书图片 {} / {count}", i + 1)
        });
        let tmp = j.dir().join("asset.part");
        let mut result = None;
        for link in variants {
            if let Ok(asset) = fetch(j, &client, link, &tmp, note.video, total).await {
                result = Some(asset);
                break;
            }
        }
        let (size, ext) = result.with_context(|| {
            format!("第 {} 项无法下载。请检查剩余空间和分享链接是否有效", i + 1)
        })?;
        total += size;
        if note.video {
            if j.task.quality == "audio" {
                let file = mux(j, &tmp, None, None).await?;
                let bytes = fs::metadata(&file).await?.len();
                return finish(j, &file, &format!("{title}.m4a"), bytes);
            }
            verify_media(j, &tmp, None, false, true).await?;
        }
        if count == 1 {
            return finish(j, &tmp, &format!("{title}.{ext}"), size);
        }
        fs::rename(&tmp, dir.join(format!("{:03}.{ext}", i + 1))).await?;
    }
    finish(j, &dir, &title, total)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    #[ignore = "needs a local silent MP4 fixture in TD_VIDEO"]
    async fn video_body_is_saved_verbatim() {
        use axum::http::Response;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("asset.part");
        let source = fs::read(std::env::var_os("TD_VIDEO").expect("TD_VIDEO"))
            .await
            .unwrap();
        let resp = Response::builder()
            .status(200)
            .header("content-type", "video/mp4")
            .body(reqwest::Body::from(source.clone()))
            .unwrap();
        let (n, ext) = save_asset(resp.into(), &path, true, |_, _| {})
            .await
            .unwrap();
        assert_eq!(ext, "mp4");
        assert_eq!(n as usize, source.len());
        assert_eq!(fs::read(&path).await.unwrap(), source);
        for (status, body) in [
            (200, "<html>login required</html>"),
            (302, "redirected"),
            (206, "partial"),
        ] {
            let response = Response::builder()
                .status(status)
                .body(reqwest::Body::from(body))
                .unwrap();
            assert!(save_asset(response.into(), &path, true, |_, _| {})
                .await
                .is_err());
        }
    }
    #[test]
    fn no_arbitrary_urls_or_error_pages() {
        assert!(cdn("https://sns-webpic-qc.xhscdn.com/one").is_ok());
        for url in [
            "http://sns.xhscdn.com/test",
            "https://example.org/?cdn=.xhscdn.com",
            "https://fake-xhscdn.com/file",
            "https://a.xhscdn.com.evil.com/",
            "https://x@a.xhscdn.com/",
        ] {
            assert!(cdn(url).is_err())
        }
        assert_eq!(extension(b"<html>login required</html>", false), None);
        assert_eq!(extension(b"RIFF1234WEBP", false), Some("webp"));
        assert_eq!(extension(b"1234ftypisom", true), Some("mp4"));
        assert_eq!(extension(b"1234ftypisom", false), None);
    }
}
