use super::Site;
use crate::source::web_url;
use anyhow::{bail, ensure, Context, Result};
use reqwest::redirect::Policy;
use std::time::Duration;
use url::Url;

pub(super) fn video_id(input: &str) -> Option<String> {
    let url = web_url(input).ok()?;
    if url.port().is_some() {
        return None;
    }
    let path = url.path().trim_matches('/');
    let id = match url.host_str()? {
        "youtu.be" | "www.youtu.be" => path.to_owned(),
        "youtube.com"
        | "www.youtube.com"
        | "m.youtube.com"
        | "music.youtube.com"
        | "www.youtube-nocookie.com"
        | "youtube-nocookie.com" => {
            if path == "watch" {
                url.query_pairs().find(|(k, _)| k == "v")?.1.into_owned()
            } else {
                let (kind, id) = path.split_once('/')?;
                if !matches!(kind, "shorts" | "live" | "embed" | "v") {
                    return None;
                }
                id.to_owned()
            }
        }
        _ => return None,
    };
    (id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'))
    .then_some(id)
}
pub(super) fn post_id(input: &str) -> Option<String> {
    let u = web_url(input).ok()?;
    if !matches!(u.host_str()?, "www.xiaohongshu.com" | "xiaohongshu.com") || u.port().is_some() {
        return None;
    }
    let (kind, id) = u.path().trim_matches('/').rsplit_once('/')?;
    (matches!(kind, "explore" | "discovery/item" | "search_result")
        && id.len() == 24
        && id.bytes().all(|b| b.is_ascii_hexdigit()))
    .then(|| id.to_ascii_lowercase())
}

fn short(input: &str) -> Option<Url> {
    let mut u = web_url(input).ok()?;
    if !matches!(u.host_str()?, "xhslink.com" | "xhslink.cn") || u.port().is_some() {
        return None;
    }
    let path = u.path().trim_matches('/');
    if path.is_empty()
        || path.len() > 100
        || !path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'_' | b'-'))
    {
        return None;
    }
    u.set_scheme("https").ok()?;
    u.set_fragment(None);
    u.set_query(None);
    Some(u)
}

// Only canonical content identifiers are kept for Chrome jobs on disk.
// A resumed signed share may need a fresh share URL if its post is not open.
pub(crate) fn persisted(input: &str) -> String {
    if let Some(id) = video_id(input) {
        return format!("https://www.youtube.com/watch?v={id}");
    }
    if let Some(id) = post_id(input) {
        return format!("https://www.xiaohongshu.com/explore/{id}");
    }
    short(input).map(Into::into).unwrap_or_default()
}

pub(super) fn check(site: Site, input: &str) -> Result<()> {
    match site {
        Site::Youtube => ensure!(
            video_id(input).is_some(),
            "Chrome 下载需要具体的 YouTube 视频或 Shorts 链接"
        ),
        Site::Xiaohongshu => ensure!(
            post_id(input).is_some() || short(input).is_some(),
            "Chrome 下载需要小红书笔记链接或分享短链"
        ),
    }
    Ok(())
}
pub(super) async fn resolve(input: &str) -> Result<(String, String)> {
    let client = reqwest::Client::builder()
        .redirect(Policy::none())
        .timeout(Duration::from_secs(15))
        .build()?;
    let mut url = web_url(input)?;
    for _ in 0..4 {
        if let Some(id) = post_id(url.as_str()) {
            let mut u = Url::parse(&format!("https://www.xiaohongshu.com/explore/{id}"))?;
            if url.query().is_some() {
                let mut pairs = u.query_pairs_mut();
                for (key, val) in url
                    .query_pairs()
                    .filter(|(k, _)| matches!(k.as_ref(), "xsec_source" | "xsec_token"))
                {
                    ensure!(val.len() < 1024, "笔记分享参数过长");
                    pairs.append_pair(&key, &val);
                }
                pairs.finish();
            }
            let path = u[url::Position::BeforePath..]
                .trim_end_matches('?')
                .to_owned();
            return Ok((id, path));
        }
        // No Chrome state accompanies the short-link lookup. Never follow an
        // arbitrary Location header or request the destination outside Chrome.
        let link = short(url.as_str()).context("小红书分享链接已失效，请重新复制笔记链接")?;
        let resp = client.get(link.clone()).send().await?;
        ensure!(
            resp.status().is_redirection(),
            "小红书短链未返回笔记，请复制浏览器中的完整地址"
        );
        let next = resp
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|v| v.to_str().ok())
            .context("分享链接缺少跳转地址")?;
        url = link.join(next).context("无效的分享链接")?;
    }
    bail!("小红书分享链接跳转次数过多")
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn content_only() {
        for link in [
            "https://youtu.be/01234567_-a?si=hidden",
            "https://m.youtube.com/shorts/01234567_-a",
            "https://www.youtube.com/watch?list=x&v=01234567_-a",
        ] {
            assert_eq!(
                persisted(link),
                "https://www.youtube.com/watch?v=01234567_-a"
            );
        }
        for bad in [
            "https://youtu.be.evil/01234567_-a",
            "https://www.youtube.com/watch?v=01234567%22-a",
            "https://u@www.youtube.com/watch?v=01234567_-a",
            "https://www.youtube.com:81/watch?v=01234567_-a",
            "https://www.xiaohongshu.com/user/profile/1234567890abcdef12345678",
            "http://xhslink.com.evil/o/xxx",
        ] {
            assert!(persisted(bad).is_empty());
        }
        let share="https://www.xiaohongshu.com/discovery/item/0123456789abcdef01234567?xsec_token=hidden#private";
        assert_eq!(
            persisted(share),
            "https://www.xiaohongshu.com/explore/0123456789abcdef01234567"
        );
        assert_eq!(
            persisted("http://xhslink.cn/o/ab_1?utm=abc"),
            "https://xhslink.cn/o/ab_1"
        );
    }
}
