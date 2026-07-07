//! Post-sampling hook registry.
//!
//! Post-sampling hooks are called after model sampling completes. They are
//! internal-only and not exposed through settings.json configuration.

use std::sync::{Arc, Mutex};

use once_cell::sync::Lazy;
use thiserror::Error;

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// Generic context for REPL hooks (both post-sampling and stop hooks).
#[derive(Debug, Clone)]
pub struct ReplHookContext {
    /// Full message history including assistant responses.
    pub messages: Vec<serde_json::Value>,
    /// System prompt text.
    pub system_prompt: String,
    /// User-provided context key-value pairs.
    pub user_context: std::collections::HashMap<String, String>,
    /// System-provided context key-value pairs.
    pub system_context: std::collections::HashMap<String, String>,
    /// Query source identifier (e.g. "repl_main_thread").
    pub query_source: Option<String>,
}

/// A post-sampling hook callback.
pub type PostSamplingHookFn =
    Arc<dyn Fn(&ReplHookContext) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>> + Send + Sync>;

// ---------------------------------------------------------------------------
// Error
// ---------------------------------------------------------------------------

/// Errors from post-sampling hook execution (logged, not propagated).
#[derive(Debug, Error)]
pub enum PostSamplingHookError {
    #[error("post-sampling hook failed: {0}")]
    Execution(String),
}

// ---------------------------------------------------------------------------
// Global registry
// ---------------------------------------------------------------------------

static POST_SAMPLING_HOOKS: Lazy<Mutex<Vec<PostSamplingHookFn>>> =
    Lazy::new(|| Mutex::new(Vec::new()));

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Register a post-sampling hook that will be called after model sampling
/// completes. This is an internal API not exposed through settings.
pub fn register_post_sampling_hook(hook: PostSamplingHookFn) {
    let mut hooks = POST_SAMPLING_HOOKS.lock().expect("post-sampling hooks lock poisoned");
    hooks.push(hook);
}

/// Clear all registered post-sampling hooks (for testing).
pub fn clear_post_sampling_hooks() {
    let mut hooks = POST_SAMPLING_HOOKS.lock().expect("post-sampling hooks lock poisoned");
    hooks.clear();
}

/// Execute all registered post-sampling hooks.
///
/// Errors are logged but do not propagate -- hook failures must not break
/// the main conversation flow.
pub async fn execute_post_sampling_hooks(context: &ReplHookContext) {
    let hooks: Vec<PostSamplingHookFn> = {
        let guard = POST_SAMPLING_HOOKS.lock().expect("post-sampling hooks lock poisoned");
        guard.clone()
    };

    for hook in hooks {
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            hook(context)
        })) {
            Ok(fut) => {
                if let Err(e) = fut.await {
                    tracing::error!("Post-sampling hook error: {}", e);
                }
            }
            Err(panic_val) => {
                tracing::error!("Post-sampling hook panicked: {:?}", panic_val);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn register_and_clear() {
        clear_post_sampling_hooks();
        let count = Arc::new(AtomicUsize::new(0));
        let c = count.clone();
        register_post_sampling_hook(Arc::new(move |_ctx| {
            c.fetch_add(1, Ordering::SeqCst);
            Box::pin(async {})
        }));
        {
            let guard = POST_SAMPLING_HOOKS.lock().unwrap();
            assert_eq!(guard.len(), 1);
        }
        clear_post_sampling_hooks();
        {
            let guard = POST_SAMPLING_HOOKS.lock().unwrap();
            assert!(guard.is_empty());
        }
    }

    #[tokio::test]
    async fn execute_calls_all_hooks() {
        clear_post_sampling_hooks();
        let count = Arc::new(AtomicUsize::new(0));

        for _ in 0..3 {
            let c = count.clone();
            register_post_sampling_hook(Arc::new(move |_ctx| {
                c.fetch_add(1, Ordering::SeqCst);
                Box::pin(async {})
            }));
        }

        let ctx = ReplHookContext {
            messages: vec![],
            system_prompt: String::new(),
            user_context: std::collections::HashMap::new(),
            system_context: std::collections::HashMap::new(),
            query_source: None,
        };
        execute_post_sampling_hooks(&ctx).await;
        assert_eq!(count.load(Ordering::SeqCst), 3);
        clear_post_sampling_hooks();
    }
}
