use super::*;
static ENDED_SESSIONS_SINCE_LAST_CONSOLIDATION: AtomicU32 = AtomicU32::new(0);
const POST_EXECUTOR_CONSOLIDATION_THRESHOLD: u32 = 3;

/// Call this after an executor session ends. Triggers consolidation after N sessions.
/// Trigger condition is mechanical (count), not semantic.
pub fn notify_executor_session_ended() {
    let count = ENDED_SESSIONS_SINCE_LAST_CONSOLIDATION.fetch_add(1, Ordering::Relaxed) + 1;
    if count >= POST_EXECUTOR_CONSOLIDATION_THRESHOLD {
        ENDED_SESSIONS_SINCE_LAST_CONSOLIDATION.store(0, Ordering::Relaxed);
        log::info!(
            "[POST_EXECUTOR] {} sessions ended since last consolidation, triggering",
            count
        );
    }
}
