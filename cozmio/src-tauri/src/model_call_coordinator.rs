//! Process-wide priority coordinator for ollama model calls.
//!
//! Cozmio talks to a single local ollama instance from several call sites:
//! the main observation loop (`/api/generate`), the recall agent
//! (`/api/chat`), the memory curator (also `/api/chat`), the consolidation/
//! compaction/daily-dream batches (`/api/generate` text-only). Ollama is
//! single-GPU and serializes generation per model, so concurrent requests
//! starve each other and frequently time out.
//!
//! This module is a small, dependency-light gate that every ollama caller
//! should `acquire()` from before sending a request. It lives in its own
//! file (rather than inside `model_client`) so the library crate
//! (`lib.rs`) — which exposes `recall_agent` and `memory_curator` — can
//! reach it. `model_client` itself is binary-only.
//!
//! Priority semantics:
//! - **Critical**: user is actively waiting (recall_agent / chat_with_memory).
//! - **High / Medium**: opportunistic vision/text fallbacks.
//! - **Low**: background loops (main_loop, memory_curator, consolidation,
//!   compaction, daily_dream). These are configured with `allow_wait=false`
//!   in `classify_request_source`, meaning when a Critical request is in
//!   flight they get an immediate "busy" Err and skip their tick rather than
//!   queuing up and piling on backlog.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelRequestPriority {
    /// User-blocking foreground requests. Must preempt all background work.
    Critical,
    High,
    Medium,
    Low,
}

impl ModelRequestPriority {
    fn rank(self) -> u8 {
        match self {
            ModelRequestPriority::Critical => 4,
            ModelRequestPriority::High => 3,
            ModelRequestPriority::Medium => 2,
            ModelRequestPriority::Low => 1,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ModelRequestClass {
    pub source: &'static str,
    pub priority: ModelRequestPriority,
    /// `true`: queue and wait for the slot. `false`: if anyone else holds or
    /// is queued for the slot, return Err immediately so the caller can skip
    /// this tick.
    pub allow_wait: bool,
}

impl ModelRequestClass {
    fn describe(self) -> String {
        format!(
            "source={} priority={:?} allow_wait={}",
            self.source, self.priority, self.allow_wait
        )
    }
}

#[derive(Debug, Clone)]
struct ActiveModelCall {
    ticket_id: u64,
    source: &'static str,
    priority: ModelRequestPriority,
    started_at_unix: i64,
}

#[derive(Debug, Clone, Copy)]
struct QueuedModelCall {
    ticket_id: u64,
    source: &'static str,
    priority: ModelRequestPriority,
    #[allow(dead_code)]
    allow_wait: bool,
    #[allow(dead_code)]
    enqueued_at_unix: i64,
}

struct CoordinatorState {
    active: Option<ActiveModelCall>,
    queue: VecDeque<QueuedModelCall>,
}

pub struct ModelCallCoordinator {
    state: Mutex<CoordinatorState>,
    wake: Condvar,
    next_ticket_id: AtomicU64,
}

impl ModelCallCoordinator {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(CoordinatorState {
                active: None,
                queue: VecDeque::new(),
            }),
            wake: Condvar::new(),
            next_ticket_id: AtomicU64::new(1),
        }
    }

    /// Block until this request is granted the slot, or return Err
    /// immediately if `allow_wait` is false and the slot is busy.
    ///
    /// The returned permit holds a `&'static` reference to the coordinator,
    /// so it is `Send + 'static` and may travel across `await` boundaries
    /// or thread boundaries (e.g. when invoked via `spawn_blocking`).
    pub fn acquire(&'static self, class: ModelRequestClass) -> Result<ModelCallPermit, String> {
        let ticket_id = self.next_ticket_id.fetch_add(1, Ordering::Relaxed);
        let queued = QueuedModelCall {
            ticket_id,
            source: class.source,
            priority: class.priority,
            allow_wait: class.allow_wait,
            enqueued_at_unix: chrono::Utc::now().timestamp(),
        };
        let mut guard = self
            .state
            .lock()
            .map_err(|_| "model call coordinator lock poisoned".to_string())?;

        if !class.allow_wait && (guard.active.is_some() || !guard.queue.is_empty()) {
            let active_text = guard.active.as_ref().map(|active| {
                format!(
                    "当前 {} 优先级 {:?} 已运行 {} 秒",
                    active.source,
                    active.priority,
                    chrono::Utc::now()
                        .timestamp()
                        .saturating_sub(active.started_at_unix)
                )
            });
            return Err(format!(
                "模型调用繁忙：{}；跳过 {}",
                active_text.unwrap_or_else(|| "队列中已有更早请求".to_string()),
                class.describe()
            ));
        }

        insert_queued_call(&mut guard.queue, queued);

        loop {
            let can_run_now = guard.active.is_none()
                && guard
                    .queue
                    .front()
                    .is_some_and(|front| front.ticket_id == ticket_id);
            if can_run_now {
                let granted = guard.queue.pop_front().expect("front exists when granting");
                guard.active = Some(ActiveModelCall {
                    ticket_id: granted.ticket_id,
                    source: granted.source,
                    priority: granted.priority,
                    started_at_unix: chrono::Utc::now().timestamp(),
                });
                return Ok(ModelCallPermit {
                    coordinator: Some(self),
                    ticket_id,
                });
            }

            guard = self
                .wake
                .wait(guard)
                .map_err(|_| "model call coordinator wait poisoned".to_string())?;
        }
    }

    fn release(&self, ticket_id: u64) {
        if let Ok(mut guard) = self.state.lock() {
            if guard
                .active
                .as_ref()
                .is_some_and(|active| active.ticket_id == ticket_id)
            {
                guard.active = None;
                self.wake.notify_all();
            }
        }
    }
}

impl Default for ModelCallCoordinator {
    fn default() -> Self {
        Self::new()
    }
}

fn insert_queued_call(queue: &mut VecDeque<QueuedModelCall>, call: QueuedModelCall) {
    let insert_at = queue
        .iter()
        .position(|existing| existing.priority.rank() < call.priority.rank())
        .unwrap_or(queue.len());
    queue.insert(insert_at, call);
}

pub struct ModelCallPermit {
    coordinator: Option<&'static ModelCallCoordinator>,
    ticket_id: u64,
}

impl ModelCallPermit {
    /// Create a no-op permit for cloud provider calls that don't need GPU serialization.
    pub fn noop() -> Self {
        Self {
            coordinator: None,
            ticket_id: 0,
        }
    }
}

impl Drop for ModelCallPermit {
    fn drop(&mut self) {
        if let Some(coord) = self.coordinator {
            coord.release(self.ticket_id);
        }
    }
}

/// Process-global coordinator. All ollama callers share this instance.
pub fn model_call_coordinator() -> &'static ModelCallCoordinator {
    static COORDINATOR: OnceLock<ModelCallCoordinator> = OnceLock::new();
    COORDINATOR.get_or_init(ModelCallCoordinator::new)
}

/// Map a free-form caller tag to a [`ModelRequestClass`].
///
/// The mapping deliberately encodes only structural facts (which subsystem is
/// calling, whether it carries an image), never semantic ones ("this seems
/// urgent"). Unknown tags fall through to the catch-all branch with
/// `allow_wait=true`, so a forgotten tag does not silently break a caller
/// that should block-and-wait.
pub fn classify_request_source(request_source: &str, has_image: bool) -> ModelRequestClass {
    match request_source {
        // User-in-the-loop foreground paths get top priority and may queue.
        "recall_agent" => ModelRequestClass {
            source: "recall_agent",
            priority: ModelRequestPriority::Critical,
            allow_wait: true,
        },
        "chat_with_memory" => ModelRequestClass {
            source: "chat_with_memory",
            priority: ModelRequestPriority::Critical,
            allow_wait: true,
        },
        // Background autonomous loops. allow_wait=false: if a Critical request
        // is in flight or queued, abort this tick rather than pile up backlog.
        "main_loop" => ModelRequestClass {
            source: "main_loop",
            priority: ModelRequestPriority::Low,
            allow_wait: false,
        },
        "memory_curator" => ModelRequestClass {
            source: "memory_curator",
            priority: ModelRequestPriority::Low,
            allow_wait: false,
        },
        "memory_consolidation" => ModelRequestClass {
            source: "memory_consolidation",
            priority: ModelRequestPriority::Low,
            allow_wait: false,
        },
        "memory_compaction" => ModelRequestClass {
            source: "memory_compaction",
            priority: ModelRequestPriority::Low,
            allow_wait: false,
        },
        "daily_dream" => ModelRequestClass {
            source: "daily_dream",
            priority: ModelRequestPriority::Low,
            allow_wait: false,
        },
        // World compression is a durable memory job — it can wait for
        // the model slot rather than skipping its tick. busy != failed.
        "world_compression" => ModelRequestClass {
            source: "world_compression",
            priority: ModelRequestPriority::Low,
            allow_wait: true,
        },
        "world_compression_finalize" => ModelRequestClass {
            source: "world_compression_finalize",
            priority: ModelRequestPriority::Low,
            allow_wait: true,
        },
        // Warmup can also wait — it's not user-blocking.
        "warmup" => ModelRequestClass {
            source: "warmup",
            priority: ModelRequestPriority::Low,
            allow_wait: true,
        },
        _ => ModelRequestClass {
            source: if has_image {
                "vision_request"
            } else {
                "text_request"
            },
            priority: if has_image {
                ModelRequestPriority::High
            } else {
                ModelRequestPriority::Medium
            },
            allow_wait: true,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_request_source_assigns_critical_to_user_paths() {
        let recall = classify_request_source("recall_agent", true);
        assert_eq!(recall.source, "recall_agent");
        assert_eq!(recall.priority, ModelRequestPriority::Critical);
        assert!(recall.allow_wait, "user is waiting → must allow wait");

        let chat = classify_request_source("chat_with_memory", false);
        assert_eq!(chat.source, "chat_with_memory");
        assert_eq!(chat.priority, ModelRequestPriority::Critical);
        assert!(chat.allow_wait);
    }

    #[test]
    fn classify_request_source_demotes_background_loops() {
        for src in [
            "main_loop",
            "memory_curator",
            "memory_consolidation",
            "memory_compaction",
            "daily_dream",
        ] {
            let class = classify_request_source(src, true);
            assert_eq!(
                class.priority,
                ModelRequestPriority::Low,
                "{} must be Low priority",
                src
            );
            assert!(
                !class.allow_wait,
                "{} must skip its tick when busy (allow_wait=false)",
                src
            );
        }
    }

    #[test]
    fn classify_request_source_allows_compression_to_wait() {
        for src in ["world_compression", "world_compression_finalize", "warmup"] {
            let class = classify_request_source(src, false);
            assert_eq!(
                class.priority,
                ModelRequestPriority::Low,
                "{} must be Low priority",
                src
            );
            assert!(
                class.allow_wait,
                "{} must wait for model slot (allow_wait=true), not skip",
                src
            );
        }
    }

    #[test]
    fn priority_critical_outranks_high() {
        assert!(ModelRequestPriority::Critical.rank() > ModelRequestPriority::High.rank());
        assert!(ModelRequestPriority::High.rank() > ModelRequestPriority::Medium.rank());
        assert!(ModelRequestPriority::Medium.rank() > ModelRequestPriority::Low.rank());
    }

    #[test]
    fn queue_orders_higher_priority_first() {
        let mut queue = VecDeque::new();
        insert_queued_call(
            &mut queue,
            QueuedModelCall {
                ticket_id: 1,
                source: "memory_compaction",
                priority: ModelRequestPriority::Low,
                allow_wait: true,
                enqueued_at_unix: 1,
            },
        );
        insert_queued_call(
            &mut queue,
            QueuedModelCall {
                ticket_id: 2,
                source: "main_loop",
                priority: ModelRequestPriority::High,
                allow_wait: true,
                enqueued_at_unix: 2,
            },
        );
        insert_queued_call(
            &mut queue,
            QueuedModelCall {
                ticket_id: 3,
                source: "chat_with_memory",
                priority: ModelRequestPriority::Critical,
                allow_wait: true,
                enqueued_at_unix: 3,
            },
        );

        assert_eq!(queue.pop_front().unwrap().source, "chat_with_memory");
        assert_eq!(queue.pop_front().unwrap().source, "main_loop");
        assert_eq!(queue.pop_front().unwrap().source, "memory_compaction");
    }

    #[test]
    fn coordinator_main_loop_skips_when_critical_active() {
        // Isolated coordinator (the singleton is shared with other tests).
        // Leak it so it has 'static lifetime, matching the production API.
        let coordinator: &'static ModelCallCoordinator =
            Box::leak(Box::new(ModelCallCoordinator::new()));

        // 1) Critical request (recall_agent) acquires the slot.
        let critical_class = classify_request_source("recall_agent", true);
        let critical_permit = coordinator
            .acquire(critical_class)
            .expect("recall_agent must acquire");

        // 2) Background loop with allow_wait=false must be rejected
        //    immediately rather than queuing.
        let bg_class = classify_request_source("main_loop", true);
        let bg_result = coordinator.acquire(bg_class);
        assert!(
            bg_result.is_err(),
            "main_loop must be rejected while a Critical request holds the slot, got Ok"
        );
        let err = bg_result.err().unwrap();
        assert!(
            err.contains("recall_agent") || err.contains("繁忙"),
            "error must mention the holder or busy state, got: {}",
            err
        );

        // Sanity: memory_curator gets the same treatment.
        let curator_class = classify_request_source("memory_curator", true);
        assert!(
            coordinator.acquire(curator_class).is_err(),
            "memory_curator must be rejected the same way"
        );

        drop(critical_permit);

        // After release the slot is free again.
        let bg_after = coordinator.acquire(classify_request_source("main_loop", true));
        assert!(
            bg_after.is_ok(),
            "main_loop must succeed after the critical permit is released, got: {:?}",
            bg_after.err()
        );
    }

    #[test]
    fn coordinator_recall_agent_preempts_main_loop() {
        // Scenario: a background Low-priority request currently holds the
        // slot (we synthesize this with allow_wait=true to bypass the
        // production rejection). While it runs, both a follow-up Low and a
        // Critical user request enqueue. When the active slot frees up the
        // Critical one must run first — the whole point of the priority
        // queue.
        let coordinator: &'static ModelCallCoordinator =
            Box::leak(Box::new(ModelCallCoordinator::new()));

        let bg_active = ModelRequestClass {
            source: "main_loop",
            priority: ModelRequestPriority::Low,
            allow_wait: true,
        };
        let bg_permit = coordinator.acquire(bg_active).expect("bg must acquire");

        let coord_for_low = coordinator;
        let low_started = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let low_started_clone = low_started.clone();
        let low_handle = std::thread::spawn(move || {
            // allow_wait=true so this request queues instead of erroring.
            let class = ModelRequestClass {
                source: "memory_consolidation",
                priority: ModelRequestPriority::Low,
                allow_wait: true,
            };
            let permit = coord_for_low.acquire(class).expect("low queues then runs");
            low_started_clone.store(true, std::sync::atomic::Ordering::SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(80));
            drop(permit);
        });

        // Give the low-priority request time to enqueue.
        std::thread::sleep(std::time::Duration::from_millis(30));

        let coord_for_crit = coordinator;
        let crit_started = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let crit_started_clone = crit_started.clone();
        let crit_handle = std::thread::spawn(move || {
            let class = classify_request_source("recall_agent", true);
            let permit = coord_for_crit
                .acquire(class)
                .expect("critical queues then runs");
            crit_started_clone.store(true, std::sync::atomic::Ordering::SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(80));
            drop(permit);
        });

        // Give the critical request time to enqueue too.
        std::thread::sleep(std::time::Duration::from_millis(30));

        // Release the active background slot.
        drop(bg_permit);

        // Wait until the critical thread acquires.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while !crit_started.load(std::sync::atomic::Ordering::SeqCst) {
            if std::time::Instant::now() > deadline {
                panic!("recall_agent did not acquire within 2s of slot release");
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }

        // At the moment crit_started flipped true, low_started must still be
        // false because Critical was head of queue (and is now sleeping for
        // 80ms inside the spawned thread before releasing).
        assert!(
            !low_started.load(std::sync::atomic::Ordering::SeqCst),
            "Low priority must not run before Critical when both are queued"
        );

        crit_handle.join().expect("critical thread joins");
        low_handle.join().expect("low thread joins");
        assert!(
            low_started.load(std::sync::atomic::Ordering::SeqCst),
            "Low must run after Critical drops its permit"
        );
    }
}
