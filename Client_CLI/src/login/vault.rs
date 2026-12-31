//! One private CLI session per server address and CA. No email or password is persisted.
use aws_lc_rs::digest::{digest, SHA256};
use ripple_client_core::rl::UpdateProfileRequest;
use rl_runtime::Wire;
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    net::SocketAddr,
    path::PathBuf,
};
use uuid::Uuid;
use zeroize::{Zeroize, Zeroizing};

#[cfg(target_os = "linux")]
#[path = "vault/linux.rs"]
mod platform;
#[cfg(target_os = "linux")]
pub use platform::DesktopVault;
#[cfg(windows)]
#[path = "vault/windows.rs"]
mod platform;

struct Directories {
    sessions: PathBuf,
    #[cfg(target_os = "linux")]
    keys: PathBuf,
}

const MAX_SAVED_BYTES: usize = 128 * 1024;

rl_runtime::record! {
    #[derive(Clone)]
    pub(super) struct Submission {
        pub operation: Vec<u8>,
        pub revision: i64,
        digest: Vec<u8>,
    }
}

impl Submission {
    pub(super) fn new(operation: Vec<u8>, revision: i64, text: &str) -> Self {
        Self {
            operation,
            revision,
            digest: digest(&SHA256, text.as_bytes()).as_ref().to_vec(),
        }
    }

    pub(super) fn matches(&self, revision: i64, text: &str) -> bool {
        self.revision == revision && digest(&SHA256, text.as_bytes()).as_ref() == self.digest
    }
}

rl_runtime::record! {
    #[derive(Default)]
    pub(super) struct Saved {
        device: Vec<u8>,
        pub user_id: i32,
        pub id: Vec<u8>,
        pub access: Vec<u8>,
        pub refresh: Vec<u8>,
        // A retry after a crash must use the operation paired with this refresh token.
        pub operation: Vec<u8>,
        // This key belongs to the session, independently of token rotation.
        pub device_secret: Vec<u8>,
        // This single-flight operation belongs to the enclosing protected identity.
        profile_edit: Vec<u8>,
        // Bind the exact editor revision to its outbox operation across process restarts.
        submissions: BTreeMap<i32, Submission>,
    }
}
impl Drop for Saved {
    fn drop(&mut self) {
        self.access.zeroize();
        self.refresh.zeroize();
        self.device_secret.zeroize();
        self.profile_edit.zeroize();
    }
}

pub(crate) struct Vault {
    pub device: Uuid,
    pub(super) saved: Option<Saved>,
    path: PathBuf,
    #[cfg(target_os = "linux")]
    key_path: PathBuf,
    binding: Vec<u8>,
    _lock: File,
}

impl Vault {
    pub(super) fn delivery_directory(&self) -> &std::path::Path {
        self.path.parent().expect("session path")
    }

    pub(crate) fn open(server: SocketAddr, ca: &[u8]) -> io::Result<Self> {
        Self::load(platform::directories()?, server, ca, platform::DOMAIN)
    }

    #[cfg(test)]
    pub(super) fn at(dir: &std::path::Path, server: SocketAddr, ca: &[u8]) -> io::Result<Self> {
        Self::load(
            Directories {
                sessions: dir.to_owned(),
                #[cfg(target_os = "linux")]
                keys: dir.to_owned(),
            },
            server,
            ca,
            platform::DOMAIN,
        )
    }

    fn load(dirs: Directories, server: SocketAddr, ca: &[u8], domain: &str) -> io::Result<Self> {
        platform::prepare(&dirs.sessions)?;
        #[cfg(target_os = "linux")]
        platform::prepare(&dirs.keys)?;
        let mut context = format!("{domain}/delivery-v1/{server}/").into_bytes();
        context.extend_from_slice(ca);
        let binding = digest(&SHA256, &context).as_ref().to_vec();
        let name: String = binding.iter().map(|byte| format!("{byte:02x}")).collect();
        let path = dirs.sessions.join(&name).with_extension("session");
        let lock = private_options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path.with_extension("lock"))?;
        #[cfg(target_os = "linux")]
        crate::linux::check_file(&lock)?;
        lock.try_lock()
            .map_err(|_| io::Error::other("Another Ripple client is using this email session"))?;
        let mut vault = Self {
            device: Uuid::new_v4(),
            saved: None,
            path,
            #[cfg(target_os = "linux")]
            key_path: dirs.keys.join(name).with_extension("key"),
            binding,
            _lock: lock,
        };
        match private_options().read(true).open(&vault.path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
            Ok(f) => {
                #[cfg(target_os = "linux")]
                crate::linux::check_file(&f)?;
                let mut data = vec![];
                f.take(MAX_SAVED_BYTES as u64 + 1).read_to_end(&mut data)?;
                if data.is_empty() || data.len() > MAX_SAVED_BYTES {
                    return Err(super::unexpected());
                }
                let record = vault.unseal(&data)?;
                let saved = Saved::decode(record.as_slice()).map_err(|_| super::unexpected())?;
                if saved.id.len() != 16
                    || saved.user_id < 10000
                    || saved.access.len() != 32
                    || saved.refresh.len() != 32
                    || saved.device_secret.len() != 32
                    || saved.operation.len() != 16
                {
                    return Err(super::unexpected());
                }
                vault.device = Uuid::from_slice(&saved.device).map_err(|_| super::unexpected())?;
                vault.saved = Some(saved);
            }
        }
        Ok(vault)
    }

    pub(super) fn save(
        &mut self,
        user_id: i32,
        id: &[u8],
        access: &[u8],
        refresh: &[u8],
        device_secret: &[u8],
    ) -> io::Result<()> {
        let previous = self
            .saved
            .as_ref()
            .filter(|old| old.user_id == user_id && old.id == id);
        let saved = Saved {
            device: self.device.as_bytes().to_vec(),
            user_id,
            id: id.to_vec(),
            access: access.to_vec(),
            refresh: refresh.to_vec(),
            device_secret: device_secret.to_vec(),
            operation: Uuid::new_v4().as_bytes().to_vec(),
            profile_edit: previous
                .map(|old| old.profile_edit.clone())
                .unwrap_or_default(),
            submissions: previous
                .map(|old| old.submissions.clone())
                .unwrap_or_default(),
        };
        if saved.access.len() != 32
            || saved.refresh.len() != 32
            || saved.device_secret.len() != 32
            || self
                .saved
                .as_ref()
                .is_some_and(|s| s.id == id && s.device_secret != device_secret)
            || saved.id.len() != 16
            || user_id < 10000
        {
            return Err(super::unexpected());
        }
        self.write(&saved)?;
        self.saved = Some(saved);
        Ok(())
    }

    fn write(&self, saved: &Saved) -> io::Result<()> {
        let record = Zeroizing::new(saved.encode_to_vec()?);
        let bytes = self.seal(&record)?;
        if bytes.len() > MAX_SAVED_BYTES {
            return Err(io::Error::other("Too many pending draft submissions."));
        }
        let temp = self.path.with_extension(format!("{}.tmp", Uuid::new_v4()));
        let replace = || -> io::Result<()> {
            let mut f = private_options().write(true).create_new(true).open(&temp)?;
            f.write_all(&bytes)?;
            f.sync_all()?;
            drop(f);
            self.replace(&temp)
        };
        if let Err(e) = replace() {
            let _ = fs::remove_file(temp);
            return Err(e);
        }
        Ok(())
    }

    pub(super) fn submission(&self, room: i32) -> Option<&Submission> {
        self.saved.as_ref()?.submissions.get(&room)
    }

    pub(super) fn submitted_rooms(&self) -> Vec<i32> {
        self.saved
            .as_ref()
            .map(|s| s.submissions.keys().copied().collect())
            .unwrap_or_default()
    }

    pub(super) fn set_submission(&mut self, room: i32, item: Option<Submission>) -> io::Result<()> {
        let mut saved = self.saved.take().ok_or_else(super::unexpected)?;
        let old = match item {
            Some(entry) => saved.submissions.insert(room, entry),
            None => saved.submissions.remove(&room),
        };
        let result = self.write(&saved);
        if result.is_err() {
            if let Some(previous) = old {
                saved.submissions.insert(room, previous);
            } else {
                saved.submissions.remove(&room);
            }
        }
        self.saved = Some(saved);
        result
    }

    pub(super) fn pending_profile(&self, uid: i32) -> io::Result<Option<UpdateProfileRequest>> {
        let saved = self
            .saved
            .as_ref()
            .filter(|s| s.user_id == uid)
            .ok_or_else(super::unexpected)?;
        if saved.profile_edit.is_empty() {
            return Ok(None);
        }
        UpdateProfileRequest::decode(&saved.profile_edit).map(Some)
    }

    pub(super) fn set_profile(
        &mut self,
        uid: i32,
        edit: Option<&UpdateProfileRequest>,
    ) -> io::Result<()> {
        let bytes = edit
            .map(Wire::encode_to_vec)
            .transpose()?
            .unwrap_or_default();
        let mut saved = self.saved.take().ok_or_else(super::unexpected)?;
        if saved.user_id != uid || (edit.is_some() && !saved.profile_edit.is_empty()) {
            self.saved = Some(saved);
            return Err(super::unexpected());
        }
        let old = std::mem::replace(&mut saved.profile_edit, bytes);
        let result = self.write(&saved);
        if result.is_err() {
            saved.profile_edit = old;
        }
        self.saved = Some(saved);
        result
    }

    pub(super) fn clear(&mut self) -> io::Result<()> {
        if let Err(e) = fs::remove_file(&self.path) {
            if e.kind() != io::ErrorKind::NotFound {
                return Err(e);
            }
        }
        self.saved = None;
        #[cfg(target_os = "linux")]
        self.forget_key()?;
        Ok(())
    }
}

fn private_options() -> OpenOptions {
    #[cfg(target_os = "linux")]
    {
        crate::linux::private_options()
    }
    #[cfg(windows)]
    {
        OpenOptions::new()
    }
}
