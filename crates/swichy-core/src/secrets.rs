use crate::error::CoreError;
use argon2::Argon2;
use chacha20poly1305::{
    aead::{Aead, KeyInit},
    XChaCha20Poly1305, XNonce,
};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const KEYRING_SERVICE: &str = "swichy-tts";

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SecretMode {
    OsKeychain,
    SessionOnly,
    PasswordVault,
}

#[derive(Serialize, Deserialize)]
struct VaultFile {
    salt_hex: String,
    nonce_hex: String,
    ciphertext_hex: String,
}

#[derive(Clone)]
pub struct SecretManager {
    mode: Arc<Mutex<SecretMode>>,
    session_map: Arc<Mutex<HashMap<String, String>>>,
    vault_path: PathBuf,
    vault_password: Arc<Mutex<Option<String>>>,
}

impl SecretManager {
    pub fn new(app_data_dir: impl AsRef<Path>) -> Self {
        Self {
            mode: Arc::new(Mutex::new(SecretMode::OsKeychain)),
            session_map: Arc::new(Mutex::new(HashMap::new())),
            vault_path: app_data_dir.as_ref().join("vault.enc"),
            vault_password: Arc::new(Mutex::new(None)),
        }
    }

    pub fn current_mode(&self) -> SecretMode {
        *self.mode.lock().expect("mode lock")
    }

    pub fn set_session_only_mode(&self) {
        *self.mode.lock().expect("mode lock") = SecretMode::SessionOnly;
    }

    pub fn unlock_or_init_password_vault(&self, password: &str) -> Result<(), CoreError> {
        if password.is_empty() {
            return Err(CoreError::Validation("Vault password cannot be empty.".into()));
        }
        if self.vault_path.exists() {
            let map = self.read_vault(password)?;
            *self.session_map.lock().expect("session map") = map;
        } else {
            self.write_vault(password, &HashMap::new())?;
        }
        *self.vault_password.lock().expect("vault pw") = Some(password.to_string());
        *self.mode.lock().expect("mode lock") = SecretMode::PasswordVault;
        Ok(())
    }

    pub fn store_secret(&self, keychain_ref: &str, secret: &str) -> Result<SecretMode, CoreError> {
        let mode = self.current_mode();
        match mode {
            SecretMode::OsKeychain => {
                let entry = keyring::Entry::new(KEYRING_SERVICE, keychain_ref)
                    .map_err(|e| CoreError::KeychainUnavailable(e.to_string()))?;
                entry
                    .set_password(secret)
                    .map_err(|e| CoreError::KeychainUnavailable(e.to_string()))?;
                Ok(SecretMode::OsKeychain)
            }
            SecretMode::SessionOnly => {
                self.session_map
                    .lock()
                    .expect("session map")
                    .insert(keychain_ref.to_string(), secret.to_string());
                Ok(SecretMode::SessionOnly)
            }
            SecretMode::PasswordVault => {
                let pw = self
                    .vault_password
                    .lock()
                    .expect("vault pw")
                    .clone()
                    .ok_or(CoreError::VaultLocked)?;
                let mut map = self.session_map.lock().expect("session map");
                map.insert(keychain_ref.to_string(), secret.to_string());
                self.write_vault(&pw, &map)?;
                Ok(SecretMode::PasswordVault)
            }
        }
    }

    pub fn get_secret(&self, keychain_ref: &str) -> Result<String, CoreError> {
        // Always check in-memory map first (covers SessionOnly & unlocked PasswordVault)
        if let Some(val) = self
            .session_map
            .lock()
            .expect("session map")
            .get(keychain_ref)
            .cloned()
        {
            return Ok(val);
        }
        match self.current_mode() {
            SecretMode::OsKeychain => {
                let entry = keyring::Entry::new(KEYRING_SERVICE, keychain_ref)
                    .map_err(|e| CoreError::KeychainUnavailable(e.to_string()))?;
                entry
                    .get_password()
                    .map_err(|e| CoreError::KeychainUnavailable(e.to_string()))
            }
            SecretMode::SessionOnly => {
                Err(CoreError::NotFound("API key not present in this session.".into()))
            }
            SecretMode::PasswordVault => Err(CoreError::VaultLocked),
        }
    }

    pub fn delete_secret(&self, keychain_ref: &str) -> Result<(), CoreError> {
        self.session_map
            .lock()
            .expect("session map")
            .remove(keychain_ref);
        match self.current_mode() {
            SecretMode::OsKeychain => {
                if let Ok(entry) = keyring::Entry::new(KEYRING_SERVICE, keychain_ref) {
                    let _ = entry.delete_credential();
                }
            }
            SecretMode::PasswordVault => {
                if let Some(pw) = self.vault_password.lock().expect("vault pw").clone() {
                    let map = self.session_map.lock().expect("session map");
                    self.write_vault(&pw, &map)?;
                }
            }
            SecretMode::SessionOnly => {}
        }
        Ok(())
    }

    /// Return all currently accessible secrets so logs/diagnostics can scrub them.
    pub fn known_secrets_for_redaction(&self) -> Vec<String> {
        self.session_map
            .lock()
            .expect("session map")
            .values()
            .cloned()
            .collect()
    }

    pub fn mask_key(raw: &str) -> String {
        let chars: Vec<char> = raw.trim().chars().collect();
        if chars.len() <= 8 {
            return "****".to_string();
        }
        let head: String = chars.iter().take(4).collect();
        let tail: String = chars[chars.len() - 4..].iter().collect();
        format!("{head}...{tail}")
    }

    fn derive_key(password: &str, salt: &[u8; 16]) -> Result<[u8; 32], CoreError> {
        let mut key = [0u8; 32];
        Argon2::default()
            .hash_password_into(password.as_bytes(), salt, &mut key)
            .map_err(|_| CoreError::VaultLocked)?;
        Ok(key)
    }

    fn write_vault(&self, password: &str, map: &HashMap<String, String>) -> Result<(), CoreError> {
        let mut salt = [0u8; 16];
        let mut nonce_bytes = [0u8; 24];
        rand::thread_rng().fill_bytes(&mut salt);
        rand::thread_rng().fill_bytes(&mut nonce_bytes);

        let key = Self::derive_key(password, &salt)?;
        let cipher = XChaCha20Poly1305::new_from_slice(&key).map_err(|_| CoreError::VaultLocked)?;
        let plaintext = serde_json::to_vec(map).expect("serialize vault");
        let ct = cipher
            .encrypt(XNonce::from_slice(&nonce_bytes), plaintext.as_ref())
            .map_err(|_| CoreError::VaultLocked)?;

        let vf = VaultFile {
            salt_hex: hex::encode(salt),
            nonce_hex: hex::encode(nonce_bytes),
            ciphertext_hex: hex::encode(ct),
        };
        let json = serde_json::to_string_pretty(&vf).expect("serialize vault wrapper");
        std::fs::write(&self.vault_path, json)?;
        Ok(())
    }

    fn read_vault(&self, password: &str) -> Result<HashMap<String, String>, CoreError> {
        let raw = std::fs::read_to_string(&self.vault_path)?;
        let vf: VaultFile = serde_json::from_str(&raw).map_err(|_| CoreError::VaultLocked)?;
        let salt_vec = hex::decode(&vf.salt_hex).map_err(|_| CoreError::VaultLocked)?;
        let nonce_vec = hex::decode(&vf.nonce_hex).map_err(|_| CoreError::VaultLocked)?;
        let ct = hex::decode(&vf.ciphertext_hex).map_err(|_| CoreError::VaultLocked)?;

        if salt_vec.len() != 16 || nonce_vec.len() != 24 {
            return Err(CoreError::VaultLocked);
        }
        let mut salt = [0u8; 16];
        salt.copy_from_slice(&salt_vec);
        let key = Self::derive_key(password, &salt)?;
        let cipher = XChaCha20Poly1305::new_from_slice(&key).map_err(|_| CoreError::VaultLocked)?;
        let pt = cipher
            .decrypt(XNonce::from_slice(&nonce_vec), ct.as_ref())
            .map_err(|_| CoreError::VaultLocked)?;
        serde_json::from_slice(&pt).map_err(|_| CoreError::VaultLocked)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn masks_key_cleanly() {
        assert_eq!(
            SecretManager::mask_key("AIzaSySWICHY_TEST_CANARY_KEY_9999"),
            "AIza...9999"
        );
    }

    #[test]
    fn password_vault_roundtrip_and_wrong_password_fails() {
        let dir = tempdir().unwrap();
        let mgr = SecretManager::new(dir.path());
        mgr.unlock_or_init_password_vault("strong-pass").unwrap();
        mgr.store_secret("k1", "AIzaSySWICHY_TEST_CANARY_KEY_9999").unwrap();

        let mgr2 = SecretManager::new(dir.path());
        assert!(mgr2.unlock_or_init_password_vault("wrong-pass").is_err());
        mgr2.unlock_or_init_password_vault("strong-pass").unwrap();
        assert_eq!(
            mgr2.get_secret("k1").unwrap(),
            "AIzaSySWICHY_TEST_CANARY_KEY_9999"
        );

        // Vault file on disk must never contain plaintext key
        let raw_vault = std::fs::read_to_string(dir.path().join("vault.enc")).unwrap();
        assert!(!raw_vault.contains("AIzaSySWICHY"));
    }
}
