use super::*;
use Site::{Xiaohongshu, Youtube};

const EXPORT: &str = concat!(
    "\u{feff}# Netscape HTTP Cookie File\r\n",
    "#HttpOnly_.youtube.com\tTRUE\t/\tTRUE\t0\tsample\tTEST_COOKIE_Y1\r\n",
    ".youtube.com\tTRUE\t/\tTRUE\t0\tsample\tTEST_COOKIE_Y2\r\n",
    "www.youtube.com\tFALSE\t/watch\tTRUE\t4102444800\twatch\tTEST_VIDEO\r\n",
    ".youtube.com\tTRUE\t/\tTRUE\t123\told\tOLD_SAMPLE\r\n",
    ".youtube.com.example\tTRUE\t/\tTRUE\t0\tother\tTEST_FAKE\r\n",
    ".google.com\tTRUE\t/\tTRUE\t0\taccount\tGLOBAL_SAMPLE\r\n",
    ".xiaohongshu.com\tTRUE\t/\tTRUE\t0\texample\tTEST_COOKIE_X\r\n"
);

#[test]
fn netscape_scoping_expiration_and_duplicate_replacement() {
    let jar = parse::parse(EXPORT.as_bytes(), Youtube).unwrap();
    let rendered = parse::netscape(&jar);
    assert_eq!(jar.len(), 2);
    assert!(rendered.contains("TEST_COOKIE_Y2") && rendered.contains("TEST_VIDEO"));
    for secret in [
        "TEST_COOKIE_Y1",
        "TEST_COOKIE_X",
        "TEST_FAKE",
        "OLD_SAMPLE",
        "GLOBAL_SAMPLE",
    ] {
        assert!(!rendered.contains(secret));
    }
    assert_eq!(parse::parse(rendered.as_bytes(), Youtube).unwrap().len(), 2);
    assert!(
        parse::parse(b".youtube.com\tTRUE\t/\tTRUE\t12\tname\texpired", Youtube)
            .err()
            .unwrap()
            .to_string()
            .contains("过期")
    );
    assert!(parse::parse(
        b".www.youtube.com\tTRUE\t/\tTRUE\t0\t__Host-wrong\tdemo",
        Youtube
    )
    .is_err());
}

#[test]
fn json_dates_and_path_boundaries() {
    let data = json!({"cookies":[
        {"domain":".xiaohongshu.com","name":"root","value":"test1","expires":-1},
        {"domain":"www.xiaohongshu.com","hostOnly":true,"path":"/explore","name":"note","value":"test2","expirationDate":4102444800.123},
        {"domain":".xiaohongshu.com","name":"exact","path":"/explore/abc","value":"test3","expirationDate":"4102444800000"},
        {"domain":"xiaohongshu.com","hostOnly":true,"name":"rootonly","value":"not_for_www"},
        {"domain":".xiaohongshu.com","name":"bad","value":"test\nHeader: nope"},
        {"domain":".xiaohongshu.com","name":"bad","value":"test; a=b"},
        {"domain":".xiaohongshu.com","name":"bad","value":"test","partitionKey":"https://example.test"},
        {"domain":".xiaohongshu.com","name":"not valid","value":"test"},
        {"domain":".xiaohongshu.com","name":"gone","value":"old","expires":1},
        {"domain":"evilxiaohongshu.com","name":"wrong","value":"test"}
    ]});
    for obj in [&data, &data["cookies"]] {
        let jar = parse::parse(&serde_json::to_vec(obj).unwrap(), Xiaohongshu).unwrap();
        assert_eq!(jar.len(), 3);
        let header = |path: &str| parse::for_note(&jar, path).unwrap();
        assert_eq!(
            header("/explore/abc").as_str(),
            "exact=test3; note=test2; root=test1"
        );
        assert_eq!(header("/explore/abcd").as_str(), "note=test2; root=test1");
        assert_eq!(header("/explorer").as_str(), "root=test1");
    }
}

#[test]
fn current_user_encryption_reopening_reimport_and_removal() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::new(tmp.path());
    let export = tmp.path().join("selected.txt");
    fs::write(&export, EXPORT).unwrap();
    store.import(&export, Youtube).unwrap();
    assert_eq!(store.info()["xiaohongshu"]["present"], false);
    store.import(&export, Xiaohongshu).unwrap();
    fs::remove_file(&export).unwrap();
    let store = Store::new(tmp.path());
    let info = store.info();
    assert_eq!(info["youtube"]["count"], 2);
    assert_eq!(info["xiaohongshu"]["count"], 1);
    assert!(!info.to_string().contains("TEST_COOKIE"));
    assert!(store.youtube_jar().unwrap().contains("TEST_COOKIE_Y2"));
    assert_eq!(
        store.note_header("/explore/abc").unwrap().as_str(),
        "example=TEST_COOKIE_X"
    );
    let saved = fs::read(store.file(Youtube)).unwrap();
    assert!(!String::from_utf8_lossy(&saved).contains("TEST_COOKIE"));
    assert!(protect::open(&saved, &purpose(Xiaohongshu)).is_err());
    for bad in [
        "[malformed",
        "",
        r#"[{"domain":".google.com","name":"x","value":"TEST_FAKE"}]"#,
    ] {
        fs::write(&export, bad).unwrap();
        let err = store.import(&export, Youtube).unwrap_err();
        assert!(!err.to_string().contains("TEST_FAKE"));
        assert_eq!(fs::read(store.file(Youtube)).unwrap(), saved);
    }
    fs::write(store.file(Youtube), b"unreadable").unwrap();
    assert_eq!(store.info()["youtube"]["unreadable"], true);
    assert!(store.youtube_jar().is_err());
    fs::write(
        &export,
        r#"[{"domain":".youtube.com","name":"new","value":"DEMO_NEW","session":true}]"#,
    )
    .unwrap();
    store.import(&export, Youtube).unwrap();
    let jar = store.youtube_jar().unwrap();
    assert!(jar.contains("DEMO_NEW") && !jar.contains("TEST_COOKIE"));
    assert_eq!(fs::read_dir(&store.dir).unwrap().count(), 2);
    store.remove(Youtube).unwrap();
    assert!(store.youtube_jar().is_err());
    assert!(store.note_header("/explore/abc").is_ok());
    store.remove(Xiaohongshu).unwrap();
    assert_eq!(fs::read_dir(&store.dir).unwrap().count(), 0);
    assert!(export.is_file());
}

#[test]
fn stale_jar_does_not_silently_fall_back_to_a_browser() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::new(tmp.path());
    fs::create_dir_all(&store.dir).unwrap();
    let stale=br#"[{"name":"old","domain":"youtube.com","subdomains":true,"path":"/","expires":1,"value":"expired"}]"#;
    let ciphertext = protect::seal(stale, &purpose(Youtube)).unwrap();
    fs::write(store.file(Youtube), &*ciphertext).unwrap();
    assert_eq!(store.info()["youtube"]["expired"], true);
    assert!(store.youtube_jar().is_err());
    let src = crate::source::parse("https://youtu.be/abcdefghijk", "auto").unwrap();
    assert!(store.route(&src, "auto", false).unwrap());
    assert!(!store.route(&src, "media", false).unwrap());
    assert!(!store.route(&src, "auto", true).unwrap());
}
