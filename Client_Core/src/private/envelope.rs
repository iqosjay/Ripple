//! RFC 9180 authenticated HPKE distributes a fresh content key to each login.
//! The service authenticates the directory. This is not a Double Ratchet session.
use crate::{ensure, rl, Result, Status};
use hpke::{
    aead::AesGcm256, kdf::HkdfSha256, kem::X25519HkdfSha256 as X25519, Deserializable, Kem,
    OpModeR, OpModeS, Serializable,
};
use rand_core::{OsRng, TryRngCore};
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
use zeroize::Zeroizing;

type Private = <X25519 as Kem>::PrivateKey;
type Public = <X25519 as Kem>::PublicKey;
type Capsule = <X25519 as Kem>::EncappedKey;
const INFO: &[u8] = b"Ripple/Layer1/private/HPKE-v1";
const MAX_MESSAGE_CIPHER: usize = 4800;
const OVERHEAD: usize = 12 + 16;

fn private(bytes: &[u8]) -> Result<Private> {
    Private::from_bytes(bytes).map_err(|_| Status::Invalid)
}

pub(super) fn public(bytes: &[u8]) -> Result<Vec<u8>> {
    Ok(X25519::sk_to_pk(&private(bytes)?).to_bytes().to_vec())
}

pub(super) fn generate() -> Zeroizing<Vec<u8>> {
    let (secret, _) = X25519::gen_keypair(&mut OsRng.unwrap_err());
    Zeroizing::new(secret.to_bytes().to_vec())
}

fn content_key(bytes: &[u8]) -> Result<LessSafeKey> {
    UnboundKey::new(&AES_256_GCM, bytes)
        .map(LessSafeKey::new)
        .map_err(|_| Status::Protocol)
}

pub(super) struct Context<'a> {
    pub room: i64,
    pub author: i32,
    // A draft has no message UUID and a distinct authenticated purpose.
    pub operation: Option<&'a [u8]>,
}

impl Context<'_> {
    fn cipher_limit(&self) -> usize {
        if self.operation.is_some() {
            MAX_MESSAGE_CIPHER
        } else {
            super::MAX_DRAFT_BYTES + OVERHEAD
        }
    }

    fn aad(&self, envelope: &rl::SealedMessage) -> Result<Vec<u8>> {
        let mut out = Vec::from(INFO);
        out.push(u8::from(self.operation.is_some()));
        out.extend(self.room.to_be_bytes());
        out.extend(self.author.to_be_bytes());
        if let Some(id) = self.operation {
            ensure(crate::valid_uuid(id))?;
            out.extend(id);
        }
        ensure(envelope.sender_key.len() == 32 && (1..=10).contains(&envelope.keys.len()))?;
        out.extend(&envelope.sender_key);
        out.push(envelope.keys.len() as u8);
        let mut prev: &[u8] = &[];
        for slot in &envelope.keys {
            ensure(slot.public_key.len() == 32 && prev < slot.public_key.as_slice())?;
            out.extend(&slot.public_key);
            prev = &slot.public_key;
        }
        ensure(
            envelope
                .keys
                .iter()
                .any(|k| k.public_key == envelope.sender_key),
        )?;
        ensure(envelope.file_id.is_empty() || crate::valid_uuid(&envelope.file_id))?;
        out.extend(&envelope.file_id);
        Ok(out)
    }

    pub(super) fn seal(
        &self,
        secret: &[u8],
        devices: Vec<rl::DeviceKey>,
        file_id: Vec<u8>,
        bytes: &[u8],
    ) -> Result<rl::SealedMessage> {
        ensure(bytes.len() <= self.cipher_limit() - OVERHEAD)?;
        let mut envelope = rl::SealedMessage {
            sender_key: public(secret)?,
            keys: devices
                .into_iter()
                .map(|d| rl::SealedKey {
                    public_key: d.public_key,
                    ..Default::default()
                })
                .collect(),
            file_id,
            ciphertext: Vec::new(),
        };
        let aad = self.aad(&envelope)?;
        let sk = private(secret)?;
        let mode = OpModeS::Auth((
            sk,
            Public::from_bytes(&envelope.sender_key).map_err(|_| Status::Invalid)?,
        ));
        let mut key = Zeroizing::new([0u8; 32]);
        let mut nonce = [0u8; 12];
        let mut rng = OsRng;
        rng.try_fill_bytes(&mut *key)
            .map_err(|_| Status::Unavailable)?;
        rng.try_fill_bytes(&mut nonce)
            .map_err(|_| Status::Unavailable)?;
        for slot in &mut envelope.keys {
            let recipient = Public::from_bytes(&slot.public_key).map_err(|_| Status::Protocol)?;
            let (enc, wrapped) = hpke::single_shot_seal::<AesGcm256, HkdfSha256, X25519, _>(
                &mode,
                &recipient,
                INFO,
                &*key,
                &aad,
                &mut OsRng.unwrap_err(),
            )
            .map_err(|_| Status::Protocol)?;
            slot.encapsulated = enc.to_bytes().to_vec();
            slot.wrapped_key = wrapped;
        }
        let mut ciphertext = bytes.to_vec();
        content_key(&*key)?
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce),
                Aad::from(&aad),
                &mut ciphertext,
            )
            .map_err(|_| Status::Unavailable)?;
        envelope.ciphertext.extend(nonce);
        envelope.ciphertext.extend(ciphertext);
        Ok(envelope)
    }

    pub(super) fn open(
        &self,
        secret: &[u8],
        local: &[u8],
        envelope: &rl::SealedMessage,
    ) -> Result<Zeroizing<Vec<u8>>> {
        ensure((OVERHEAD..=self.cipher_limit()).contains(&envelope.ciphertext.len()))?;
        let aad = self.aad(envelope)?;
        let slot = envelope
            .keys
            .iter()
            .find(|k| k.public_key == local)
            .ok_or(Status::PermissionDenied)?;
        let sender = Public::from_bytes(&envelope.sender_key).map_err(|_| Status::Protocol)?;
        let enc = Capsule::from_bytes(&slot.encapsulated).map_err(|_| Status::Protocol)?;
        let key = Zeroizing::new(
            hpke::single_shot_open::<AesGcm256, HkdfSha256, X25519>(
                &OpModeR::Auth(sender),
                &private(secret)?,
                &enc,
                INFO,
                &slot.wrapped_key,
                &aad,
            )
            .map_err(|_| Status::Protocol)?,
        );
        let (prefix, data) = envelope.ciphertext.split_at(12);
        let mut bytes = Zeroizing::new(data.to_vec());
        let size = content_key(&key)?
            .open_in_place(
                Nonce::try_assume_unique_for_key(prefix).map_err(|_| Status::Protocol)?,
                Aad::from(&aad),
                &mut bytes,
            )
            .map_err(|_| Status::Protocol)?
            .len();
        bytes.truncate(size);
        Ok(bytes)
    }
}
