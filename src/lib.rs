mod catalog;
#[cfg(windows)]
mod chrome;
mod engine;
mod http;
#[cfg(windows)]
mod imported;
mod kuaishou;
mod media;
mod quark;
mod share;
mod source;
mod torrent;
use anyhow::{Context, Result};
pub use engine::{Config, Engine};
use serde_json::{json, Value};
use std::sync::{Arc, OnceLock};

static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
static ENGINE: OnceLock<Arc<Engine>> = OnceLock::new();

fn call(raw: &str) -> Result<Value> {
    let v: Value = serde_json::from_str(raw)?;
    if v["action"] == "init" {
        if ENGINE.get().is_none() {
            let cfg: Config = serde_json::from_value(v)?;
            let rt = RUNTIME.get_or_init(|| {
                tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(4)
                    .enable_all()
                    .build()
                    .expect("runtime")
            });
            let _guard = rt.enter();
            let e = Engine::new(cfg, rt.handle().clone())?;
            let _ = ENGINE.set(e);
        }
        return Ok(json!(true));
    }
    ENGINE.get().context("引擎未启动")?.request(v)
}
fn response(raw: &str) -> String {
    match std::panic::catch_unwind(|| call(raw)) {
        Ok(Ok(result)) => json!({"ok":true,"result":result}),
        Ok(Err(e)) => json!({"ok":false,"error":e.to_string()}),
        Err(_) => json!({"ok":false,"error":"下载引擎异常"}),
    }
    .to_string()
}

#[cfg(windows)]
mod windows {
    use std::ffi::{c_char, CStr, CString};
    #[no_mangle]
    unsafe extern "C" fn td_request(input: *const c_char) -> *mut c_char {
        if input.is_null() {
            return std::ptr::null_mut();
        }
        let r = super::response(&CStr::from_ptr(input).to_string_lossy());
        CString::new(r).unwrap().into_raw()
    }
    #[no_mangle]
    unsafe extern "C" fn td_free(output: *mut c_char) {
        if !output.is_null() {
            drop(CString::from_raw(output))
        }
    }
}

#[cfg(target_os = "android")]
#[no_mangle]
extern "system" fn Java_org_takudown_app_MainActivity_request(
    mut env: jni::JNIEnv,
    _class: jni::objects::JClass,
    input: jni::objects::JString,
) -> jni::sys::jstring {
    let Ok(s) = env.get_string(&input) else {
        return std::ptr::null_mut();
    };
    let r = response(&s.to_string_lossy());
    env.new_string(r)
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}
