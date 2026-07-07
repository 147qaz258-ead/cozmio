//! Core types for the secure storage subsystem.
//!
//! [`SecureStorage`] is the trait all backends implement. [`SecureStorageData`]
//! is a flexible JSON map. [`SecureStorageError`] covers I/O, keyring, and
//! serialization failures. [`UpdateResult`] reports success with an optional
//! warning.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// Flexible JSON data stored by secure storage backends.
pub type SecureStorageData = HashMap<String, serde_json::Value>;

/// Result of an update operation.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UpdateResult {
    /// Whether the update succeeded.
    pub success: bool,

    /// Optional warning (e.g. plaintext storage is insecure).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
}

/// Errors that can occur during secure storage operations.
#[derive(Debug, thiserror::Error)]
pub enum SecureStorageError {
    /// An I/O error occurred (file not found, permission denied, etc.).
    #[error("I/O error: {0}")]
    IoError(String),

    /// The OS keyring is unavailable or returned an error.
    #[error("Keyring error: {0}")]
    KeyringError(String),

    /// Failed to serialize or deserialize stored data.
    #[error("Serialization error: {0}")]
    SerializationError(String),

    /// The requested item was not found.
    #[error("Not found")]
    NotFound,
}

/// Trait for secure storage backends.
///
/// All implementations must be `Send + Sync` so they can be shared across
/// threads. Backends store arbitrary JSON data keyed by the backend's own
/// identity (e.g. keyring service + username, or file path).
pub trait SecureStorage: Send + Sync {
    /// Human-readable name for this storage backend.
    fn name(&self) -> &str;

    /// Read the stored data. Returns `Ok(None)` if no data exists yet.
    fn read(&self) -> Result<Option<SecureStorageData>, SecureStorageError>;

    /// Write (create or replace) the stored data.
    fn update(&self, data: &SecureStorageData) -> Result<UpdateResult, SecureStorageError>;

    /// Delete the stored data. Returns whether data was actually removed.
    fn delete(&self) -> Result<bool, SecureStorageError>;
}
