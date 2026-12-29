use crate::{engine::Job, http, source::filename};
use anyhow::{bail, ensure, Context, Result};
use librqbit::{AddTorrent, AddTorrentOptions, AddTorrentResponse, Session, SessionOptions};
use std::{path::PathBuf, sync::Arc, time::Duration};
use tokio::{
    fs,
    time::{sleep, timeout},
};

async fn receive(j: &Job, session: &Arc<Session>) -> Result<String> {
    let cache = j.engine.config.state.join(format!("{}.torrent", j.task.id));
    let input = if cache.is_file() {
        AddTorrent::from_bytes(fs::read(&cache).await?)
    } else if j.task.source.url.starts_with("magnet:") {
        AddTorrent::from_url(j.task.source.url.clone())
    } else {
        let mut r = http::request(j)?.send().await?.error_for_status()?;
        let mut buf = Vec::new();
        while let Some(chunk) = r.chunk().await? {
            ensure!(
                buf.len() + chunk.len() <= 16 * 1024 * 1024,
                "种子超过 16 MiB"
            );
            buf.extend_from_slice(&chunk)
        }
        AddTorrent::from_bytes(buf)
    };
    let output = j.dir().join("files").to_string_lossy().into_owned();
    let meta = timeout(
        Duration::from_secs(150),
        session.add_torrent(
            input,
            Some(AddTorrentOptions {
                list_only: true,
                output_folder: Some(output.clone()),
                ..Default::default()
            }),
        ),
    )
    .await
    .context("磁力链接元数据获取超时，请检查是否有可用节点")??;
    let AddTorrentResponse::ListOnly(meta) = meta else {
        bail!("种子读取失败")
    };
    let title = meta
        .info
        .name
        .as_ref()
        .map(|s| filename(&String::from_utf8_lossy(s.as_ref())))
        .unwrap_or_else(|| j.task.source.name.clone());
    let mut total = 0u64;
    for f in meta.info.iter_file_details()? {
        ensure!(
            !f.attrs().symlink && f.symlink_path.is_none(),
            "不支持包含符号链接的种子"
        );
        for c in f.filename.iter_components() {
            let c = c?;
            ensure!(
                !c.is_empty() && !c.contains(':') && c != "." && c != ".." && !c.contains('\0'),
                "不安全的种子路径"
            );
            #[cfg(windows)]
            ensure!(
                filename(c.trim_start_matches('.')) == c.trim_start_matches('.')
                    && !c.ends_with([' ', '.']),
                "种子含 Windows 不支持的文件名"
            );
        }
        total = total.checked_add(f.len).context("种子文件过大")?;
    }
    ensure!(total > 0, "种子为空");
    if !cache.exists() {
        fs::write(&cache, &meta.torrent_bytes).await?
    }
    j.update(|t| {
        t.source.name = title.clone();
        t.total = Some(total);
        t.message = "正在校验已有数据".into()
    });
    let h = session
        .add_torrent(
            AddTorrent::from_bytes(meta.torrent_bytes),
            Some(AddTorrentOptions {
                output_folder: Some(output),
                initial_peers: Some(meta.seen_peers),
                overwrite: true,
                ..Default::default()
            }),
        )
        .await?
        .into_handle()
        .context("无法创建 BT 任务")?;
    loop {
        let stats = h.stats();
        if let Some(err) = stats.error {
            bail!("BT 下载失败：{err}")
        }
        j.update(|t| {
            t.done = stats.progress_bytes;
            if let Some(live) = stats.live {
                t.message = format!("已连接 {} 个节点", live.snapshot.peer_stats.live)
            }
        });
        if stats.finished {
            break;
        }
        sleep(Duration::from_millis(500)).await;
    }
    Ok(title)
}
pub async fn download(j: &Job) -> Result<PathBuf> {
    j.message("正在获取种子信息");
    let session = Session::new_with_opts(
        j.dir(),
        SessionOptions {
            disable_dht: j.engine.config.disable_dht,
            disable_dht_persistence: true,
            enable_upnp_port_forwarding: false,
            ..Default::default()
        },
    )
    .await?;
    let result = tokio::select! {
        _=j.cancel.cancelled()=>Err(anyhow::anyhow!("暂停")),
        res=receive(j,&session)=>res
    };
    session.stop().await;
    drop(session);
    let title = result?;
    let out = j.publish(&j.dir().join("files"), &title)?;
    let _ = fs::remove_file(j.engine.config.state.join(format!("{}.torrent", j.task.id))).await;
    Ok(out)
}
