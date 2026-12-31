//! Desktop credentials and cache never share the CLI vault.
use aws_lc_rs::{
    aead::{self, Aad, LessSafeKey, Nonce, UnboundKey},
    digest::{digest, SHA256},
    rand::fill,
};
use ripple_client_core::{operation, Client};
use rl_runtime::Wire;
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
        return Ok((format!("127.0.0.1:{port}"), ca, root.join("Layer1")));
    }
    Ok((
        SERVER.to_string(),
        CA.to_vec(),
        PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("AppData")?)
            .join("Ripple")
            .join("Desktop")
            .join("Layer1"),
    ))
}

rl_runtime::record! {
    #[derive(Default)]
    pub struct Identity {
        pub device: Vec<u8>,
        pub uid: i32,
        pub session: Vec<u8>,
        pub device_secret: Vec<u8>,
        pub access: Vec<u8>,
        pub refresh: Vec<u8>,
        pub op: Vec<u8>,
    }
}
impl Identity {
    fn valid(&self) -> bool {
        self.uid >= 10000
            && self.device.len() == 16
            && self.session.len() == 16
            && self.access.len() == 32
            && self.refresh.len() == 32
            && self.op.len() == 16
            && self.device_secret.len() == 32
    }

    fn same_login(&self, other: &Self) -> bool {
        self.uid == other.uid
            && self.session == other.session
            && self.device_secret == other.device_secret
    }
}

impl Drop for Identity {
    fn drop(&mut self) {
        self.device_secret.zeroize();
        self.access.zeroize();
        self.refresh.zeroize();
    }
}
rl_runtime::record! {
    #[derive(Default, Debug, Clone, Copy)]
    pub struct Settings {
        pub silent: bool,
        pub close_exits: bool,
        pub theme: u32,
        pub preview: bool,
    }
}

pub struct Storage {
    db: Connection,
    key: LessSafeKey,
    pub server: String,
    pub ca: Vec<u8>,
    pub service: Vec<u8>,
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
    // Reserve space before copying the session so sealing does not leave a plaintext allocation.
    let mut buffer = Vec::with_capacity(data.len() + aead::AES_256_GCM.tag_len() + nonce.len());
    buffer.extend_from_slice(data);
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
            &[
                b"Ripple.Desktop.Layer1.Delivery/",
                server.as_bytes(),
                ca.as_slice(),
            ]
            .concat(),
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
            server,
            ca,
            service: binding.as_ref().to_vec(),
            id: Identity::default(),
        };
        s.id = s.get("session")?.unwrap_or_else(|| {
            let mut id = Identity::default();
            id.device = operation();
            id
        });
        if s.id.uid > 0 && !s.id.valid() {
            return Err("Invalid saved identity".into());
        }
        Ok(s)
    }
    pub fn sign_in(&mut self, c: &Client) -> Stored<()> {
        let id = Identity {
            device: self.id.device.clone(),
            uid: c.user_id(),
            session: c.session_id().to_vec(),
            device_secret: c.device_secret().to_vec(),
            access: c.token(false).to_vec(),
            refresh: c.token(true).to_vec(),
            op: operation(),
        };
        if !id.valid() || (self.id.uid > 0 && !self.id.same_login(&id)) {
            return Err("Invalid login identity".into());
        }
        self.put("session", &id)?;
        self.id = id;
        Ok(())
    }
    pub fn sign_out(&mut self) -> Stored<()> {
        self.db.execute(
            "DELETE FROM store WHERE k IN ('session', 'profile_edit') OR k LIKE ?1",
            [format!("{}.%", self.id.uid)],
        )?;
        self.id = Identity::default();
        self.id.device = operation();
        Ok(())
    }
    pub fn clear_profile_edit(&self) -> Stored<()> {
        self.db
            .execute("DELETE FROM store WHERE k='profile_edit'", [])?;
        Ok(())
    }
    pub fn clear_avatars(&self) -> Stored<()> {
        self.db.execute(
            "DELETE FROM store WHERE k LIKE ?1",
            [format!("{}.avatar.%", self.id.uid)],
        )?;
        Ok(())
    }
    pub fn clear_avatar(&self, id: i32) -> Stored<()> {
        self.db.execute(
            "DELETE FROM store WHERE k=?1",
            [format!("{}.avatar.{id}", self.id.uid)],
        )?;
        Ok(())
    }
    pub fn clear_history_pages(&self) -> Stored<()> {
        self.db.execute(
            "DELETE FROM store WHERE k GLOB ?1 AND k <> ?2",
            [
                format!("{}.history.[0-9]*", self.id.uid),
                format!("{}.history.1", self.id.uid),
            ],
        )?;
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
    pub fn get<M: Wire + Default>(&self, k: &str) -> Stored<Option<M>> {
        let bytes: Option<Vec<u8>> = self
            .db
            .query_row("SELECT v FROM store WHERE k=?1", [k], |r| r.get(0))
            .optional()?;
        let Some(bytes) = bytes else { return Ok(None) };
        let plaintext = decrypt(&self.key, k, bytes)?;
        Ok(Some(M::decode(plaintext.as_slice())?))
    }
    pub fn put<M: Wire>(&self, k: &str, obj: &M) -> Stored<()> {
        let cipher = encrypt(&self.key, k, &Zeroizing::new(obj.encode_to_vec()?))?;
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
    fn encrypted_identity_retains_only_the_current_login_key() {
        let id = Identity {
            uid: 10001,
            session: operation(),
            device: operation(),
            access: vec![7; 32],
            refresh: vec![8; 32],
            device_secret: vec![9; 32],
            op: operation(),
        };
        let key = cipher(&[2; 32]).unwrap();
        let encoded = Zeroizing::new(id.encode_to_vec().unwrap());
        let sealed = encrypt(&key, "session", &encoded).unwrap();
        assert!(!sealed.windows(32).any(|part| part == id.device_secret));
        let record = decrypt(&key, "session", sealed).unwrap();
        let mut restored = Identity::decode(&record).unwrap();
        assert!(restored.valid() && id.same_login(&restored));
        restored.access.fill(3);
        restored.refresh.fill(4);
        assert!(id.same_login(&restored));
        restored.device_secret.fill(5);
        assert!(!id.same_login(&restored));
        restored.device_secret.zeroize();
        assert!(!restored.valid());
    }
    fn signed_in_storage() -> Storage {
        let mut id = Identity::default();
        id.uid = 10001;
        let storage = Storage {
            db: Connection::open_in_memory().unwrap(),
            key: cipher(&[7; 32]).unwrap(),
            server: String::new(),
            ca: Vec::new(),
            service: Vec::new(),
            id,
        };
        storage
            .db
            .execute_batch("CREATE TABLE store(k TEXT PRIMARY KEY, v BLOB NOT NULL)")
            .unwrap();
        storage
    }

    #[test]
    fn restoring_history_invalidates_only_this_accounts_private_pages() {
        let storage = signed_in_storage();
        let data = vec![1u8, 3, 5];
        let keep = [
            "10001.home",
            "10001.center",
            "10001.history.1",
            "10001.history.-10002",
            "10002.history.10001",
            "session",
        ];
        for name in keep {
            storage.put(name, &data).unwrap();
        }
        storage.put("10001.history.10002", &data).unwrap();
        storage.clear_history_pages().unwrap();
        assert!(storage
            .get::<Vec<u8>>("10001.history.10002")
            .unwrap()
            .is_none());
        for name in keep {
            assert_eq!(storage.get::<Vec<u8>>(name).unwrap().as_ref(), Some(&data));
        }
    }

    #[test]
    fn logout_erases_only_the_previous_session_and_its_local_records() {
        let mut storage = signed_in_storage();
        let data = vec![1u8, 3, 5];
        for name in [
            "10001.home",
            "10001.center",
            "10001.restored",
            "10001.history.10002",
            "10002.home",
            "session",
            "profile_edit",
            "settings",
        ] {
            storage.put(name, &data).unwrap();
        }
        storage.sign_out().unwrap();
        for name in [
            "10001.home",
            "10001.center",
            "10001.restored",
            "10001.history.10002",
            "session",
            "profile_edit",
        ] {
            assert!(storage.get::<Vec<u8>>(name).unwrap().is_none());
        }
        for name in ["10002.home", "settings"] {
            assert_eq!(storage.get::<Vec<u8>>(name).unwrap().as_ref(), Some(&data));
        }
    }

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
