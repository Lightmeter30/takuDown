use crate::source::web_url;
use anyhow::{ensure, Result};
use serde_json::{json, Value};

use url::Url;

fn resource(value: &str) -> Option<Url> {
    let u = web_url(value).ok()?;
    let h = u.host_str()?;
    if u.scheme() == "https"
        && [
            ".kwimgs.com",
            ".yximgs.com",
            ".kuaishou.com",
            ".gifshow.com",
            ".kwaicdn.com",
            ".kwai.net",
        ]
        .iter()
        .any(|s| h.ends_with(s))
    {
        Some(u)
    } else {
        None
    }
}
fn items(html: &str, referrer: &str) -> Result<Value> {
    let mut entries = vec![];
    let mut title = "快手作品".to_owned();
    // The mobile share page includes a JSON state for the visible photo or album.
    // Do not execute page JS or collect profile pictures and background audio.
    for candidate in html.split("window.INIT_STATE").skip(1) {
        let Some(body) = candidate.trim_start().strip_prefix('=') else {
            continue;
        };
        let Some(Ok(Value::Object(state))) = serde_json::Deserializer::from_str(body.trim_start())
            .into_iter::<Value>()
            .next()
        else {
            continue;
        };
        for obj in state.values() {
            let Some(photo) = obj.get("photo") else {
                continue;
            };
            let Some(id) = photo["photoId"]
                .as_str()
                .filter(|x| !x.is_empty() && x.chars().all(|c| c.is_ascii_alphanumeric()))
            else {
                continue;
            };
            if let Some(author) = photo["userName"].as_str() {
                title = format!("快手 · {author}")
            }
            if let Some(url) = photo["mainMvUrls"]
                .as_array()
                .and_then(|l| l.iter().find_map(|v| resource(v["url"].as_str()?)))
            {
                entries.push(json!({"url":url.as_str(),"name":format!("kuaishou-{id}.mp4"),"referer":referrer}));
            }
            let album = &obj["atlas"];
            let host = album["cdnList"][0]["cdn"]
                .as_str()
                .or_else(|| album["cdn"][0].as_str());
            if let (Some(cdn), Some(files)) = (host, album["list"].as_array()) {
                for (index, v) in files.iter().take(200).enumerate() {
                    let Some(path) = v.as_str().filter(|p| p.starts_with('/')) else {
                        continue;
                    };
                    let Some(url) = resource(&format!("https://{cdn}{path}")) else {
                        continue;
                    };
                    let ext = match url.path().rsplit('.').next() {
                        Some("png") => "png",
                        Some("webp") => "webp",
                        _ => "jpg",
                    };
                    entries.push(json!({"url":url.as_str(),"name":format!("kuaishou-{id}-{:02}.{ext}",index+1),"referer":referrer}));
                }
            }
            if !entries.is_empty() {
                break;
            }
        }
        if !entries.is_empty() {
            break;
        }
    }
    ensure!(
        !entries.is_empty(),
        "网页没有提供可直接下载的快手资源，请用上方按钮打开网页"
    );
    Ok(json!({"title":title,"items":entries}))
}

pub async fn resolve(url: &str) -> Result<Value> {
    let (html, referer) = crate::share::read_page(
        web_url(url)?,
        &[
            "kuaishou.com",
            "gifshow.com",
            "kwai.com",
            "chenzhongtech.com",
            "kuaishouzt.com",
        ],
    )
    .await?;
    items(&html, &referer)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn public_share() {
        let page = r#"<script>window.INIT_STATE = {"sample":{"photo":{"photoId":"34","mainMvUrls":[{"url":"https://example.com/a"},{"url":"https://v.a.kwimgs.com/clip.mp4"}]},"atlas":{"cdn":["p.a.yximgs.com"],"list":["/sample.jpg","/sample.png"]}}};</script>"#;
        let result = items(page, "https://www.kuaishou.com/").unwrap();
        assert_eq!(result["items"].as_array().unwrap().len(), 3);
        assert_eq!(result["items"][0]["url"], "https://v.a.kwimgs.com/clip.mp4");
        assert_eq!(result["items"][2]["name"], "kuaishou-34-02.png");
        assert!(items("window.INIT_STATE = {}", "").is_err());
    }
}
