use std::fs;
use std::path::{Path, PathBuf};

pub fn ensure_token(data_dir: &Path) -> std::io::Result<String> {
    let token_path = token_path(data_dir);
    if token_path.exists() {
        let token = fs::read_to_string(&token_path)?;
        Ok(token.trim().to_string())
    } else {
        let token = generate_token();
        fs::create_dir_all(data_dir.join("cozmio"))?;
        fs::write(&token_path, &token)?;
        Ok(token)
    }
}

pub fn validate_token(provided: &str, data_dir: &Path) -> bool {
    match fs::read_to_string(token_path(data_dir)) {
        Ok(stored) => stored.trim() == provided,
        Err(_) => false,
    }
}

pub fn token_path(data_dir: &Path) -> PathBuf {
    data_dir.join("cozmio").join("api_token")
}

fn generate_token() -> String {
    use std::fmt::Write;
    let bytes: [u8; 32] = rand_bytes();
    let mut s = String::with_capacity(64);
    for b in &bytes {
        write!(s, "{:02x}", b).unwrap();
    }
    s
}

fn rand_bytes() -> [u8; 32] {
    use uuid::Uuid;
    let mut buf = [0u8; 32];
    let u1 = Uuid::new_v4();
    let u2 = Uuid::new_v4();
    buf[..16].copy_from_slice(u1.as_bytes());
    buf[16..].copy_from_slice(u2.as_bytes());
    buf
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ensure_token_creates_and_reads() {
        let tmp = tempfile::tempdir().unwrap();
        let token1 = ensure_token(tmp.path()).unwrap();
        assert_eq!(token1.len(), 64);
        let token2 = ensure_token(tmp.path()).unwrap();
        assert_eq!(token1, token2);
    }

    #[test]
    fn test_validate_token_correct() {
        let tmp = tempfile::tempdir().unwrap();
        let token = ensure_token(tmp.path()).unwrap();
        assert!(validate_token(&token, tmp.path()));
    }

    #[test]
    fn test_validate_token_wrong() {
        let tmp = tempfile::tempdir().unwrap();
        ensure_token(tmp.path()).unwrap();
        assert!(!validate_token("wrong-token", tmp.path()));
    }
}
