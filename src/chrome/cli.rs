//! The only browser interface is the installed chrome-devtools CLI. We do not
//! open a debug socket, inspect browser profiles, or enable remote debugging.
use super::Site;
use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;
use std::{
    env,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{process::Command, time::timeout};

const UNAVAILABLE: &str = "无法连接现有 Chrome。请打开浏览器并在 Chrome 中允许本机连接，再重试";
const MISSING: &str = "未找到 Chrome 连接组件。请完整解压 Windows 完整版，保留 tools 文件夹";
const MAX_REPLY: usize = 8 * 1024 * 1024;

pub(super) struct Cli {
    program: PathBuf,
    script: Option<PathBuf>,
}
#[derive(Deserialize)]
struct Pages {
    pages: Vec<Page>,
}
#[derive(Deserialize)]
pub(super) struct Page {
    pub id: u64,
    pub url: String,
    #[serde(default)]
    selected: bool,
}

fn find_cli(tools: &Path) -> Result<Cli> {
    let bundle = tools.join("chrome");
    let program = bundle.join("node.exe");
    let entry = bundle.join("package/out/Default/gen/src/bin/chrome-devtools.js");
    if program.is_file() && entry.is_file() {
        return Ok(Cli {
            program,
            script: Some(entry),
        });
    }
    let path = env::var_os("PATH").context(MISSING)?;
    let dirs = env::split_paths(&path)
        .filter(|p| p.is_absolute())
        .collect::<Vec<_>>();
    for dir in &dirs {
        let exe = dir.join("chrome-devtools.exe");
        if exe.is_file() {
            return Ok(Cli {
                program: exe,
                script: None,
            });
        }
        // Invoke the same CLI entry as npm's Windows shim, without cmd.exe:
        // no shell interpolation, no execution-policy change, no 8 KiB limit.
        let script =
            dir.join("node_modules/chrome-devtools-mcp/out/Default/gen/src/bin/chrome-devtools.js");
        if dir.join("chrome-devtools.cmd").is_file() && script.is_file() {
            let node = std::iter::once(dir)
                .chain(dirs.iter())
                .map(|p| p.join("node.exe"))
                .find(|p| p.is_file())
                .context(MISSING)?;
            return Ok(Cli {
                program: node,
                script: Some(script),
            });
        }
    }
    bail!(MISSING)
}

fn parse_message<T: serde::de::DeserializeOwned>(raw: &str) -> Result<T> {
    #[derive(Deserialize)]
    struct Reply {
        message: String,
    }
    let invalid = "Chrome 未返回有效的媒体数据。请保持页面打开并重试";
    let msg = serde_json::from_str::<Reply>(raw)
        .ok()
        .context(invalid)?
        .message;
    let (_, json) = msg.split_once("```json\n").context(invalid)?;
    let (json, _) = json.rsplit_once("\n```").context(invalid)?;
    serde_json::from_str(json).ok().context(invalid)
}

impl Cli {
    async fn call(&self, args: &[&str]) -> Result<String> {
        let mut cmd = Command::new(&self.program);
        if let Some(script) = &self.script {
            cmd.arg(script);
        }
        cmd.args(args)
            .creation_flags(0x08000000)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .stdout(Stdio::piped())
            .kill_on_drop(true);
        let out = timeout(Duration::from_secs(40), cmd.output())
            .await
            .context("Chrome 响应超时。请在浏览器中确认连接提示后重试")?
            .context(UNAVAILABLE)?;
        // Neither the page list nor an error from the CLI may reach app logs.
        ensure!(
            (out.status.success()
                || (args == ["status"]
                    && String::from_utf8_lossy(&out.stdout).contains("daemon is not running")))
                && out.stdout.len() <= MAX_REPLY,
            "{UNAVAILABLE}"
        );
        String::from_utf8(out.stdout).ok().context(UNAVAILABLE)
    }
    pub async fn connect(tools: &Path) -> Result<Self> {
        let cli = find_cli(tools)?;
        let mut status = cli.call(&["status"]).await?;
        if status.contains("daemon is not running") {
            let help = cli.call(&["start", "--help"]).await?;
            let mut args = vec!["start", "--autoConnect", "--no-usage-statistics"];
            if help.contains("--slim") {
                args.push("--slim");
            }
            cli.call(&args).await?;
            status = cli.call(&["status"]).await?;
        }
        ensure!(
            is_auto(&status),
            "Chrome 工具当前并非自动连接模式。请先检查连接模式，应用不会切换浏览器"
        );
        Ok(cli)
    }
    pub async fn pages(&self) -> Result<Vec<Page>> {
        let data = self.call(&["list_pages", "--output-format=json"]).await?;
        Ok(serde_json::from_str::<Pages>(&data)
            .ok()
            .context(UNAVAILABLE)?
            .pages)
    }
    pub async fn evaluate<T: serde::de::DeserializeOwned>(
        &self,
        id: u64,
        script: &str,
    ) -> Result<T> {
        ensure!(script.len() < 26_000, "分享链接过长，请重新复制分享链接");
        let raw = self
            .call(&[
                "evaluate_script",
                script.trim().trim_end_matches(';'),
                "--pageId",
                &id.to_string(),
                "--output-format=json",
            ])
            .await?;
        parse_message(&raw)
    }
    pub async fn navigate(&self, id: u64, target: &str, init: &str) -> Result<()> {
        self.call(&[
            "navigate_page",
            &id.to_string(),
            "--type",
            "url",
            "--url",
            target,
            "--initScript",
            init,
            "--handleBeforeUnload",
            "dismiss",
            "--timeout",
            "27000",
            "--output-format=json",
        ])
        .await?;
        Ok(())
    }
    pub async fn authorized_page(
        &self,
        site: Site,
        preferred: Option<&str>,
        access: super::Access,
    ) -> Result<u64> {
        let prefix = format!("{}/", site.origin());
        let mut tabs = self.pages().await?;
        // A previously enabled site can open a missing homepage. Never inspect
        // or navigate an unrelated tab, or launch a browser in another mode.
        let other = match site {
            Site::Youtube => Site::Xiaohongshu,
            Site::Xiaohongshu => Site::Youtube,
        };
        let other_prefix = format!("{}/", other.origin());
        let from = tabs
            .iter()
            .find(|t| access.enabled(other) && t.url.starts_with(&other_prefix))
            .map(|t| t.id);
        tabs.retain(|tab| tab.url.starts_with(&prefix));
        let opening = tabs.is_empty() && from.is_some();
        if let Some(id) = from.filter(|_| tabs.is_empty()) {
            let open=format!("()=>{{if(location.origin!=='{}')return false;window.open('{}','_blank','noopener,noreferrer');return true;}}",other.origin(),prefix);
            ensure!(
                self.evaluate::<bool>(id, &open).await?,
                "请打开对应网站再重试"
            );
            for _ in 0..8 {
                tokio::time::sleep(Duration::from_millis(500)).await;
                tabs = self.pages().await?;
                tabs.retain(|t| t.url.starts_with(&prefix));
                if !tabs.is_empty() {
                    break;
                }
            }
        }
        tabs.sort_by_key(|tab| {
            let matches = preferred.is_some_and(|id| {
                super::input::post_id(&tab.url).is_some_and(|candidate| candidate == id)
            });
            (!matches, !tab.selected)
        });
        ensure!(
            !tabs.is_empty(),
            "请在当前 Chrome 中打开 {} 并登录，再重试",
            site.name()
        );
        let probe =
            include_str!("../../windows/chrome/connect.js").replace("__ORIGIN__", site.origin());
        let mut logged_out = false;
        for attempt in 0..if opening { 10 } else { 2 } {
            if attempt > 0 {
                tokio::time::sleep(Duration::from_millis(850)).await;
            }
            for page in tabs.iter().take(8) {
                match self.evaluate::<String>(page.id, &probe).await?.as_str() {
                    "ready" => return Ok(page.id),
                    "login" => logged_out = true,
                    _ => {}
                }
            }
            if logged_out && (!opening || attempt > 1) {
                break;
            }
        }
        if logged_out {
            bail!("请先在 Chrome 中登录 {}，再重试", site.name());
        }
        bail!(
            "未能确认 {} 登录。请在 Chrome 中打开该站点首页并等待加载完成",
            site.name()
        )
    }
}

fn is_auto(status: &str) -> bool {
    status.contains("daemon is running")
        && status
            .lines()
            .find_map(|line| line.trim().strip_prefix("args="))
            .and_then(|args| serde_json::from_str::<Vec<String>>(args).ok())
            .is_some_and(|args| {
                args.iter().any(|s| {
                    matches!(
                        s.as_str(),
                        "--auto-connect"
                            | "--autoConnect"
                            | "--auto-connect=true"
                            | "--autoConnect=true"
                    )
                })
            })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_other_browser_modes() {
        assert!(is_auto(
            "cli daemon is running.\nargs=[\"--viaCli\",\"--auto-connect\"]"
        ));
        assert!(!is_auto(
            "cli daemon is running.\nargs=[\"--auto-connect=false\"]"
        ));
        assert!(!is_auto("cli daemon is running.\nargs=[\"--isolated\"]"));
    }
    #[test]
    fn ignores_console_output() {
        let reply =
            serde_json::json!({"message":"Result:\n```json\n\"ready\"\n```","console":["private"]});
        assert_eq!(
            parse_message::<String>(&reply.to_string()).unwrap(),
            "ready"
        );
        let err = parse_message::<String>("sensitive text").unwrap_err();
        assert!(!err.to_string().contains("sensitive"));
    }
}
