//! Public mobile share pages. Only read JSON supplied by the page, without
//! running remote scripts or modifying playback links.
use crate::source::web_url;
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use std::time::Duration;
use url::Url;

pub const MOBILE_AGENT: &str = "Mozilla/5.0 (Linux; Android 13; Mobile) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Mobile Safari/537.36";

fn allowed(u: &Url, domains: &[&str]) -> bool {
    u.scheme() == "https"
        && u.username().is_empty()
        && u.password().is_none()
        && u.port_or_known_default() == Some(443)
        && u.host_str().is_some_and(|host| {
            domains.iter().any(|d| {
                host == *d
                    || host
                        .strip_suffix(d)
                        .is_some_and(|prefix| prefix.ends_with('.'))
            })
        })
}

pub async fn read_page(source: Url, domains: &'static [&'static str]) -> Result<(String, String)> {
    ensure!(allowed(&source, domains), "请使用对应平台的 HTTPS 分享链接");
    let client = reqwest::Client::builder()
        .user_agent(MOBILE_AGENT)
        .timeout(Duration::from_secs(18))
        .redirect(reqwest::redirect::Policy::custom(move |p| {
            if p.previous().len() < 7 && allowed(p.url(), domains) {
                p.follow()
            } else {
                p.stop()
            }
        }))
        .build()?;
    let mut res = client.get(source).send().await.context("分享页连接失败")?;
    ensure!(res.status().is_success(), "无法读取分享页，请打开网页查看");
    let referer = format!("{}/", res.url().origin().ascii_serialization());
    let mut bytes = Vec::new();
    while let Some(b) = res.chunk().await.context("无法读取分享内容")? {
        ensure!(
            bytes.len() + b.len() <= 6 * 1024 * 1024,
            "分享页过大，请使用网页嗅探"
        );
        bytes.extend_from_slice(&b);
    }
    Ok((String::from_utf8_lossy(&bytes).into_owned(), referer))
}

fn douyin_page(raw: &str) -> Result<Url> {
    let u = web_url(raw)?;
    ensure!(
        allowed(&u, &["douyin.com", "iesdouyin.com"]),
        "需要抖音分享链接"
    );
    let path: Vec<_> = u.path().trim_matches('/').split('/').collect();
    if let [kind @ ("video" | "note"), id] = path.as_slice() {
        if !id.is_empty() && id.bytes().all(|c| c.is_ascii_digit()) {
            return web_url(&format!("https://www.iesdouyin.com/share/{kind}/{id}/"));
        }
    }
    Ok(u)
}

fn first_media(values: &Value) -> Option<Url> {
    values.as_array()?.iter().find_map(|v| {
        let url = web_url(v.as_str()?).ok()?;
        allowed(
            &url,
            &[
                "snssdk.com",
                "douyinvod.com",
                "douyinpic.com",
                "douyin.com",
                "byteimg.com",
                "iesdouyin.com",
                "douyincdn.com",
            ],
        )
        .then_some(url)
    })
}

fn douyin_items(html: &str, referer: &str) -> Result<Value> {
    let mut items = Vec::new();
    let mut title = "抖音分享".to_owned();
    for candidate in html.split("window._ROUTER_DATA").skip(1) {
        let Some(body) = candidate.trim_start().strip_prefix('=') else {
            continue;
        };
        let Some(Ok(state)) = serde_json::Deserializer::from_str(body.trim_start())
            .into_iter::<Value>()
            .next()
        else {
            continue;
        };
        let Some(routes) = state["loaderData"].as_object() else {
            continue;
        };
        for route in routes.values() {
            let post = &route["videoInfoRes"]["item_list"][0];
            let Some(id) = post["aweme_id"]
                .as_str()
                .filter(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()))
            else {
                continue;
            };
            if let Some(name) = post["author"]["nickname"].as_str() {
                title = format!("抖音 · {name}");
            }
            if let Some(images) = post["images"].as_array() {
                for (idx, image) in images.iter().take(200).enumerate() {
                    if let Some(url) = first_media(&image["url_list"]) {
                        let ext = if url.path().contains(".webp") {
                            "webp"
                        } else {
                            "jpg"
                        };
                        items.push(json!({"url":url.as_str(),"name":format!("douyin-{id}-{:02}.{ext}",idx+1),"referer":referer}));
                    }
                }
            }
            if items.is_empty() {
                if let Some(url) = first_media(&post["video"]["play_addr"]["url_list"]) {
                    items.push(json!({"url":url.as_str(),"name":format!("douyin-{id}.mp4"),"referer":referer}));
                }
            }
            if !items.is_empty() {
                break;
            }
        }
        if !items.is_empty() {
            break;
        }
    }
    ensure!(
        !items.is_empty(),
        "分享页未提供可下载的作品，请尝试媒体解析或打开网页"
    );
    Ok(json!({"title":title,"items":items}))
}
pub async fn douyin(raw: &str) -> Result<Value> {
    let (html, referer) = read_page(douyin_page(raw)?, &["douyin.com", "iesdouyin.com"]).await?;
    douyin_items(&html, &referer)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn public_douyin_page() {
        assert_eq!(
            douyin_page("https://www.douyin.com/video/123?from=copy")
                .unwrap()
                .path(),
            "/share/video/123/"
        );
        assert!(douyin_page("https://douyin.com.example.org/video/123").is_err());
        let page = r#"<script>window._ROUTER_DATA = {"loaderData":{"video_(id)/page":{"videoInfoRes":{"item_list":[{"aweme_id":"123","video":{"play_addr":{"url_list":["https://example.org/v","https://aweme.snssdk.com/aweme/v1/playwm/?id=123"]}}}]}}}};</script>"#;
        let data = douyin_items(page, "https://www.iesdouyin.com/").unwrap();
        assert_eq!(data["items"][0]["name"], "douyin-123.mp4");
        assert_eq!(
            data["items"][0]["url"],
            "https://aweme.snssdk.com/aweme/v1/playwm/?id=123"
        );
        assert!(douyin_items("window._ROUTER_DATA = {}", "").is_err());
    }
}
