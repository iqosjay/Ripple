//! Separate keys for keyed lookups and authenticated encryption, independent of TLS.
use std::{env, fs, io};

use aws_lc_rs::{
    aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM},
    hmac,
};
use ripple_wire::pb::ErrorCode;

pub(crate) struct Protection {
    cipher: LessSafeKey,
    lookup: hmac::Key,
}

impl Protection {
    pub(crate) fn load() -> io::Result<Self> {
        let path = env::var_os("RIPPLE_AUTH_KEY_FILE")
            .ok_or_else(|| io::Error::other("RIPPLE_AUTH_KEY_FILE is required"))?;
        let bytes = fs::read(path)?;
        let master: [u8; 32] = bytes
            .try_into()
            .map_err(|_| io::Error::other("Expected a 32-byte authentication key"))?;
        Self::new(&master)
    }

    fn new(master: &[u8; 32]) -> io::Result<Self> {
        let root = hmac::Key::new(hmac::HMAC_SHA256, master);
        let encryption = hmac::sign(&root, b"ripple/auth/encryption/v1");
        let lookup = hmac::sign(&root, b"ripple/auth/lookup/v1");
        let key = UnboundKey::new(&AES_256_GCM, encryption.as_ref())
            .map_err(|_| io::Error::other("Authentication key setup failed"))?;
        Ok(Self {
            cipher: LessSafeKey::new(key),
            lookup: hmac::Key::new(hmac::HMAC_SHA256, lookup.as_ref()),
        })
    }

    pub(crate) fn tag(&self, purpose: &[u8], parts: &[&[u8]]) -> Vec<u8> {
        let mut mac = hmac::Context::with_key(&self.lookup);
        mac.update(purpose);
        for part in parts {
            mac.update(&(part.len() as u64).to_be_bytes());
            mac.update(part);
        }
        mac.sign().as_ref().to_vec()
    }

    pub(crate) fn seal(&self, context: &[u8], bytes: &[u8]) -> Result<Vec<u8>, ErrorCode> {
        let mut nonce = [0u8; 12];
        getrandom::fill(&mut nonce).map_err(|_| ErrorCode::Internal)?;
        let mut output = Vec::with_capacity(13 + bytes.len() + AES_256_GCM.tag_len());
        output.push(1);
        output.extend_from_slice(&nonce);
        output.extend_from_slice(bytes);
        let tag = self
            .cipher
            .seal_in_place_separate_tag(
                Nonce::assume_unique_for_key(nonce),
                Aad::from(context),
                &mut output[13..],
            )
            .map_err(|_| ErrorCode::Internal)?;
        output.extend_from_slice(tag.as_ref());
        Ok(output)
    }

    pub(crate) fn open(&self, context: &[u8], mut bytes: Vec<u8>) -> Result<Vec<u8>, ErrorCode> {
        if bytes.len() < 13 + AES_256_GCM.tag_len() || bytes[0] != 1 {
            return Err(ErrorCode::Internal);
        }
        let nonce =
            Nonce::try_assume_unique_for_key(&bytes[1..13]).map_err(|_| ErrorCode::Internal)?;
        self.cipher
            .open_in_place(nonce, Aad::from(context), &mut bytes[13..])
            .map(|value| value.to_vec())
            .map_err(|_| ErrorCode::Internal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sealed_records_are_bound_to_purpose_and_identity() {
        let keys = Protection::new(&[7; 32]).unwrap();
        let bytes = keys.seal(b"session-a", b"example").unwrap();
        assert_eq!(keys.open(b"session-a", bytes.clone()).unwrap(), b"example");
        assert!(keys.open(b"session-b", bytes).is_err());
        assert_ne!(keys.tag(b"access", &[b"a"]), keys.tag(b"refresh", &[b"a"]));
    }
}
