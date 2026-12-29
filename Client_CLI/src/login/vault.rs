//! One private Windows session per server address and CA. No email or password is persisted.
use aws_lc_rs::digest::{digest, SHA256};
use ripple_client_core::rl::UpdateProfileRequest;
use rl_runtime::Wire;
use std::{
    env,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    net::SocketAddr,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    ptr,
};
use uuid::Uuid;
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    },
    Storage::FileSystem::{MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH},
};
use zeroize::{Zeroize, Zeroizing};

rl_runtime::record! {
    #[derive(Default, Debug)]
    pub(super) struct Saved {
        device: Vec<u8>,
        pub user_id: i32,
        pub id: Vec<u8>,
        pub access: Vec<u8>,
        pub refresh: Vec<u8>,
        // A retry after a crash must use the operation paired with this refresh token.
        pub operation: Vec<u8>,
        // This single-flight operation belongs to the enclosing protected identity.
        profile_edit: Vec<u8>,
    }
}
impl Drop for Saved {
    fn drop(&mut self) {
        self.access.zeroize();
        self.refresh.zeroize();
        self.profile_edit.zeroize();
    }
}

pub(crate) struct Vault {
    pub device: Uuid,
    pub(super) saved: Option<Saved>,
    path: PathBuf,
    binding: Vec<u8>,
    _lock: File,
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
            return Err(super::unexpected());
        }
        let bytes = std::slice::from_raw_parts_mut(out.pbData, out.cbData as usize);
        let result = Zeroizing::new(bytes.to_vec());
        bytes.zeroize();
        LocalFree(out.pbData.cast());
        Ok(result)
    }
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain(Some(0)).collect()
}

impl Vault {
    pub(crate) fn open(server: SocketAddr, ca: &[u8]) -> io::Result<Self> {
        let base = env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .ok_or_else(|| io::Error::other("Windows local app data is unavailable"))?;
        Self::at(&base.join("Ripple").join("CLI").join("layer1"), server, ca)
    }

    pub(super) fn at(dir: &Path, server: SocketAddr, ca: &[u8]) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        let mut context = format!("ripple-windows-layer1/{server}/").into_bytes();
        context.extend_from_slice(ca);
        let binding = digest(&SHA256, &context).as_ref().to_vec();
        let name: String = binding.iter().map(|byte| format!("{byte:02x}")).collect();
        let path = dir.join(name).with_extension("session");
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path.with_extension("lock"))?;
        lock.try_lock()
            .map_err(|_| io::Error::other("Another Ripple CLI is using this email session"))?;
        let mut vault = Self {
            device: Uuid::new_v4(),
            saved: None,
            path,
            binding,
            _lock: lock,
        };
        match File::open(&vault.path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
            Ok(f) => {
                let mut data = vec![];
                f.take(8193).read_to_end(&mut data)?;
                if data.is_empty() || data.len() > 8192 {
                    return Err(super::unexpected());
                }
                let record = protect(&data, &vault.binding, false)?;
                let saved = Saved::decode(record.as_slice()).map_err(|_| super::unexpected())?;
                if saved.id.len() != 16
                    || saved.user_id < 10000
                    || saved.access.len() != 32
                    || saved.refresh.len() != 32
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
    ) -> io::Result<()> {
        let saved = Saved {
            device: self.device.as_bytes().to_vec(),
            user_id,
            id: id.to_vec(),
            access: access.to_vec(),
            refresh: refresh.to_vec(),
            operation: Uuid::new_v4().as_bytes().to_vec(),
            profile_edit: self
                .saved
                .as_ref()
                .filter(|old| old.user_id == user_id && old.id == id)
                .map(|old| old.profile_edit.clone())
                .unwrap_or_default(),
        };
        if saved.access.len() != 32
            || saved.refresh.len() != 32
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
        let bytes = protect(&record, &self.binding, true)?;
        let temp = self.path.with_extension(format!("{}.tmp", Uuid::new_v4()));
        let replace = || -> io::Result<()> {
            let mut f = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp)?;
            f.write_all(&bytes)?;
            f.sync_all()?;
            drop(f);
            // Both paths are on the same volume. Never delete the previous record before replacement.
            if unsafe {
                MoveFileExW(
                    wide(&temp).as_ptr(),
                    wide(&self.path).as_ptr(),
                    MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
                )
            } == 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        };
        if let Err(e) = replace() {
            let _ = fs::remove_file(temp);
            return Err(e);
        }
        Ok(())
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
        Ok(())
    }
}
