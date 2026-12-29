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

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn range_resume_across_restarts() {
    let dir = TempDir::new().unwrap();
    let engine = create(&dir);
    let bytes = Bytes::from((0..3_200_000).map(|i| (i % 237) as u8).collect::<Vec<_>>());
    let content = bytes.clone();
    let ranges = Arc::new(Mutex::new(Vec::<(usize, usize)>::new()));
    let seen = ranges.clone();
    let app = Router::new().route(
        "/data",
        get(move |headers: HeaderMap| {
            let bytes = content.clone();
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
                    .header("etag", "\"id1\"")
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
    let engine = create(&dir);
    assert_eq!(tasks(&engine)[0]["status"], "paused");
    engine.request(json!({"action":"resume","id":id})).unwrap();
    let t = until(&engine, 0, |t| t["status"] == "done").await;
    assert_eq!(t["name"], "测试.bin");
    assert_eq!(fs::read(output(&t)).unwrap(), bytes);
    assert!(ranges
        .lock()
        .unwrap()
        .iter()
        .any(|(a, _)| *a > 0 && *a < 800_000));
    assert!(!fs::read_to_string(dir.path().join("state/queue.json"))
        .unwrap()
        .contains("/data"));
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
    torrent.extend_from_slice(b"7:privatei1eee");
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
    session.stop().await;
    assert_eq!(fs::read(output(&t).join("demo.bin")).unwrap(), bytes);
}
