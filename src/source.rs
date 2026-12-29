use anyhow::{bail, ensure, Context, Result};
use base64::{
    engine::general_purpose::{STANDARD, URL_SAFE},
    Engine,
};
use percent_encoding::percent_decode_str;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;
use url::Url;

#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    File,
    Media,
    Torrent,
    Browser,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Source {
    pub url: String,
    pub kind: Kind,
    pub site: String,
    pub name: String,
}

pub fn filename(raw: &str) -> String {
    let mut value: String = raw
        .chars()
        .map(|c| {
            if c.is_control()
                || "<>:\"/\\|?*".contains(c)
                || matches!(c, '\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
            {
                '_'
            } else {
                c
            }
        })
        .collect();
    value = value.trim_matches([' ', '.']).to_string();
    if value.len() > 160 {
        let ext = value
            .rsplit_once('.')
            .filter(|(_, e)| e.len() <= 12)
            .map(|(_, e)| format!(".{e}"))
            .unwrap_or_default();
        let mut n = 160 - ext.len();
        while !value.is_char_boundary(n) {
            n -= 1
        }
        value.truncate(n);
        value.push_str(&ext);
    }
    static RESERVED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(con|prn|aux|nul|com[0-9¹²³]|lpt[0-9¹²³]) *(\.|$)").unwrap()
    });
    if RESERVED.is_match(&value) {
        value.insert(0, '_')
    }
    if value.is_empty() {
        "download.bin".into()
    } else {
        value
    }
}

pub fn decoded(s: &str) -> String {
    percent_decode_str(s).decode_utf8_lossy().into_owned()
}
pub fn web_url(text: &str) -> Result<Url> {
    let u = Url::parse(text).context("链接格式不正确")?;
    ensure!(
        matches!(u.scheme(), "http" | "https")
            && u.has_host()
            && u.username().is_empty()
            && u.password().is_none(),
        "仅支持不带账号密码的 HTTP(S) 地址"
    );
    Ok(u)
}
fn thunder(text: &str) -> Result<String> {
    let input = decoded(
        text[10..]
            .trim_end_matches('/')
            .split('?')
            .next()
            .unwrap_or(""),
    );
    let bytes = STANDARD
        .decode(&input)
        .or_else(|_| URL_SAFE.decode(&input))
        .context("迅雷链接的 Base64 编码无效")?;
    let data = std::str::from_utf8(&bytes)
        .map(|s| s.to_string())
        .unwrap_or_else(|_| encoding_rs::GBK.decode(&bytes).0.into_owned());
    Ok(data
        .strip_prefix("AA")
        .and_then(|s| s.strip_suffix("ZZ"))
        .context("迅雷链接缺少 AA/ZZ 标记")?
        .to_string())
}
pub fn extract(input: &str) -> Vec<String> {
    static LINKS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)(?:https?://|magnet:\?|thunder://)[^\s<>"“”「」【】、，。！；]+"#)
            .unwrap()
    });
    let mut found = vec![];
    for m in LINKS.find_iter(input) {
        let s = m
            .as_str()
            .trim_end_matches(['\'', '）', '】', '，', '。', ',', '!']);
        if !found.iter().any(|v| v == s) {
            found.push(s.to_owned())
        }
        if found.len() >= 100 {
            break;
        }
    }
    found
}
pub fn parse(raw: &str, mode: &str) -> Result<Source> {
    let mut value = raw.trim().to_owned();
    ensure!(value.len() <= 32768, "链接过长");
    let wrapped = value.to_ascii_lowercase().starts_with("thunder://");
    if wrapped {
        value = thunder(&value)?;
    }
    let mut u = Url::parse(&value).context("链接格式不正确")?;
    if u.scheme() == "magnet" {
        let pairs: Vec<_> = u.query_pairs().collect();
        ensure!(
            pairs
                .iter()
                .any(|(k, v)| k == "xt" && v.to_ascii_lowercase().starts_with("urn:btih:")),
            "需要含 BTIH 的磁力链接（BT v1）"
        );
        let title = pairs
            .iter()
            .find(|(k, _)| k == "dn")
            .or_else(|| pairs.iter().find(|(k, _)| k == "xt"))
            .unwrap()
            .1
            .as_ref();
        return Ok(Source {
            url: value,
            kind: Kind::Torrent,
            name: filename(title),
            site: "BitTorrent".into(),
        });
    }
    web_url(&value)?;
    let host = u.host_str().unwrap().to_owned();
    let is = |d: &str| host == d || host.ends_with(&format!(".{d}"));
    let path = u.path().to_lowercase();
    let last = decoded(
        u.path_segments()
            .and_then(|mut s| s.next_back())
            .unwrap_or(""),
    );
    let mut name = filename(if last.is_empty() { &host } else { &last });
    let mut kind = Kind::File;
    let site = if path.ends_with(".torrent") {
        kind = Kind::Torrent;
        "BitTorrent"
    } else if path.ends_with(".m3u8") || path.ends_with(".mpd") {
        kind = Kind::Media;
        "HLS / DASH"
    } else if is("github.com") {
        let seg: Vec<_> = u
            .path()
            .trim_matches('/')
            .split('/')
            .map(str::to_owned)
            .collect();
        if seg.len() >= 2 && mode != "file" {
            let repo = seg[1].trim_end_matches(".git");
            if seg.len() == 2 {
                name = filename(&format!("{repo}.zip"));
                u = web_url(&format!(
                    "https://api.github.com/repos/{}/{repo}/zipball",
                    seg[0]
                ))?;
            } else if seg[2] == "blob" && seg.len() > 4 {
                u = web_url(&format!(
                    "https://raw.githubusercontent.com/{}/{repo}/{}",
                    seg[0],
                    seg[3..].join("/")
                ))?;
            } else if seg[2] == "releases"
                && !matches!(seg.get(3).map(String::as_str), Some("download"))
                && seg.get(4).map(String::as_str) != Some("download")
            {
                kind = Kind::Browser;
            } else if matches!(seg[2].as_str(), "tree" | "issues" | "pull") {
                kind = Kind::Browser
            }
        }
        "GitHub"
    } else if is("raw.githubusercontent.com")
        || is("githubusercontent.com")
        || is("codeload.github.com")
    {
        "GitHub"
    } else if is("pan.baidu.com") || is("yun.baidu.com") || is("pan.baidu.cn") {
        if !path.contains("/download") && !path.contains("/file/") {
            kind = Kind::Browser
        }
        "百度网盘"
    } else if is("pan.quark.cn") || is("drive.quark.cn") {
        if !path.contains("/download") {
            kind = Kind::Browser
        }
        "夸克网盘"
    } else if is("xunlei.com") {
        kind = Kind::Browser;
        "迅雷云盘"
    } else if is("weixin.qq.com") || is("weixin.com") || is("wechat.com") {
        kind = Kind::Browser;
        "微信视频号"
    } else if is("kuaishou.com") || is("gifshow.com") || is("kwai.com") {
        kind = Kind::Browser;
        "快手"
    } else if is("douyin.com") || is("iesdouyin.com") {
        kind = Kind::Media;
        "抖音"
    } else if is("xiaohongshu.com") || is("xhslink.com") || is("xhslink.cn") {
        kind = Kind::Media;
        "小红书"
    } else if is("bilibili.com") || is("b23.tv") || is("bilibili.tv") {
        kind = Kind::Media;
        "哔哩哔哩"
    } else if is("youtube.com") || is("youtu.be") || is("youtube-nocookie.com") {
        kind = Kind::Media;
        "YouTube"
    } else if is("x.com") || is("twitter.com") || is("t.co") {
        kind = Kind::Media;
        "X / Twitter"
    } else if wrapped {
        "迅雷"
    } else {
        "HTTP"
    };
    match mode {
        "auto" | "" => (),
        "file" => kind = Kind::File,
        "media" => kind = Kind::Media,
        "torrent" => kind = Kind::Torrent,
        "browser" => kind = Kind::Browser,
        _ => bail!("未知下载方式"),
    }
    if mode == "browser" {
        u = web_url(&value)?
    }
    Ok(Source {
        url: u.to_string(),
        kind,
        site: site.to_owned(),
        name,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        assert_eq!(filename("../a:b?.txt"), "_a_b_.txt");
        assert_eq!(filename("CON.txt"), "_CON.txt");
        assert_eq!(filename("   ..."), "download.bin");
        assert!(filename(&format!("{}.mp4", "我".repeat(99))).ends_with(".mp4"));
    }
    #[test]
    fn dispatch() {
        for (d, kind) in [
            ("v.douyin.com", Kind::Media),
            ("xhslink.com", Kind::Media),
            ("xhslink.cn", Kind::Media),
            ("b23.tv", Kind::Media),
            ("youtu.be", Kind::Media),
            ("x.com", Kind::Media),
            ("v.kuaishou.com", Kind::Browser),
            ("channels.weixin.qq.com", Kind::Browser),
            ("pan.quark.cn", Kind::Browser),
            ("pan.baidu.com", Kind::Browser),
            ("youtube.com.example.org", Kind::File),
        ] {
            assert_eq!(
                parse(&format!("https://{d}/watch"), "auto").unwrap().kind,
                kind
            )
        }
        assert_eq!(
            parse("https://github.com/a/b/blob/master/z.c", "auto")
                .unwrap()
                .url,
            "https://raw.githubusercontent.com/a/b/master/z.c"
        );
        assert_eq!(
            parse("https://github.com/a/b", "auto").unwrap().url,
            "https://api.github.com/repos/a/b/zipball"
        );
        let link = format!(
            "thunder://{}",
            STANDARD.encode("AAhttps://example.org/z.zipZZ")
        );
        assert_eq!(parse(&link, "auto").unwrap().name, "z.zip");
        assert!(parse("file:///c:/test", "auto").is_err());
        assert_eq!(
            extract("复制 https://v.douyin.com/x/。还有 https://x.com/2").len(),
            2
        )
    }
}
