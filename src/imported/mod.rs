//! Explicit import from a file selected in the Windows host. The renderer
//! gets counts only. Queue records contain a route flag, never a cookie jar.
mod parse;
mod protect;

use crate::{
    chrome::{input, Site},
    engine::Job,
    source::{Kind, Source},
};
use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};
use zeroize::Zeroizing;

const MAX_FILE: usize = 8 * 1024 * 1024;

pub(crate) struct Store {
    dir: PathBuf,
}

fn key(site: Site) -> &'static str {
    match site {
        Site::Youtube => "youtube",
        Site::Xiaohongshu => "xiaohongshu",
    }
}
fn purpose(site: Site) -> String {
    format!("takuDown:import:v1:{}", key(site))
}
fn read(path: &Path) -> Result<Zeroizing<Vec<u8>>> {
    let file = File::open(path).context("无法打开 Cookie 文件，请重新选择")?;
    let meta = file.metadata()?;
    ensure!(
        meta.is_file() && meta.len() > 0 && meta.len() <= MAX_FILE as u64,
        "请选择不超过 8 MiB 的非空 Cookie 文件"
    );
    let mut data = Zeroizing::new(Vec::with_capacity(meta.len() as usize));
    file.take(MAX_FILE as u64 + 1)
        .read_to_end(&mut data)
        .context("无法读取 Cookie 文件")?;
    ensure!(data.len() <= MAX_FILE, "Cookie 文件超过 8 MiB");
    Ok(data)
}
impl Store {
    pub fn new(state: &Path) -> Self {
        Self {
            dir: state.join("credentials"),
        }
    }
    fn file(&self, site: Site) -> PathBuf {
        self.dir.join(format!("{}.dpapi", key(site)))
    }
    pub fn route(&self, source: &Source, mode: &str, in_app: bool) -> Result<bool> {
        if source.kind != Kind::Media || in_app || !matches!(mode, "auto" | "") {
            return Ok(false);
        }
        let Some(site) = Site::from_source(source) else {
            return Ok(false);
        };
        if !self
            .file(site)
            .try_exists()
            .context("无法检查已导入的 Cookie，请检查本机目录权限")?
        {
            return Ok(false);
        }
        input::check(site, &source.url)?;
        Ok(true)
    }
    pub fn import(&self, path: &Path, site: Site) -> Result<()> {
        // Only the native file picker supplies this path. Never discover or
        // enumerate user files. Replace the selected site's record only.
        use std::path::{Component, Prefix};
        let local = matches!(path.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_)|Prefix::VerbatimDisk(_)));
        ensure!(
            local && path.is_absolute() && path.is_file(),
            "请从本机选择 Cookie 文件"
        );
        let raw = read(path)?;
        let jar = parse::parse(&raw, site)?;
        let data = Zeroizing::new(serde_json::to_vec(&jar)?);
        let encrypted = protect::seal(&data, &purpose(site))?;
        ensure!(
            encrypted.len() <= MAX_FILE,
            "加密数据过大，请仅导出这个站点的 Cookie"
        );
        fs::create_dir_all(&self.dir).context("无法创建 Cookie 存储目录")?;
        let tmp = self.dir.join(format!("{}.dpapi.tmp", uuid::Uuid::new_v4()));
        let mut f = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&tmp)
            .context("无法创建加密的 Cookie 文件")?;
        let result = (|| -> std::io::Result<()> {
            f.write_all(&encrypted)?;
            f.sync_all()?;
            drop(f);
            fs::rename(&tmp, self.file(site))
        })();
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result.context("无法保存 Cookie，原记录已保留")?;
        Ok(())
    }
    pub fn remove(&self, site: Site) -> Result<()> {
        match fs::remove_file(self.file(site)) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => bail!("删除 Cookie 失败，请检查目录权限"),
        }
    }
    fn load(&self, site: Site) -> Result<parse::Jar> {
        let data = read(&self.file(site))
            .ok()
            .context("此任务需要已导入的 Cookie，请在设置中重新导入")?;
        let plain = protect::open(&data, &purpose(site))?;
        let mut data: parse::Jar = serde_json::from_slice(&plain)
            .ok()
            .context("Cookie 存储已损坏，请重新导入")?;
        ensure!(
            !data.is_empty() && data.iter().all(|c| c.valid(site)),
            "Cookie 记录无效，请重新导入"
        );
        let time = parse::now();
        data.retain(|c| c.live(time));
        Ok(data)
    }
    fn status(&self, site: Site) -> Value {
        if matches!(self.file(site).try_exists(), Ok(false)) {
            return json!({"present":false,"count":0});
        }
        match self.load(site) {
            Ok(jar) => json!({"present":true,"count":jar.len(),"expired":jar.is_empty()}),
            Err(_) => json!({"present":true,"count":0,"unreadable":true}),
        }
    }
    pub fn info(&self) -> Value {
        json!({"youtube":self.status(Site::Youtube),"xiaohongshu":self.status(Site::Xiaohongshu)})
    }
    fn active(&self, site: Site) -> Result<parse::Jar> {
        let jar = self.load(site)?;
        ensure!(!jar.is_empty(), "Cookie 已过期，请登录网站后重新导出并导入");
        Ok(jar)
    }
    pub fn youtube_jar(&self) -> Result<Zeroizing<String>> {
        Ok(parse::netscape(&self.active(Site::Youtube)?))
    }
    pub fn note_header(&self, path: &str) -> Result<Zeroizing<String>> {
        parse::for_note(&self.active(Site::Xiaohongshu)?, path)
    }
}

pub(crate) async fn download(j: &Job) -> Result<PathBuf> {
    let site = Site::from_source(&j.task.source).context("该网站不支持导入 Cookie")?;
    input::check(site, &j.task.source.url)?;
    ensure!(!j.task.chrome, "此任务有多个登录来源，请重新添加");
    j.update(|t| {
        t.done = 0;
        t.total = None;
        t.buffered_percent = None;
        t.message = "正在读取本机加密的 Cookie".into()
    });
    tokio::select! {
        _=j.cancel.cancelled()=>bail!("已暂停"),
        result=async{
            match site {
                Site::Youtube=>crate::media::download(j).await,
                Site::Xiaohongshu=>crate::chrome::rednote::download(j).await,
            }
        }=>result,
    }
}

#[cfg(test)]
mod tests;
