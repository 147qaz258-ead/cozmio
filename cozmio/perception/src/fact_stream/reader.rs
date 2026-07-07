//! Fact-stream reader (inlined from cozmio_memory).

use super::schema::WindowSnapshot;
use super::storage::FactStreamStorage;

pub struct FactStreamReader {
    storage: FactStreamStorage,
}

impl FactStreamReader {
    pub fn new(storage: FactStreamStorage) -> Self {
        Self { storage }
    }

    pub fn range(&self, from_ts: i64, to_ts: i64) -> std::io::Result<Vec<WindowSnapshot>> {
        self.storage.read_range(from_ts, to_ts)
    }

    pub fn latest(&self) -> std::io::Result<Option<WindowSnapshot>> {
        self.storage.read_latest()
    }
}
