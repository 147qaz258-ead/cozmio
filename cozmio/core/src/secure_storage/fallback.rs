//! Fallback storage that tries a primary backend first, then a secondary.
//!
//! [`FallbackStorage`] wraps two [`SecureStorage`] implementations. On read it
//! tries the primary first; if that fails or returns `None`, it falls back to
//! the secondary. On update it tries the primary; if that fails it writes to
//! the secondary and, if the primary previously had data, deletes the stale
//! entry from the primary. On delete it removes data from both backends.

use super::types::{SecureStorage, SecureStorageData, SecureStorageError, UpdateResult};

// ---------------------------------------------------------------------------
// FallbackStorage
// ---------------------------------------------------------------------------

/// Storage that delegates to a primary backend, falling back to a secondary
/// on failure.
pub struct FallbackStorage {
    primary: Box<dyn SecureStorage>,
    secondary: Box<dyn SecureStorage>,
}

impl FallbackStorage {
    /// Create a new fallback storage with the given primary and secondary
    /// backends.
    pub fn new(primary: Box<dyn SecureStorage>, secondary: Box<dyn SecureStorage>) -> Self {
        Self { primary, secondary }
    }
}

impl SecureStorage for FallbackStorage {
    fn name(&self) -> &str {
        // Report the primary's name so callers can identify the preferred
        // backend.
        self.primary.name()
    }

    fn read(&self) -> Result<Option<SecureStorageData>, SecureStorageError> {
        // Try primary first.
        match self.primary.read() {
            Ok(Some(data)) => return Ok(Some(data)),
            Ok(None) => {
                // Primary has no data — try secondary.
            }
            Err(_) => {
                // Primary failed — try secondary.
            }
        }
        self.secondary.read()
    }

    fn update(&self, data: &SecureStorageData) -> Result<UpdateResult, SecureStorageError> {
        // Try primary first.
        match self.primary.update(data) {
            Ok(result) => return Ok(result),
            Err(_) => {
                // Primary failed — fall back to secondary.
            }
        }

        let result = self.secondary.update(data)?;

        // If the primary previously had data, try to delete the stale entry.
        // A failure to delete from primary is not fatal — the secondary write
        // already succeeded.
        if let Ok(Some(_)) = self.primary.read() {
            let _ = self.primary.delete();
        }

        Ok(result)
    }

    fn delete(&self) -> Result<bool, SecureStorageError> {
        let primary_deleted = self.primary.delete().unwrap_or(false);
        let secondary_deleted = self.secondary.delete()?;
        Ok(primary_deleted || secondary_deleted)
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// In-memory storage for testing.
    struct MemoryStorage {
        name: String,
        data: Mutex<Option<SecureStorageData>>,
        fail_writes: Mutex<bool>,
    }

    impl MemoryStorage {
        fn new(name: &str) -> Self {
            Self {
                name: name.into(),
                data: Mutex::new(None),
                fail_writes: Mutex::new(false),
            }
        }

        fn set_fail_writes(&self, fail: bool) {
            *self.fail_writes.lock().unwrap() = fail;
        }
    }

    impl SecureStorage for MemoryStorage {
        fn name(&self) -> &str {
            &self.name
        }

        fn read(&self) -> Result<Option<SecureStorageData>, SecureStorageError> {
            let guard = self.data.lock().unwrap();
            Ok(guard.clone())
        }

        fn update(&self, data: &SecureStorageData) -> Result<UpdateResult, SecureStorageError> {
            if *self.fail_writes.lock().unwrap() {
                return Err(SecureStorageError::IoError("simulated failure".into()));
            }
            let mut guard = self.data.lock().unwrap();
            *guard = Some(data.clone());
            Ok(UpdateResult {
                success: true,
                warning: None,
            })
        }

        fn delete(&self) -> Result<bool, SecureStorageError> {
            if *self.fail_writes.lock().unwrap() {
                return Err(SecureStorageError::IoError("simulated failure".into()));
            }
            let mut guard = self.data.lock().unwrap();
            let existed = guard.is_some();
            *guard = None;
            Ok(existed)
        }
    }

    fn make_data(key: &str, value: &str) -> SecureStorageData {
        let mut d = SecureStorageData::new();
        d.insert(key.into(), serde_json::json!(value));
        d
    }

    #[test]
    fn read_from_primary_when_available() {
        let primary = MemoryStorage::new("primary");
        let secondary = MemoryStorage::new("secondary");

        // Pre-populate primary.
        let data = make_data("k", "from_primary");
        primary.update(&data).expect("update primary");

        let fallback = FallbackStorage::new(Box::new(primary), Box::new(secondary));
        let result = fallback.read().expect("read").expect("some");
        assert_eq!(result.get("k").unwrap(), "from_primary");
    }

    #[test]
    fn read_falls_back_to_secondary() {
        let primary = MemoryStorage::new("primary");
        let secondary = MemoryStorage::new("secondary");

        // Only secondary has data.
        let data = make_data("k", "from_secondary");
        secondary.update(&data).expect("update secondary");

        let fallback = FallbackStorage::new(Box::new(primary), Box::new(secondary));
        let result = fallback.read().expect("read").expect("some");
        assert_eq!(result.get("k").unwrap(), "from_secondary");
    }

    #[test]
    fn update_writes_to_primary() {
        let primary = MemoryStorage::new("primary");
        let secondary = MemoryStorage::new("secondary");

        let fallback = FallbackStorage::new(Box::new(primary), Box::new(secondary));
        let data = make_data("k", "v");
        let result = fallback.update(&data).expect("update");
        assert!(result.success);

        // Verify primary has the data.
        let read = fallback.read().expect("read").expect("some");
        assert_eq!(read.get("k").unwrap(), "v");
    }

    #[test]
    fn update_falls_back_when_primary_fails() {
        let primary = MemoryStorage::new("primary");
        let secondary = MemoryStorage::new("secondary");

        primary.set_fail_writes(true);

        let fallback = FallbackStorage::new(Box::new(primary), Box::new(secondary));
        let data = make_data("k", "fallback_v");
        let result = fallback.update(&data).expect("update");
        assert!(result.success);

        // Read back through fallback to verify secondary has the data.
        let read = fallback.read().expect("read").expect("some");
        assert_eq!(read.get("k").unwrap(), "fallback_v");
    }

    #[test]
    fn delete_removes_from_both() {
        let primary = MemoryStorage::new("primary");
        let secondary = MemoryStorage::new("secondary");

        let data = make_data("k", "v");
        primary.update(&data.clone()).expect("p");
        secondary.update(&data).expect("s");

        let fallback = FallbackStorage::new(Box::new(primary), Box::new(secondary));
        let deleted = fallback.delete().expect("delete");
        assert!(deleted);
    }

    #[test]
    fn name_returns_primary_name() {
        let primary = MemoryStorage::new("Keyring");
        let secondary = MemoryStorage::new("Plaintext");
        let fallback = FallbackStorage::new(Box::new(primary), Box::new(secondary));
        assert_eq!(fallback.name(), "Keyring");
    }
}
