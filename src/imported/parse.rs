//! Only user-selected export files. This module does not read browser profiles.
use super::Site;
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fmt::Write,
    time::{SystemTime, UNIX_EPOCH},
};
use zeroize::{Zeroize, Zeroizing};

const MAX_COOKIES: usize = 512;
#[derive(Serialize, Deserialize)]
pub(super) struct Cookie {
    domain: String,
    subdomains: bool,
    path: String,
    name: String,
    value: String,
    expires: u64,
}
impl Drop for Cookie {
    fn drop(&mut self) {
        self.value.zeroize();
    }
}

pub(super) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn site(domain: &str) -> Option<Site> {
    match domain {
        "youtube.com" | "www.youtube.com" => Some(Site::Youtube),
        "xiaohongshu.com" | "www.xiaohongshu.com" => Some(Site::Xiaohongshu),
        _ => None,
    }
}
impl Cookie {
    pub(super) fn valid(&self, target: Site) -> bool {
        site(&self.domain) == Some(target)
            && !self.name.is_empty()
            && self.name.len() <= 256
            && self
                .name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_|~".contains(&b))
            && self.value.len() <= 16384
            && self
                .value
                .bytes()
                .all(|b| b.is_ascii_graphic() && b != b';')
            && self.path.starts_with('/')
            && self.path.len() <= 1024
            && self.path.bytes().all(|b| b.is_ascii_graphic())
            && (!self.name.starts_with("__Host-") || (!self.subdomains && self.path == "/"))
    }
    pub(super) fn live(&self, time: u64) -> bool {
        self.expires == 0 || self.expires > time
    }
    fn applies(&self, host: &str, path: &str) -> bool {
        let domain = host == self.domain
            || self.subdomains
                && host
                    .strip_suffix(&self.domain)
                    .is_some_and(|s| s.ends_with('.'));
        domain
            && path.strip_prefix(&self.path).is_some_and(|rest| {
                rest.is_empty() || self.path.ends_with('/') || rest.starts_with('/')
            })
    }
}

pub(super) type Jar = Vec<Cookie>;
pub(super) fn netscape(jar: &Jar) -> Zeroizing<String> {
    let mut data = Zeroizing::new(String::from("# Netscape HTTP Cookie File\n"));
    for c in jar {
        // Never broaden the original domain or path. Login requests are HTTPS-only.
        let (dot, sub) = if c.subdomains {
            (".", "TRUE")
        } else {
            ("", "FALSE")
        };
        let _ = writeln!(
            data,
            "{dot}{}\t{sub}\t{}\tTRUE\t{}\t{}\t{}",
            c.domain, c.path, c.expires, c.name, c.value
        );
    }
    data
}
pub(super) fn for_note(jar: &Jar, path: &str) -> Result<Zeroizing<String>> {
    let mut matched = jar
        .iter()
        .filter(|c| c.applies("www.xiaohongshu.com", path))
        .collect::<Vec<_>>();
    matched.sort_by_key(|c| std::cmp::Reverse(c.path.len()));
    let mut header = Zeroizing::new(String::new());
    for c in matched {
        if !header.is_empty() {
            header.push_str("; ");
        }
        let _ = write!(header, "{}={}", c.name, c.value);
    }
    ensure!(
        !header.is_empty(),
        "导入的 Cookie 不适用于这篇小红书笔记，请重新导入对应网站的文件"
    );
    ensure!(
        header.len() <= 64 * 1024,
        "小红书 Cookie 过大，请只导入该网站的有效记录"
    );
    Ok(header)
}

fn epoch(raw: &str) -> Option<u64> {
    let number = raw.parse::<f64>().ok()?;
    if !number.is_finite() || (number < 0. && number != -1.) {
        return None;
    }
    if number == -1. || number == 0. {
        return Some(0);
    }
    let seconds = if number >= 1e12 {
        number / 1000.
    } else {
        number
    };
    (1.0..=253402300799.0)
        .contains(&seconds)
        .then_some(seconds as u64)
}
fn text_row(line: &str) -> Option<Cookie> {
    let line = line.strip_prefix("#HttpOnly_").unwrap_or(line);
    let cols: Vec<_> = line.split('\t').collect();
    if cols.len() != 7 {
        return None;
    }
    let domain = cols[0]
        .strip_prefix('.')
        .unwrap_or(cols[0])
        .to_ascii_lowercase();
    site(&domain)?;
    let subdomains = match cols[1].to_ascii_uppercase().as_str() {
        "TRUE" => true,
        "FALSE" => false,
        _ => return None,
    };
    if !matches!(cols[3].to_ascii_uppercase().as_str(), "TRUE" | "FALSE") {
        return None;
    }
    Some(Cookie {
        domain,
        subdomains,
        path: cols[2].to_owned(),
        name: cols[5].to_owned(),
        value: cols[6].to_owned(),
        expires: epoch(cols[4])?,
    })
}
fn json_row(row: &Value) -> Option<Cookie> {
    let host = row.get("domain")?.as_str()?;
    let domain = host.strip_prefix('.').unwrap_or(host).to_ascii_lowercase();
    site(&domain)?;
    if row.get("partitionKey").is_some_and(|k| !k.is_null()) || row["partitioned"] == true {
        return None;
    }
    let subdomains = row
        .get("hostOnly")
        .and_then(Value::as_bool)
        .map(|host| !host)
        .unwrap_or_else(|| host.starts_with('.'));
    let expiry = ["expirationDate", "expires", "expiration", "expiry"]
        .into_iter()
        .find_map(|k| row.get(k).filter(|v| !v.is_null()));
    let expires = match expiry {
        None => 0,
        Some(Value::Number(n)) => epoch(&n.to_string())?,
        Some(Value::String(s)) if s.eq_ignore_ascii_case("session") => 0,
        Some(Value::String(s)) => epoch(s)?,
        _ => return None,
    };
    Some(Cookie {
        domain,
        subdomains,
        path: row
            .get("path")
            .map_or(Some("/"), Value::as_str)?
            .to_string(),
        name: row.get("name")?.as_str()?.to_string(),
        value: row.get("value")?.as_str()?.to_string(),
        expires,
    })
}

pub(super) fn parse(data: &[u8], only: Site) -> Result<Jar> {
    let text = std::str::from_utf8(data)
        .ok()
        .context("请使用 UTF-8 的 Netscape cookies.txt 或 JSON 文件")?
        .trim_start_matches('\u{feff}')
        .trim_start_matches([' ', '\t', '\r', '\n']);
    let time = now();
    let mut entries = BTreeMap::new();
    let mut expired = false;
    let mut accept = |row: Cookie| -> Result<()> {
        let Some(target) = site(&row.domain) else {
            return Ok(());
        };
        if only != target || !row.valid(target) {
            return Ok(());
        }
        let www = match target {
            Site::Youtube => "www.youtube.com",
            Site::Xiaohongshu => "www.xiaohongshu.com",
        };
        if !row.subdomains && row.domain != www {
            return Ok(());
        }
        if !row.live(time) {
            expired = true;
            return Ok(());
        }
        let key = (row.domain.clone(), row.path.clone(), row.name.clone());
        entries.insert(key, row);
        ensure!(
            entries.len() <= MAX_COOKIES,
            "有效 Cookie 超过 512 条，请按站点分别导入"
        );
        Ok(())
    };
    if text.starts_with(['[', '{']) {
        let json: Value = serde_json::from_str(text)
            .ok()
            .context("无法解析 Cookie JSON，请选择完整的导出文件")?;
        let rows = json
            .as_array()
            .or_else(|| json.get("cookies")?.as_array())
            .context("JSON 需为 Cookie 数组或包含 cookies 数组")?;
        for row in rows.iter().filter_map(json_row) {
            accept(row)?;
        }
    } else {
        for row in text
            .lines()
            .filter(|s| !s.starts_with('#') || s.starts_with("#HttpOnly_"))
            .filter_map(text_row)
        {
            accept(row)?;
        }
    }
    if entries.is_empty() {
        if expired {
            bail!("匹配到的 Cookie 已过期，请重新登录网站后导出")
        }
        bail!("文件中没有所选网站的有效 Cookie，请确认网站和导出格式（Netscape TXT 或 JSON）")
    }
    Ok(entries.into_values().collect())
}
