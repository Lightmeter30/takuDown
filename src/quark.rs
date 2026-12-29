// Quark Drive's web endpoints are subject to change. Only read the signed-in
// account's file list and request a link for the selected file.
use crate::{
    engine::{Job, SessionData},
    http,
    source::web_url,
};
use anyhow::{ensure, Context, Result};
use reqwest::header::{COOKIE, ORIGIN, REFERER, USER_AGENT};
use serde_json::{json, Value};
use std::{path::PathBuf, time::Duration};
const ROOT: &str = "https://drive-pc.quark.cn/1/clouddrive/file";
const REFERER_URL: &str = "https://pan.quark.cn/";

pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}
async fn api(session: &SessionData, id: &str, page: Option<u64>) -> Result<Value> {
    ensure!(valid_id(id), "无效的文件编号");
    ensure!(
        !session.cookie.is_empty(),
        "请先在内置浏览器登录夸克网盘，然后连接我的文件"
    );
    let client = reqwest::Client::builder()
        .https_only(true)
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let req = if let Some(n) = page {
        client.get(format!("{ROOT}/sort")).query(&[
            ("pdir_fid", id),
            ("_size", "100"),
            ("_page", &n.to_string()),
            ("_fetch_sub_dirs", "1"),
        ])
    } else {
        client
            .post(format!("{ROOT}/download"))
            .json(&json!({"fids":[id]}))
    };
    let res = req
        .query(&[("pr", "ucpro"), ("fr", "pc")])
        .header(COOKIE, &session.cookie)
        .header(REFERER, REFERER_URL)
        .header(ORIGIN, "https://pan.quark.cn")
        .header(USER_AGENT, &session.agent)
        .send()
        .await
        .context("夸克网盘连接失败")?;
    ensure!(
        res.status().is_success(),
        "夸克网盘返回 HTTP {}，请检查登录状态或使用网页下载",
        res.status()
    );
    let data = res
        .json::<Value>()
        .await
        .context("夸克网盘返回内容格式错误")?;
    ensure!(
        data["status"] == 200 && data["code"].as_i64().unwrap_or(0) == 0,
        "夸克网盘未授权本次操作（{}），请检查登录状态及下载权限",
        data["code"]
    );
    Ok(data)
}
pub async fn list(session: &SessionData, dir: &str, offset: u64) -> Result<Value> {
    let data = api(session, dir, Some(offset / 100 + 1)).await?;
    items(&data)
}
fn items(data: &Value) -> Result<Value> {
    let mut entries = vec![];
    for f in data["data"]["list"]
        .as_array()
        .context("未找到夸克网盘文件列表")?
    {
        let fid = f["fid"]
            .as_str()
            .filter(|v| valid_id(v))
            .context("无效的网盘文件编号")?;
        entries.push(json!({"fid":fid,"dir":f["dir"]==true||f["file_type"]==0,"name":f["file_name"],"size":f["size"]}));
    }
    Ok(json!({"items":entries}))
}
fn url(value: &Value) -> Result<String> {
    let link = web_url(
        value["data"][0]["download_url"]
            .as_str()
            .context("夸克网盘没有提供下载地址")?,
    )?;
    ensure!(
        link.scheme() == "https"
            && link
                .host_str()
                .is_some_and(|h| h.ends_with(".quark.cn") || h.ends_with(".uc.cn")),
        "夸克网盘返回了非预期域名"
    );
    Ok(link.to_string())
}
pub async fn download(j: &Job) -> Result<PathBuf> {
    let fid = j
        .task
        .source
        .url
        .strip_prefix("quarkfs:")
        .context("未指定网盘文件")?;
    let session = j.engine.quark.lock().unwrap().clone();
    let data = tokio::select! {
        _=j.cancel.cancelled()=>anyhow::bail!("暂停"),
        result=api(&session,fid,None)=>result?
    };
    let mut transfer = j.clone();
    transfer.task.source.url = url(&data)?;
    transfer.task.session = SessionData {
        agent: session.agent,
        referer: REFERER_URL.to_owned(),
        ..Default::default()
    };
    http::download(&transfer).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quark_entries() {
        let list =
            items(&json!({"data":{"list":[{"fid":"9dff9e","dir":true,"file_name":"sample"}]}}))
                .unwrap();
        assert_eq!(list["items"][0]["dir"], true);
        assert!(!valid_id("../root"));
        assert!(
            url(&json!({"data":[{"download_url":"https://test.quark.cn.example.org/file"}]}))
                .is_err()
        );
        assert!(url(&json!({"data":[{"download_url":"https://dl-pc.pds.quark.cn/file"}]})).is_ok());
    }
}
