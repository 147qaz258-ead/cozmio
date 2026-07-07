//! Secure storage subsystem for Cozmio credentials and secrets.
//!
//! Provides a trait-based abstraction ([`SecureStorage`]) with two
//! implementations:
//!
//! - [`keyring_storage::KeyringStorage`] — cross-platform OS keystore via the
//!   `keyring` crate.
//! - [`plaintext_storage::PlaintextStorage`] — file-based JSON fallback for
//!   environments where the OS keystore is unavailable.
//!
//! [`fallback::FallbackStorage`] combines a primary and secondary backend,
//! trying the primary first and falling back to the secondary on failure.

pub mod fallback;
pub mod keyring_storage;
pub mod plaintext_storage;
pub mod types;

pub use fallback::FallbackStorage;
pub use keyring_storage::KeyringStorage;
pub use plaintext_storage::PlaintextStorage;
pub use types::{SecureStorage, SecureStorageData, SecureStorageError, UpdateResult};
