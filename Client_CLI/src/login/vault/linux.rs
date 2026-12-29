//! Headless login must work without a desktop session bus or an unlocked keyring.
use super::{Directories, Vault};
use crate::linux::{check_file, cli_dir, private_options, xdg_dir};
use aws_lc_rs::{
    aead::{Aad, Nonce, RandomizedNonceKey, AES_256_GCM, NONCE_LEN},
    rand,
};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::Path,
};
use zeroize::Zeroizing;

pub(super) use crate::linux::private_dir as prepare;
pub(super) const DOMAIN: &str = "ripple-linux-cli-layer1";

pub(super) fn directories() -> io::Result<Directories> {
    Ok(Directories {
        sessions: cli_dir(&xdg_dir("XDG_STATE_HOME", ".local/state")?)?.join("layer1"),
        keys: cli_dir(&xdg_dir("XDG_CONFIG_HOME", ".config")?)?.join("layer1"),
    })
}

fn invalid_record() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Cannot authenticate the saved Ripple session",
    )
}

fn sync_parent(path: &Path) -> io::Result<()> {
    File::open(path.parent().ok_or_else(invalid_record)?)?.sync_all()
}

impl Vault {
    fn key(&self, create: bool) -> io::Result<RandomizedNonceKey> {
        let mut bytes = Zeroizing::new([0u8; 32]);
        match private_options().read(true).open(&self.key_path) {
            Ok(mut f) => {
                check_file(&f)?;
                if f.metadata()?.len() != bytes.len() as u64 {
                    return Err(invalid_record());
                }
                f.read_exact(&mut *bytes)?;
            }
            Err(e) if create && e.kind() == io::ErrorKind::NotFound => {
                rand::fill(&mut *bytes)
                    .map_err(|_| io::Error::other("Cannot generate session key"))?;
                let mut f = private_options()
                    .write(true)
                    .create_new(true)
                    .open(&self.key_path)?;
                let result = check_file(&f)
                    .and_then(|_| f.write_all(&*bytes))
                    .and_then(|_| f.sync_all())
                    .and_then(|_| sync_parent(&self.key_path));
                if let Err(e) = result {
                    let _ = fs::remove_file(&self.key_path);
                    return Err(e);
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(invalid_record()),
            Err(e) => return Err(e),
        }
        RandomizedNonceKey::new(&AES_256_GCM, &*bytes).map_err(|_| invalid_record())
    }

    pub(super) fn seal(&self, data: &[u8]) -> io::Result<Zeroizing<Vec<u8>>> {
        // Reserve the tag before copying secrets to avoid a plaintext reallocation.
        let mut record = Zeroizing::new(Vec::with_capacity(
            data.len() + AES_256_GCM.tag_len() + NONCE_LEN,
        ));
        record.extend_from_slice(data);
        let nonce = self
            .key(!self.path.try_exists()?)?
            .seal_in_place_append_tag(Aad::from(&self.binding), &mut *record)
            .map_err(|_| invalid_record())?;
        record.extend_from_slice(nonce.as_ref());
        Ok(record)
    }

    pub(super) fn unseal(&self, data: &[u8]) -> io::Result<Zeroizing<Vec<u8>>> {
        let offset = data
            .len()
            .checked_sub(NONCE_LEN)
            .ok_or_else(invalid_record)?;
        let (ciphertext, nonce) = data.split_at(offset);
        let nonce = Nonce::try_assume_unique_for_key(nonce).map_err(|_| invalid_record())?;
        let mut record = Zeroizing::new(ciphertext.to_owned());
        let len = self
            .key(false)?
            .open_in_place(nonce, Aad::from(&self.binding), &mut record)
            .map_err(|_| invalid_record())?
            .len();
        record.truncate(len);
        Ok(record)
    }

    pub(super) fn replace(&self, temp: &Path) -> io::Result<()> {
        fs::rename(temp, &self.path)?;
        sync_parent(&self.path)
    }

    pub(super) fn forget_key(&self) -> io::Result<()> {
        sync_parent(&self.path)?;
        match fs::remove_file(&self.key_path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
            Ok(()) => sync_parent(&self.key_path),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};
    use uuid::Uuid;

    #[test]
    fn vault_rejects_corruption_and_missing_keys_without_replacing_them() {
        let dir = std::env::temp_dir().join(Uuid::new_v4().to_string());
        let host = "127.0.0.1:7444".parse().unwrap();
        let open = || Vault::at(&dir, host, b"test");
        let mut vault = open().unwrap();
        vault.save(10001, &[1; 16], &[2; 32], &[3; 32]).unwrap();
        let path = vault.path.clone();
        let key_path = vault.key_path.clone();
        let record = fs::read(&path).unwrap();
        assert!(!record
            .windows(32)
            .any(|chunk| chunk == [2; 32] || chunk == [3; 32]));
        let mut corrupt = record.clone();
        corrupt[0] ^= 1;
        drop(vault);
        fs::write(&path, &corrupt).unwrap();
        assert!(open().is_err());
        assert_eq!(fs::read(&path).unwrap(), corrupt);
        fs::write(&path, record).unwrap();
        fs::remove_file(&key_path).unwrap();
        assert!(open().is_err());
        assert!(!key_path.exists());
        fs::remove_file(&path).unwrap();
        fs::remove_file(path.with_extension("lock")).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn vault_rejects_shared_directories_and_linked_session_files() {
        let dir = std::env::temp_dir().join(Uuid::new_v4().to_string());
        let open = || Vault::at(&dir, "127.0.0.1:7444".parse().unwrap(), b"test");
        let path = open().unwrap().path;
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(open().is_err());
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        let lock = path.with_extension("lock");
        symlink(&lock, &path).unwrap();
        assert!(open().is_err());
        fs::remove_file(path).unwrap();
        fs::remove_file(lock).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
