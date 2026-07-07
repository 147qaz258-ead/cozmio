//! File-based plaintext storage fallback for environments without OS keystore.
//!
//! Data is stored as JSON in `~/.cozmio/.credentials.json`. On Unix, file
//! permissions are set to `0o600` (owner read/write only). A warning is
//! included in every [`UpdateResult`] reminding the user that credentials are
//! stored in plaintext.

use std::fs;
use std::path::PathBuf;

use super::types::{SecureStorage, SecureStorageData, SecureStorageError, UpdateResult};

/// Default filename for the plaintext credentials file.
const CREDENTIALS_FILE: &str = ".credentials.json";

/// Plaintext warning included in every update result.
const PLAINTEXT_WARNING: &str =
    "Credentials are stored in plaintext. Consider configuring OS keyring access.";

// ---------------------------------------------------------------------------
// PlaintextStorage
// ---------------------------------------------------------------------------

/// File-based plaintext storage for credentials.
///
/// Suitable as a fallback when the OS keyring is unavailable. Stores data as
/// JSON in `~/.cozmio/.credentials.json`.
pub struct PlaintextStorage {
    path: PathBuf,
}

impl PlaintextStorage {
    /// Create a new plaintext storage using the default path.
    ///
    /// The path is `~/.cozmio/.credentials.json`. If the home directory cannot
    /// be resolved, returns an error immediately.
    pub fn new() -> Result<Self, SecureStorageError> {
        let home = dirs::home_dir()
            .ok_or_else(|| SecureStorageError::IoError("Cannot determine home directory".into()))?;
        let dir = home.join(".cozmio");
        let path = dir.join(CREDENTIALS_FILE);
        Ok(Self { path })
    }

    /// Create a plaintext storage with an explicit file path (useful for
    /// testing).
    pub fn with_path(path: PathBuf) -> Self {
        Self { path }
    }

    /// Ensure the parent directory exists, creating it if needed.
    fn ensure_dir(&self) -> Result<(), SecureStorageError> {
        if let Some(parent) = self.path.parent() {
            if !parent.exists() {
                fs::create_dir_all(parent).map_err(|e| {
                    SecureStorageError::IoError(format!(
                        "Failed to create directory {}: {e}",
                        parent.display()
                    ))
                })?;
            }
        }
        Ok(())
    }

    /// Set file permissions to owner-only on Unix. No-op on Windows.
    #[cfg(unix)]
    fn set_permissions(&self) -> Result<(), SecureStorageError> {
        use std::os::unix::fs::PermissionsExt;
        let perms = fs::Permissions::from_mode(0o600);
        fs::set_permissions(&self.path, perms).map_err(|e| {
            SecureStorageError::IoError(format!(
                "Failed to set permissions on {}: {e}",
                self.path.display()
            ))
        })
    }

    #[cfg(not(unix))]
    fn set_permissions(&self) -> Result<(), SecureStorageError> {
        // Windows NTFS ACLs are the correct mechanism; no chmod equivalent.
        Ok(())
    }
}

impl SecureStorage for PlaintextStorage {
    fn name(&self) -> &str {
        "PlaintextStorage"
    }

    fn read(&self) -> Result<Option<SecureStorageData>, SecureStorageError> {
        if !self.path.exists() {
            return Ok(None);
        }
        let contents = fs::read_to_string(&self.path).map_err(|e| {
            SecureStorageError::IoError(format!("Failed to read {}: {e}", self.path.display()))
        })?;
        let data: SecureStorageData = serde_json::from_str(&contents)
            .map_err(|e| SecureStorageError::SerializationError(e.to_string()))?;
        Ok(Some(data))
    }

    fn update(&self, data: &SecureStorageData) -> Result<UpdateResult, SecureStorageError> {
        self.ensure_dir()?;
        let json_str = serde_json::to_string_pretty(data)
            .map_err(|e| SecureStorageError::SerializationError(e.to_string()))?;
        fs::write(&self.path, json_str.as_bytes()).map_err(|e| {
            SecureStorageError::IoError(format!("Failed to write {}: {e}", self.path.display()))
        })?;
        self.set_permissions()?;
        Ok(UpdateResult {
            success: true,
            warning: Some(PLAINTEXT_WARNING.into()),
        })
    }

    fn delete(&self) -> Result<bool, SecureStorageError> {
        if !self.path.exists() {
            return Ok(false);
        }
        fs::remove_file(&self.path).map_err(|e| {
            SecureStorageError::IoError(format!("Failed to delete {}: {e}", self.path.display()))
        })?;
        Ok(true)
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_and_read_roundtrip() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("test_creds.json");
        let storage = PlaintextStorage::with_path(path);

        let mut data = SecureStorageData::new();
        data.insert("api_key".into(), serde_json::json!("secret123"));

        let result = storage.update(&data).expect("update");
        assert!(result.success);
        assert!(result.warning.is_some());

        let read_back = storage.read().expect("read").expect("some data");
        assert_eq!(read_back.get("api_key").unwrap(), "secret123");
    }

    #[test]
    fn read_nonexistent_returns_none() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("no_such_file.json");
        let storage = PlaintextStorage::with_path(path);

        assert!(storage.read().expect("read").is_none());
    }

    #[test]
    fn delete_removes_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("delete_me.json");
        let storage = PlaintextStorage::with_path(path.clone());

        let data = SecureStorageData::new();
        storage.update(&data).expect("update");
        assert!(path.exists());

        let removed = storage.delete().expect("delete");
        assert!(removed);
        assert!(!path.exists());
    }

    #[test]
    fn delete_nonexistent_returns_false() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("ghost.json");
        let storage = PlaintextStorage::with_path(path);

        let removed = storage.delete().expect("delete");
        assert!(!removed);
    }

    #[test]
    fn update_includes_plaintext_warning() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("warn.json");
        let storage = PlaintextStorage::with_path(path);

        let data = SecureStorageData::new();
        let result = storage.update(&data).expect("update");
        assert!(result.warning.unwrap().contains("plaintext"));
    }

    #[test]
    fn ensure_dir_creates_parent() {
        let dir = tempfile::tempdir().expect("tempdir");
        let nested = dir.path().join("a").join("b").join("creds.json");
        let storage = PlaintextStorage::with_path(nested.clone());

        let data = SecureStorageData::new();
        storage.update(&data).expect("update with nested dir");
        assert!(nested.exists());
    }
}
