use super::{Directories, Vault};
use std::{
    env, fs, io,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    ptr,
};
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    },
    Storage::FileSystem::{MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH},
};
use zeroize::{Zeroize, Zeroizing};

pub(super) const DOMAIN: &str = "ripple-windows-layer1-e2ee";

pub(super) fn directories() -> io::Result<Directories> {
    let base = env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| io::Error::other("Windows local app data is unavailable"))?;
    Ok(Directories {
        sessions: base.join("Ripple").join("CLI").join("layer1"),
    })
}

pub(super) fn prepare(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)
}

impl Vault {
    pub(super) fn seal(&self, data: &[u8]) -> io::Result<Zeroizing<Vec<u8>>> {
        protect(data, &self.binding, true)
    }

    pub(super) fn unseal(&self, data: &[u8]) -> io::Result<Zeroizing<Vec<u8>>> {
        protect(data, &self.binding, false)
    }

    pub(super) fn replace(&self, temp: &Path) -> io::Result<()> {
        // Both paths are on the same volume. Never delete the previous record before replacement.
        if unsafe {
            MoveFileExW(
                wide(temp).as_ptr(),
                wide(&self.path).as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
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
            return Err(super::super::unexpected());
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
