//! Desktop credentials and cache never share the CLI vault.
use aws_lc_rs::{
    aead::{self, Aad, LessSafeKey, Nonce, UnboundKey},
    digest::{digest, SHA256},
    rand::fill,
};
use prost::Message;
use ripple_client_core::{operation, Client};
use rusqlite::{Connection, OptionalExtension};
use std::{io, path::PathBuf, ptr};
use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};
use zeroize::{Zeroize, Zeroizing};
pub const CA: &[u8] = include_bytes!("../../Client_Android/app/src/main/res/raw/email_ca.crt");
pub const SERVER: &str = "139.155.144.91:7444";
pub fn endpoint() -> Stored<(String, Vec<u8>, PathBuf)> {
    #[cfg(debug_assertions)]
    if let Some(port) = std::env::var_os("RIPPLE_TEST_PORT") {
        let port = port.to_str().ok_or("port")?.parse::<u16>()?;
        let ca = std::fs::read(std::env::var_os("RIPPLE_TEST_CA").ok_or("ca")?)?;
        let root = PathBuf::from(std::env::var_os("RIPPLE_TEST_HOME").ok_or("root")?);
        return Ok((format!("127.0.0.1:{port}"), ca, root));
    }
    Ok((
        SERVER.to_string(),
        CA.to_vec(),
        PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("AppData")?)
            .join("Ripple")
            .join("Desktop"),
    ))
}

#[derive(Message)]
pub struct Identity {
    #[prost(bytes, tag = "1")]
    pub device: Vec<u8>,
    #[prost(int32, tag = "2")]
    pub uid: i32,
    #[prost(bytes, tag = "3")]
    pub access: Vec<u8>,
    #[prost(bytes, tag = "4")]
    pub refresh: Vec<u8>,
    #[prost(bytes, tag = "5")]
    pub op: Vec<u8>,
}
impl Drop for Identity {
    fn drop(&mut self) {
        self.access.zeroize();
        self.refresh.zeroize();
    }
}
#[derive(Message, Clone, Copy)]
pub struct Settings {
    #[prost(bool, tag = "1")]
    pub silent: bool,
    #[prost(bool, tag = "2")]
    pub close_exits: bool,
    #[prost(uint32, tag = "3")]
    pub theme: u32,
    #[prost(bool, tag = "4")]
    pub preview: bool,
}

pub struct Storage {
    db: Connection,
    key: LessSafeKey,
    pub id: Identity,
}
type Stored<T> = Result<T, Box<dyn std::error::Error>>;

fn cipher(bytes: &[u8]) -> Stored<LessSafeKey> {
    Ok(LessSafeKey::new(
        UnboundKey::new(&aead::AES_256_GCM, bytes).map_err(|_| "key")?,
    ))
}
fn encrypt(key: &LessSafeKey, label: &str, data: &[u8]) -> Stored<Vec<u8>> {
    let mut nonce = [0; 12];
    fill(&mut nonce).map_err(|_| "entropy")?;
    let mut buffer = data.to_owned();
    key.seal_in_place_append_tag(
        Nonce::assume_unique_for_key(nonce),
        Aad::from(label.as_bytes()),
        &mut buffer,
    )
    .map_err(|_| "seal")?;
    buffer.extend(nonce);
    Ok(buffer)
}
fn decrypt(key: &LessSafeKey, label: &str, mut buffer: Vec<u8>) -> Stored<Zeroizing<Vec<u8>>> {
    let n = buffer.len().checked_sub(12).ok_or("nonce")?;
    let nonce = Nonce::try_assume_unique_for_key(&buffer[n..]).map_err(|_| "nonce")?;
    let data = key
        .open_in_place(nonce, Aad::from(label.as_bytes()), &mut buffer[..n])
        .map_err(|_| "open")?;
    let len = data.len();
    buffer.truncate(len);
    Ok(Zeroizing::new(buffer))
}
impl Storage {
    pub fn open() -> Stored<Self> {
        let (server, ca, path) = endpoint()?;
        std::fs::create_dir_all(&path)?;
        let binding = digest(
            &SHA256,
            &[b"Ripple.Desktop.v1/", server.as_bytes(), ca.as_slice()].concat(),
        );
        let name: String = binding
            .as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let db = Connection::open(path.join(format!("{name}.db")))?;
        db.execute_batch("PRAGMA secure_delete=ON; CREATE TABLE IF NOT EXISTS store(k TEXT PRIMARY KEY,v BLOB NOT NULL);")?;
        let existing: Option<Vec<u8>> = db
            .query_row("SELECT v FROM store WHERE k='key'", [], |r| r.get(0))
            .optional()?;
        let secret = match existing {
            Some(sealed) => protect(&sealed, binding.as_ref(), false)?,
            None => {
                let mut random = Zeroizing::new(vec![0; 32]);
                fill(&mut random).map_err(|_| "entropy")?;
                let sealed = protect(&random, binding.as_ref(), true)?;
                db.execute("INSERT INTO store VALUES('key',?1)", [sealed.as_slice()])?;
                random
            }
        };
        let key = cipher(&secret)?;
        let mut s = Self {
            db,
            key,
            id: Identity::default(),
        };
        s.id = s.get("session")?.unwrap_or_else(|| {
            let mut id = Identity::default();
            id.device = operation();
            id
        });
        Ok(s)
    }
    pub fn sign_in(&mut self, c: &Client) -> Stored<()> {
        let id = Identity {
            device: self.id.device.clone(),
            uid: c.user_id(),
            access: c.token(false).to_vec(),
            refresh: c.token(true).to_vec(),
            op: operation(),
        };
        self.put("session", &id)?;
        self.id = id;
        Ok(())
    }
    pub fn sign_out(&mut self) -> Stored<()> {
        self.db.execute("DELETE FROM store WHERE k='session'", [])?;
        self.id = Identity::default();
        self.id.device = operation();
        Ok(())
    }
    pub fn purge(&self) -> Stored<()> {
        self.db.execute(
            "DELETE FROM store WHERE k LIKE ?1",
            [format!("{}.%", self.id.uid)],
        )?;
        self.db.execute_batch("VACUUM;")?;
        Ok(())
    }
    pub fn get<M: Message + Default>(&self, k: &str) -> Stored<Option<M>> {
        let bytes: Option<Vec<u8>> = self
            .db
            .query_row("SELECT v FROM store WHERE k=?1", [k], |r| r.get(0))
            .optional()?;
        let Some(bytes) = bytes else { return Ok(None) };
        let plaintext = decrypt(&self.key, k, bytes)?;
        Ok(Some(M::decode(plaintext.as_slice())?))
    }
    pub fn put<M: Message>(&self, k: &str, obj: &M) -> Stored<()> {
        let cipher = encrypt(&self.key, k, &Zeroizing::new(obj.encode_to_vec()))?;
        self.db.execute(
            "INSERT OR REPLACE INTO store(k,v) VALUES(?1,?2)",
            rusqlite::params![k, cipher],
        )?;
        Ok(())
    }
}

fn protect(data: &[u8], binding: &[u8], encrypt: bool) -> io::Result<Zeroizing<Vec<u8>>> {
    let blob = |bytes: &[u8]| CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let mut out = CRYPT_INTEGER_BLOB::default();
    // DPAPI borrows the inputs synchronously. The returned buffer belongs to LocalFree.
    unsafe {
        let ok = if encrypt {
            CryptProtectData(
                &blob(data),
                ptr::null(),
                &blob(binding),
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &blob(data),
                ptr::null_mut(),
                &blob(binding),
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        if out.pbData.is_null() {
            return Err(io::Error::other("DPAPI"));
        }
        let bytes = std::slice::from_raw_parts_mut(out.pbData, out.cbData as usize);
        let result = Zeroizing::new(bytes.to_vec());
        bytes.zeroize();
        LocalFree(out.pbData.cast());
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dpapi_binds_windows_data_to_endpoint() {
        let key = protect(b"local-only", b"test-endpoint", true).unwrap();
        assert_ne!(key.as_slice(), b"local-only");
        assert_eq!(
            protect(&key, b"test-endpoint", false).unwrap().as_slice(),
            b"local-only"
        );
        assert!(protect(&key, b"another-endpoint", false).is_err());
    }
    #[test]
    fn cache_authenticated_and_scoped() {
        let key = cipher(&[2; 32]).unwrap();
        let data = encrypt(&key, "id.dialog", b"cache data").unwrap();
        assert_eq!(
            decrypt(&key, "id.dialog", data.clone()).unwrap().as_slice(),
            b"cache data"
        );
        assert!(decrypt(&key, "other.dialog", data.clone()).is_err());
        let mut bad = data;
        bad[1] ^= 1;
        assert!(decrypt(&key, "id.dialog", bad).is_err());
    }
}
