//! Coturn REST credentials go to accepted endpoints only. The shared key stays on the server.
use std::{
    env, fs, io,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use aws_lc_rs::hmac;
use base64::{
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
    Engine,
};
use ripple_wire::pb::CallIce;
use uuid::Uuid;
use zeroize::Zeroizing;

const VALIDITY_SECONDS: u64 = 7200;

pub(super) struct Turn {
    urls: Vec<String>,
    key: hmac::Key,
    identity: hmac::Key,
}

impl Turn {
    pub fn load() -> io::Result<Option<Self>> {
        match (
            env::var_os("RIPPLE_TURN_URLS"),
            env::var_os("RIPPLE_TURN_SECRET_FILE"),
        ) {
            (None, None) => Ok(None),
            (Some(list), Some(file)) if PathBuf::from(&file).is_absolute() => {
                let list = list
                    .into_string()
                    .map_err(|_| io::Error::other("Invalid TURN URLs"))?;
                let secret = Zeroizing::new(fs::read_to_string(file)?);
                Self::new(&list, secret.trim_end_matches(['\n', '\r'])).map(Some)
            }
            _ => Err(io::Error::other(
                "Configure both RIPPLE_TURN_URLS and an absolute RIPPLE_TURN_SECRET_FILE",
            )),
        }
    }

    pub(super) fn new(list: &str, secret: &str) -> io::Result<Self> {
        let urls: Vec<_> = list.split(',').map(|s| s.trim().to_owned()).collect();
        if !ripple_wire::ice::valid_urls(&urls)
            || !(32..=128).contains(&secret.len())
            || !secret.bytes().all(|b| b.is_ascii_graphic())
        {
            return Err(io::Error::other("Invalid TURN configuration"));
        }
        Ok(Self {
            urls,
            // Coturn's shared-secret protocol requires HMAC-SHA1 and padded Base64.
            key: hmac::Key::new(hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, secret.as_bytes()),
            identity: hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes()),
        })
    }

    pub fn issue(&self, user: i32, call: Uuid) -> CallIce {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        // Avoid exposing either account or call identifiers to the relay.
        let mut context = hmac::Context::with_key(&self.identity);
        context.update(b"ripple/turn/v1");
        context.update(&user.to_be_bytes());
        context.update(call.as_bytes());
        let alias = URL_SAFE_NO_PAD.encode(&context.sign().as_ref()[..16]);
        let username = format!("{}:{alias}", now + VALIDITY_SECONDS);
        let credential = STANDARD.encode(hmac::sign(&self.key, username.as_bytes()).as_ref());
        CallIce {
            urls: self.urls.clone(),
            username,
            credential,
        }
    }
}
