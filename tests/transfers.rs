use axum::{
    body::{Body, Bytes},
    http::{HeaderMap, Response},
    routing::get,
    Router,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    convert::Infallible,
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
use takudown::{Config, Engine};
use tempfile::TempDir;
use tokio::{
    net::TcpListener,
    time::{sleep, timeout},
};

fn create(dir: &TempDir) -> Arc<Engine> {
    Engine::new(
        Config {
            state: dir.path().join("state"),
            output: dir.path().join("downloads"),
            tools: std::env::var_os("TD_TOOLS")
                .map(PathBuf::from)
                .unwrap_or_default(),
            native: PathBuf::new(),
            disable_dht: true,
        },
        tokio::runtime::Handle::current(),
    )
    .unwrap()
}
async fn serve(app: Router) -> String {
    let socket = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", socket.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
    url
}
fn tasks(e: &EngineRef) -> Vec<Value> {
    e.request(json!({"action":"list"})).unwrap()["tasks"]
        .as_array()
        .unwrap()
        .clone()
}
type EngineRef = Arc<Engine>;
async fn until(e: &EngineRef, i: usize, check: impl Fn(&Value) -> bool) -> Value {
    timeout(Duration::from_secs(30), async {
        loop {
            let t = tasks(e)[i].clone();
            if check(&t) {
                return t;
            }
            assert_ne!(t["status"], "failed", "{t}");
            sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timeout: {:?}", tasks(e)))
}
fn output(v: &Value) -> PathBuf {
    v["path"].as_str().unwrap().into()
}

#[cfg(windows)]
#[tokio::test]
async fn imported_session_routes_are_private_persistent_and_site_specific() {
    let dir = TempDir::new().unwrap();
    let state = dir.path().join("state");
    let export = dir.path().join("test-input.txt");
    let e = create(&dir);
    fs::write(
        &export,
        concat!(
            ".youtube.com\tTRUE\t/\tTRUE\t0\tsample\tSYNTHETIC_YT\n",
            ".xiaohongshu.com\tTRUE\t/\tTRUE\t0\tsample\tSYNTHETIC_XHS\n"
        ),
    )
    .unwrap();
    for site in ["youtube", "xiaohongshu"] {
        let result = e
            .request(json!({"action":"cookieVault","op":"import","site":site,"nativePath":export}))
            .unwrap();
        assert_eq!(result[site]["count"], 1);
        assert!(!result.to_string().contains("SYNTHETIC"));
    }
    drop(e);
    fs::remove_file(&export).unwrap();
    fs::write(
        state.join("chrome-sites.json"),
        br#"{"youtube":true,"xiaohongshu":true}"#,
    )
    .unwrap();
    let e = create(&dir);
    e.request(json!({"action":"settings","limit":1})).unwrap();
    let socket = TcpListener::bind("127.0.0.1:0").await.unwrap();
    e.request(
        json!({"action":"add","url":format!("http://{}/block",socket.local_addr().unwrap())}),
    )
    .unwrap();
    let mut ids = Vec::new();
    for (url,mode) in [
        ("https://youtu.be/abcdefghijk?si=PRIVATE_TEST","auto"),
        ("https://www.xiaohongshu.com/explore/0123456789abcdef01234567?xsec_token=SENSITIVE_TEST","auto"),
        ("https://youtu.be/abcdefghijX","media")
    ]{
        ids.push(e.request(json!({"action":"add","mode":mode,"url":url})).unwrap());
    }
    let rows = tasks(&e);
    for t in &rows[1..3] {
        assert_eq!(t["imported"], true);
        assert_eq!(t["chrome"], false);
    }
    assert_eq!(rows[3]["imported"], false);
    e.request(json!({"action":"pause","id":ids[2]})).unwrap();
    e.request(json!({"action":"resume","id":ids[2],"useImported":true}))
        .unwrap();
    assert_eq!(tasks(&e)[3]["imported"], true);
    let disk = fs::read_to_string(state.join("queue.json")).unwrap();
    for s in [
        "SYNTHETIC",
        "PRIVATE_TEST",
        "SENSITIVE_TEST",
        "xsec_token",
        "test-input.txt",
        "nativePath",
    ] {
        assert!(!disk.contains(s));
    }
    let removed = e
        .request(json!({"action":"cookieVault","op":"remove","site":"youtube"}))
        .unwrap();
    assert_eq!(removed["youtube"]["present"], false);
    assert_eq!(removed["xiaohongshu"]["count"], 1);
    let rows = tasks(&e);
    assert_eq!(rows[1]["status"], "paused");
    assert_eq!(rows[2]["status"], "queued");
    assert_eq!(rows[3]["status"], "paused");
    assert!(e
        .request(json!({"action":"resume","id":ids[0],"useImported":true}))
        .is_err());
    e.request(json!({"action":"pauseAll"})).unwrap();
}

#[cfg(windows)]
#[tokio::test]
async fn chrome_permissions_queue_and_redaction() {
    let dir = TempDir::new().unwrap();
    let state = dir.path().join("state");
    fs::create_dir_all(&state).unwrap();
    // Old observations alone must never authorize a browser connection.
    fs::write(
        state.join("chrome-login-status.json"),
        br#"{"youtube":"signed_in"}"#,
    )
    .unwrap();
    let status = json!({"action":"chrome","op":"get"});
    assert_eq!(
        create(&dir).request(status.clone()).unwrap()["youtube"],
        false
    );
    fs::write(
        state.join("chrome-sites.json"),
        br#"{"youtube":true,"xiaohongshu":true}"#,
    )
    .unwrap();
    let e = create(&dir);
    e.request(json!({"action":"settings","limit":1})).unwrap();
    // Occupy the one slot with a loopback request. No real browser is used.
    let socket = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/blocking", socket.local_addr().unwrap());
    e.request(json!({"action":"add","url":url})).unwrap();
    let link =
        "https://www.xiaohongshu.com/explore/0123456789abcdef01234567?xsec_token=SENSITIVE_TEST";
    e.request(json!({"action":"add","url":link,"mode":"auto"}))
        .unwrap();
    e.request(json!({"action":"add","url":"https://youtu.be/ABCDEFGHIJK?si=PRIVATE_TEST"}))
        .unwrap();
    let old = e
        .request(json!({"action":"add","url":"https://youtu.be/ABCDEFGHIJL","mode":"media"}))
        .unwrap();
    let rows = tasks(&e);
    assert_eq!(rows[1]["chrome"], true);
    assert_eq!(rows[2]["chrome"], true);
    assert_eq!(rows[3]["chrome"], false);
    e.request(json!({"action":"pause","id":old})).unwrap();
    e.request(json!({"action":"resume","id":old,"useChrome":true}))
        .unwrap();
    assert_eq!(tasks(&e)[3]["chrome"], true);
    e.request(json!({"action":"chrome","op":"disconnect","site":"youtube"}))
        .unwrap();
    let rows = tasks(&e);
    assert_eq!(rows[1]["status"], "queued");
    assert_eq!(rows[2]["status"], "paused");
    assert_eq!(rows[3]["status"], "paused");
    let disk = fs::read_to_string(state.join("queue.json")).unwrap();
    for secret in ["SENSITIVE_TEST", "PRIVATE_TEST", "xsec_token"] {
        assert!(!disk.contains(secret));
    }
    assert!(disk.contains("watch?v=ABCDEFGHIJK"));
    let restored = create(&dir);
    assert_eq!(
        restored.request(status).unwrap(),
        json!({"youtube":false,"xiaohongshu":true})
    );
    e.request(json!({"action":"pauseAll"})).unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn range_resume_across_restarts() {
    run_interrupted_transfer(false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn changed_validator_discards_previous_fragments() {
    run_interrupted_transfer(true).await;
}

async fn run_interrupted_transfer(change_version: bool) {
    use std::sync::atomic::{AtomicBool, Ordering};
    let dir = TempDir::new().unwrap();
    let engine = create(&dir);
    let bytes = Bytes::from((0..3_200_000).map(|i| (i % 237) as u8).collect::<Vec<_>>());
    let content = bytes.clone();
    let updated = Arc::new(AtomicBool::new(false));
    let server_version = updated.clone();
    let ranges = Arc::new(Mutex::new(Vec::<(usize, usize)>::new()));
    let seen = ranges.clone();
    let app = Router::new().route(
        "/data",
        get(move |headers: HeaderMap| {
            let version2 = server_version.load(Ordering::Acquire);
            let bytes = if change_version && !version2 {
                Bytes::from(vec![0xED; content.len()])
            } else {
                content.clone()
            };
            let ranges = seen.clone();
            async move {
                let range = headers["range"]
                    .to_str()
                    .unwrap()
                    .strip_prefix("bytes=")
                    .unwrap();
                let (a, b) = range.split_once('-').unwrap();
                let (a, b) = (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap());
                ranges.lock().unwrap().push((a, b));
                let len = bytes.len();
                let body = futures_util::stream::unfold((a, bytes), move |(i, data)| async move {
                    if i > b {
                        return None;
                    }
                    sleep(Duration::from_millis(12)).await;
                    let end = (i + 16_384).min(b + 1);
                    Some((Ok::<_, Infallible>(data.slice(i..end)), (end, data)))
                });
                Response::builder()
                    .status(206)
                    .header("etag", if version2 { "\"id2\"" } else { "\"id1\"" })
                    .header(
                        "content-disposition",
                        "attachment; filename*=UTF-8''%E6%B5%8B%E8%AF%95.bin",
                    )
                    .header("content-range", format!("bytes {a}-{b}/{len}"))
                    .body(Body::from_stream(body))
                    .unwrap()
            }
        }),
    );
    let url = serve(app).await;
    let id = engine
        .request(
            json!({"action":"add","url":format!("{url}/data"),"cookie":"SECRET_X=test","threads":4,
        "hash":format!("{:x}",Sha256::digest(&bytes))}),
        )
        .unwrap();
    until(&engine, 0, |t| t["done"].as_u64().unwrap() > 200_000).await;
    engine.request(json!({"action":"pause","id":id})).unwrap();
    until(&engine, 0, |t| t["status"] == "paused").await;
    assert!(ranges.lock().unwrap().len() >= 5);
    assert!(!fs::read_to_string(dir.path().join("state/queue.json"))
        .unwrap()
        .contains("SECRET_X"));
    drop(engine);
    ranges.lock().unwrap().clear();
    updated.store(change_version, Ordering::Release);
    let engine = create(&dir);
    assert_eq!(tasks(&engine)[0]["status"], "paused");
    engine.request(json!({"action":"resume","id":id})).unwrap();
    let t = until(&engine, 0, |t| t["status"] == "done").await;
    assert_eq!(t["name"], "测试.bin");
    assert_eq!(fs::read(output(&t)).unwrap(), bytes);
    let resumed_at_offset = ranges
        .lock()
        .unwrap()
        .iter()
        .any(|(a, _)| *a > 0 && *a < 800_000);
    assert_eq!(resumed_at_offset, !change_version);
    assert!(!fs::read_to_string(dir.path().join("state/queue.json"))
        .unwrap()
        .contains("/data"));
}

#[tokio::test(flavor = "multi_thread")]
async fn capture_cookie_stays_at_original_origin() {
    let dir = TempDir::new().unwrap();
    let e = create(&dir);
    let cdn = serve(Router::new().route(
        "/file",
        get(|h: HeaderMap| async move {
            if h.contains_key("cookie") {
                "unexpected cookie"
            } else {
                "clean download"
            }
        }),
    ))
    .await;
    let page = serve(Router::new().route(
        "/jump",
        get(move |h: HeaderMap| {
            let cdn = cdn.clone();
            async move {
                assert_eq!(h["cookie"], "example=local");
                axum::response::Redirect::temporary(&format!("{cdn}/file"))
            }
        }),
    ))
    .await;
    e.request(json!({"action":"add","url":format!("{page}/jump"),"cookie":"example=local"}))
        .unwrap();
    let t = until(&e, 0, |t| t["status"] == "done").await;
    assert_eq!(fs::read_to_string(output(&t)).unwrap(), "clean download");
}

#[tokio::test(flavor = "multi_thread")]
async fn fallback_integrity_and_collisions() {
    let dir = TempDir::new().unwrap();
    let e = create(&dir);
    let url = serve(
        Router::new()
            .route("/a", get(|| async { "hello" }))
            .route("/b", get(|| async { "world" }))
            .route(
                "/gate",
                get(|| async { axum::response::Html("<html>login</html>") }),
            ),
    )
    .await;
    e.request(json!({"action":"settings","limit":1})).unwrap();
    for path in ["a", "b"] {
        e.request(json!({"action":"add","name":"file.txt","url":format!("{url}/{path}")}))
            .unwrap();
    }
    for (i, content) in ["hello", "world"].iter().enumerate() {
        let t = until(&e, i, |t| t["status"] == "done").await;
        assert_eq!(&fs::read_to_string(output(&t)).unwrap(), content);
    }
    assert_eq!(tasks(&e)[1]["name"], "file (1).txt");
    e.request(json!({"action":"add","url":format!("{url}/b"),"hash":"0".repeat(64)}))
        .unwrap();
    e.request(json!({"action":"add","url":format!("{url}/gate")}))
        .unwrap();
    for i in 2..4 {
        until(&e, i, |t| t["status"] == "failed").await;
    }
    assert!(!dir.path().join("downloads/b").exists());
    e.request(json!({"action":"clear"})).unwrap();
    assert_eq!(tasks(&e).len(), 2);
    assert!(dir.path().join("downloads/file.txt").is_file());
}

#[tokio::test(flavor = "multi_thread")]
async fn reject_unexpected_response_and_follow_thunder() {
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    let dir = TempDir::new().unwrap();
    let e = create(&dir);
    let url = serve(
        Router::new()
            .route(
                "/broken",
                get(|headers: HeaderMap| async move {
                    if !headers.contains_key("range") {
                        return Response::builder()
                            .header("content-type", "image/webp")
                            .body(Body::from("fixture"))
                            .unwrap();
                    }
                    Response::builder()
                        .status(206)
                        .header("content-range", "bytes 5-5/15")
                        .body(Body::from("x"))
                        .unwrap()
                }),
            )
            .route(
                "/compressed",
                get(|| async { ([("content-encoding", "gzip")], "not the original") }),
            )
            .route("/sample", get(|| async { "hello world" })),
    )
    .await;
    for path in ["broken", "compressed"] {
        e.request(json!({"action":"add","url":format!("{url}/{path}")}))
            .unwrap();
    }
    for (i, reason) in ["分段探测", "压缩"].iter().enumerate() {
        let t = until(&e, i, |x| x["status"] == "failed").await;
        assert!(t["message"].as_str().unwrap().contains(reason));
        assert!(t["path"].is_null());
    }
    let wrapped = format!("thunder://{}", STANDARD.encode(format!("AA{url}/sampleZZ")));
    e.request(json!({"action":"add","url":wrapped})).unwrap();
    let t = until(&e, 2, |x| x["status"] == "done").await;
    assert_eq!(fs::read_to_string(output(&t)).unwrap(), "hello world");
    e.request(json!({"action":"add","url":format!("{url}/broken"),"threads":1}))
        .unwrap();
    let t = until(&e, 3, |x| x["status"] == "done").await;
    assert_eq!(t["name"], "broken.webp");
    assert_eq!(fs::read_to_string(output(&t)).unwrap(), "fixture");
}

#[tokio::test(flavor = "multi_thread")]
async fn cloud_sessions_do_not_persist() {
    let dir = TempDir::new().unwrap();
    let e = create(&dir);
    for data in [
        json!({"action":"add","name":"file","fsid":"1234"}),
        json!({"action":"add","name":"file","fid":"test_fid"}),
    ] {
        e.request(data).unwrap();
    }
    for i in 0..2 {
        until(&e, i, |x| x["status"] == "failed").await;
    }
    let saved = fs::read_to_string(dir.path().join("state/queue.json")).unwrap();
    assert!(saved.contains("baidufs:1234") && saved.contains("quarkfs:test_fid"));
    assert!(!saved.contains("access_token") && !saved.contains("cookie"));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "Requires bundled media tools and a local test video"]
async fn local_media() {
    let dir = TempDir::new().unwrap();
    let e = create(&dir);
    let bytes = fs::read(std::env::var("TD_VIDEO").unwrap()).unwrap();
    let url = serve(Router::new().route(
        "/test.mp4",
        get(move || {
            let b = bytes.clone();
            async move { ([("content-type", "video/mp4")], b) }
        }),
    ))
    .await;
    e.request(json!({"action":"add","mode":"media","url":format!("{url}/test.mp4")}))
        .unwrap();
    let t = until(&e, 0, |t| t["status"] == "done").await;
    assert_eq!(
        fs::read(output(&t)).unwrap(),
        fs::read(std::env::var("TD_VIDEO").unwrap()).unwrap()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn bittorrent_local_peer() {
    use librqbit::{AddTorrent, AddTorrentOptions, Session, SessionOptions};
    use sha1::Sha1;
    let dir = TempDir::new().unwrap();
    let seed = dir.path().join("seed");
    fs::create_dir(&seed).unwrap();
    let bytes = (0..1_110_000).map(|i| (i % 209) as u8).collect::<Vec<_>>();
    fs::write(seed.join("demo.bin"), &bytes).unwrap();
    let session = Session::new_with_opts(
        seed.clone(),
        SessionOptions {
            disable_dht: true,
            listen_port_range: Some(41520..41620),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let port = session.tcp_listen_port().unwrap();
    let tracker = serve(Router::new().route(
        "/announce",
        get(move || async move {
            let mut reply =
                b"d8:completei1e10:incompletei1e8:intervali5e5:peers6:\x7f\x00\x00\x01".to_vec();
            reply.extend_from_slice(&port.to_be_bytes());
            reply.push(b'e');
            reply
        }),
    ))
    .await
        + "/announce";
    let hashes: Vec<u8> = bytes
        .chunks(65536)
        .flat_map(|c| Sha1::digest(c).to_vec())
        .collect();
    let mut torrent = format!(
        "d8:announce{}:{}4:infod6:lengthi{}e4:name8:demo.bin12:piece lengthi65536e6:pieces{}:",
        tracker.len(),
        tracker,
        bytes.len(),
        hashes.len()
    )
    .into_bytes();
    torrent.extend(hashes);
    // The seed must be permitted to share metadata. DHT is disabled on both
    // ends so all peer discovery stays on the loopback tracker.
    torrent.extend_from_slice(b"ee");
    let path = dir.path().join("test.torrent");
    fs::write(&path, &torrent).unwrap();
    let handle = session
        .add_torrent(
            AddTorrent::from_bytes(torrent),
            Some(AddTorrentOptions {
                overwrite: true,
                disable_trackers: true,
                output_folder: Some(seed.to_string_lossy().into_owned()),
                ..Default::default()
            }),
        )
        .await
        .unwrap()
        .into_handle()
        .unwrap();
    timeout(Duration::from_secs(10), handle.wait_until_completed())
        .await
        .unwrap()
        .unwrap();
    let e = create(&dir);
    e.request(json!({"action":"localTorrent","path":path,"name":"test.torrent"}))
        .unwrap();
    let t = until(&e, 0, |t| t["status"] == "done").await;
    assert_eq!(fs::read(output(&t).join("demo.bin")).unwrap(), bytes);

    // A fresh job has to discover the seed and fetch metadata over the wire.
    let mut magnet = url::Url::parse("magnet:?").unwrap();
    magnet
        .query_pairs_mut()
        .append_pair(
            "xt",
            &format!("urn:btih:{}", handle.info_hash().as_string()),
        )
        .append_pair("tr", &tracker);
    e.request(json!({"action":"add","url":magnet.as_str()}))
        .unwrap();
    let t = until(&e, 1, |t| t["status"] == "done").await;
    assert_eq!(fs::read(output(&t).join("demo.bin")).unwrap(), bytes);
    session.stop().await;
}
