//! Cross-platform secure storage using the OS keystore via the `keyring` crate.
//!
//! On Windows this uses the Credential Manager; on macOS the Keychain; on
//! Linux the Secret Service (e.g. GNOME Keyring). Data is stored as a JSON
//! string inside a single keyring entry identified by service name and
//! username.

use std::env;

use super::types::{SecureStorage, SecureStorageData, SecureStorageError, UpdateResult};

// ---------------------------------------------------------------------------
// KeyringStorage
// ---------------------------------------------------------------------------

/// Secure storage backed by the OS keyring.
pub struct KeyringStorage {
    service: String,
    username: String,
}

impl KeyringStorage {
    /// Create a new keyring storage entry.
    ///
    /// `suffix` is appended to the service name `"Cozmio"` so multiple logical
    /// stores can coexist (e.g. `"Cozmio-Tokens"`, `"Cozmio-ApiKeys"`).
    pub fn new(suffix: Option<&str>) -> Self {
        let service = match suffix {
            Some(s) => format!("Cozmio-{s}"),
            None => "Cozmio".into(),
        };
        let username = env::var("COZMIO_KEYRING_USER")
            .or_else(|_| env::var("USER").or_else(|_| env::var("USERNAME")))
            .unwrap_or_else(|_| "default".into());
        Self { service, username }
    }

    /// Build a `keyring::Entry` from the stored service and username.
    fn entry(&self) -> Result<keyring::Entry, SecureStorageError> {
        keyring::Entry::new(&self.service, &self.username)
            .map_err(|e| SecureStorageError::KeyringError(e.to_string()))
    }
}

impl SecureStorage for KeyringStorage {
    fn name(&self) -> &str {
        &self.service
    }

    fn read(&self) -> Result<Option<SecureStorageData>, SecureStorageError> {
        let entry = self.entry()?;
        let json_str = match entry.get_password() {
            Ok(s) => s,
            Err(keyring::Error::NoEntry) => return Ok(None),
            Err(e) => return Err(SecureStorageError::KeyringError(e.to_string())),
        };
        let data: SecureStorageData = serde_json::from_str(&json_str)
            .map_err(|e| SecureStorageError::SerializationError(e.to_string()))?;
        Ok(Some(data))
    }

    fn update(&self, data: &SecureStorageData) -> Result<UpdateResult, SecureStorageError> {
        let entry = self.entry()?;
        let json_str = serde_json::to_string(data)
            .map_err(|e| SecureStorageError::SerializationError(e.to_string()))?;
        entry
            .set_password(&json_str)
            .map_err(|e| SecureStorageError::KeyringError(e.to_string()))?;
        Ok(UpdateResult {
            success: true,
            warning: None,
        })
    }

    fn delete(&self) -> Result<bool, SecureStorageError> {
        let entry = self.entry()?;
        match entry.delete_credential() {
            Ok(()) => Ok(true),
            Err(keyring::Error::NoEntry) => Ok(false),
            Err(e) => Err(SecureStorageError::KeyringError(e.to_string())),
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_without_suffix_uses_base_service() {
        let storage = KeyringStorage::new(None);
        assert_eq!(storage.service, "Cozmio");
    }

    #[test]
    fn new_with_suffix_appends() {
        let storage = KeyringStorage::new(Some("Tokens"));
        assert_eq!(storage.service, "Cozmio-Tokens");
    }

    #[test]
    fn name_returns_service() {
        let storage = KeyringStorage::new(Some("ApiKeys"));
        assert_eq!(storage.name(), "Cozmio-ApiKeys");
    }
}
