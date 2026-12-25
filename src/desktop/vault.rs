//! Keep only the profile encryption key in the OS vault.
use super::{Result, STORAGE};
use chacha20poly1305::{
    ChaCha20Poly1305, KeyInit, Nonce,
    aead::{Aead, AeadCore, OsRng},
};
use std::{fs, os::unix::fs::DirBuilderExt, path::PathBuf};

pub fn home() -> Result<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME").ok_or(STORAGE)?);
    #[cfg(target_os = "macos")]
    let dir = home.join("Library/Application Support/FeintDesktop");
    #[cfg(target_os = "linux")]
    let dir = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(".local/share"))
        .join("FeintDesktop");
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)
        .map_err(|_| STORAGE)?;
    Ok(dir)
}

#[cfg(not(test))]
fn cipher(create: bool) -> Result<ChaCha20Poly1305> {
    let entry = keyring::Entry::new("cloud.feint.desktop", "profile-v1").map_err(|_| STORAGE)?;
    match entry.get_secret() {
        Ok(key) => ChaCha20Poly1305::new_from_slice(&key).map_err(|_| STORAGE),
        Err(keyring::Error::NoEntry) if create => {
            let key = ChaCha20Poly1305::generate_key(&mut OsRng);
            entry.set_secret(&key).map_err(|_| STORAGE)?;
            Ok(ChaCha20Poly1305::new(&key))
        }
        _ => Err(STORAGE),
    }
}

// Unit tests never touch the user's real keychain.
#[cfg(test)]
fn cipher(_: bool) -> Result<ChaCha20Poly1305> {
    static KEY: std::sync::LazyLock<chacha20poly1305::Key> =
        std::sync::LazyLock::new(|| ChaCha20Poly1305::generate_key(&mut OsRng));
    Ok(ChaCha20Poly1305::new(&KEY))
}

pub(super) fn protect(bytes: Vec<u8>, encrypt: bool) -> Result<Vec<u8>> {
    let cipher = cipher(encrypt)?;
    if encrypt {
        let nonce = ChaCha20Poly1305::generate_nonce(&mut OsRng);
        let mut data = nonce.to_vec();
        data.extend(
            cipher
                .encrypt(&nonce, bytes.as_slice())
                .map_err(|_| STORAGE)?,
        );
        Ok(data)
    } else {
        let (nonce, data) = bytes.split_at_checked(12).ok_or(STORAGE)?;
        cipher
            .decrypt(Nonce::from_slice(nonce), data)
            .map_err(|_| STORAGE)
    }
}

#[test]
fn corrupted_profile_is_rejected() {
    let mut sealed = protect(b"fixture".to_vec(), true).unwrap();
    sealed[0] ^= 1;
    assert!(protect(sealed, false).is_err());
    assert!(protect(Vec::new(), false).is_err());
}
