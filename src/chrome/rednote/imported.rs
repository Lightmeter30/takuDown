//! Read the selected note directly when a user supplied an export. This code
//! has no connection to a browser and never evaluates page scripts.
use super::{cdn, Note};
use crate::{engine::Job, source::web_url};
use anyhow::{bail, ensure, Context, Result};
use futures_util::StreamExt;
use reqwest::{
    header::{HeaderValue, COOKIE},
    redirect::Policy,
    Client,
};
use serde_json::Value;
use std::{cmp::Reverse, time::Duration};
use url::Url;

const LIMIT: usize = 8 * 1024 * 1024;

fn target(id: &str, path: &str) -> Result<Url> {
    let url = web_url(&format!("https://www.xiaohongshu.com{path}"))?;
    ensure!(
        url.host_str() == Some("www.xiaohongshu.com")
            && url.port().is_none()
            && url.path() == format!("/explore/{id}")
            && url.fragment().is_none(),
        "无效的小红书笔记地址"
    );
    Ok(url)
}

pub(super) async fn fetch(j: &Job, id: &str, path: &str) -> Result<Note> {
    let url = target(id, path)?;
    let mut cookie = HeaderValue::from_str(&j.engine.imported.note_header(url.path())?)
        .ok()
        .context("小红书 Cookie 格式不正确，请重新导入")?;
    cookie.set_sensitive(true);
    // This client makes exactly one authenticated HTTPS request. A redirect to
    // login, any share service or CDN must never inherit the note's Cookie.
    let client=Client::builder()
        .redirect(Policy::none())
        .referer(false)
        .timeout(Duration::from_secs(30))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
        .build()?;
    let response = client.get(url).header(COOKIE, cookie).send().await?;
    let status = response.status();
    if status.is_redirection() || matches!(status.as_u16(), 401 | 403) {
        bail!("笔记访问受限或 Cookie 已失效，请检查分享链接或重新导入 Cookie")
    }
    ensure!(
        status == reqwest::StatusCode::OK,
        "小红书返回 HTTP {}，请检查完整分享链接后重试",
        status.as_u16()
    );
    let mut body = response.bytes_stream();
    let mut html = Vec::new();
    while let Some(chunk) = body.next().await {
        let chunk = chunk?;
        ensure!(html.len() + chunk.len() <= LIMIT, "小红书笔记页面过大");
        html.extend_from_slice(&chunk);
    }
    let text = std::str::from_utf8(&html)
        .ok()
        .context("小红书页面编码无效")?;
    extract(text, id, &j.task.quality)
}

// Only the noteDetailMap object is relevant. The surrounding initial state
// may include JavaScript expressions. Treat bare undefined as null, while
// leaving strings (including escaped quotes or braces in titles) untouched.
fn map(text: &str) -> Option<Value> {
    let (_, state) = text.split_once("window.__INITIAL_STATE__")?;
    let (_, body) = state.split_once("\"noteDetailMap\"")?;
    let raw = body.trim_start().strip_prefix(':')?.trim_start();
    if !raw.starts_with('{') {
        return None;
    }
    let mut out = Vec::new();
    let (mut escaped, mut quoted, mut depth, mut i) = (false, false, 0usize, 0usize);
    let bytes = raw.as_bytes();
    while i < bytes.len() {
        let c = bytes[i];
        if quoted {
            if escaped {
                escaped = false;
            } else if c == b'\\' {
                escaped = true;
            } else if c == b'"' {
                quoted = false;
            }
        } else {
            match c {
                b'"' => quoted = true,
                b'{' => depth += 1,
                b'}' => depth = depth.checked_sub(1)?,
                b'u' if bytes[i..].starts_with(b"undefined") => {
                    out.extend_from_slice(b"null");
                    i += 9;
                    continue;
                }
                _ => {}
            }
        }
        out.push(c);
        if depth == 0 {
            return serde_json::from_slice(&out).ok();
        }
        i += 1;
    }
    None
}

fn candidates<'a>(links: impl Iterator<Item = &'a Value>) -> Vec<String> {
    let mut out = Vec::new();
    for raw in links.filter_map(Value::as_str) {
        let Ok(mut url) = web_url(raw) else { continue };
        if url.set_scheme("https").is_err() || cdn(url.as_str()).is_err() {
            continue;
        }
        url.set_fragment(None);
        let url = String::from(url);
        if !out.contains(&url) {
            out.push(url);
        }
        if out.len() == 5 {
            break;
        }
    }
    out
}
fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}
fn size(v: &Value) -> u64 {
    v.as_u64().unwrap_or_default()
}
fn extract(text: &str, id: &str, quality: &str) -> Result<Note> {
    let data = map(text).context("无法读取笔记，请确认分享链接完整，必要时重新导入 Cookie")?;
    let note = data
        .as_object()
        .and_then(|m| m.values().map(|v| &v["note"]).find(|n| n["noteId"] == id))
        .context("未能访问指定笔记，请检查分享链接和 Cookie 是否有效")?;
    let title = note["title"]
        .as_str()
        .unwrap_or_default()
        .trim()
        .chars()
        .take(140)
        .collect();
    let streams = &note["video"]["media"]["stream"];
    let video = note["type"] == "video" || !streams.is_null();
    let items = if video {
        let max = match quality {
            "720" => 720,
            "1080" => 1080,
            _ => u64::MAX,
        };
        let mut available: Vec<_> = streams
            .as_object()
            .into_iter()
            .flat_map(|m| m.values())
            .flat_map(list)
            .filter(|v| matches!(&v["drm"], Value::Null | Value::Bool(false)) || v["drm"] == 0)
            .filter(|v| size(&v["height"]).min(size(&v["width"])) <= max)
            .collect();
        available.sort_by_key(|v| {
            Reverse((
                size(&v["height"]).saturating_mul(size(&v["width"])),
                size(&v["avgBitrate"]),
            ))
        });
        let links = candidates(
            available
                .into_iter()
                .flat_map(|v| std::iter::once(&v["masterUrl"]).chain(list(&v["backupUrls"]))),
        );
        ensure!(
            !links.is_empty(),
            "笔记没有符合要求的可用视频流，请检查权限或改选最佳画质"
        );
        vec![links]
    } else {
        list(&note["imageList"])
            .take(101)
            .map(|v| {
                candidates(
                    std::iter::once(&v["urlDefault"])
                        .chain(list(&v["infoList"]).map(|i| &i["url"]))
                        .chain([&v["url"], &v["urlPre"]]),
                )
            })
            .collect()
    };
    Ok(Note {
        title,
        video,
        items,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const ID: &str = "0123456789abcdef01234567";
    #[test]
    fn only_requested_note_and_trusted_assets() {
        let html = r#"<script>window.__INITIAL_STATE__={"unused":new Map(),"noteDetailMap": {"a":{"note":{"noteId":"other"}},"b":{"note":{"title":"字 } \" :undefined","unused":undefined,"noteId":"0123456789abcdef01234567","imageList":[{"urlDefault":"http://picture.xhscdn.com/one#x","url":"https://other.example/p"},{"url":"https://cdn.xhscdn.com/two"}]}}},"other":new Set()}</script>"#;
        let note = extract(html, ID, "best").unwrap();
        super::super::check(&note).unwrap();
        assert_eq!(note.title, "字 } \" :undefined");
        assert_eq!(
            note.items,
            vec![
                vec!["https://picture.xhscdn.com/one"],
                vec!["https://cdn.xhscdn.com/two"]
            ]
        );
        assert!(extract(html, "incorrect", "best").is_err());
        assert!(extract("<html>login</html>", ID, "best").is_err());
        assert!(target(ID, "@evil.test/explore/0123456789abcdef01234567").is_err());
        assert!(target(ID, "/explore/0123456789abcdef01234567?xsec_source=test").is_ok());
    }
    #[test]
    fn video_quality_and_no_cover_fallback() {
        let html = r#"window.__INITIAL_STATE__={"noteDetailMap":{"post":{"note":{"noteId":"0123456789abcdef01234567","type":"video","video":{"media":{"stream":{"h264":[{"masterUrl":"https://v.xhscdn.com/large","width":1080,"height":1920},{"masterUrl":"https://v.xhscdn.com/restricted","width":720,"height":1280,"drm":true},{"masterUrl":"http://v.xhscdn.com/small","width":720,"height":1280}]}}}}}}}"#;
        assert_eq!(
            extract(html, ID, "720").unwrap().items[0],
            ["https://v.xhscdn.com/small"]
        );
        assert_eq!(
            extract(html, ID, "best").unwrap().items[0][0],
            "https://v.xhscdn.com/large"
        );
        assert!(extract(&html.replace(".xhscdn.com", ".example"), ID, "best").is_err());
    }
}
