use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::Path,
};

use base64::{Engine, engine::general_purpose::STANDARD};
use chacha20poly1305::{
    ChaCha20Poly1305, Nonce,
    aead::{Aead, KeyInit},
};
use rand::RngCore;

/// Authenticated ChaCha20-Poly1305 credential vault for account CookieStores.
/// Format: 12-byte random nonce || AEAD ciphertext (identical to desktop vault format).
#[derive(Clone)]
pub struct CredentialVault {
    key: [u8; 32],
}

impl CredentialVault {
    pub fn from_key(key: [u8; 32]) -> Self {
        Self { key }
    }

    pub fn ephemeral() -> Self {
        let mut key = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut key);
        Self { key }
    }

    /// Loads a 32-byte key (raw 32 bytes or base64-encoded 32 bytes) from `path`.
    pub fn load_key_file(path: &Path) -> io::Result<Self> {
        let raw = fs::read(path)?;
        let key = decode_key_bytes(&raw)
            .ok_or_else(|| io::Error::other("Invalid credential key file; expected 32 bytes."))?;
        Ok(Self { key })
    }

    /// Loads or atomically provisions a private 32-byte key file at `path`.
    pub fn load_or_create_key_file(path: &Path) -> io::Result<Self> {
        if path.exists() {
            return Self::load_key_file(path);
        }
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent)?;
        }
        let mut key = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut key);
        let encoded = STANDARD.encode(key);
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(path) {
            Ok(mut file) => {
                file.write_all(encoded.as_bytes())?;
                file.sync_all()?;
                Ok(Self { key })
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Self::load_key_file(path),
            Err(error) => Err(error),
        }
    }

    pub fn seal(&self, plaintext: &[u8]) -> Result<Vec<u8>, &'static str> {
        let cipher = ChaCha20Poly1305::new((&self.key).into());
        let mut nonce = [0u8; 12];
        rand::thread_rng().fill_bytes(&mut nonce);
        let encrypted = cipher
            .encrypt(Nonce::from_slice(&nonce), plaintext)
            .map_err(|_| "凭证加密失败。")?;
        let mut out = Vec::with_capacity(12 + encrypted.len());
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&encrypted);
        Ok(out)
    }

    pub fn open(&self, sealed: &[u8]) -> Result<Vec<u8>, &'static str> {
        if sealed.len() < 28 {
            return Err("加密凭证已损坏。");
        }
        let cipher = ChaCha20Poly1305::new((&self.key).into());
        cipher
            .decrypt(Nonce::from_slice(&sealed[..12]), &sealed[12..])
            .map_err(|_| "加密凭证校验失败。")
    }
}

fn decode_key_bytes(raw: &[u8]) -> Option<[u8; 32]> {
    if raw.len() == 32 {
        return raw.try_into().ok();
    }
    let text = std::str::from_utf8(raw).ok()?.trim();
    if let Ok(decoded) = STANDARD.decode(text)
        && decoded.len() == 32
    {
        return decoded.try_into().ok();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seal_and_open_round_trip_with_unique_nonces() {
        let vault = CredentialVault::from_key([7u8; 32]);
        let a = vault.seal(b"cookie-jar").unwrap();
        let b = vault.seal(b"cookie-jar").unwrap();
        assert_ne!(a, b);
        assert_eq!(vault.open(&a).unwrap(), b"cookie-jar");
        assert_eq!(vault.open(&b).unwrap(), b"cookie-jar");
        assert!(CredentialVault::from_key([8u8; 32]).open(&a).is_err());
    }
}
