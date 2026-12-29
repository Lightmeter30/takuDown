//! Implement rqbit's digest interface with the same ring backend as rustls.
//! Only for the v1 BitTorrent wire format and piece verification.
use ring::digest::{Context, SHA1_FOR_LEGACY_USE_ONLY};

pub trait ISha1 {
    fn new() -> Self;
    fn update(&mut self, buf: &[u8]);
    fn finish(self) -> [u8; 20];
}

pub struct Sha1(Context);

impl ISha1 for Sha1 {
    fn new() -> Self {
        Self(Context::new(&SHA1_FOR_LEGACY_USE_ONLY))
    }

    fn update(&mut self, buf: &[u8]) {
        self.0.update(buf);
    }

    fn finish(self) -> [u8; 20] {
        self.0.finish().as_ref().try_into().expect("SHA-1 length")
    }
}
