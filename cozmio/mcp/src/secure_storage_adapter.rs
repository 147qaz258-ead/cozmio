//! Adapter that implements MCP's [`SecureStorage`] trait by wrapping
//! [`cozmio_core::secure_storage::SecureStorage`].
//!
//! The core crate uses a generic `HashMap<String, serde_json::Value>` as its
//! data format, while MCP has a domain-specific [`SecureStorageData`] struct
//! with `mcp_oauth` and `mcp_oauth_client_config` fields. This adapter
//! serializes/deserializes between the two representations.

use std::collections::HashMap;

use super::auth_storage::{self, AuthStorageError};
use super::auth_types::SecureStorageData;

// ---------------------------------------------------------------------------
// CoreStorageAdapter
// ---------------------------------------------------------------------------

/// Wraps a `cozmio_core::secure_storage::SecureStorage` backend so it can be
/// used wherever MCP's `SecureStorage` trait is expected.
///
/// On `read()`: calls core's `read()`, then deserializes the
/// `HashMap<String, serde_json::Value>` into MCP's `SecureStorageData`.
///
/// On `update()`: serializes MCP's `SecureStorageData` into
/// `HashMap<String, serde_json::Value>`, then calls core's `update()`.
///
/// On `read_async()`: calls core's synchronous `read()` (core does not yet
/// support async I/O for secure storage).
pub struct CoreStorageAdapter {
    inner: Box<dyn cozmio_core::secure_storage::SecureStorage>,
}

impl CoreStorageAdapter {
    /// Create an adapter wrapping the given core storage backend.
    pub fn new(inner: Box<dyn cozmio_core::secure_storage::SecureStorage>) -> Self {
        Self { inner }
    }

    /// Create the default adapter: `FallbackStorage(KeyringStorage, PlaintextStorage)`.
    ///
    /// Falls back to plaintext file storage when the OS keyring is unavailable.
    pub fn default_fallback() -> Result<Self, String> {
        let primary = cozmio_core::secure_storage::KeyringStorage::new(None);
        let secondary = cozmio_core::secure_storage::PlaintextStorage::new()
            .map_err(|e| format!("failed to init PlaintextStorage: {}", e))?;
        let fallback = cozmio_core::secure_storage::FallbackStorage::new(
            Box::new(primary),
            Box::new(secondary),
        );
        Ok(Self::new(Box::new(fallback)))
    }
}

// ---------------------------------------------------------------------------
// Conversion helpers
// ---------------------------------------------------------------------------

/// Convert MCP's domain-specific `SecureStorageData` into the core crate's
/// generic `HashMap<String, serde_json::Value>`.
fn mcp_data_to_core(data: &SecureStorageData) -> HashMap<String, serde_json::Value> {
    match serde_json::to_value(data) {
        Ok(serde_json::Value::Object(map)) => map.into_iter().collect(),
        _ => HashMap::new(),
    }
}

/// Convert the core crate's generic `HashMap<String, serde_json::Value>` into
/// MCP's domain-specific `SecureStorageData`.
fn core_data_to_mcp(data: &HashMap<String, serde_json::Value>) -> SecureStorageData {
    let val = serde_json::Value::Object(data.clone().into_iter().collect());
    serde_json::from_value(val).unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Map core errors to MCP auth errors
// ---------------------------------------------------------------------------

fn map_core_error(e: cozmio_core::secure_storage::SecureStorageError) -> AuthStorageError {
    match e {
        cozmio_core::secure_storage::SecureStorageError::IoError(msg) => {
            AuthStorageError::Io(std::io::Error::new(std::io::ErrorKind::Other, msg))
        }
        cozmio_core::secure_storage::SecureStorageError::KeyringError(msg) => {
            AuthStorageError::Io(std::io::Error::new(std::io::ErrorKind::Other, msg))
        }
        cozmio_core::secure_storage::SecureStorageError::SerializationError(msg) => {
            // Wrap as an IO error with the serialization message since
            // serde_json::Error cannot be constructed from a string.
            AuthStorageError::Io(std::io::Error::new(std::io::ErrorKind::InvalidData, msg))
        }
        cozmio_core::secure_storage::SecureStorageError::NotFound => AuthStorageError::NoData,
    }
}

// ---------------------------------------------------------------------------
// Trait impl
// ---------------------------------------------------------------------------

impl auth_storage::SecureStorage for CoreStorageAdapter {
    fn read(&self) -> auth_storage::Result<Option<SecureStorageData>> {
        match self.inner.read() {
            Ok(Some(data)) => Ok(Some(core_data_to_mcp(&data))),
            Ok(None) => Ok(None),
            Err(e) => Err(map_core_error(e)),
        }
    }

    fn read_async(&self) -> auth_storage::Result<Option<SecureStorageData>> {
        // Core does not yet support async I/O; delegate to the sync path.
        self.read()
    }

    fn update(&self, data: SecureStorageData) -> auth_storage::Result<()> {
        let core_data = mcp_data_to_core(&data);
        self.inner.update(&core_data).map_err(map_core_error)?;
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Mutex;

    /// In-memory core storage for testing.
    struct MemoryCoreStorage {
        data: Mutex<Option<cozmio_core::secure_storage::SecureStorageData>>,
    }

    impl MemoryCoreStorage {
        fn new() -> Self {
            Self {
                data: Mutex::new(None),
            }
        }
    }

    impl cozmio_core::secure_storage::SecureStorage for MemoryCoreStorage {
        fn name(&self) -> &str {
            "MemoryCoreStorage"
        }

        fn read(
            &self,
        ) -> Result<
            Option<cozmio_core::secure_storage::SecureStorageData>,
            cozmio_core::secure_storage::SecureStorageError,
        > {
            Ok(self.data.lock().unwrap().clone())
        }

        fn update(
            &self,
            data: &cozmio_core::secure_storage::SecureStorageData,
        ) -> Result<
            cozmio_core::secure_storage::UpdateResult,
            cozmio_core::secure_storage::SecureStorageError,
        > {
            *self.data.lock().unwrap() = Some(data.clone());
            Ok(cozmio_core::secure_storage::UpdateResult {
                success: true,
                warning: None,
            })
        }

        fn delete(&self) -> Result<bool, cozmio_core::secure_storage::SecureStorageError> {
            let existed = self.data.lock().unwrap().is_some();
            *self.data.lock().unwrap() = None;
            Ok(existed)
        }
    }

    #[test]
    fn roundtrip_empty_data() {
        let core = MemoryCoreStorage::new();
        let adapter = CoreStorageAdapter::new(Box::new(core));

        // Read from empty storage.
        let result = adapter.read().expect("read");
        assert!(result.is_none());

        // Write default MCP data.
        let data = SecureStorageData::default();
        adapter.update(data).expect("update");

        // Read back.
        let result = adapter.read().expect("read").expect("some");
        assert!(result.mcp_oauth.is_empty());
        assert!(result.mcp_oauth_client_config.is_empty());
    }

    #[test]
    fn roundtrip_with_oauth_entries() {
        let core = MemoryCoreStorage::new();
        let adapter = CoreStorageAdapter::new(Box::new(core));

        let mut data = SecureStorageData::default();
        let mut oauth_map = HashMap::new();
        oauth_map.insert(
            "server_key_1".to_string(),
            super::super::auth_types::OAuthTokenEntry {
                server_name: "test-server".to_string(),
                server_url: "https://example.com".to_string(),
                access_token: "at_123".to_string(),
                ..Default::default()
            },
        );
        data.mcp_oauth = oauth_map;

        adapter.update(data.clone()).expect("update");
        let result = adapter.read().expect("read").expect("some");

        assert_eq!(result.mcp_oauth.len(), 1);
        let entry = result.mcp_oauth.get("server_key_1").expect("entry");
        assert_eq!(entry.server_name, "test-server");
        assert_eq!(entry.access_token, "at_123");
    }

    #[test]
    fn read_async_delegates_to_sync() {
        let core = MemoryCoreStorage::new();
        let adapter = CoreStorageAdapter::new(Box::new(core));

        let data = SecureStorageData::default();
        adapter.update(data).expect("update");

        let sync_result = adapter.read().expect("sync read");
        let async_result = adapter.read_async().expect("async read");
        assert_eq!(sync_result.is_some(), async_result.is_some());
    }
}
