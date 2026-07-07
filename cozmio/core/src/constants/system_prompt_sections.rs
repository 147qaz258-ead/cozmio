//! System prompt section abstraction with caching.
//!
//! Adapted from Claude Code's systemPromptSections.ts. Provides a
//! structured way to define system prompt sections that can be
//! memoized (cached until clear/compact) or volatile (recomputed
//! every turn, breaking the prompt cache when the value changes).
//!
//! The compute function is synchronous (`fn() -> Option<String>`)
//! rather than async, since Rust's async closures in trait objects
//! add significant complexity. Callers that need async computation
//! should resolve the value before constructing the section.

use parking_lot::Mutex;
use std::collections::HashMap;

/// Type alias for the compute function used by system prompt sections.
pub type ComputeFn = fn() -> Option<String>;

/// A system prompt section with optional caching.
///
/// - `name`: Unique identifier used as the cache key.
/// - `compute`: Function that produces the section content.
/// - `cache_break`: If true, the section is recomputed every turn and
///   breaks the prompt cache when the value changes.
#[derive(Clone)]
pub struct SystemPromptSection {
    /// Unique name used as the cache key.
    pub name: String,
    /// Function that produces the section content.
    pub compute: ComputeFn,
    /// Whether this section breaks the prompt cache (recomputed every turn).
    pub cache_break: bool,
}

/// Global cache for system prompt section values.
/// Uses parking_lot::Mutex which does not poison on panic.
static SECTION_CACHE: Mutex<Option<HashMap<String, Option<String>>>> = Mutex::new(None);

fn ensure_cache() -> parking_lot::MutexGuard<'static, Option<HashMap<String, Option<String>>>> {
    let mut guard = SECTION_CACHE.lock();
    if guard.is_none() {
        *guard = Some(HashMap::new());
    }
    guard
}

/// Create a memoized system prompt section.
///
/// Computed once, cached until `clear_system_prompt_sections` is called
/// (typically on `/clear` or `/compact`).
pub fn system_prompt_section(name: impl Into<String>, compute: ComputeFn) -> SystemPromptSection {
    SystemPromptSection {
        name: name.into(),
        compute,
        cache_break: false,
    }
}

/// Create a volatile system prompt section that recomputes every turn.
///
/// This WILL break the prompt cache when the value changes.
/// The `reason` parameter documents why cache-breaking is necessary
/// (it is not used at runtime, only for code documentation).
pub fn dangerous_uncached_system_prompt_section(
    name: impl Into<String>,
    compute: ComputeFn,
    _reason: &str,
) -> SystemPromptSection {
    SystemPromptSection {
        name: name.into(),
        compute,
        cache_break: true,
    }
}

/// Resolve all system prompt sections, returning prompt strings.
///
/// For non-volatile sections, returns the cached value if available.
/// For volatile sections (or uncached non-volatile), calls the compute
/// function and stores the result in the cache.
///
/// Returns a `Vec<Option<String>>` where `None` means the section
/// produced no content.
pub fn resolve_system_prompt_sections(sections: &[SystemPromptSection]) -> Vec<Option<String>> {
    let mut guard = ensure_cache();
    // ensure_cache() guarantees the inner Option is Some(HashMap)
    let cache = match guard.as_mut() {
        Some(c) => c,
        None => return sections.iter().map(|s| (s.compute)()).collect(),
    };

    sections
        .iter()
        .map(|s| {
            if !s.cache_break {
                if let Some(cached) = cache.get(&s.name) {
                    return cached.clone();
                }
            }
            let value = (s.compute)();
            cache.insert(s.name.clone(), value.clone());
            value
        })
        .collect()
}

/// Clear all system prompt section state.
///
/// Called on `/clear` and `/compact` to force recomputation of
/// all sections on the next turn.
pub fn clear_system_prompt_sections() {
    let mut guard = SECTION_CACHE.lock();
    *guard = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cached_section_returns_same_value_on_second_call() {
        clear_system_prompt_sections();

        // Test via the cache mechanism directly: resolve twice with the same name
        // and verify the second returns the cached value.
        let section =
            system_prompt_section("test_cached_stability", || Some("fixed_value".to_string()));
        let results1 = resolve_system_prompt_sections(&[section.clone()]);
        assert_eq!(results1, vec![Some("fixed_value".to_string())]);

        // Second call should return the same cached value
        let results2 = resolve_system_prompt_sections(&[section]);
        assert_eq!(results2, vec![Some("fixed_value".to_string())]);
    }

    #[test]
    fn uncached_section_recomputes_each_call() {
        clear_system_prompt_sections();

        // Use a static counter to verify recomputation
        static VOLATILE_COUNT: std::sync::atomic::AtomicUsize =
            std::sync::atomic::AtomicUsize::new(0);
        VOLATILE_COUNT.store(0, std::sync::atomic::Ordering::SeqCst);

        let section = dangerous_uncached_system_prompt_section(
            "test_volatile_unique",
            || {
                let n = VOLATILE_COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Some(format!("volatile_{}", n))
            },
            "testing",
        );
        let results1 = resolve_system_prompt_sections(&[section.clone()]);
        let results2 = resolve_system_prompt_sections(&[section]);
        // Volatile section should produce different values each time
        assert_ne!(results1, results2);
    }

    #[test]
    fn none_result_is_cached() {
        clear_system_prompt_sections();

        let section = system_prompt_section("test_none_cached", || None);
        let results1 = resolve_system_prompt_sections(&[section.clone()]);
        assert_eq!(results1, vec![None]);

        // Second resolve should also return None (from cache)
        let results2 = resolve_system_prompt_sections(&[section]);
        assert_eq!(results2, vec![None]);
    }

    #[test]
    fn clear_resets_cache() {
        clear_system_prompt_sections();

        static CLEAR_COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        CLEAR_COUNT.store(0, std::sync::atomic::Ordering::SeqCst);

        let section = system_prompt_section("test_clear_reset_unique", || {
            let n = CLEAR_COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Some(format!("clear_{}", n))
        });
        let results1 = resolve_system_prompt_sections(&[section.clone()]);
        // After clear, should recompute with a new value
        clear_system_prompt_sections();
        let results2 = resolve_system_prompt_sections(&[section]);
        assert_ne!(results1, results2);
    }
}
