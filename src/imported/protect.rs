//! DPAPI current-user scope. Deliberately never uses CRYPTPROTECT_LOCAL_MACHINE.
use anyhow::{ensure, Result};
use std::{ptr, slice};
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    },
};
use zeroize::{Zeroize, Zeroizing};

pub(super) fn seal(data: &[u8], purpose: &str) -> Result<Zeroizing<Vec<u8>>> {
    transform(data, purpose, true)
}
pub(super) fn open(data: &[u8], purpose: &str) -> Result<Zeroizing<Vec<u8>>> {
    transform(data, purpose, false)
}
fn transform(data: &[u8], purpose: &str, encrypt: bool) -> Result<Zeroizing<Vec<u8>>> {
    ensure!(
        !data.is_empty() && data.len() <= super::MAX_FILE,
        "Cookie 数据大小无效"
    );
    let blob = |s: &[u8]| CRYPT_INTEGER_BLOB {
        cbData: s.len() as u32,
        pbData: s.as_ptr().cast_mut(),
    };
    let input = blob(data);
    // Context separation prevents a file for one site being used for the other.
    let entropy = blob(purpose.as_bytes());
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: inputs are read-only for the duration of the synchronous call.
    // On success DPAPI gives us a LocalAlloc buffer of exactly cbData bytes.
    unsafe {
        let ok = if encrypt {
            CryptProtectData(
                &input,
                ptr::null(),
                &entropy,
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                ptr::null_mut(),
                &entropy,
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        ensure!(
            ok != 0 && !output.pbData.is_null(),
            "Windows 无法保护或读取此账号的 Cookie，请重新导入"
        );
        let buf = slice::from_raw_parts_mut(output.pbData, output.cbData as usize);
        let result = Zeroizing::new(buf.to_vec());
        buf.zeroize();
        LocalFree(output.pbData.cast());
        Ok(result)
    }
}
