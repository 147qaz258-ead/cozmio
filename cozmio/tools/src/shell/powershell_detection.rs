//! PowerShell detection on the system.
//!
//! Finds PowerShell via PATH, preferring `pwsh` (PowerShell Core 7+)
//! and falling back to `powershell` (5.1). On Linux, snap launchers
//! are detected and bypassed in favor of direct binary paths.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use once_cell::sync::Lazy;

/// PowerShell edition inferred from the binary name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PowerShellEdition {
    /// PowerShell 7+ (`pwsh` / `pwsh.exe`). Supports `&&`, `||`, `?:`, `??`.
    Core,
    /// Windows PowerShell 5.1 (`powershell` / `powershell.exe`).
    /// No pipeline chain operators, stderr-sets-$? bug, UTF-16 default.
    Desktop,
}

/// Cached PowerShell path (lazy-initialized once).
static CACHED_PATH: Lazy<Mutex<Option<Option<String>>>> = Lazy::new(|| Mutex::new(None));

/// Probe whether a path points to an existing regular file.
fn probe_path(p: &Path) -> Option<String> {
    match std::fs::metadata(p) {
        Ok(meta) if meta.is_file() => p.to_str().map(|s| s.to_string()),
        _ => None,
    }
}

/// Resolve a symlink to its target. Returns the original path on error.
fn realpath(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

/// Check if a path is inside `/snap/`.
fn is_snap_path(p: &Path) -> bool {
    p.starts_with("/snap/")
}

/// Search PATH for an executable by name.
fn which(name: &str) -> Option<String> {
    let path_var = std::env::var("PATH").ok()?;
    let separator = if cfg!(target_os = "windows") {
        ';'
    } else {
        ':'
    };

    for dir in path_var.split(separator) {
        let candidate = Path::new(dir).join(name);
        // On Windows, also try with .exe extension
        let candidates = if cfg!(target_os = "windows") && !name.ends_with(".exe") {
            vec![
                candidate.clone(),
                Path::new(dir).join(format!("{}.exe", name)),
            ]
        } else {
            vec![candidate.clone()]
        };
        for c in &candidates {
            if c.is_file() {
                return c.to_str().map(|s| s.to_string());
            }
        }
    }
    None
}

/// Attempts to find PowerShell on the system via PATH.
///
/// Prefers `pwsh` (PowerShell Core 7+), falls back to `powershell` (5.1).
///
/// On Linux, if PATH resolves to a snap launcher (`/snap/...`) — directly or
/// via a symlink chain like `/usr/bin/pwsh -> /snap/bin/pwsh` — probe known
/// apt/rpm install locations instead: the snap launcher can hang in
/// subprocesses while snapd initializes confinement, but the underlying
/// binary at `/opt/microsoft/powershell/7/pwsh` is reliable.
pub fn find_power_shell() -> Option<String> {
    if let Some(pwsh_path) = which("pwsh") {
        // Snap launcher hangs in subprocesses. Prefer the direct binary.
        if cfg!(target_os = "linux") {
            let resolved = realpath(Path::new(&pwsh_path));
            if is_snap_path(Path::new(&pwsh_path)) || is_snap_path(&resolved) {
                let direct = probe_path(Path::new("/opt/microsoft/powershell/7/pwsh"))
                    .or_else(|| probe_path(Path::new("/usr/bin/pwsh")));
                if let Some(d) = direct {
                    let direct_resolved = realpath(Path::new(&d));
                    if !is_snap_path(Path::new(&d)) && !is_snap_path(&direct_resolved) {
                        return Some(d);
                    }
                }
            }
        }
        return Some(pwsh_path);
    }

    if let Some(ps_path) = which("powershell") {
        return Some(ps_path);
    }

    None
}

/// Gets the cached PowerShell path. Returns a memoized result that resolves
/// to the PowerShell executable path or None.
pub fn get_cached_power_shell_path() -> Option<String> {
    let mut cache = CACHED_PATH.lock().ok()?;
    if cache.is_none() {
        *cache = Some(find_power_shell());
    }
    cache.clone().flatten()
}

/// Infers the PowerShell edition from the binary name without spawning.
///
/// - `pwsh` / `pwsh.exe` -> `Core` (PowerShell 7+: supports `&&`, `||`, `?:`, `??`)
/// - `powershell` / `powershell.exe` -> `Desktop` (Windows PowerShell 5.1)
pub fn get_power_shell_edition() -> Option<PowerShellEdition> {
    let p = get_cached_power_shell_path()?;
    let base = Path::new(&p)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();

    match base.as_str() {
        "pwsh" => Some(PowerShellEdition::Core),
        _ => Some(PowerShellEdition::Desktop),
    }
}

/// Resets the cached PowerShell path. Only for testing.
pub fn reset_power_shell_cache() {
    if let Ok(mut cache) = CACHED_PATH.lock() {
        *cache = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edition_from_pwsh_path() {
        assert_eq!(
            infer_edition_from_path("/opt/microsoft/powershell/7/pwsh"),
            Some(PowerShellEdition::Core)
        );
    }

    #[test]
    fn edition_from_powershell_path() {
        assert_eq!(
            infer_edition_from_path(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe"),
            Some(PowerShellEdition::Desktop)
        );
    }

    #[test]
    fn edition_from_pwsh_exe_path() {
        assert_eq!(
            infer_edition_from_path(r"C:\Program Files\PowerShell\7\pwsh.exe"),
            Some(PowerShellEdition::Core)
        );
    }

    /// Helper for testing: infer edition directly from a path string.
    fn infer_edition_from_path(p: &str) -> Option<PowerShellEdition> {
        let base = Path::new(p)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();
        match base.as_str() {
            "pwsh" => Some(PowerShellEdition::Core),
            _ => Some(PowerShellEdition::Desktop),
        }
    }
}
