use crate::{
    engine::{Engine, Job},
    http,
    source::{filename, web_url},
};
use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value};
use std::{path::PathBuf, time::Duration};
use url::Url;

fn release_api(url: &str) -> Result<Url> {
    let u = web_url(url)?;
    ensure!(
        u.host_str() == Some("github.com"),
        "请输入 GitHub Release 页面链接"
    );
    let parts: Vec<_> = u.path().trim_matches('/').split('/').collect();
    ensure!(
        parts.len() >= 3 && parts[2] == "releases",
        "请输入 GitHub Release 页面链接"
    );
    let mut api = web_url("https://api.github.com")?;
    {
        let mut p = api.path_segments_mut().unwrap();
        p.extend(["repos", parts[0], parts[1], "releases"]);
        match parts.get(3).copied() {
            None | Some("latest") => {
                p.push("latest");
            }
            Some("tag") if parts.len() > 4 => {
                p.push("tags")
                    .push(&crate::source::decoded(&parts[4..].join("/")));
            }
            _ => bail!("仅支持最新版本或指定标签的 Release 页面"),
        }
    }
    Ok(api)
}
fn release_items(data: &Value) -> Result<Value> {
    let assets = data["assets"].as_array().context("未找到发行版附件")?;
    let mut items = Vec::new();
    for a in assets {
        let Some(url) = a["browser_download_url"].as_str() else {
            continue;
        };
        if web_url(url)?.host_str() != Some("github.com") {
            continue;
        }
        let hash = a["digest"]
            .as_str()
            .and_then(|s| s.strip_prefix("sha256:"))
            .unwrap_or("");
        items.push(json!({"url":url,"name":a["name"],"size":a["size"],"hash":hash}));
    }
    ensure!(
        !items.is_empty(),
        "此发行版没有上传附件，可在网页中下载源码"
    );
    Ok(json!({"title":data["tag_name"],"items":items}))
}
async fn release(e: &Engine, url: &str) -> Result<Value> {
    let response = e
        .client
        .get(release_api(url)?)
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .context("无法访问 GitHub API，请检查网络或代理")?;
    ensure!(
        response.status().is_success(),
        "GitHub API 返回 {}，可切换到网页嗅探",
        response.status()
    );
    release_items(&response.json().await.context("GitHub API 格式错误")?)
}
async fn baidu_api(token: &str, endpoint: &str, query: &[(&str, &str)]) -> Result<Value> {
    ensure!(
        !token.is_empty() && token.len() < 4096,
        "请先在资源嗅探页连接百度网盘"
    );
    let client = reqwest::Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(25))
        .build()?;
    let response = client
        .get(format!("https://pan.baidu.com/rest/2.0/xpan/{endpoint}"))
        .query(&[("access_token", token)])
        .query(query)
        .send()
        .await
        .context("无法连接百度网盘")?;
    ensure!(response.status().is_success(), "百度网盘 HTTP 请求失败");
    let body: Value = response.json().await.context("百度网盘返回格式错误")?;
    let code = body
        .get("errno")
        .or_else(|| body.get("error_code"))
        .and_then(Value::as_i64)
        .unwrap_or(-1);
    ensure!(code == 0, "百度网盘错误 {code}，请检查令牌、目录与权限");
    Ok(body)
}
fn baidu_items(data: &Value) -> Result<Value> {
    let mut items = Vec::new();
    for obj in data["list"].as_array().context("未取得文件列表")? {
        let id = obj["fs_id"]
            .as_u64()
            .context("无法读取网盘文件编号")?
            .to_string();
        items.push(json!({"fsid":id,"dir":obj["isdir"]==1,"name":obj["server_filename"],"path":obj["path"],"size":obj["size"]}));
    }
    Ok(json!({"items":items}))
}
pub async fn query(e: &Engine, params: &Value) -> Result<Value> {
    if params["type"] == "quark" {
        let session: crate::engine::SessionData = serde_json::from_value(params.clone())?;
        let list = crate::quark::list(
            &session,
            params["dir"].as_str().unwrap_or("0"),
            params["offset"].as_u64().unwrap_or(0),
        )
        .await?;
        *e.quark.lock().unwrap() = session;
        return Ok(list);
    }
    if params["type"] == "kuaishou" {
        return crate::kuaishou::resolve(params["url"].as_str().context("缺少地址")?).await;
    }
    if params["type"] == "douyin" {
        return crate::share::douyin(params["url"].as_str().context("缺少地址")?).await;
    }
    if params["type"] == "github" {
        return release(e, params["url"].as_str().context("缺少地址")?).await;
    }
    ensure!(params["type"] == "baidu", "不支持的文件目录");
    let token = params["token"]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| e.baidu.lock().unwrap().clone());
    let dir = params["dir"].as_str().unwrap_or("/");
    let offset = params["offset"].as_u64().unwrap_or(0).to_string();
    let data = baidu_api(
        &token,
        "file",
        &[
            ("method", "list"),
            ("dir", dir),
            ("start", &offset),
            ("limit", "100"),
            ("order", "name"),
        ],
    )
    .await?;
    let result = baidu_items(&data)?;
    if params["token"].is_string() {
        *e.baidu.lock().unwrap() = token;
    }
    Ok(result)
}

pub async fn download(j: &Job) -> Result<PathBuf> {
    let id = j
        .task
        .source
        .url
        .strip_prefix("baidufs:")
        .context("无效的网盘文件")?
        .parse::<u64>()?;
    let token = j.engine.baidu.lock().unwrap().clone();
    let data = tokio::select! {
        _=j.cancel.cancelled()=>bail!("暂停"),
        result=metadata(&token,id)=>result?
    };
    // The API URL, token and temporary CDN link never become part of queue.json.
    let mut transfer = j.clone();
    transfer.task.source.url = data.0;
    transfer.task.source.name = data.1;
    transfer.task.custom = true;
    transfer.task.session.agent = "pan.baidu.com".into();
    http::download(&transfer).await
}
async fn metadata(token: &str, id: u64) -> Result<(String, String)> {
    let ids = format!("[{id}]");
    let data = baidu_api(
        token,
        "multimedia",
        &[("method", "filemetas"), ("dlink", "1"), ("fsids", &ids)],
    )
    .await?;
    let entry = &data["list"][0];
    let link = authorized_link(
        entry["dlink"].as_str().context("此文件没有可用下载链接")?,
        token,
    )?;
    let name = filename(
        entry["filename"]
            .as_str()
            .or_else(|| entry["path"].as_str().and_then(|s| s.rsplit('/').next()))
            .unwrap_or("download.bin"),
    );
    Ok((link.to_string(), name))
}
fn authorized_link(raw: &str, token: &str) -> Result<Url> {
    let mut link = web_url(raw)?;
    ensure!(
        link.scheme() == "https"
            && link.port_or_known_default() == Some(443)
            && link
                .host_str()
                .is_some_and(|h| h.ends_with(".baidu.com") || h.ends_with(".baidupcs.com")),
        "网盘返回了非预期下载域名"
    );
    if !link.query_pairs().any(|(k, _)| k == "access_token") {
        link.query_pairs_mut().append_pair("access_token", token);
    }
    Ok(link)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn temporary_baidu_link() {
        let url = authorized_link("https://d.pcs.baidu.com/get?id=abc", "a+b&c").unwrap();
        assert_eq!(url.query(), Some("id=abc&access_token=a%2Bb%26c"));
        assert_eq!(authorized_link(url.as_str(), "x").unwrap(), url);
        assert!(authorized_link("https://d.baidu.com.example.org/get", "x").is_err());
        assert!(authorized_link("http://pcs.baidu.com/get", "x").is_err());
    }
    #[test]
    fn releases() {
        assert_eq!(
            release_api("https://github.com/a/b/releases")
                .unwrap()
                .as_str(),
            "https://api.github.com/repos/a/b/releases/latest"
        );
        assert_eq!(
            release_api("https://github.com/a/b/releases/tag/v1.2")
                .unwrap()
                .as_str(),
            "https://api.github.com/repos/a/b/releases/tags/v1.2"
        );
        assert!(release_api("https://github.com.example/a/b/releases").is_err());
        let value=release_items(&json!({"assets":[{"name":"app.exe","digest":"sha256:abc","browser_download_url":"https://github.com/a/b/releases/download/z/app.exe"}]})).unwrap();
        assert_eq!(value["items"][0]["hash"], "abc");
    }
    #[test]
    fn fsid_is_lossless() {
        let value =
            baidu_items(&json!({"list":[{"fs_id":9300900499022222u64,"isdir":1,"path":"/docs"}]}))
                .unwrap();
        assert_eq!(value["items"][0]["fsid"], "9300900499022222");
        assert_eq!(value["items"][0]["dir"], true);
    }
}
