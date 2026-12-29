use crate::{
    http, media,
    source::{self, Kind, Source},
    torrent,
};
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

#[derive(Clone, Deserialize)]
pub struct Config {
    pub state: PathBuf,
    pub output: PathBuf,
    pub tools: PathBuf,
    #[serde(default)]
    pub native: PathBuf,
    /// Useful for tracker-only networks and local integration tests.
    #[serde(default)]
    pub disable_dht: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Queued,
    Running,
    Stopping,
    Paused,
    Failed,
    Done,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Task {
    pub id: Uuid,
    #[serde(flatten)]
    pub source: Source,
    pub status: Status,
    pub done: u64,
    pub total: Option<u64>,
    pub message: String,
    pub path: Option<PathBuf>,
    pub threads: usize,
    pub quality: String,
    pub hash: String,
    pub custom: bool,
    pub folder: PathBuf,
    #[cfg(windows)]
    #[serde(default)]
    pub chrome: bool,
    #[cfg(windows)]
    #[serde(default)]
    pub imported: bool,
    #[cfg(windows)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub buffered_percent: Option<f64>,
    #[serde(skip)]
    pub session: SessionData,
}
#[derive(Default, Clone, Deserialize)]
#[serde(default)]
pub struct SessionData {
    pub cookie: String,
    pub referer: String,
    pub agent: String,
}

#[derive(Serialize, Deserialize)]
struct Queue {
    tasks: Vec<Task>,
    limit: usize,
    output: PathBuf,
    #[serde(skip)]
    running: HashMap<Uuid, CancellationToken>,
    #[serde(skip)]
    warning: String,
}

pub struct Engine {
    pub config: Config,
    #[cfg(windows)]
    pub(crate) chrome: crate::chrome::Connections,
    #[cfg(windows)]
    pub(crate) imported: crate::imported::Store,
    pub(crate) baidu: Mutex<String>,
    pub(crate) quark: Mutex<SessionData>,
    queue: Mutex<Queue>,
    pub client: reqwest::Client,
    pub runtime: tokio::runtime::Handle,
}
#[derive(Clone)]
pub struct Job {
    pub engine: Arc<Engine>,
    pub task: Task,
    pub cancel: CancellationToken,
}
impl Job {
    pub fn dir(&self) -> PathBuf {
        self.task
            .folder
            .join(".takudown")
            .join(self.task.id.to_string())
    }
    pub fn update(&self, f: impl FnOnce(&mut Task)) {
        let mut q = self.engine.queue.lock().unwrap();
        if let Some(t) = q.tasks.iter_mut().find(|x| x.id == self.task.id) {
            f(t)
        }
    }
    pub fn message(&self, s: impl Into<String>) {
        self.update(|t| t.message = s.into())
    }
    async fn run(&self) -> Result<PathBuf> {
        tokio::fs::create_dir_all(self.dir())
            .await
            .context("无法创建临时目录，请检查存储空间与权限")?;
        match self.task.source.kind {
            Kind::File if self.task.source.url.starts_with("quarkfs:") => {
                crate::quark::download(self).await
            }
            Kind::File if self.task.source.url.starts_with("baidufs:") => {
                crate::catalog::download(self).await
            }
            Kind::File => http::download(self).await,
            #[cfg(windows)]
            Kind::Media if self.task.imported => crate::imported::download(self).await,
            #[cfg(windows)]
            Kind::Media if self.task.chrome => crate::chrome::download(self).await,
            Kind::Media => media::download(self).await,
            Kind::Torrent => torrent::download(self).await,
            Kind::Browser => bail!("请在嗅探窗口中选择资源"),
        }
    }
    // Move within the same filesystem. Only one publisher holds this lock.
    pub fn publish(&self, file: &Path, name: &str) -> Result<PathBuf> {
        let _guard = self.engine.queue.lock().unwrap();
        let name = source::filename(name);
        let path = Path::new(&name);
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        let ext = path
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy()))
            .unwrap_or_default();
        for i in 0..10000 {
            let n = if i == 0 {
                name.clone()
            } else {
                format!("{stem} ({i}){ext}")
            };
            let out = self.task.folder.join(n);
            if out.try_exists()? {
                continue;
            }
            fs::rename(file, &out).context("无法保存下载文件")?;
            return Ok(out);
        }
        bail!("目录中同名文件过多")
    }
}
fn field<'a>(v: &'a Value, name: &str) -> &'a str {
    v.get(name).and_then(Value::as_str).unwrap_or("")
}
impl Engine {
    pub fn new(config: Config, runtime: tokio::runtime::Handle) -> Result<Arc<Self>> {
        fs::create_dir_all(&config.state)?;
        let file = config.state.join("queue.json");
        let mut queue: Queue = if file.exists() {
            serde_json::from_slice(&fs::read(file)?).context("任务记录损坏，请先备份 queue.json")?
        } else {
            Queue {
                tasks: vec![],
                output: config.output.clone(),
                limit: 3,
                running: HashMap::new(),
                warning: String::new(),
            }
        };
        for task in &mut queue.tasks {
            if matches!(
                task.status,
                Status::Running | Status::Queued | Status::Stopping
            ) {
                task.status = Status::Paused;
                task.message = "上次退出时未完成，点击继续".into();
            }
        }
        queue.limit = queue.limit.clamp(1, 6);
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::limited(10))
            .user_agent("takuDown/0.1 (https://github.com/Lightmeter30/takuDown)")
            .referer(false)
            .connect_timeout(Duration::from_secs(18))
            .read_timeout(Duration::from_secs(45))
            .build()?;
        Ok(Arc::new(Self {
            #[cfg(windows)]
            chrome: crate::chrome::Connections::new(&config.state),
            #[cfg(windows)]
            imported: crate::imported::Store::new(&config.state),
            config,
            baidu: Mutex::new(String::new()),
            quark: Mutex::new(SessionData::default()),
            queue: Mutex::new(queue),
            runtime,
            client,
        }))
    }
    fn save(&self, q: &mut Queue) {
        let write = || -> Result<()> {
            let p = self.config.state.join("queue.tmp");
            let mut disk = serde_json::to_value(&*q)?;
            for t in disk["tasks"].as_array_mut().unwrap() {
                if t["status"] == "done" {
                    t["url"] = json!("")
                }
                #[cfg(windows)]
                if t["chrome"] == true || t["imported"] == true {
                    t.as_object_mut().unwrap().remove("buffered_percent");
                    t["url"] = json!(crate::chrome::input::persisted(
                        t["url"].as_str().unwrap_or_default()
                    ));
                }
            }
            fs::write(&p, serde_json::to_vec(&disk)?)?;
            fs::rename(p, self.config.state.join("queue.json"))?;
            Ok(())
        };
        q.warning = write()
            .err()
            .map(|e| format!("任务记录写入失败，退出后可能无法恢复。{e}"))
            .unwrap_or_default()
    }
    fn schedule(self: &Arc<Self>, q: &mut Queue) {
        while q.running.len() < q.limit {
            let Some(t) = q.tasks.iter_mut().find(|t| t.status == Status::Queued) else {
                break;
            };
            t.status = Status::Running;
            t.message = "正在连接".into();
            let id = t.id;
            let cancel = CancellationToken::new();
            q.running.insert(id, cancel.clone());
            let job = Job {
                engine: self.clone(),
                task: t.clone(),
                cancel: cancel.clone(),
            };
            let engine = self.clone();
            self.runtime.spawn(async move {
                let dir = job.dir();
                let result = tokio::spawn(async move { job.run().await })
                    .await
                    .unwrap_or_else(|_| Err(anyhow::anyhow!("任务异常中断")));
                if result.is_ok() {
                    let _ = tokio::fs::remove_dir_all(dir).await;
                }
                let mut q = engine.queue.lock().unwrap();
                q.running.remove(&id);
                if let Some(t) = q.tasks.iter_mut().find(|t| t.id == id) {
                    match result {
                        Ok(path) => {
                            t.status = Status::Done;
                            t.source.name = path
                                .file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .into();
                            t.path = Some(path);
                            t.source.url.clear();
                            t.session = SessionData::default();
                            t.message = if t.hash.is_empty() {
                                "下载完成"
                            } else {
                                "SHA-256 校验通过"
                            }
                            .into();
                        }
                        Err(_) if cancel.is_cancelled() => {
                            t.status = Status::Paused;
                            t.message = "已暂停".into();
                        }
                        Err(e) => {
                            t.status = Status::Failed;
                            t.message = error_message(&e);
                        }
                    }
                }
                engine.schedule(&mut q);
            });
        }
        self.save(q)
    }
    pub fn request(self: &Arc<Self>, v: Value) -> Result<Value> {
        let action = field(&v, "action");
        #[cfg(windows)]
        if action == "cookieVault" {
            use crate::chrome::Site;
            let op = field(&v, "op");
            if op == "get" {
                return Ok(self.imported.info());
            }
            let site = Site::key(field(&v, "site"))?;
            let mut q = self.queue.lock().unwrap();
            match op {
                "import" => self
                    .imported
                    .import(Path::new(field(&v, "nativePath")), site)?,
                "remove" => {
                    self.imported.remove(site)?;
                    let Queue { running, tasks, .. } = &mut *q;
                    for t in tasks
                        .iter_mut()
                        .filter(|t| t.imported && Site::from_source(&t.source) == Some(site))
                    {
                        if let Some(cancel) = running.get(&t.id) {
                            t.status = Status::Stopping;
                            cancel.cancel();
                        } else if t.status == Status::Queued {
                            t.status = Status::Paused;
                            t.message = "本机 Cookie 已删除，请重新导入后继续".into();
                        }
                    }
                    self.schedule(&mut q);
                }
                _ => bail!("未知的 Cookie 操作"),
            }
            return Ok(self.imported.info());
        }
        #[cfg(windows)]
        if action == "chrome" {
            use crate::chrome::Site;
            let op = field(&v, "op");
            if op == "get" {
                return Ok(json!(self.chrome.get()));
            }
            let site = Site::key(field(&v, "site"))?;
            if op == "connect" {
                self.runtime.block_on(crate::chrome::verify(
                    site,
                    &self.config.tools,
                    self.chrome.get(),
                ))?;
                return Ok(json!(self.chrome.set(site, true)?));
            }
            ensure!(op == "disconnect", "未知的 Chrome 操作");
            let mut q = self.queue.lock().unwrap();
            let access = self.chrome.set(site, false)?;
            let Queue { running, tasks, .. } = &mut *q;
            for t in tasks
                .iter_mut()
                .filter(|t| t.chrome && Site::from_source(&t.source) == Some(site))
            {
                if let Some(cancel) = running.get(&t.id) {
                    t.status = Status::Stopping;
                    cancel.cancel();
                } else if t.status == Status::Queued {
                    t.status = Status::Paused;
                    t.message = "已断开 Chrome 连接".into();
                }
            }
            self.schedule(&mut q);
            return Ok(json!(access));
        }
        if action == "catalog" {
            return self.runtime.block_on(crate::catalog::query(self, &v));
        }
        if action == "disconnect" {
            self.baidu.lock().unwrap().clear();
            *self.quark.lock().unwrap() = SessionData::default();
            if v["forgetSessions"] == true {
                for task in &mut self.queue.lock().unwrap().tasks {
                    task.session = SessionData::default();
                }
            }
            return Ok(json!(true));
        }
        if action == "parse" {
            let mut result = vec![];
            let links = source::extract(field(&v, "text"));
            ensure!(
                !links.is_empty(),
                "未找到有效链接，请粘贴分享文本、网址或磁力链接"
            );
            for s in links {
                let mut parsed = serde_json::to_value(source::parse(&s, field(&v, "mode"))?)?;
                parsed["input"] = json!(s);
                result.push(parsed)
            }
            return Ok(json!(result));
        }
        let mut q = self.queue.lock().unwrap();
        match action {
            "list" => {
                let mut data = serde_json::to_value(&*q)?;
                for t in data["tasks"].as_array_mut().unwrap() {
                    t.as_object_mut().unwrap().remove("url");
                }
                data["warning"] = json!(q.warning);
                data["media"] = json!(media::available(&self.config));
                data["active"] = json!(q.running.len());
                return Ok(data);
            }
            "settings" => {
                if let Some(limit) = v["limit"].as_u64() {
                    q.limit = limit.clamp(1, 6) as usize
                }
                #[cfg(not(target_os = "android"))]
                if let Some(folder) = v["folder"].as_str() {
                    let path = PathBuf::from(folder);
                    ensure!(
                        path.is_absolute() && path.is_dir(),
                        "请先选择已有的下载文件夹"
                    );
                    q.output = path;
                }
            }
            "add" | "localTorrent" => {
                let id = Uuid::new_v4();
                let mut src = if let Some(fid) = v["fid"].as_str() {
                    ensure!(crate::quark::valid_id(fid), "无效的网盘文件编号");
                    Source {
                        url: format!("quarkfs:{fid}"),
                        name: source::filename(field(&v, "name")),
                        kind: Kind::File,
                        site: "夸克网盘".into(),
                    }
                } else if let Some(fsid) = v["fsid"].as_str() {
                    let num = fsid.parse::<u64>().context("网盘文件编号无效")?;
                    Source {
                        url: format!("baidufs:{num}"),
                        name: source::filename(field(&v, "name")),
                        kind: Kind::File,
                        site: "百度网盘 API".into(),
                    }
                } else if action == "localTorrent" {
                    let p = Path::new(field(&v, "path"));
                    ensure!(
                        p.is_file() && p.metadata()?.len() <= 16 * 1024 * 1024,
                        "请选择小于 16 MiB 的种子文件"
                    );
                    fs::copy(p, self.config.state.join(format!("{id}.torrent")))?;
                    Source {
                        url: String::new(),
                        name: source::filename(field(&v, "name")),
                        kind: Kind::Torrent,
                        site: "BitTorrent".into(),
                    }
                } else {
                    source::parse(field(&v, "url"), field(&v, "mode"))?
                };
                ensure!(src.kind != Kind::Browser, "请先在嗅探窗口中选择资源");
                ensure!(
                    src.url.is_empty()
                        || !q.tasks.iter().any(|t| t.source.url == src.url
                            && t.source.kind == src.kind
                            && matches!(
                                t.status,
                                Status::Running | Status::Queued | Status::Stopping
                            )),
                    "该链接正在下载"
                );
                let custom = src.kind == Kind::File && !field(&v, "name").trim().is_empty();
                if custom {
                    src.name = source::filename(field(&v, "name"))
                }
                let hash = field(&v, "hash").trim().to_lowercase();
                ensure!(
                    hash.is_empty()
                        || src.kind == Kind::File
                            && hash.len() == 64
                            && hash.bytes().all(|b| b.is_ascii_hexdigit()),
                    "仅直链文件支持 64 位 SHA-256 校验值"
                );
                let mut session: SessionData = serde_json::from_value(v.clone())?;
                if matches!(field(&v, "shareSite"), "douyin" | "kuaishou") && src.kind == Kind::File
                {
                    src.site = if v["shareSite"] == "douyin" {
                        "抖音"
                    } else {
                        "快手"
                    }
                    .into();
                    session.agent = crate::share::MOBILE_AGENT.to_owned();
                }
                #[cfg(windows)]
                let (imported, chrome) = {
                    let mode = field(&v, "mode");
                    let in_app = v.get("session").is_some();
                    let imported = self.imported.route(&src, mode, in_app)?;
                    let chrome = !imported && self.chrome.route(&src, mode, in_app)?;
                    if imported || chrome {
                        session = SessionData::default();
                    }
                    (imported, chrome)
                };
                let task = Task {
                    id,
                    #[cfg(windows)]
                    imported,
                    #[cfg(windows)]
                    chrome,
                    #[cfg(windows)]
                    buffered_percent: None,
                    source: src,
                    status: Status::Queued,
                    done: 0,
                    total: None,
                    message: "等待空闲位置".into(),
                    path: None,
                    threads: v["threads"].as_u64().unwrap_or(6).clamp(1, 16) as usize,
                    quality: field(&v, "quality").to_owned(),
                    hash,
                    custom,
                    folder: q.output.clone(),
                    session,
                };
                q.tasks.push(task);
                self.schedule(&mut q);
                return Ok(json!(id));
            }
            "pause" | "pauseAll" | "resume" | "resumeAll" | "remove" | "clear" | "reveal"
            | "link" => {
                let id = field(&v, "id").parse::<Uuid>().ok();
                if action == "clear" {
                    q.tasks.retain(|t| t.status != Status::Done)
                } else if action == "remove" {
                    let id = id.context("缺少任务编号")?;
                    ensure!(!q.running.contains_key(&id), "请先暂停任务");
                    if let Some(i) = q.tasks.iter().position(|t| t.id == id) {
                        let t = q.tasks.remove(i);
                        let dir = t.folder.join(".takudown").join(id.to_string());
                        let _ = fs::remove_file(self.config.state.join(format!("{id}.torrent")));
                        self.runtime.spawn(async move {
                            let _ = tokio::fs::remove_dir_all(dir).await;
                        });
                    }
                } else {
                    let Queue { running, tasks, .. } = &mut *q;
                    for t in tasks
                        .iter_mut()
                        .filter(|t| action.ends_with("All") || Some(t.id) == id)
                    {
                        match action {
                            "reveal" => return Ok(json!(t.path.as_ref().unwrap_or(&t.folder))),
                            "link" => return Ok(json!(t.source.url)),
                            "pause" | "pauseAll" => {
                                if let Some(c) = running.get(&t.id) {
                                    t.status = Status::Stopping;
                                    c.cancel()
                                } else if t.status == Status::Queued {
                                    t.status = Status::Paused;
                                    t.message = "已暂停".into()
                                }
                            }
                            _ if t.status == Status::Paused || t.status == Status::Failed => {
                                #[cfg(windows)]
                                if action == "resume" && v["useImported"] == true {
                                    ensure!(
                                        self.imported.route(&t.source, "auto", false)?,
                                        "请先在设置中导入对应网站的 Cookie"
                                    );
                                    t.chrome = false;
                                    t.imported = true;
                                    t.session = SessionData::default();
                                } else if action == "resume" && v["useChrome"] == true {
                                    ensure!(
                                        self.chrome.route(&t.source, "auto", false)?,
                                        "请先在设置中连接对应网站"
                                    );
                                    t.chrome = true;
                                    t.imported = false;
                                    t.session = SessionData::default();
                                }
                                t.status = Status::Queued;
                                t.message = "等待空闲位置".into()
                            }
                            _ => (),
                        }
                    }
                }
            }
            _ => bail!("无法识别的操作"),
        }
        self.schedule(&mut q);
        Ok(json!(true))
    }
}
fn error_message(e: &anyhow::Error) -> String {
    if let Some(net) = e.downcast_ref::<reqwest::Error>() {
        if let Some(status) = net.status() {
            return format!("服务器返回 HTTP {status}，请检查链接和登录状态");
        }
        return if net.is_timeout() {
            "连接超时，请检查网络并重试"
        } else {
            "网络请求失败，请检查网络、证书或代理设置"
        }
        .into();
    }
    e.to_string().chars().take(300).collect()
}
