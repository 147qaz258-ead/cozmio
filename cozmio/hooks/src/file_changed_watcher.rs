//! File change watcher for hook system.
//!
//! Watches configured file paths and triggers FileChanged hooks when files
//! are modified, added, or removed. Also handles CwdChanged hooks when the
//! working directory changes.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::RwLock;
use tokio::task::JoinHandle;

use crate::hooks::hooks_config_snapshot::{get_hooks_config_from_snapshot, HooksSettings};

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// File change event type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileChangeEvent {
    Change,
    Add,
    Unlink,
}

impl std::fmt::Display for FileChangeEvent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FileChangeEvent::Change => write!(f, "change"),
            FileChangeEvent::Add => write!(f, "add"),
            FileChangeEvent::Unlink => write!(f, "unlink"),
        }
    }
}

/// Result of executing file-changed or cwd-changed hooks.
#[derive(Debug, Clone, Default)]
pub struct HookOutsideReplResult {
    pub results: Vec<IndividualHookResult>,
    pub watch_paths: Vec<String>,
    pub system_messages: Vec<String>,
}

/// Result of a single hook execution outside the REPL.
#[derive(Debug, Clone)]
pub struct IndividualHookResult {
    pub succeeded: bool,
    pub output: Option<String>,
}

/// Callback for notifying the user about hook results.
pub type NotifyCallback = Arc<dyn Fn(&str, bool) + Send + Sync>;

/// Trait for executing hooks outside the REPL context.
pub trait HookExecutor: Send + Sync {
    /// Execute file-changed hooks for the given path and event.
    fn execute_file_changed_hooks(
        &self,
        path: &str,
        event: FileChangeEvent,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = HookOutsideReplResult> + Send>>;

    /// Execute cwd-changed hooks for the given old/new directories.
    fn execute_cwd_changed_hooks(
        &self,
        old_cwd: &str,
        new_cwd: &str,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = HookOutsideReplResult> + Send>>;

    /// Clear CWD env files.
    fn clear_cwd_env_files(&self) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>;
}

// ---------------------------------------------------------------------------
// Watcher state
// ---------------------------------------------------------------------------

/// State for the file change watcher.
struct WatcherState {
    current_cwd: PathBuf,
    dynamic_watch_paths: Vec<String>,
    dynamic_watch_paths_sorted: Vec<String>,
    initialized: bool,
    has_env_hooks: bool,
    notify_callback: Option<NotifyCallback>,
    watcher_handle: Option<JoinHandle<()>>,
}

impl Default for WatcherState {
    fn default() -> Self {
        Self {
            current_cwd: PathBuf::new(),
            dynamic_watch_paths: Vec::new(),
            dynamic_watch_paths_sorted: Vec::new(),
            initialized: false,
            has_env_hooks: false,
            notify_callback: None,
            watcher_handle: None,
        }
    }
}

// ---------------------------------------------------------------------------
// File changed watcher
// ---------------------------------------------------------------------------

/// Manages file watching and hook triggering.
pub struct FileChangedWatcher {
    state: Arc<RwLock<WatcherState>>,
    executor: Arc<dyn HookExecutor>,
}

impl FileChangedWatcher {
    pub fn new(executor: Arc<dyn HookExecutor>) -> Self {
        Self {
            state: Arc::new(RwLock::new(WatcherState::default())),
            executor,
        }
    }

    /// Set the notification callback for hook results.
    pub async fn set_env_hook_notifier(&self, cb: Option<NotifyCallback>) {
        let mut state = self.state.write().await;
        state.notify_callback = cb;
    }

    /// Initialize the file change watcher for the given CWD.
    pub async fn initialize(&self, cwd: &Path) {
        let mut state = self.state.write().await;
        if state.initialized {
            return;
        }
        state.initialized = true;
        state.current_cwd = cwd.to_owned();

        let config = get_hooks_config_from_snapshot();
        state.has_env_hooks = has_env_hooks(&config);

        if !state.has_env_hooks {
            return;
        }

        let paths = resolve_watch_paths(&state, &config);
        if paths.is_empty() {
            return;
        }

        tracing::debug!("FileChanged: watching {} paths", paths.len());
        // In a real implementation, start a notify-based watcher here.
        // For now, we just record the paths.
    }

    /// Update dynamic watch paths from hook output.
    pub async fn update_watch_paths(&self, paths: Vec<String>) {
        let mut state = self.state.write().await;
        if !state.initialized {
            return;
        }

        let mut sorted = paths.clone();
        sorted.sort();

        if sorted.len() == state.dynamic_watch_paths_sorted.len()
            && sorted.iter().zip(state.dynamic_watch_paths_sorted.iter()).all(|(a, b)| a == b)
        {
            return;
        }

        state.dynamic_watch_paths = paths;
        state.dynamic_watch_paths_sorted = sorted;

        // Restart watching with new paths
        if state.watcher_handle.is_some() {
            if let Some(handle) = state.watcher_handle.take() {
                handle.abort();
            }
        }
        // In a real implementation, restart the watcher here.
    }

    /// Handle a CWD change, triggering CwdChanged hooks.
    pub async fn on_cwd_changed(&self, old_cwd: &Path, new_cwd: &Path) {
        if old_cwd == new_cwd {
            return;
        }

        let config = get_hooks_config_from_snapshot();
        let current_has_env_hooks = has_env_hooks(&config);
        if !current_has_env_hooks {
            return;
        }

        {
            let mut state = self.state.write().await;
            state.current_cwd = new_cwd.to_owned();
        }

        self.executor.clear_cwd_env_files().await;

        let hook_result = self
            .executor
            .execute_cwd_changed_hooks(
                &old_cwd.to_string_lossy(),
                &new_cwd.to_string_lossy(),
            )
            .await
            .unwrap_or_default();

        {
            let mut state = self.state.write().await;
            state.dynamic_watch_paths = hook_result.watch_paths.clone();
            let mut sorted = hook_result.watch_paths;
            sorted.sort();
            state.dynamic_watch_paths_sorted = sorted;
        }

        let state = self.state.read().await;
        for msg in &hook_result.system_messages {
            if let Some(ref cb) = state.notify_callback {
                cb(msg, false);
            }
        }
        for r in &hook_result.results {
            if !r.succeeded {
                if let Some(ref output) = r.output {
                    if let Some(ref cb) = state.notify_callback {
                        cb(output, true);
                    }
                }
            }
        }
    }

    /// Handle a file change event.
    pub async fn handle_file_event(&self, path: &str, event: FileChangeEvent) {
        tracing::debug!("FileChanged: {} {}", event, path);

        match self.executor.execute_file_changed_hooks(path, event).await {
            Ok(result) => {
                if !result.watch_paths.is_empty() {
                    self.update_watch_paths(result.watch_paths).await;
                }
                let state = self.state.read().await;
                for msg in &result.system_messages {
                    if let Some(ref cb) = state.notify_callback {
                        cb(msg, false);
                    }
                }
                for r in &result.results {
                    if !r.succeeded {
                        if let Some(ref output) = r.output {
                            if let Some(ref cb) = state.notify_callback {
                                cb(output, true);
                            }
                        }
                    }
                }
            }
            Err(e) => {
                let msg = format!("FileChanged hook failed: {}", e);
                tracing::debug!("{}", msg);
                let state = self.state.read().await;
                if let Some(ref cb) = state.notify_callback {
                    cb(&msg, true);
                }
            }
        }
    }

    /// Dispose the watcher (called on cleanup).
    pub async fn dispose(&self) {
        let mut state = self.state.write().await;
        if let Some(handle) = state.watcher_handle.take() {
            handle.abort();
        }
        state.dynamic_watch_paths.clear();
        state.dynamic_watch_paths_sorted.clear();
        state.initialized = false;
        state.has_env_hooks = false;
        state.notify_callback = None;
    }

    /// Reset the watcher for testing.
    pub async fn reset_for_testing(&self) {
        self.dispose().await;
    }
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

fn has_env_hooks(config: &Option<HooksSettings>) -> bool {
    match config {
        Some(c) => {
            let cwd_changed = c.get("CwdChanged").map(|v| v.len()).unwrap_or(0);
            let file_changed = c.get("FileChanged").map(|v| v.len()).unwrap_or(0);
            cwd_changed > 0 || file_changed > 0
        }
        None => false,
    }
}

fn resolve_watch_paths(
    state: &WatcherState,
    config: &Option<HooksSettings>,
) -> Vec<String> {
    let matchers = config
        .as_ref()
        .and_then(|c| c.get("FileChanged"))
        .cloned()
        .unwrap_or_default();

    let mut static_paths: Vec<String> = Vec::new();
    for m in &matchers {
        if let Some(ref matcher) = m.matcher {
            for name in matcher.split('|').map(|s| s.trim()) {
                if name.is_empty() {
                    continue;
                }
                let path = Path::new(name);
                if path.is_absolute() {
                    static_paths.push(name.to_owned());
                } else {
                    let full = state.current_cwd.join(name);
                    static_paths.push(full.to_string_lossy().to_string());
                }
            }
        }
    }

    // Combine static matcher paths with dynamic paths, deduplicated.
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for p in static_paths.iter().chain(state.dynamic_watch_paths.iter()) {
        if seen.insert(p.clone()) {
            result.push(p.clone());
        }
    }
    result
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_env_hooks_with_config() {
        let mut config = std::collections::HashMap::new();
        config.insert(
            "FileChanged".to_owned(),
            vec![crate::hooks::hooks_config_snapshot::HookMatcher {
                matcher: None,
                hooks: vec![],
            }],
        );
        assert!(has_env_hooks(&Some(config)));
    }

    #[test]
    fn has_env_hooks_empty() {
        let config: HooksSettings = std::collections::HashMap::new();
        assert!(!has_env_hooks(&Some(config)));
    }

    #[test]
    fn has_env_hooks_none() {
        assert!(!has_env_hooks(&None));
    }
}
