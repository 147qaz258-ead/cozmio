//! Sandbox and directory logic for filesystem permissions.
//!
//! Contains temp directory resolution, scratchpad management, session
//! memory paths, bundled skills root, and settings paths.

use once_cell::sync::Lazy;
use rand::Rng;

use super::sanitize_path;

// ---------------------------------------------------------------------------
// Scratchpad feature flag
// ---------------------------------------------------------------------------

/// Check if the scratchpad feature is enabled.
pub fn is_scratchpad_enabled() -> bool {
    std::env::var("COZMIO_SCRATCHPAD_ENABLED")
        .map(|v| v == "1")
        .unwrap_or(false)
}

// ---------------------------------------------------------------------------
// Temp directory
// ---------------------------------------------------------------------------

/// Get the Claude temp directory name.
///
/// On Unix: `claude-{uid}` to prevent multi-user permission conflicts.
/// On Windows: `claude` (tmpdir is already per-user).
pub fn get_claude_temp_dir_name() -> String {
    #[cfg(target_os = "windows")]
    {
        "claude".to_string()
    }
    #[cfg(not(target_os = "windows"))]
    {
        // Use UID to create per-user directories
        let uid = std::process::id();
        format!("claude-{}", uid)
    }
}

/// Get the Claude temp directory path (memoized).
pub fn get_claude_temp_dir() -> &'static str {
    static CLAUDE_TEMP_DIR: Lazy<String> = Lazy::new(|| {
        let base_tmp_dir = if let Ok(custom) = std::env::var("CLAUDE_CODE_TMPDIR") {
            custom
        } else {
            #[cfg(target_os = "windows")]
            {
                std::env::var("TEMP")
                    .or_else(|_| std::env::var("TMP"))
                    .unwrap_or_else(|_| "C:\\Temp".to_string())
            }
            #[cfg(not(target_os = "windows"))]
            {
                "/tmp".to_string()
            }
        };

        let resolved_base_tmp_dir = std::path::Path::new(&base_tmp_dir)
            .canonicalize()
            .map(|c| c.to_string_lossy().to_string())
            .unwrap_or(base_tmp_dir);

        let sep = std::path::MAIN_SEPARATOR;
        format!(
            "{}{}{}",
            resolved_base_tmp_dir,
            sep,
            get_claude_temp_dir_name()
        )
    });

    CLAUDE_TEMP_DIR.as_str()
}

// ---------------------------------------------------------------------------
// Bundled skills root
// ---------------------------------------------------------------------------

/// Root for bundled-skill file extraction.
///
/// SECURITY: The per-process random nonce is the load-bearing defense.
/// Memoized so extraction writes and permission checks agree on the path.
pub fn get_bundled_skills_root() -> &'static str {
    static BUNDLED_SKILLS_ROOT: Lazy<String> = Lazy::new(|| {
        let nonce: String = rand::thread_rng()
            .sample_iter(&rand::distributions::Alphanumeric)
            .take(32)
            .map(char::from)
            .collect();
        let sep = std::path::MAIN_SEPARATOR;
        format!(
            "{}{}bundled-skills{}{}{}{}",
            get_claude_temp_dir(),
            sep,
            sep,
            env!("CARGO_PKG_VERSION"),
            sep,
            nonce
        )
    });

    BUNDLED_SKILLS_ROOT.as_str()
}

// ---------------------------------------------------------------------------
// Project temp directory
// ---------------------------------------------------------------------------

/// Get the project temp directory path with trailing separator.
pub fn get_project_temp_dir() -> String {
    let cwd = std::env::current_dir()
        .map(|c| c.to_string_lossy().to_string())
        .unwrap_or_else(|_| ".".to_string());
    let sep = std::path::MAIN_SEPARATOR;
    format!(
        "{}{}{}{}",
        get_claude_temp_dir(),
        sep,
        sanitize_path(&cwd),
        sep
    )
}

// ---------------------------------------------------------------------------
// Scratchpad directory
// ---------------------------------------------------------------------------

/// Get the scratchpad directory path for the current session.
pub fn get_scratchpad_dir() -> String {
    let sep = std::path::MAIN_SEPARATOR;
    let session_id = get_session_id();
    format!("{}{}{}scratchpad", get_project_temp_dir(), session_id, sep,)
}

/// Ensure the scratchpad directory exists for the current session.
///
/// Creates the directory with secure permissions (0o700 on Unix).
pub async fn ensure_scratchpad_dir() -> Result<String, String> {
    if !is_scratchpad_enabled() {
        return Err("Scratchpad directory feature is not enabled".to_string());
    }

    let scratchpad_dir = get_scratchpad_dir();

    #[cfg(target_family = "unix")]
    {
        tokio::fs::create_dir_all(&scratchpad_dir)
            .await
            .map_err(|e| format!("Failed to create scratchpad dir: {}", e))?;

        use std::os::unix::fs::PermissionsExt;
        let perms = std::fs::Permissions::from_mode(0o700);
        std::fs::set_permissions(&scratchpad_dir, perms)
            .map_err(|e| format!("Failed to set scratchpad dir permissions: {}", e))?;
    }

    #[cfg(target_os = "windows")]
    {
        tokio::fs::create_dir_all(&scratchpad_dir)
            .await
            .map_err(|e| format!("Failed to create scratchpad dir: {}", e))?;
    }

    Ok(scratchpad_dir)
}

// ---------------------------------------------------------------------------
// Session memory
// ---------------------------------------------------------------------------

/// Get the session memory directory path.
pub fn get_session_memory_dir() -> String {
    let project_dir = get_project_dir(
        &std::env::current_dir()
            .map(|c| c.to_string_lossy().to_string())
            .unwrap_or_else(|_| ".".to_string()),
    );
    let session_id = get_session_id();
    let sep = std::path::MAIN_SEPARATOR;
    format!(
        "{}{}{}{}session-memory{}",
        project_dir, sep, session_id, sep, sep
    )
}

/// Get the session memory file path.
pub fn get_session_memory_path() -> String {
    format!("{}summary.md", get_session_memory_dir())
}

// ---------------------------------------------------------------------------
// Settings paths
// ---------------------------------------------------------------------------

/// Get all settings file paths.
pub fn get_settings_paths() -> Vec<String> {
    let mut paths = Vec::new();
    let dir_name = cozmio_core::paths::cozmio_dir_name();

    if let Ok(cwd) = std::env::current_dir() {
        let sep = std::path::MAIN_SEPARATOR;
        let cwd_s = cwd.to_string_lossy();
        paths.push(format!("{}{}{}{}settings.json", cwd_s, sep, dir_name, sep));
        paths.push(format!(
            "{}{}{}{}settings.local.json",
            cwd_s, sep, dir_name, sep
        ));
    }

    if let Some(config_dir) = dirs::config_dir() {
        let sep = std::path::MAIN_SEPARATOR;
        let config_s = config_dir.to_string_lossy();
        paths.push(format!("{}{}cozmio{}settings.json", config_s, sep, sep));
        paths.push(format!(
            "{}{}cozmio{}settings.local.json",
            config_s, sep, sep
        ));
    }

    paths
}

// ---------------------------------------------------------------------------
// Resolved working directory paths
// ---------------------------------------------------------------------------

/// Get resolved working directory paths (memoized per call).
pub fn get_resolved_working_dir_paths(path: &str) -> Vec<String> {
    let expanded = super::expand_path(path);
    let mut result = vec![expanded.clone()];
    if let Ok(canonical) = std::path::Path::new(&expanded).canonicalize() {
        let canonical_str = canonical.to_string_lossy().to_string();
        if canonical_str != expanded {
            result.push(canonical_str);
        }
    }
    result
}

// ---------------------------------------------------------------------------
// Tool results directory
// ---------------------------------------------------------------------------

/// Get the tool results directory path.
pub fn get_tool_results_dir() -> String {
    let sep = std::path::MAIN_SEPARATOR;
    format!("{}{}tool-results", get_project_temp_dir(), sep)
}

// ---------------------------------------------------------------------------
// Project directory
// ---------------------------------------------------------------------------

/// Get the project directory for a given CWD.
pub fn get_project_dir(cwd: &str) -> String {
    let sep = std::path::MAIN_SEPARATOR;
    let dir_name = cozmio_core::paths::cozmio_dir_name();
    if let Some(home) = dirs::home_dir() {
        format!(
            "{}{}{}{}projects{}{}",
            home.to_string_lossy(),
            sep,
            dir_name,
            sep,
            sep,
            sanitize_path(cwd)
        )
    } else {
        format!("{}{}projects{}{}", dir_name, sep, sep, sanitize_path(cwd))
    }
}

// ---------------------------------------------------------------------------
// Session ID
// ---------------------------------------------------------------------------

/// Get the current session ID.
fn get_session_id() -> String {
    if let Ok(id) = std::env::var("COZMIO_SESSION_ID") {
        return id;
    }
    static SESSION_ID: Lazy<String> = Lazy::new(|| uuid::Uuid::new_v4().to_string());
    SESSION_ID.clone()
}

// ---------------------------------------------------------------------------
// Claude config home dir
// ---------------------------------------------------------------------------

/// Get the Cozmio config home directory.
pub fn get_claude_config_home_dir() -> String {
    let sep = std::path::MAIN_SEPARATOR;
    let dir_name = cozmio_core::paths::cozmio_dir_name();
    if let Some(home) = dirs::home_dir() {
        format!("{}{}{}", home.to_string_lossy(), sep, dir_name)
    } else {
        dir_name.to_string()
    }
}
