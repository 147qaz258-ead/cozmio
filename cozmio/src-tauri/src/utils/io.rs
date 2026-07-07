use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrepMatch {
    pub path: PathBuf,
    pub line_number: usize,
    pub line: String,
}

pub fn read_file(path: &Path) -> std::io::Result<String> {
    std::fs::read_to_string(path)
}

pub fn write_file(path: &Path, content: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, content)
}

pub fn grep_files(dir: &Path, pattern: &str, limit: usize) -> std::io::Result<Vec<GrepMatch>> {
    let mut matches = Vec::new();
    grep_dir(dir, pattern, limit, &mut matches)?;
    matches.sort_by(|a, b| a.path.cmp(&b.path).then(a.line_number.cmp(&b.line_number)));
    Ok(matches)
}

pub fn glob_files(dir: &Path, pattern: &str) -> std::io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    glob_dir(dir, pattern, &mut files)?;
    files.sort();
    Ok(files)
}

fn grep_dir(
    dir: &Path,
    pattern: &str,
    limit: usize,
    matches: &mut Vec<GrepMatch>,
) -> std::io::Result<()> {
    if matches.len() >= limit || !dir.exists() {
        return Ok(());
    }

    for entry in std::fs::read_dir(dir)? {
        if matches.len() >= limit {
            break;
        }
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            grep_dir(&path, pattern, limit, matches)?;
            continue;
        }
        let Ok(content) = std::fs::read_to_string(&path) else {
            continue;
        };
        for (idx, line) in content.lines().enumerate() {
            if matches.len() >= limit {
                break;
            }
            if line.contains(pattern) {
                matches.push(GrepMatch {
                    path: path.clone(),
                    line_number: idx + 1,
                    line: line.to_string(),
                });
            }
        }
    }
    Ok(())
}

fn glob_dir(dir: &Path, pattern: &str, files: &mut Vec<PathBuf>) -> std::io::Result<()> {
    if !dir.exists() {
        return Ok(());
    }

    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            glob_dir(&path, pattern, files)?;
        } else if path_matches(&path, pattern) {
            files.push(path);
        }
    }
    Ok(())
}

fn path_matches(path: &Path, pattern: &str) -> bool {
    let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };

    if pattern == "*" {
        return true;
    }
    if let Some(ext) = pattern.strip_prefix("*.") {
        return path.extension().and_then(|value| value.to_str()) == Some(ext);
    }
    file_name.contains(pattern)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_write_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("nested").join("note.md");
        write_file(&path, "hello").unwrap();
        assert_eq!(read_file(&path).unwrap(), "hello");
    }

    #[test]
    fn grep_files_returns_line_matches() {
        let tmp = tempfile::tempdir().unwrap();
        write_file(&tmp.path().join("a.md"), "alpha\nbeta").unwrap();
        write_file(&tmp.path().join("nested").join("b.md"), "beta\nbeta").unwrap();
        let matches = grep_files(tmp.path(), "beta", 10).unwrap();
        assert_eq!(matches.len(), 3);
        assert_eq!(matches[0].line_number, 2);
    }

    #[test]
    fn glob_files_matches_extension_recursively() {
        let tmp = tempfile::tempdir().unwrap();
        write_file(&tmp.path().join("a.md"), "a").unwrap();
        write_file(&tmp.path().join("nested").join("b.txt"), "b").unwrap();
        write_file(&tmp.path().join("nested").join("c.md"), "c").unwrap();
        let files = glob_files(tmp.path(), "*.md").unwrap();
        assert_eq!(files.len(), 2);
    }
}
