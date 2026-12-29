use crate::{
    engine::Job,
    source::{decoded, filename, web_url},
};
use anyhow::{bail, ensure, Context, Result};
use futures_util::future::try_join_all;
use reqwest::{header::*, RequestBuilder, Response, StatusCode};
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::{
    fs::{self, File, OpenOptions},
    io::{AsyncReadExt, AsyncWriteExt},
};

pub fn request(j: &Job) -> Result<RequestBuilder> {
    let s = &j.task.session;
    let mut r = j
        .engine
        .client
        .get(web_url(&j.task.source.url)?)
        .header(ACCEPT_ENCODING, "identity");
    if !s.cookie.is_empty() {
        r = r.header(COOKIE, &s.cookie)
    }
    if !s.referer.is_empty() {
        r = r.header(REFERER, web_url(&s.referer)?.as_str())
    }
    if !s.agent.is_empty() {
        r = r.header(USER_AGENT, &s.agent)
    }
    Ok(r)
}
fn value(r: &Response, name: HeaderName) -> Option<&str> {
    r.headers().get(name).and_then(|x| x.to_str().ok())
}
fn validator(r: &Response) -> Option<String> {
    value(r, ETAG)
        .filter(|s| !s.starts_with("W/"))
        .or_else(|| value(r, LAST_MODIFIED))
        .map(str::to_owned)
}
fn check_encoding(r: &Response) -> Result<()> {
    ensure!(
        value(r, CONTENT_ENCODING).is_none_or(|v| v.eq_ignore_ascii_case("identity")),
        "服务器强制压缩了响应，无法校验文件内容"
    );
    Ok(())
}
fn range(r: &Response) -> Option<(u64, u64, u64)> {
    let (span, n) = value(r, CONTENT_RANGE)?
        .strip_prefix("bytes ")?
        .split_once('/')?;
    let (a, b) = span.split_once('-')?;
    Some((a.parse().ok()?, b.parse().ok()?, n.parse().ok()?))
}
fn disposition(header: &str) -> Option<String> {
    let mut basic = None;
    for p in header.split(';').skip(1) {
        if let Some((key, v)) = p.trim().split_once('=') {
            let v = v.trim_matches([' ', '"']);
            if key.eq_ignore_ascii_case("filename*") {
                if let Some(s) = v.splitn(3, '\'').nth(2) {
                    return Some(filename(&decoded(s)));
                }
            } else if key.eq_ignore_ascii_case("filename") && !v.is_empty() {
                basic = Some(filename(v))
            }
        }
    }
    basic
}
fn parts(n: u64, max: usize) -> Vec<(u64, u64)> {
    let count = (max as u64).min(n.div_ceil(512 * 1024)).max(1);
    let width = n.div_ceil(count);
    (0..count)
        .map(|i| (i * width, ((i + 1) * width).min(n) - 1))
        .collect()
}

async fn stream(
    j: &Job,
    mut res: Response,
    path: &Path,
    append: bool,
    expected: Option<u64>,
) -> Result<u64> {
    let mut f = OpenOptions::new()
        .create(true)
        .write(true)
        .append(append)
        .truncate(!append)
        .open(path)
        .await?;
    let mut len = 0;
    while let Some(chunk) = res.chunk().await? {
        len += chunk.len() as u64;
        ensure!(expected.is_none_or(|n| len <= n), "响应长度超出请求范围");
        f.write_all(&chunk).await?;
        j.update(|t| t.done += chunk.len() as u64);
    }
    f.flush().await?;
    ensure!(
        expected.is_none_or(|n| len == n),
        "下载提前结束，文件长度不符"
    );
    Ok(len)
}
struct Plan {
    size: u64,
    tag: Option<String>,
    chunks: Vec<(u64, u64)>,
}
impl Plan {
    async fn part(&self, j: &Job, i: usize) -> Result<PathBuf> {
        let (a, b) = self.chunks[i];
        let path = j.dir().join(format!("part-{i}"));
        let mut counted = 0;
        for attempt in 0..4 {
            let have = fs::metadata(&path).await.map(|m| m.len()).unwrap_or(0);
            ensure!(have <= b - a + 1, "临时分片长度异常，请移除后重建任务");
            j.update(|t| t.done = t.done.saturating_sub(counted) + have);
            if have == b - a + 1 {
                return Ok(path);
            }
            let start = a + have;
            let run = async {
                let mut req = request(j)?.header(RANGE, format!("bytes={start}-{b}"));
                if let Some(tag) = &self.tag {
                    req = req.header(IF_RANGE, tag)
                }
                let res = req.send().await?.error_for_status()?;
                check_encoding(&res)?;
                ensure!(
                    res.status() == StatusCode::PARTIAL_CONTENT
                        && range(&res) == Some((start, b, self.size)),
                    "服务器返回了不正确的分片，请重试或改用单线程"
                );
                ensure!(
                    self.tag.is_none() || validator(&res).is_none() || self.tag == validator(&res),
                    "下载期间文件发生变化，请重新开始"
                );
                stream(j, res, &path, true, Some(b - start + 1)).await?;
                Ok::<(), anyhow::Error>(())
            }
            .await;
            match run {
                Ok(_) => return Ok(path),
                Err(e) if attempt == 3 => return Err(e),
                Err(_) => {
                    counted = fs::metadata(&path).await.map(|m| m.len()).unwrap_or(have);
                    tokio::time::sleep(Duration::from_millis(350 << attempt)).await;
                }
            }
        }
        unreachable!()
    }
    async fn fetch(&self, j: &Job) -> Result<PathBuf> {
        let dir = j.dir();
        let mark = dir.join("ranges.json");
        let key = serde_json::to_vec(&(self.size, &self.tag, &self.chunks))?;
        // Never trust fragments from an earlier attempt without a resource validator.
        if self.tag.is_none() || fs::read(&mark).await.ok().as_ref() != Some(&key) {
            for i in 0..16 {
                let p = dir.join(format!("part-{i}"));
                if p.try_exists()? {
                    fs::remove_file(p).await?
                }
            }
            fs::write(&mark, key).await?;
        }
        j.update(|t| {
            t.done = 0;
            t.total = Some(self.size);
            t.message = format!("{} 路分段下载", self.chunks.len())
        });
        let pieces = try_join_all((0..self.chunks.len()).map(|i| self.part(j, i))).await?;
        if pieces.len() == 1 {
            return Ok(pieces[0].clone());
        }
        j.message("正在合并分片");
        let tmp = dir.join("assembled");
        let mut out = File::create(&tmp).await?;
        for p in pieces {
            let mut f = File::open(p).await?;
            tokio::io::copy(&mut f, &mut out).await?;
        }
        out.flush().await?;
        ensure!(
            out.metadata().await?.len() == self.size,
            "合并后文件长度不符"
        );
        Ok(tmp)
    }
}

async fn transfer(j: &Job) -> Result<(PathBuf, String)> {
    // Some servers return a malformed 206 to any Range request. An explicit
    // single connection is also the escape hatch for these servers.
    let ranged = j.task.threads > 1;
    let req = request(j)?;
    let mut probe = if ranged {
        req.header(RANGE, "bytes=0-0")
    } else {
        req
    }
    .send()
    .await?;
    if ranged
        && matches!(
            probe.status(),
            StatusCode::RANGE_NOT_SATISFIABLE | StatusCode::BAD_REQUEST | StatusCode::FORBIDDEN
        )
    {
        probe = request(j)?.send().await?;
    }
    let probe = probe.error_for_status()?;
    check_encoding(&probe)?;
    let mime = value(&probe, CONTENT_TYPE)
        .unwrap_or("")
        .to_ascii_lowercase();
    let suggested = value(&probe, CONTENT_DISPOSITION).and_then(disposition);
    let cloud = matches!(j.task.source.site.as_str(), "百度网盘 API" | "夸克网盘");
    ensure!(
        !cloud
            || !mime.starts_with("application/json")
            || suggested.is_some()
            || j.task.source.name.to_ascii_lowercase().ends_with(".json"),
        "网盘没有返回文件，请重新连接并检查下载权限"
    );
    ensure!(
        !mime.starts_with("text/html")
            || suggested.is_some()
            || j.task.source.name.ends_with(".html"),
        "返回的是网页，请用资源嗅探或媒体模式，必要时先登录"
    );
    let mut name = j.task.source.name.clone();
    if !j.task.custom {
        if let Some(s) = suggested {
            name = s
        } else if !name.contains('.') {
            name.push_str(match mime.split(';').next().unwrap_or("") {
                "video/mp4" => ".mp4",
                "audio/mpeg" => ".mp3",
                "audio/mp4" => ".m4a",
                "image/jpeg" => ".jpg",
                "image/png" => ".png",
                "image/avif" => ".avif",
                "image/gif" => ".gif",
                "image/webp" => ".webp",
                "image/heic" => ".heic",
                "image/svg+xml" => ".svg",
                "audio/ogg" => ".ogg",
                "audio/flac" => ".flac",
                "video/webm" => ".webm",
                "application/pdf" => ".pdf",
                "application/zip" => ".zip",
                _ => "",
            })
        }
    }
    j.update(|t| t.source.name = name.clone());
    let path = if probe.status() == StatusCode::PARTIAL_CONTENT {
        ensure!(ranged, "服务器把完整文件请求当成了分片，请检查直链");
        let (a, b, size) = range(&probe).context("服务器未提供有效的 Content-Range")?;
        ensure!(
            a == 0 && b == 0 && size > 0 && size <= i64::MAX as u64,
            "分段探测响应无效"
        );
        let plan = Plan {
            size,
            tag: validator(&probe),
            chunks: parts(size, j.task.threads),
        };
        drop(probe);
        plan.fetch(j).await?
    } else {
        ensure!(probe.status() == StatusCode::OK, "服务器未返回文件");
        let expected = probe.content_length();
        let file = j.dir().join("single");
        j.update(|t| {
            t.done = 0;
            t.total = expected;
            t.message = "单连接下载".into()
        });
        let len = stream(j, probe, &file, false, expected).await?;
        j.update(|t| t.total = Some(len));
        file
    };
    if !j.task.hash.is_empty() {
        j.message("正在校验 SHA-256");
        let mut f = File::open(&path).await?;
        let mut buf = vec![0u8; 256 * 1024];
        let mut h = Sha256::new();
        loop {
            let n = f.read(&mut buf).await?;
            if n == 0 {
                break;
            }
            h.update(&buf[..n]);
        }
        if format!("{:x}", h.finalize()) != j.task.hash {
            let _ = fs::remove_file(j.dir().join("ranges.json")).await;
            bail!("SHA-256 不匹配，未保存到下载目录")
        }
    }
    Ok((path, name))
}
pub async fn download(j: &Job) -> Result<PathBuf> {
    let (path, name) = tokio::select! {
        _=j.cancel.cancelled()=>bail!("暂停"),
        r=transfer(j)=>r?
    };
    j.publish(&path, &name)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn contiguous() {
        for n in [1, 512 * 1024, 512 * 1024 + 1, 33_333_333, 1 << 35] {
            let p = parts(n, 16);
            assert_eq!(p[0].0, 0);
            assert_eq!(p.last().unwrap().1, n - 1);
            assert!(p.windows(2).all(|x| x[0].1 + 1 == x[1].0));
        }
    }
    #[test]
    fn name() {
        assert_eq!(
            disposition("attachment;filename=a.txt; filename*=UTF-8''%E4%B8%AD.txt").unwrap(),
            "中.txt"
        )
    }
}
