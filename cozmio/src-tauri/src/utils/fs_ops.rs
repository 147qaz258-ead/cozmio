use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub trait FsOps: Send + Sync {
    fn read_to_string(&self, path: &Path) -> std::io::Result<String>;
    fn write_string(&self, path: &Path, content: &str) -> std::io::Result<()>;
    fn create_dir_all(&self, path: &Path) -> std::io::Result<()>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct RealFsOps;

impl FsOps for RealFsOps {
    fn read_to_string(&self, path: &Path) -> std::io::Result<String> {
        std::fs::read_to_string(path)
    }

    fn write_string(&self, path: &Path, content: &str) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, content)
    }

    fn create_dir_all(&self, path: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(path)
    }
}

#[derive(Debug, Default, Clone)]
pub struct MockFsOps {
    files: Arc<Mutex<BTreeMap<PathBuf, String>>>,
    dirs: Arc<Mutex<Vec<PathBuf>>>,
}

impl MockFsOps {
    pub fn written_string(&self, path: &Path) -> Option<String> {
        self.files.lock().ok()?.get(path).cloned()
    }

    pub fn created_dirs(&self) -> Vec<PathBuf> {
        self.dirs
            .lock()
            .map(|dirs| dirs.clone())
            .unwrap_or_default()
    }
}

impl FsOps for MockFsOps {
    fn read_to_string(&self, path: &Path) -> std::io::Result<String> {
        self.files
            .lock()
            .map_err(|_| std::io::Error::new(std::io::ErrorKind::Other, "mock fs poisoned"))?
            .get(path)
            .cloned()
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "mock file missing"))
    }

    fn write_string(&self, path: &Path, content: &str) -> std::io::Result<()> {
        self.files
            .lock()
            .map_err(|_| std::io::Error::new(std::io::ErrorKind::Other, "mock fs poisoned"))?
            .insert(path.to_path_buf(), content.to_string());
        Ok(())
    }

    fn create_dir_all(&self, path: &Path) -> std::io::Result<()> {
        self.dirs
            .lock()
            .map_err(|_| std::io::Error::new(std::io::ErrorKind::Other, "mock fs poisoned"))?
            .push(path.to_path_buf());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mock_fs_roundtrips_written_content() {
        let fs = MockFsOps::default();
        let path = PathBuf::from("memory/USER.md");
        fs.write_string(&path, "hello").unwrap();
        assert_eq!(fs.read_to_string(&path).unwrap(), "hello");
        assert_eq!(fs.written_string(&path).unwrap(), "hello");
    }

    #[test]
    fn mock_fs_records_created_dirs() {
        let fs = MockFsOps::default();
        fs.create_dir_all(Path::new("memory")).unwrap();
        assert_eq!(fs.created_dirs(), vec![PathBuf::from("memory")]);
    }
}
