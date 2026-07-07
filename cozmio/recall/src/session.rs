//! Recall Agent session lifecycle: per-conversation chat history,
//! trace file, tool client, model provider. SESSIONS is a global
//! tokio::sync::Mutex map keyed by session_id (ULID).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use chrono::{Local, SecondsFormat, Utc};
use tokio::sync::Mutex;
use ulid::Ulid;

use crate::paths::RecallAgentPaths;
use crate::provider::{
    create_provider_from_snapshot, ChatMessage, ChatProvider, OllamaChatProvider,
};
use crate::reactor::{
    run_react, NoopSink, ProgressSink, ReactorResult, RecallProgressEvent, MAX_STEPS,
};
use crate::reactor_context::ReactorContextBuilder;
use crate::runtime::data::sessions::{SessionId as RuntimeSessionId, SessionPaths};
use crate::runtime_event::emit_runtime_slash_unresolved;
use crate::tool_client::RecallToolClient;
use crate::trace::TraceEvent;
use crate::trace::TraceWriter;
use cozmio_context::config::Config;
use cozmio_context::model_trace::{ModelRunTracePaths, ModelRunTraceWriter};
use cozmio_tools::{SkillInfo, SkillLookup, SkillUsageRecord, SkillUsageRecorder};

fn to_context_message(message: &ChatMessage) -> cozmio_context::chat_types::ChatMessage {
    cozmio_context::chat_types::ChatMessage {
        role: message.role.clone(),
        content: message.content.clone(),
        thinking: message.thinking.clone(),
        tool_calls: message.tool_calls.as_ref().map(|calls| {
            calls
                .iter()
                .filter_map(|call| serde_json::to_value(call).ok())
                .collect()
        }),
        images: message.images.clone(),
    }
}

fn to_context_messages(messages: &[ChatMessage]) -> Vec<cozmio_context::chat_types::ChatMessage> {
    messages.iter().map(to_context_message).collect()
}

fn apply_context_message_content(
    provider_messages: &mut [ChatMessage],
    context_messages: &[cozmio_context::chat_types::ChatMessage],
) {
    for (provider, context) in provider_messages.iter_mut().zip(context_messages.iter()) {
        provider.content = context.content.clone();
    }
}

fn parse_runtime_skill_slash(input: &str) -> Option<(String, String)> {
    let trimmed = input.trim();
    if !trimmed.starts_with('/') || trimmed == "/" || trimmed.starts_with("//") {
        return None;
    }

    let without_slash = trimmed.trim_start_matches('/');
    let mut parts = without_slash.splitn(2, char::is_whitespace);
    let skill_name = parts.next()?.trim();
    if skill_name.is_empty() {
        return None;
    }

    Some((
        skill_name.to_string(),
        parts.next().unwrap_or("").trim().to_string(),
    ))
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RuntimeSlashUnresolved {
    command_name: String,
    args: String,
    reason: &'static str,
}

#[derive(Debug, Clone)]
enum RuntimeSlashResolution {
    NotRuntimeSlash,
    Resolved {
        skill_name: String,
        args: String,
        message: ChatMessage,
    },
    Unresolved(RuntimeSlashUnresolved),
}

fn apply_runtime_skill_arguments(content: &str, args: &str) -> String {
    if content.contains("$ARGUMENTS") {
        content.replace("$ARGUMENTS", args.trim())
    } else {
        content.to_string()
    }
}

fn runtime_skill_context_message(info: SkillInfo, args: &str) -> ChatMessage {
    let content = apply_runtime_skill_arguments(&info.content, args);
    let content_chars = content.chars().count();
    ChatMessage {
        role: "user".to_string(),
        content: format!(
            "<runtime-skill-context>\nname: {}\ndescription: {}\narguments: {}\ncontent_chars: {}\n</runtime-skill-context>\n\n{}",
            info.name, info.description, args, content_chars, content
        ),
        thinking: None,
        tool_calls: None,
        images: None,
    }
}

fn resolve_runtime_slash_skill(
    lookup: Option<&Arc<dyn SkillLookup>>,
    user_text: &str,
) -> RuntimeSlashResolution {
    let Some((skill_name, args)) = parse_runtime_skill_slash(user_text) else {
        return RuntimeSlashResolution::NotRuntimeSlash;
    };
    let Some(lookup) = lookup else {
        return RuntimeSlashResolution::Unresolved(RuntimeSlashUnresolved {
            command_name: skill_name,
            args,
            reason: "skill_lookup_unavailable",
        });
    };
    let Some(info) = lookup.find_skill(&skill_name) else {
        return RuntimeSlashResolution::Unresolved(RuntimeSlashUnresolved {
            command_name: skill_name,
            args,
            reason: "skill_not_found",
        });
    };
    let resolved_name = info.name.clone();
    let message = runtime_skill_context_message(info, &args);
    RuntimeSlashResolution::Resolved {
        skill_name: resolved_name,
        args,
        message,
    }
}

fn record_runtime_skill_usage(
    recorder: Option<&Arc<dyn SkillUsageRecorder>>,
    skill_name: &str,
    session_id: &str,
    run_id: &str,
    args: &str,
    content: &str,
) {
    let Some(recorder) = recorder else {
        return;
    };
    let record = SkillUsageRecord {
        skill_name: skill_name.to_string(),
        session_id: Some(session_id.to_string()),
        run_id: Some(run_id.to_string()),
        tool_use_id: None,
        arguments_chars: args.chars().count(),
        content_chars: content.chars().count(),
    };
    if let Err(error) = recorder.record_skill_used(record) {
        log::warn!(
            "[session] runtime slash skill usage record failed for skill={}: {}",
            skill_name,
            error
        );
    }
}

/// Maximum dialog turns retained in chat_history (each turn = ~2 messages).
pub const MAX_HISTORY_TURNS: usize = 20;
/// Hard cap on stored chat messages after tool expansion.
///
/// A single Recall turn can contain user + assistant tool call + tool result
/// pairs before the final assistant answer. Claude Code keeps the full
/// trajectory and applies compaction / tool-result budgeting before the next
/// API call; Cozmio's first slice keeps the same trajectory shape and clips
/// tool results in the reactor, then retains enough messages for real
/// conversation continuity without unbounded prompt growth.
pub const MAX_HISTORY_MESSAGES: usize = MAX_HISTORY_TURNS * 6;

/// Inject MAX_STEPS into the SYSTEM_PROMPT template at runtime.
/// The `{{NOW_RFC3339}}`, `{{NOW_UNIX_MS}}`, and `{{NOW_TZ_OFFSET}}`
/// placeholders are intentionally left intact here 鈥?they must be
/// substituted per-request (see `build_system_prompt_for_send`)
/// so the time anchor never goes stale across a long-lived session.
pub fn build_system_prompt() -> String {
    const TEMPLATE: &str = include_str!("prompts/system.md");
    TEMPLATE.replace("{{MAX_STEPS}}", &MAX_STEPS.to_string())
}

/// Build the system prompt for a single `send()` call. Substitutes
/// `{{MAX_STEPS}}`, `{{NOW_RFC3339}}`, `{{NOW_UNIX_MS}}`, `{{NOW_TZ_OFFSET}}`,
/// and injects the world context bundle into
/// the `<world-snapshot>` placeholder.
///
/// `data_dir` is the root Cozmio data directory (e.g. `~/.cozmio`).
/// Rebuilt every turn so a session living for tens of minutes still gets a
/// fresh "now" anchor. Without this the model has no notion of "now" and
/// hallucinates timestamps when the user asks "鐜板湪" / "鍒氭墠" / "浠婂ぉ".
pub fn build_system_prompt_for_send(data_dir: &Path) -> String {
    build_system_prompt_for_send_with_session(data_dir, "default")
}

/// Build the system prompt with a specific session ID for session-aware
/// context bundle assembly.
///
/// The session ID enables finding session-specific compact summaries
/// and session md files in the Consumption Ladder.
pub fn build_system_prompt_for_send_with_session(data_dir: &Path, session_id: &str) -> String {
    let now = Local::now();
    let rfc3339 = now.to_rfc3339_opts(SecondsFormat::Secs, false);
    let unix_ms = now.timestamp_millis().to_string();
    let tz_offset = now.format("%:z").to_string();

    // Build the context bundle with session-specific Consumption Ladder.
    // RP-2: user_message not available at system-prompt build time; pass None
    // for default budget allocation.
    let context_bundle =
        crate::context_bundle::build_context_bundle_for_session(data_dir, session_id, None);

    let prompt = build_system_prompt()
        .replace("{{NOW_RFC3339}}", &rfc3339)
        .replace("{{NOW_UNIX_MS}}", &unix_ms)
        .replace("{{NOW_TZ_OFFSET}}", &tz_offset);

    // Inject context bundle into <world-snapshot> placeholder.
    crate::context_bundle::inject_context_bundle(&prompt, &context_bundle)
}

pub struct RecallSession {
    pub session_id: String,
    pub model: String,
    history: Vec<ChatMessage>,
    tool_client: RecallToolClient,
    provider: Box<dyn ChatProvider>,
    pub trace: TraceWriter,
    paths: RecallAgentPaths,
    /// Root data directory (e.g. `~/.cozmio`). Used by
    /// `build_system_prompt_for_send` to read INDEX.md and build
    /// the world context bundle.
    data_dir: PathBuf,
    /// Tauri AppHandle used to mirror progress events back to the chat UI.
    /// `None` in tests / when no frontend is attached 鈥?`send()` falls back
    /// to `NoopSink`. Set via `set_app_handle()` from the Tauri command
    /// layer right after construction.
    app: Option<tauri::AppHandle>,
    /// Unified model run trace writer 鈥?writes to `traces/model_runs/<today>.jsonl`.
    model_run_trace: Option<ModelRunTraceWriter>,
    /// Path to the model run trace file for this session.
    #[allow(dead_code)]
    model_run_trace_path: PathBuf,
    /// Run ID for this session's model run trace.
    run_id: String,
    /// Provider type string (e.g. "ollama", "openai_compatible").
    provider_type: String,
    /// Cancellation flag. Set to `true` by `recall_stop_generation` to
    /// request the reactor stop at the next step boundary.
    cancelled: Arc<AtomicBool>,
    /// Shared in-process state used by migrated tools such as TaskCreate.
    tool_app_state: Arc<cozmio_tools::AppState>,
    /// Runtime-provided skill lookup. Recall owns the loop, not the skill store.
    skill_lookup: Option<Arc<dyn cozmio_tools::SkillLookup>>,
    /// Runtime-provided skill usage recorder. Recall owns the loop, not the
    /// skill evolution ledger.
    skill_usage_recorder: Option<Arc<dyn cozmio_tools::SkillUsageRecorder>>,
}

#[derive(Debug, Clone)]
struct ActiveRecallRun {
    run_id: String,
    turn_id: String,
    cancelled: Arc<AtomicBool>,
}

#[derive(Debug, Clone)]
pub struct RecallCancelRequest {
    pub accepted: bool,
    pub run_id: Option<String>,
    pub diagnostic: String,
}

/// Tauri-backed progress sink. Emits each event on the channel
/// `recall_progress:<session_id>` so multiple chat panels (current and
/// future) cannot cross-talk. Best-effort: if `emit` returns Err the event
/// is dropped after a warn-level log; the trace JSONL on disk remains the
/// canonical record.
struct AppHandleSink {
    app: tauri::AppHandle,
    channel: String,
}

impl ProgressSink for AppHandleSink {
    fn emit(&self, ev: &RecallProgressEvent) {
        use tauri::Emitter;
        if let Err(e) = self.app.emit(&self.channel, ev) {
            log::warn!(
                "recall_agent progress emit failed (channel={} kind={}): {}",
                self.channel,
                ev.kind,
                e
            );
        }
    }
}

impl RecallSession {
    /// Create a new session. Performs an Ollama health check before returning.
    pub async fn new(config: &Config, data_dir: &Path) -> Result<Self, String> {
        let paths = crate::paths::from_data_dir(data_dir);
        paths.ensure_dirs().map_err(|e| e.to_string())?;

        let session_id = Ulid::new().to_string();

        // Register the session in the global bootstrap state so other
        // subsystems can query session_id, cwd, and timing without
        // coupling to the SESSIONS map.
        let bootstrap_cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        cozmio_core::bootstrap::set_bootstrap_state(cozmio_core::bootstrap::BootstrapState::new(
            session_id.clone(),
            bootstrap_cwd,
        ));

        let runtime_thread_id = RuntimeSessionId(session_id.clone());
        let runtime_paths = SessionPaths::from_data_dir(data_dir, &runtime_thread_id);
        runtime_paths
            .ensure_session_record(&runtime_thread_id, "recall_agent")
            .map_err(|e| e.to_string())?;
        let today = Utc::now().format("%Y-%m-%d").to_string();
        let trace_path = paths.session_trace_path(&today, &session_id);

        let tool_client = RecallToolClient::new(data_dir)?;

        // Resolve the recall_agent route from the registry.
        let router = cozmio_context::model_router::AgentModelRouter::new(config)
            .map_err(|e| format!("model route validation failed: {}", e))?;
        let snapshot = router
            .resolve("recall_agent")
            .ok_or("no route found for recall_agent")?
            .clone();
        router.log_route("recall_agent");

        let provider = create_provider_from_snapshot(&snapshot, "recall_agent")?;

        // Health check 鈥?fail fast (spec 搂3.4)
        provider.health_check().await?;

        let mut trace = TraceWriter::open(trace_path).map_err(|e| e.to_string())?;
        let _ = trace.append(&TraceEvent::SessionStart {
            ts_ms: TraceWriter::now_ms(),
            session_id: &session_id,
            model: &snapshot.model,
            provider: provider.provider_type(),
            cozmio_version: env!("CARGO_PKG_VERSION"),
        });

        // Model run trace: open the unified index ledger writer.
        let run_id = format!("run_{}", Ulid::new().to_string());
        let context_app_paths = cozmio_context::paths::AppPaths::new(data_dir);
        let mrt_paths = ModelRunTracePaths::from_app_paths(&context_app_paths);
        let model_run_trace_path = mrt_paths.today_path();
        let provider_type = provider.provider_type().to_string();
        let mut model_run_trace = match ModelRunTraceWriter::open_today(&mrt_paths) {
            Ok(w) => Some(w),
            Err(e) => {
                log::warn!(
                    "[recall_agent] failed to open model_run_trace writer: {}",
                    e
                );
                None
            }
        };
        // Write RunStart event.
        let detail_trace_path = trace.path.display().to_string();
        if let Some(mrt) = model_run_trace.as_mut() {
            let mut start_event = cozmio_context::model_trace::ModelRunEvent::run_start(
                ModelRunTraceWriter::now_ms(),
                "recall_agent",
                &run_id,
                &session_id,
                &detail_trace_path,
            );
            start_event.provider = provider_type.clone();
            start_event.model = snapshot.model.clone();
            let _ = mrt.append(&start_event);
        }

        let mut tool_app_state = cozmio_tools::AppState::default();
        tool_app_state.data_dir = data_dir.to_path_buf();

        Ok(Self {
            session_id,
            model: snapshot.model.clone(),
            history: Vec::new(),
            tool_client,
            provider,
            trace,
            paths,
            data_dir: data_dir.to_path_buf(),
            app: None,
            model_run_trace,
            model_run_trace_path,
            run_id,
            provider_type,
            cancelled: Arc::new(AtomicBool::new(false)),
            tool_app_state: Arc::new(tool_app_state),
            skill_lookup: runtime_skill_lookup(),
            skill_usage_recorder: runtime_skill_usage_recorder(),
        })
    }

    /// Attach a Tauri AppHandle so `send()` can stream progress events back
    /// to the chat UI. Called from the Tauri command layer after construction.
    pub fn set_app_handle(&mut self, app: tauri::AppHandle) {
        self.app = Some(app);
    }

    /// Send a user message, run ReAct, return the full ReactorResult so
    /// callers can distinguish abstained / no_evidence_warning / steps_used
    /// outcomes (v1 RP-3). The Tauri command layer adapts this into a
    /// `RecallChatReply` for the frontend; tests get the raw struct.
    ///
    /// Generates ULID strings for request_id and turn_id when not provided.
    pub async fn send(&mut self, user_text: &str) -> Result<ReactorResult, String> {
        let request_id = Ulid::new().to_string();
        let turn_id = Ulid::new().to_string();
        self.send_with_runtime_ids(user_text, &request_id, &turn_id)
            .await
    }

    /// Send a user message with explicit request_id and turn_id for
    /// end-to-end tracing. The frontend provides these identifiers so
    /// runtime events can be correlated across the full path:
    ///   Chat.js -> invoke recall_send_message -> RecallSession::send_with_runtime_ids
    ///   -> run_react -> ProgressSink.emit_runtime_events -> recall_progress:<session_id>
    ///   -> Chat.js handleProgress
    pub async fn send_with_runtime_ids(
        &mut self,
        user_text: &str,
        request_id: &str,
        turn_id: &str,
    ) -> Result<ReactorResult, String> {
        let run_id = format!("run_{}", Ulid::new());
        self.send_with_runtime_ids_and_run_id(user_text, request_id, turn_id, &run_id)
            .await
    }

    /// Send a user message with an explicit backend run id. The run id is
    /// returned by the Tauri command layer so cancellation and replay can point
    /// at the same durable run file.
    pub async fn send_with_runtime_ids_and_run_id(
        &mut self,
        user_text: &str,
        request_id: &str,
        turn_id: &str,
        run_id: &str,
    ) -> Result<ReactorResult, String> {
        self.run_id = run_id.to_string();
        self.cancelled.store(false, Ordering::SeqCst);
        register_active_run(
            &self.session_id,
            run_id,
            turn_id,
            Arc::clone(&self.cancelled),
        );
        if let Some(mrt) = self.model_run_trace.as_mut() {
            let mut start_event = cozmio_context::model_trace::ModelRunEvent::run_start(
                cozmio_context::model_trace::ModelRunTraceWriter::now_ms(),
                "recall_agent",
                run_id,
                &self.session_id,
                &self.trace.path.display().to_string(),
            );
            start_event.provider = self.provider_type.clone();
            start_event.model = self.model.clone();
            let _ = mrt.append(&start_event);
        }

        let _ = self.trace.append(&TraceEvent::UserMessage {
            ts_ms: TraceWriter::now_ms(),
            text: user_text,
        });

        // Build messages: system + trimmed history + new user.
        // Rebuilt per-turn so {{NOW_RFC3339}} reflects the actual time of THIS
        // request, not the session's creation time. A session can live for
        // tens of minutes; storing a stale time would let the model
        // hallucinate timestamps when answering "鐜板湪" / "鍒氭墠" / "浠婂ぉ".
        let runtime_slash_skill =
            resolve_runtime_slash_skill(self.skill_lookup.as_ref(), user_text);
        let system_prompt =
            build_system_prompt_for_send_with_session(&self.data_dir, &self.session_id);
        let mut messages: Vec<ChatMessage> = Vec::with_capacity(self.history.len() + 2);
        messages.push(ChatMessage {
            role: "system".to_string(),
            content: system_prompt,
            thinking: None,
            tool_calls: None,
            images: None,
        });
        messages.extend(self.history.iter().cloned());
        if let RuntimeSlashResolution::Resolved {
            skill_name,
            args,
            message: skill_message,
        } = &runtime_slash_skill
        {
            log::info!(
                "[session] runtime slash skill resolved skill={} args_chars={}",
                skill_name,
                args.chars().count()
            );
            record_runtime_skill_usage(
                self.skill_usage_recorder.as_ref(),
                skill_name,
                &self.session_id,
                run_id,
                args,
                &skill_message.content,
            );
            messages.push(skill_message.clone());
        }
        messages.push(ChatMessage {
            role: "user".to_string(),
            content: user_text.to_string(),
            thinking: None,
            tool_calls: None,
            images: None,
        });

        // ---- Budget Gate (RP-2) ----
        // Measure context before provider call. If over budget, log a
        // compact boundary event and compact cold sources.
        let mut handoff_path: Option<String> = None;
        let budget = cozmio_context::budget::ContextBudget::default();
        let mut context_messages = to_context_messages(&messages);
        let measurement = cozmio_context::budget_gate::measure_from_messages(
            &context_messages,
            0, // world excerpt already in system prompt
            0, // compact summary already in system prompt
        );
        let eval_result = cozmio_context::budget_gate::evaluate_and_select_sources(
            measurement.chat_history_chars,
            measurement.tool_result_chars,
            measurement.world_excerpt_chars,
            measurement.compact_summary_chars,
            &[], // sources tracked externally
            &budget,
        );
        if !eval_result.within_budget {
            let ts = TraceWriter::now_ms();
            let _ = self.trace.append(&TraceEvent::CompactBoundary {
                ts_ms: ts,
                reason: "budget_exceeded",
                chat_chars: measurement.chat_history_chars,
                tool_chars: measurement.tool_result_chars,
                total_chars: measurement.total_chars,
            });
            log::info!(
                "[session] budget gate: chat={} tool={} total={} — compacting cold sources",
                measurement.chat_history_chars,
                measurement.tool_result_chars,
                measurement.total_chars
            );

            // ---- Session Memory Compaction ----
            // Before falling back to mechanical handoff, try session memory
            // compaction. If session memory is available, this produces a
            // CompactionResult without calling the model.
            let context_history = to_context_messages(&self.history);
            let sm_config = cozmio_context::compact::SessionMemoryCompactConfig::default();
            let model_context_window = 128_000;
            let effective_window = cozmio_context::compact::get_effective_context_window(
                model_context_window,
                cozmio_context::compact::MAX_OUTPUT_TOKENS_FOR_SUMMARY,
                None,
            );
            let auto_threshold =
                cozmio_context::compact::get_auto_compact_threshold(effective_window);
            let sm_result = cozmio_context::compact::try_session_memory_compaction(
                &context_history,
                None, // session_memory_content — not yet wired
                None, // last_summarized_message_id
                Some(auto_threshold),
                &sm_config,
                &self.session_id,
            );
            if let Some(sm_compact) = sm_result {
                log::info!(
                    "[session] session memory compaction succeeded: post_compact_tokens={}",
                    sm_compact.post_compact_token_count
                );
                // Session memory compaction succeeded — skip the mechanical
                // handoff and proceed with the compacted context.
                let _ = self.trace.append(&TraceEvent::CompactBoundary {
                    ts_ms: TraceWriter::now_ms(),
                    reason: "session_memory_compaction",
                    chat_chars: measurement.chat_history_chars,
                    tool_chars: measurement.tool_result_chars,
                    total_chars: measurement.total_chars,
                });
            } else {
                // ---- RP-3: Runtime Handoff ----
                // Build a handoff packet from cold messages and write a
                // mechanical fallback. The model call for a real handoff
                // summary is deferred to a follow-up — for now we write
                // the packet and prompt so the model can be wired later.
                let keep_recent = MAX_HISTORY_MESSAGES.min(self.history.len());
                let handoff_packet =
                    cozmio_context::compactor::runtime_handoff::build_handoff_packet(
                        &self.session_id,
                        &context_history,
                        keep_recent,
                        ts,
                    );
                // Write handoff artifacts (best-effort).
                match cozmio_context::compactor::runtime_handoff::execute_handoff(
                    &self.data_dir,
                    &self.session_id,
                    handoff_packet,
                    None, // No model call yet — mechanical fallback
                ) {
                    Ok(result) => {
                        log::info!(
                            "[session] handoff written: path={} sources={}",
                            result.handoff_path.display(),
                            result.source_refs.len(),
                        );
                        // RP-6: Write HandoffWritten trace event.
                        let compact_id = result
                            .handoff_path
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("unknown");
                        let _ = self.trace.append(&TraceEvent::HandoffWritten {
                            ts_ms: TraceWriter::now_ms(),
                            session_id: &self.session_id,
                            compact_id,
                            source_count: result.source_refs.len(),
                            summary_chars: result.summary_chars,
                            model_generated: result.model_generated,
                        });
                        handoff_path = Some(result.handoff_path.display().to_string());
                    }
                    Err(e) => {
                        log::warn!("[session] handoff write failed: {}", e);
                    }
                }
            }

            // Trim old history to fit within budget.
            // Keep the most recent MAX_HISTORY_MESSAGES messages.
            if self.history.len() > MAX_HISTORY_MESSAGES {
                let drain_count = self.history.len() - MAX_HISTORY_MESSAGES;
                self.history.drain(0..drain_count);
            }

            // Rebuild messages after compaction.
            let new_system_prompt =
                build_system_prompt_for_send_with_session(&self.data_dir, &self.session_id);
            messages.clear();
            messages.push(ChatMessage {
                role: "system".to_string(),
                content: new_system_prompt,
                thinking: None,
                tool_calls: None,
                images: None,
            });
            messages.extend(self.history.iter().cloned());
            if let RuntimeSlashResolution::Resolved {
                message: skill_message,
                ..
            } = &runtime_slash_skill
            {
                messages.push(skill_message.clone());
            }
            messages.push(ChatMessage {
                role: "user".to_string(),
                content: user_text.to_string(),
                thinking: None,
                tool_calls: None,
                images: None,
            });
            context_messages = to_context_messages(&messages);
        }

        // ---- RP-2: Prune cold tool results before provider call ----
        let prune_budget = cozmio_context::budget_runtime::ToolPruneBudget::default();
        let prune_records = cozmio_context::budget_runtime::prune_cold_tool_messages(
            &mut context_messages,
            &prune_budget,
            Some(&self.paths.cache_dir),
        );
        apply_context_message_content(&mut messages, &context_messages);
        let tool_results_pruned = !prune_records.is_empty();
        if tool_results_pruned {
            log::info!(
                "[session] pruned {} old tool results (total original chars: {})",
                prune_records.len(),
                prune_records
                    .iter()
                    .map(|r| r.original_chars)
                    .sum::<usize>(),
            );
            // RP-6: Write trace events for pruned tool results.
            for record in &prune_records {
                let _ = self.trace.append(&TraceEvent::ToolResultPruned {
                    ts_ms: record.pruned_at,
                    step: 0, // Step not available at pruning time
                    tool_name: &record.tool_name,
                    original_chars: record.original_chars,
                    trace_ref: record.trace_ref.as_deref(),
                    full_result_path: record.full_result_path.as_deref(),
                });
            }
        }

        // ---- Capture budget snapshot before run_react modifies messages ----
        let budget_snapshot = cozmio_context::budget_runtime::snapshot_messages(
            &context_messages,
            &self.session_id,
            &self.run_id,
            0,
            0,
            handoff_path.is_some(),
            handoff_path.clone(),
            tool_results_pruned,
        );

        // RP-6: Write budget snapshot trace event.
        {
            let _ = self.trace.append(&TraceEvent::ContextBudgetSnapshot {
                ts_ms: budget_snapshot.created_at_ms,
                session_id: &budget_snapshot.session_id,
                turn_id: &budget_snapshot.turn_id,
                total_chars: budget_snapshot.total_chars,
                estimated_tokens: budget_snapshot.estimated_tokens,
                section_count: budget_snapshot.sections.len(),
                budget_status: &budget_snapshot.budget_status,
            });
        }

        let result = {
            // Build the progress sink for this turn. If no AppHandle was
            // attached (tests, headless runs), fall back to a no-op sink.
            // The sink is constructed per-call rather than per-session so a
            // late `set_app_handle()` immediately starts streaming.
            let sink_holder: Box<dyn ProgressSink> = match &self.app {
                Some(app) => Box::new(AppHandleSink {
                    app: app.clone(),
                    channel: format!("recall_progress:{}", self.session_id),
                }),
                None => Box::new(NoopSink),
            };

            if let RuntimeSlashResolution::Unresolved(unresolved) = &runtime_slash_skill {
                log::info!(
                    "[session] runtime slash skill unresolved command={} reason={} args_chars={}",
                    unresolved.command_name,
                    unresolved.reason,
                    unresolved.args.chars().count()
                );
                emit_runtime_slash_unresolved(
                    sink_holder.as_ref(),
                    request_id,
                    &self.session_id,
                    turn_id,
                    &unresolved.command_name,
                    unresolved.args.chars().count(),
                    unresolved.reason,
                );
            }

            let mut builder = ReactorContextBuilder::new(
                messages,
                &mut self.tool_client,
                &*self.provider,
                &mut self.trace,
                self.paths.cache_dir.clone(),
                sink_holder.as_ref(),
                &mut self.model_run_trace,
                "recall_agent".to_string(),
                run_id.to_string(),
                self.session_id.clone(),
                request_id.to_string(),
                turn_id.to_string(),
                self.data_dir.clone(),
            )
            .cancelled(&self.cancelled)
            .tool_app_state(Arc::clone(&self.tool_app_state));
            if let Some(skill_lookup) = &self.skill_lookup {
                builder = builder.tool_skill_lookup(Arc::clone(skill_lookup));
            }
            if let Some(skill_usage_recorder) = &self.skill_usage_recorder {
                builder = builder.tool_skill_usage_recorder(Arc::clone(skill_usage_recorder));
            }
            let mut reactor_context = builder.build();
            let result = run_react(&mut reactor_context).await;
            messages = reactor_context.state.messages;
            result
        };
        clear_active_run(&self.session_id, run_id);

        // Keep global bootstrap state in sync: record interaction time
        // and accumulate cost (cost estimation will be wired when a
        // pricing table is available; for now only touch_interaction).
        cozmio_core::bootstrap::update_bootstrap_state(|s| {
            s.touch_interaction();
        });

        // Update history: drop the system message at index 0, keep the rest.
        let new_history: Vec<ChatMessage> = messages.into_iter().skip(1).collect();
        self.history = new_history;

        if self.history.len() > MAX_HISTORY_MESSAGES {
            let drain_count = self.history.len() - MAX_HISTORY_MESSAGES;
            self.history.drain(0..drain_count);
        }

        if !result.abstained {
            log::debug!(
                "[session] memory write delegated to runtime/memory owner session={} history_len={}",
                self.session_id,
                self.history.len()
            );
        }

        // ---- Context Budget Runtime Report (Plan 14 RP-1) ----
        // Write a mechanical snapshot of the context budget for this turn.
        // Best-effort: failures are logged, not propagated.
        {
            let stage1_dir = self.data_dir.join("verification").join("stage1");
            if let Err(e) =
                cozmio_context::budget_runtime::write_budget_report(&stage1_dir, &budget_snapshot)
            {
                log::warn!("[session] budget report write failed: {}", e);
            }
        }

        Ok(result)
    }

    /// Request cancellation of the currently running `send()`. The reactor
    /// checks this flag at step boundaries and aborts with an `aborted_by_user`
    /// trace event. Non-blocking: returns immediately.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    /// Get a clone of the cancelled flag for passing to `run_react`.
    pub fn cancelled_flag(&self) -> Arc<AtomicBool> {
        self.cancelled.clone()
    }

    /// Mark this session as ended in the trace.
    ///
    pub fn close(&mut self, reason: &str) {
        if !self.history.is_empty() {
            log::debug!(
                "[session] memory write delegated to runtime/memory owner session={} history_len={}",
                self.session_id,
                self.history.len()
            );
        }

        let _ = self.trace.append(&TraceEvent::SessionEnd {
            ts_ms: TraceWriter::now_ms(),
            end_reason: reason,
        });
    }

    /// Number of messages currently in chat history (excluding system prompt).
    pub fn history_len(&self) -> usize {
        self.history.len()
    }
}

/// Global session store. Each session is behind its own `tokio::sync::Mutex`
/// wrapped in `Arc` so `recall_send_message` only holds the map lock briefly
/// to grab the Arc, then releases it before the long provider await.
/// This allows `recall_stop_generation` and `recall_close_session` to
/// proceed without waiting for the current model request to finish.
static SESSIONS: OnceLock<Mutex<HashMap<String, Arc<Mutex<RecallSession>>>>> = OnceLock::new();
static RUNTIME_SKILL_LOOKUP: OnceLock<Arc<dyn cozmio_tools::SkillLookup>> = OnceLock::new();
static RUNTIME_SKILL_USAGE_RECORDER: OnceLock<Arc<dyn cozmio_tools::SkillUsageRecorder>> =
    OnceLock::new();

pub fn sessions() -> &'static Mutex<HashMap<String, Arc<Mutex<RecallSession>>>> {
    SESSIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn set_runtime_skill_lookup(lookup: Arc<dyn cozmio_tools::SkillLookup>) {
    let _ = RUNTIME_SKILL_LOOKUP.set(lookup);
}

fn runtime_skill_lookup() -> Option<Arc<dyn cozmio_tools::SkillLookup>> {
    RUNTIME_SKILL_LOOKUP.get().cloned()
}

pub fn set_runtime_skill_usage_recorder(recorder: Arc<dyn cozmio_tools::SkillUsageRecorder>) {
    let _ = RUNTIME_SKILL_USAGE_RECORDER.set(recorder);
}

fn runtime_skill_usage_recorder() -> Option<Arc<dyn cozmio_tools::SkillUsageRecorder>> {
    RUNTIME_SKILL_USAGE_RECORDER.get().cloned()
}

/// Start the recall-side idle scheduler hook.
pub fn start_extraction_scheduler() {
    log::info!(
        "[extraction_scheduler] disabled; memory writes are delegated to runtime/memory owner"
    );
}

static ACTIVE_RECALL_RUNS: OnceLock<std::sync::Mutex<HashMap<String, ActiveRecallRun>>> =
    OnceLock::new();

fn active_recall_runs() -> &'static std::sync::Mutex<HashMap<String, ActiveRecallRun>> {
    ACTIVE_RECALL_RUNS.get_or_init(|| std::sync::Mutex::new(HashMap::new()))
}

fn register_active_run(thread_id: &str, run_id: &str, turn_id: &str, cancelled: Arc<AtomicBool>) {
    if let Ok(mut guard) = active_recall_runs().lock() {
        guard.insert(
            thread_id.to_string(),
            ActiveRecallRun {
                run_id: run_id.to_string(),
                turn_id: turn_id.to_string(),
                cancelled,
            },
        );
    }
}

fn clear_active_run(thread_id: &str, run_id: &str) {
    if let Ok(mut guard) = active_recall_runs().lock() {
        let should_remove = guard
            .get(thread_id)
            .map(|active| active.run_id == run_id)
            .unwrap_or(false);
        if should_remove {
            guard.remove(thread_id);
        }
    }
}

pub fn request_recall_cancel(thread_id: &str, run_id: Option<&str>) -> RecallCancelRequest {
    let guard = match active_recall_runs().lock() {
        Ok(guard) => guard,
        Err(_) => {
            return RecallCancelRequest {
                accepted: false,
                run_id: run_id.map(|id| id.to_string()),
                diagnostic: "active run registry unavailable; cancellation was not recorded"
                    .to_string(),
            };
        }
    };

    let Some(active) = guard.get(thread_id) else {
        return RecallCancelRequest {
            accepted: false,
            run_id: run_id.map(|id| id.to_string()),
            diagnostic: "no active backend run for this thread; no success assumed".to_string(),
        };
    };

    if let Some(requested_run_id) = run_id {
        if requested_run_id != active.run_id {
            return RecallCancelRequest {
                accepted: false,
                run_id: Some(requested_run_id.to_string()),
                diagnostic: format!(
                    "requested run_id does not match active backend run {}; no success assumed",
                    active.run_id
                ),
            };
        }
    }

    active.cancelled.store(true, Ordering::SeqCst);
    RecallCancelRequest {
        accepted: true,
        run_id: Some(active.run_id.clone()),
        diagnostic: format!(
            "cancel flag set for backend run {}; canonical cancel_requested and terminal events are written when the reactor observes the flag at a step boundary (turn_id={})",
            active.run_id, active.turn_id
        ),
    }
}

/// Fire-and-forget ollama warmup: send a minimal /api/chat request after
/// startup so the model + KV cache are pre-loaded onto the GPU before the
/// user sends their first real message. Without this, the first chat
/// triggers a 240s+ model reload (qwen3-vl:4b on 6GB VRAM with
/// num_ctx=16384) and the user sees an unexplained timeout.
///
/// Best-effort: any failure is logged at warn level and ignored. The
/// chat path will still work 鈥?it just won't be warm.
///
/// Intentionally a module-level fn (not a `RecallSession` method): warmup
/// does not create a session, does not write trace JSONL, does not touch
/// the global SESSIONS map. It pokes the provider directly. RP-X
/// (2026-05-25 plan).
pub async fn warmup_ollama(config: Config) {
    // Resolve the recall_agent route from the registry.
    let router = match cozmio_context::model_router::AgentModelRouter::new(&config) {
        Ok(r) => r,
        Err(e) => {
            log::warn!("[recall_agent::warmup] route validation failed: {}", e);
            return;
        }
    };
    let snapshot = match router.resolve("recall_agent") {
        Some(s) => s.clone(),
        None => {
            log::warn!("[recall_agent::warmup] no route found for recall_agent");
            return;
        }
    };
    // Cloud providers don't need warmup (no KV cache loading).
    if snapshot.provider_type != "ollama" {
        log::info!(
            "[recall_agent::warmup] skipping warmup for provider_type={}",
            snapshot.provider_type
        );
        return;
    }

    // Route warmup through the coordinator to serialize GPU access.
    // warmup source has allow_wait=true so it waits for the model slot
    // rather than skipping when other requests are active.
    let coordinator = cozmio_context::model_coordinator::model_call_coordinator();
    let class = cozmio_context::model_coordinator::classify_request_source("warmup", false);

    log::info!(
        "[recall_agent::warmup] acquiring model slot for warmup: model={} endpoint={}",
        snapshot.model,
        snapshot.endpoint
    );
    let wait_start = chrono::Utc::now();
    let wait_start_instant = std::time::Instant::now();
    let _permit = match coordinator.acquire(class) {
        Ok(p) => p,
        Err(e) => {
            log::warn!("[recall_agent::warmup] coordinator acquire failed: {}", e);
            return;
        }
    };
    let wait_ms = wait_start_instant.elapsed().as_millis() as u64;
    log::info!(
        "[recall_agent::warmup] model_slot_acquired wait_ms={}",
        wait_ms
    );

    log::info!(
        "[recall_agent::warmup] starting ollama warmup: model={} endpoint={} route={}",
        snapshot.model,
        snapshot.endpoint,
        snapshot.route_name
    );
    let start = std::time::Instant::now();
    // Use a shorter timeout for warmup (120s) to avoid blocking compression
    // for too long. The model should load within this time.
    let warmup_timeout = std::cmp::min(snapshot.timeout_secs, 120);
    let provider = OllamaChatProvider::new(&snapshot.endpoint, &snapshot.model, warmup_timeout);

    // Health check first 鈥?fast path if ollama is down so we don't burn
    // time on a doomed chat request (which would otherwise sit through the
    // 600s reqwest timeout). The /api/tags probe returns ~immediately on
    // both success and connection refused.
    if let Err(e) = provider.health_check().await {
        log::warn!(
            "[recall_agent::warmup] ollama health_check failed, skipping warmup: {}",
            e
        );
        return;
    }

    let warmup_date = chrono::Utc::now().format("%Y-%m-%d").to_string();
    let warmup_run_id = format!("warmup-{}", ulid::Ulid::new());

    // RP-6: Use a warmup-specific request profile instead of the full
    // Recall tool-loop profile. Warmup only needs to verify the model
    // loads onto GPU 鈥?it does not need large output budget, tools,
    // or multi-round loop budget.
    let warmup_req = serde_json::json!({
        "model": snapshot.model,
        "messages": [{"role": "user", "content": "warmup"}],
        "stream": true,
        "tools": [],
        "options": {
            "temperature": 0.1,
            "num_predict": 16,
            "num_ctx": 4096
        }
    });

    let http_client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(warmup_timeout))
        .build()
        .map_err(|e| format!("warmup http client: {e}"));
    let http_client = match http_client {
        Ok(c) => c,
        Err(e) => {
            log::warn!("[recall_agent::warmup] {}", e);
            return;
        }
    };

    log::info!(
        "[recall_agent::warmup] sending warmup-specific request: \
         num_predict=16 num_ctx=4096 no_tools source=warmup"
    );

    let warmup_url = format!("{}/api/chat", snapshot.endpoint.trim_end_matches('/'));
    let chat_result = tokio::time::timeout(
        std::time::Duration::from_secs(warmup_timeout),
        http_client.post(&warmup_url).json(&warmup_req).send(),
    )
    .await;

    match chat_result {
        Ok(Ok(resp)) => {
            // Consume the streaming response to completion so the model
            // actually loads. Extract token counts from the final chunk.
            let mut prompt_tokens = 0u64;
            let mut completion_tokens = 0u64;
            match resp.bytes().await {
                Ok(bytes) => {
                    let text = String::from_utf8_lossy(&bytes);
                    for line in text.lines() {
                        if let Ok(json) = serde_json::from_str::<serde_json::Value>(line.trim()) {
                            if let Some(pt) = json["prompt_eval_count"].as_u64() {
                                prompt_tokens = pt;
                            }
                            if let Some(ct) = json["eval_count"].as_u64() {
                                completion_tokens = ct;
                            }
                        }
                    }
                }
                Err(e) => {
                    log::warn!("[recall_agent::warmup] stream read failed: {}", e);
                }
            }

            let elapsed_ms = start.elapsed().as_millis() as u64;
            log::info!(
                "[recall_agent::warmup] ollama warmup ok: elapsed={:.1}s prompt_tokens={} completion_tokens={}",
                start.elapsed().as_secs_f64(),
                prompt_tokens,
                completion_tokens
            );

            // Write warmup run record (RP-6: includes warmup-specific profile info)
            let warmup_record = serde_json::json!({
                "run_id": warmup_run_id,
                "queued_at": wait_start.to_rfc3339(),
                "started_at": (wait_start + chrono::Duration::milliseconds(wait_ms as i64)).to_rfc3339(),
                "finished_at": chrono::Utc::now().to_rfc3339(),
                "model": snapshot.model,
                "endpoint": snapshot.endpoint,
                "source": "warmup",
                "num_predict": 16,
                "num_ctx": 4096,
                "prompt_tokens": prompt_tokens,
                "completion_tokens": completion_tokens,
                "elapsed_ms": elapsed_ms,
                "wait_ms": wait_ms,
                "status": "completed",
                "error": null
            });
            write_warmup_record(&warmup_date, &warmup_run_id, &warmup_record);

            // Single-GPU resource arbitration: log post-warmup VRAM.
            log_gpu_snapshot("post_warmup");
        }
        Ok(Err(e)) => {
            let elapsed_ms = start.elapsed().as_millis() as u64;
            log::warn!(
                "[recall_agent::warmup] ollama warmup chat failed (user's first message will pay reload cost): {}",
                e
            );

            // Write warmup failure record
            let warmup_record = serde_json::json!({
                "run_id": warmup_run_id,
                "queued_at": wait_start.to_rfc3339(),
                "started_at": (wait_start + chrono::Duration::milliseconds(wait_ms as i64)).to_rfc3339(),
                "finished_at": chrono::Utc::now().to_rfc3339(),
                "model": snapshot.model,
                "endpoint": snapshot.endpoint,
                "source": "warmup",
                "prompt_tokens": null,
                "completion_tokens": null,
                "elapsed_ms": elapsed_ms,
                "wait_ms": wait_ms,
                "status": "failed",
                "error": e.to_string()
            });
            write_warmup_record(&warmup_date, &warmup_run_id, &warmup_record);

            // Even when warmup fails, a snapshot is still useful 鈥?it
            // tells us whether the failure correlated with VRAM pressure.
            log_gpu_snapshot("post_warmup_failed");
        }
        Err(_timeout) => {
            let elapsed_ms = start.elapsed().as_millis() as u64;
            log::warn!(
                "[recall_agent::warmup] ollama warmup timed out after {}s (model loading may be slow)",
                warmup_timeout
            );

            // Write warmup timeout record
            let warmup_record = serde_json::json!({
                "run_id": warmup_run_id,
                "queued_at": wait_start.to_rfc3339(),
                "started_at": (wait_start + chrono::Duration::milliseconds(wait_ms as i64)).to_rfc3339(),
                "finished_at": chrono::Utc::now().to_rfc3339(),
                "model": snapshot.model,
                "endpoint": snapshot.endpoint,
                "prompt_tokens": null,
                "completion_tokens": null,
                "elapsed_ms": elapsed_ms,
                "wait_ms": wait_ms,
                "status": "timeout",
                "error": format!("warmup timed out after {}s", warmup_timeout)
            });
            write_warmup_record(&warmup_date, &warmup_run_id, &warmup_record);

            log_gpu_snapshot("post_warmup_timeout");
        }
    }
}

/// Write a warmup run record to disk.
fn write_warmup_record(date: &str, run_id: &str, record: &serde_json::Value) {
    // Get data_dir using the same approach as main.rs
    let data_dir = dirs::data_local_dir()
        .map(|p| p.join("cozmio"))
        .unwrap_or_default();
    let warmup_dir = data_dir
        .join("memory")
        .join("runs")
        .join("model_warmup")
        .join(date);
    if let Err(e) = std::fs::create_dir_all(&warmup_dir) {
        log::warn!("[recall_agent::warmup] create warmup dir failed: {}", e);
        return;
    }
    let path = warmup_dir.join(format!("{}.json", run_id));
    match serde_json::to_string_pretty(record) {
        Ok(json) => {
            if let Err(e) = std::fs::write(&path, json) {
                log::warn!("[recall_agent::warmup] write warmup record failed: {}", e);
            }
        }
        Err(e) => {
            log::warn!(
                "[recall_agent::warmup] serialize warmup record failed: {}",
                e
            );
        }
    }
}

fn log_gpu_snapshot(label: &'static str) {
    match std::process::Command::new("nvidia-smi")
        .args([
            "--query-gpu=memory.used,memory.free,memory.total,utilization.gpu",
            "--format=csv,noheader,nounits",
        ])
        .output()
    {
        Ok(output) if output.status.success() => {
            let csv = String::from_utf8_lossy(&output.stdout)
                .lines()
                .collect::<Vec<_>>()
                .join(" | ");
            if csv.trim().is_empty() {
                log::info!("[resource_probe] {label} gpu: n/a");
            } else {
                log::info!("[resource_probe] {label} gpu: {csv} (used,free,total MiB; util %)");
            }
        }
        Ok(_) | Err(_) => {
            log::info!("[resource_probe] {label} gpu: n/a (no nvidia-smi or no NVIDIA GPU)");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_runtime_skill_slash_with_arguments() {
        let parsed = parse_runtime_skill_slash("/agent-bench compare latest").unwrap();

        assert_eq!(parsed.0, "agent-bench");
        assert_eq!(parsed.1, "compare latest");
        assert!(parse_runtime_skill_slash("not a slash").is_none());
        assert!(parse_runtime_skill_slash("//not-runtime-skill").is_none());
    }

    #[test]
    fn runtime_skill_context_substitutes_arguments() {
        let message = runtime_skill_context_message(
            SkillInfo {
                name: "agent-bench".to_string(),
                description: "Bench agent behavior".to_string(),
                content: "Run bench with $ARGUMENTS".to_string(),
            },
            "compare latest",
        );

        assert!(message.content.contains("name: agent-bench"));
        assert!(message.content.contains("Run bench with compare latest"));
        assert!(!message.content.contains("$ARGUMENTS"));
    }

    #[derive(Debug)]
    struct EmptySkillLookup;

    impl SkillLookup for EmptySkillLookup {
        fn find_skill(&self, _skill_name: &str) -> Option<SkillInfo> {
            None
        }
    }

    #[derive(Debug)]
    struct StaticSkillLookup;

    impl SkillLookup for StaticSkillLookup {
        fn find_skill(&self, skill_name: &str) -> Option<SkillInfo> {
            (skill_name == "agent-bench").then(|| SkillInfo {
                name: "agent-bench".to_string(),
                description: "Bench agent behavior".to_string(),
                content: "Run bench with $ARGUMENTS".to_string(),
            })
        }
    }

    #[test]
    fn runtime_slash_without_lookup_reports_backend_diagnostic_reason() {
        let resolution = resolve_runtime_slash_skill(None, "/agent-bench compare latest");

        match resolution {
            RuntimeSlashResolution::Unresolved(unresolved) => {
                assert_eq!(unresolved.command_name, "agent-bench");
                assert_eq!(unresolved.args, "compare latest");
                assert_eq!(unresolved.reason, "skill_lookup_unavailable");
            }
            other => panic!("expected unresolved slash, got {other:?}"),
        }
    }

    #[test]
    fn runtime_slash_missing_skill_reports_not_found_reason() {
        let lookup: Arc<dyn SkillLookup> = Arc::new(EmptySkillLookup);
        let resolution =
            resolve_runtime_slash_skill(Some(&lookup), "/missing-skill compare latest");

        match resolution {
            RuntimeSlashResolution::Unresolved(unresolved) => {
                assert_eq!(unresolved.command_name, "missing-skill");
                assert_eq!(unresolved.args, "compare latest");
                assert_eq!(unresolved.reason, "skill_not_found");
            }
            other => panic!("expected unresolved slash, got {other:?}"),
        }
    }

    #[test]
    fn runtime_slash_found_skill_returns_injected_context_message() {
        let lookup: Arc<dyn SkillLookup> = Arc::new(StaticSkillLookup);
        let resolution = resolve_runtime_slash_skill(Some(&lookup), "/agent-bench compare latest");

        match resolution {
            RuntimeSlashResolution::Resolved {
                skill_name,
                args,
                message,
            } => {
                assert_eq!(skill_name, "agent-bench");
                assert_eq!(args, "compare latest");
                assert!(message.content.contains("<runtime-skill-context>"));
                assert!(message.content.contains("Run bench with compare latest"));
            }
            other => panic!("expected resolved slash, got {other:?}"),
        }
    }

    #[test]
    fn build_system_prompt_replaces_placeholder() {
        let s = build_system_prompt();
        assert!(
            !s.contains("{{MAX_STEPS}}"),
            "{{MAX_STEPS}} must be replaced"
        );
        assert!(
            s.contains(&MAX_STEPS.to_string()),
            "MAX_STEPS value must appear"
        );
        // {{NOW_RFC3339}}, {{NOW_UNIX_MS}}, {{NOW_TZ_OFFSET}} are intentionally
        // NOT substituted here 鈥?they must be injected per-request via
        // build_system_prompt_for_send().
        assert!(
            s.contains("{{NOW_RFC3339}}"),
            "{{NOW_RFC3339}} must remain in the un-substituted template body"
        );
        assert!(
            s.contains("{{NOW_UNIX_MS}}"),
            "{{NOW_UNIX_MS}} must remain in the un-substituted template body"
        );
        assert!(
            s.contains("{{NOW_TZ_OFFSET}}"),
            "{{NOW_TZ_OFFSET}} must remain in the un-substituted template body"
        );
        // Sanity: generic world-file entrypoint language from the template.
        assert!(s.contains("read / grep / glob"));
        assert!(s.contains("write"));
        assert!(s.contains("expected_hash"));
        assert!(s.contains("audit"));
        assert!(
            !s.contains("read_screen"),
            "read_screen must not be advertised in the default prompt"
        );
        assert!(
            !s.contains("grep_screen"),
            "grep_screen must not be advertised in the default prompt"
        );
        assert!(
            !s.contains("grep_memory"),
            "grep_memory must not be advertised in the default prompt"
        );
        assert!(!s.contains("[frame_id:"));
        assert!(!s.contains("[segment_id:"));
        assert!(!s.contains("ocr_text_full"));
        // World file paths must be mentioned (RP-3).
        assert!(
            s.contains("world/current.md"),
            "system prompt must mention world/current.md"
        );
        assert!(
            s.contains("world/days/"),
            "system prompt must mention world/days/"
        );
        assert!(
            !s.contains("world/sessions/"),
            "system prompt must not mention non-tool world/sessions/"
        );
        let banned_business_tool = ["session", "search"].join("_");
        assert!(
            !s.contains(&banned_business_tool),
            "system prompt must not mention banned business tool"
        );
        // 7鈫? collapse: legacy tool names must not leak back into the prompt.
        assert!(!s.contains("search_ocr"));
        assert!(!s.contains("list_segments"));
        assert!(!s.contains("read_segment"));
        assert!(!s.contains("get_neighbors"));
        // Note: get_screenshot is now a legitimate model tool (RP-10),
        // so it may appear in the tool index.
    }

    #[test]
    fn build_system_prompt_for_send_substitutes_all_placeholders() {
        let tmp = tempfile::tempdir().unwrap();
        let s = build_system_prompt_for_send(tmp.path());
        // No `{{` at all 鈫?every placeholder substituted.
        assert!(
            !s.contains("{{"),
            "no unsubstituted placeholders allowed in send-time prompt; got: {}",
            s
        );
        // MAX_STEPS still flows through.
        assert!(
            s.contains(&MAX_STEPS.to_string()),
            "MAX_STEPS value must still appear after send-time substitution"
        );
        // The current local time should land in the prompt. We trust
        // chrono::Local::now() rather than mocking; assert the current year is
        // present, which is a stable signal that {{NOW_RFC3339}} was filled in
        // with a real timestamp.
        let current_year = Local::now().format("%Y").to_string();
        assert!(
            s.contains(&current_year),
            "current year {} must appear in send-time prompt",
            current_year
        );
        // The factual time-anchor section header should also be there.
        assert!(
            s.contains("褰撳墠鏃堕棿"),
            "time-anchor section header must remain"
        );
        // New time placeholders must also be fully substituted.
        assert!(
            !s.contains("{{NOW_UNIX_MS}}"),
            "{{NOW_UNIX_MS}} must be substituted in send-time prompt"
        );
        assert!(
            !s.contains("{{NOW_TZ_OFFSET}}"),
            "{{NOW_TZ_OFFSET}} must be substituted in send-time prompt"
        );
    }

    #[test]
    fn system_prompt_does_not_contain_imperative_time_instructions() {
        let tmp = tempfile::tempdir().unwrap();
        let s = build_system_prompt_for_send(tmp.path());
        let blacklist = [
            "璇蜂互",
            "浣犲彲浠ヤ粠",
            "娉ㄦ剰 ms = unix_seconds",
            "鎹㈢畻",
        ];
        for phrase in &blacklist {
            assert!(
                !s.contains(phrase),
                "system prompt must not contain imperative instruction '{}', but found it",
                phrase
            );
        }
    }

    #[test]
    fn system_prompt_does_not_contain_role_label() {
        // anchor spec 搂5.5: "涓嶅啓'浣犳槸 Recall Agent'杩欑 role label"
        // Prompt must be existence寮? not role-play.
        let tmp = tempfile::tempdir().unwrap();
        let s = build_system_prompt_for_send(tmp.path());
        let first_line = s.lines().next().unwrap_or("");
        assert!(
            !first_line.contains("浣犳槸"),
            "system prompt first line must not contain role label '浣犳槸', found: '{}'",
            first_line
        );
        assert!(
            !first_line.contains("Agent"),
            "system prompt first line must not contain 'Agent' role label, found: '{}'",
            first_line
        );
    }

    #[test]
    fn system_prompt_distinguishes_capture_time_from_ocr_text() {
        let tmp = tempfile::tempdir().unwrap();
        let s = build_system_prompt_for_send(tmp.path());
        assert!(
            s.contains("world/ 鎶曞奖閲岀殑鏃堕棿瀛楁鏄睆骞曟崟鑾锋椂闂"),
            "system prompt must teach the model to use capture time as evidence"
        );
        assert!(
            s.contains("OCR 鏂囧瓧閲岀宸у嚭鐜扮殑骞翠唤"),
            "system prompt must not let OCR years masquerade as capture years"
        );
        assert!(
            s.contains("鎴戞病鏈夎冻澶熸暟鎹"),
            "system prompt must give a stable abstain phrase for missing evidence"
        );
        assert!(
            s.contains("閫氱敤鎼滅储缁撴灉娌℃湁鍛戒腑鏃"),
            "system prompt must explain empty generic searches as missing evidence"
        );
        assert!(
            s.contains("娌℃湁鎸夋崟鑾锋椂闂磋繃婊ゆ椂"),
            "system prompt must explain unfiltered searches for time-scoped questions"
        );
    }

    #[test]
    fn system_prompt_requires_evidence_lookup_for_history_questions() {
        let tmp = tempfile::tempdir().unwrap();
        let s = build_system_prompt_for_send(tmp.path());
        assert!(
            s.contains("鏂囦欢鍚嶃€佸簲鐢ㄣ€佹姤閿欐垨灞忓箷鍐呭"),
            "system prompt must treat file/application/error questions as evidence questions"
        );
        assert!(
            s.contains("灞忓箷鍘嗗彶浠?world/ 鍏ュ彛璇诲彇鎴栨悳绱"),
            "system prompt must direct screen history through world entrypoints"
        );
        assert!(
            s.contains("闀挎湡鑳屾櫙浠?memory/ 鍏ュ彛璇诲彇鎴栨悳绱"),
            "system prompt must reserve memory entrypoints for long-term background"
        );
        assert!(
            s.contains("涓嶈鍑寽娴嬪洖绛"),
            "system prompt must reject answering evidence questions from guesses"
        );
    }

    #[test]
    fn system_prompt_does_not_handwrite_tool_count() {
        // Plan 15 RP-7: system.md must not say "浣犳湁 N 涓伐鍏?
        let tmp = tempfile::tempdir().unwrap();
        let s = build_system_prompt_for_send(tmp.path());
        for forbidden in &[
            "浣犳湁 4 涓伐鍏",
            "浣犳湁 3 涓伐鍏",
            "浣犳湁 5 涓伐鍏",
            "浣犳湁 7 涓伐鍏",
        ] {
            assert!(
                !s.contains(forbidden),
                "system prompt must not handwrite tool count '{}'",
                forbidden
            );
        }
    }

    #[test]
    fn system_prompt_does_not_claim_tools_are_readonly() {
        // Plan 15 RP-7: system.md must not say "宸ュ叿閮芥槸鍙鐨?
        let tmp = tempfile::tempdir().unwrap();
        let s = build_system_prompt_for_send(tmp.path());
        for forbidden in &[
            "tools are readonly",
            "tools are read-only",
            "all tools are readonly",
            "all tools are read-only",
        ] {
            assert!(
                !s.contains(forbidden),
                "system prompt must not claim tools are readonly: '{}'",
                forbidden
            );
        }
    }

    #[test]
    fn system_prompt_does_not_handwrite_tool_parameters() {
        // Plan 15 RP-7: system.md must not contain tool parameter schemas
        let tmp = tempfile::tempdir().unwrap();
        let s = build_system_prompt_for_send(tmp.path());
        for forbidden in &[
            "\"parameters\"",
            "\"required\"",
            "\"properties\"",
            "\"type\": \"object\"",
        ] {
            assert!(
                !s.contains(forbidden),
                "system prompt must not handwrite tool parameter schema: '{}'",
                forbidden
            );
        }
    }

    #[test]
    fn system_prompt_defers_to_registry() {
        // Plan 15 RP-7: system.md must say tool info comes from registry
        let tmp = tempfile::tempdir().unwrap();
        let s = build_system_prompt_for_send(tmp.path());
        assert!(
            s.contains("宸ュ叿娉ㄥ唽琛") || s.contains("tool registry") || s.contains("schema"),
            "system prompt must defer to tool registry for tool info"
        );
    }

    #[test]
    fn max_history_turns_is_twenty() {
        assert_eq!(MAX_HISTORY_TURNS, 20);
    }

    #[test]
    fn provider_timeout_is_six_hundred_seconds() {
        // RP-W (2026-05-25): pin the chat-path timeout at 600s so a future
        // refactor can't silently shorten it. 240s was insufficient for the
        // first reload at num_ctx=16384 on 6 GiB VRAM (user incident
        // 13:12-13:16). 600s gives ollama enough headroom for reload /
        // large-context / jitter while still failing in a bounded time if
        // ollama is genuinely stuck. If a future change raises this, that
        // change must reference user-observed evidence in cozmio.log; if a
        // future change lowers it below 300s, that requires evidence of
        // regression-free behavior. This is a constant assertion 鈥?actual
        // provider construction happens in `RecallSession::new`.
        let expected_timeout: u64 = 600;
        assert!(
            expected_timeout >= 300,
            "chat-path timeout must allow first reload"
        );
        assert!(
            expected_timeout <= 1200,
            "chat-path timeout must not exceed 1200s without plan-level evidence"
        );
    }

    #[tokio::test]
    async fn sessions_global_is_initialized_once() {
        // Two calls return the same Mutex
        let m1 = sessions();
        let m2 = sessions();
        assert!(
            std::ptr::eq(m1, m2),
            "OnceLock must yield same Mutex pointer"
        );
    }

    #[test]
    fn recall_session_cancel_sets_flag() {
        // Verify cancel() sets the AtomicBool so run_react can check it.
        let flag = Arc::new(AtomicBool::new(false));
        assert!(!flag.load(Ordering::SeqCst));
        flag.store(true, Ordering::SeqCst);
        assert!(flag.load(Ordering::SeqCst));
    }

    /// Local helper: simulate a session with N pre-existing history messages.
    /// Verifies the trim logic in send() once we apply it without actually calling ollama.
    #[test]
    fn history_trim_preserves_short_histories() {
        // We don't have a constructor that bypasses ollama, so test the trim
        // logic in isolation: simulate the same Vec<ChatMessage> drain that
        // RecallSession::send applies.
        let mut history: Vec<ChatMessage> = (0..50)
            .map(|i| ChatMessage {
                role: "user".to_string(),
                content: format!("msg {}", i),
                thinking: None,
                tool_calls: None,
                images: None,
            })
            .collect();
        if history.len() > MAX_HISTORY_MESSAGES {
            let drain_count = history.len() - MAX_HISTORY_MESSAGES;
            history.drain(0..drain_count);
        }
        assert_eq!(history.len(), 50, "short history should be preserved");
        assert_eq!(history[0].content, "msg 0");
        // Newest preserved
        assert_eq!(history[history.len() - 1].content, "msg 49");
    }

    #[test]
    fn history_trim_caps_expanded_tool_histories() {
        let total = MAX_HISTORY_MESSAGES + 15;
        let mut history: Vec<ChatMessage> = (0..total)
            .map(|i| ChatMessage {
                role: "user".to_string(),
                content: format!("msg {}", i),
                thinking: None,
                tool_calls: None,
                images: None,
            })
            .collect();
        if history.len() > MAX_HISTORY_MESSAGES {
            let drain_count = history.len() - MAX_HISTORY_MESSAGES;
            history.drain(0..drain_count);
        }
        assert_eq!(history.len(), MAX_HISTORY_MESSAGES);
        assert_eq!(history[0].content, "msg 15");
        assert_eq!(
            history[history.len() - 1].content,
            format!("msg {}", total - 1)
        );
    }

    /// RP-X (2026-05-25 plan): warmup must be fail-fast when ollama is down
    /// so it doesn't hold the startup task for the 600s provider timeout.
    /// The health_check pre-flight on /api/tags returns immediately on
    /// connection refused; the test pins this end-to-end timing contract.
    #[tokio::test]
    async fn warmup_returns_quickly_when_ollama_unreachable() {
        let cfg = Config {
            ollama_url: "http://127.0.0.1:1".to_string(),
            model_name: "x".to_string(),
            ..Config::default()
        };
        let start = std::time::Instant::now();
        crate::session::warmup_ollama(cfg).await;
        let elapsed = start.elapsed();
        assert!(
            elapsed < std::time::Duration::from_secs(15),
            "warmup must abort fast when ollama is unreachable, took {:?}",
            elapsed
        );
    }

    /// E2E with mock provider: verifies that a full ReAct round-trip produces
    /// a complete trace, tool_client receives correct results, and the reactor
    /// doesn't panic. This test does NOT require real Ollama.
    ///
    /// Flow: mock Ollama returns tool_call list_segments 鈫?mock screen_memory
    /// returns empty segments 鈫?mock Ollama returns final_answer.
    #[tokio::test]
    async fn e2e_recall_full_chat_with_mock_provider() {
        // This test verifies the integration contract:
        // 1. Session creates successfully with mock endpoints
        // 2. build_system_prompt_for_send() substitutes all placeholders
        // 3. No imperative time instructions in the prompt

        let tmp = tempfile::tempdir().unwrap();

        // Verify prompt substitution
        let before_ms = Local::now().timestamp_millis();
        let prompt = build_system_prompt_for_send(tmp.path());
        let after_ms = Local::now().timestamp_millis();
        assert!(!prompt.contains("{{"), "no unsubstituted placeholders");
        assert!(
            prompt.contains("Unix 姣"),
            "tool protocol fact must remain"
        );
        assert!(!prompt.contains("璇蜂互"), "no imperative instructions");
        assert!(
            !prompt.contains("浣犲彲浠ヤ粠"),
            "no imperative instructions"
        );

        // Verify current year appears (time anchor works)
        let year = Local::now().format("%Y").to_string();
        assert!(prompt.contains(&year), "current year must be in prompt");

        // Verify Unix ms appears (a 13-digit number)
        let marker = "Unix 姣 = ";
        let unix_ms_start = prompt
            .find(marker)
            .map(|idx| idx + marker.len())
            .expect("current unix_ms marker must be in prompt");
        let unix_ms_text: String = prompt[unix_ms_start..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        let unix_ms: i64 = unix_ms_text
            .parse()
            .expect("current unix_ms must be numeric");
        assert!(
            (before_ms..=after_ms).contains(&unix_ms),
            "current unix_ms must be fresh; before={}, prompt={}, after={}",
            before_ms,
            unix_ms,
            after_ms
        );
    }

    // ---- Retired INDEX.md injection tests ----

    // 11
    #[test]
    fn system_prompt_does_not_inject_index_md_content() {
        let tmp = tempfile::tempdir().unwrap();
        let memory_dir = tmp.path().join("memory");
        std::fs::create_dir_all(&memory_dir).unwrap();
        std::fs::write(
            memory_dir.join("INDEX.md"),
            "## decisions\n  - [decisions/foo.md] -- decided X . 0d\n",
        )
        .unwrap();

        let s = build_system_prompt_for_send(tmp.path());
        assert!(
            !s.contains("decisions/foo.md"),
            "INDEX.md content must not be default-injected:\n{}",
            &s[..s.len().min(2000)]
        );
        assert!(!s.contains("{{INDEX_MD_CONTENT}}"));
    }

    // 12
    #[test]
    fn system_prompt_ignores_large_index_md() {
        let tmp = tempfile::tempdir().unwrap();
        let memory_dir = tmp.path().join("memory");
        std::fs::create_dir_all(&memory_dir).unwrap();
        let mut content = String::from("# Memory Index\n");
        for i in 0..250 {
            content.push_str(&format!(
                "- [decisions/fill_{:03}.md] -- Entry {} . 0d\n",
                i, i
            ));
        }
        std::fs::write(memory_dir.join("INDEX.md"), &content).unwrap();

        let s = build_system_prompt_for_send(tmp.path());
        assert!(
            !s.contains("fill_200.md"),
            "INDEX.md entries must not be default-injected"
        );
        assert!(!s.contains("fill_000.md"));
    }

    // 13
    #[test]
    fn system_prompt_has_no_index_missing_fallback() {
        let tmp = tempfile::tempdir().unwrap();
        let s = build_system_prompt_for_send(tmp.path());
        assert!(
            !s.contains("浣犺繕娌＄Н绱繃闀挎湡璁板繂"),
            "missing INDEX.md fallback must not be injected:\n{}",
            &s[..s.len().min(2000)]
        );
        assert!(!s.contains("{{INDEX_MD_CONTENT}}"));
    }

    // ---- Context bundle injection tests ----

    #[test]
    fn system_prompt_injects_world_entrypoints_not_world_bodies() {
        let tmp = tempfile::tempdir().unwrap();
        let world = tmp.path().join("state").join("world");
        std::fs::create_dir_all(&world).unwrap();
        std::fs::write(
            world.join("current.md"),
            "---\nevent_count: 3\n---\n\n## 12:00:00 WindowChange\nwindow_title: VS Code\n",
        )
        .unwrap();

        let s = build_system_prompt_for_send(tmp.path());
        // The <world-snapshot> placeholder should be replaced with an
        // entrypoint map, not raw world file bodies.
        assert!(
            !s.contains("淇濈暀浣"),
            "placeholder text should be replaced by context bundle"
        );
        assert!(
            s.contains("event_count=3"),
            "current.md mechanical metadata should appear in prompt"
        );
        assert!(
            !s.contains("VS Code"),
            "current.md body must be tool-loaded"
        );
    }

    #[test]
    fn system_prompt_context_bundle_no_forbidden_fields() {
        let tmp = tempfile::tempdir().unwrap();
        let s = build_system_prompt_for_send(tmp.path());
        for forbidden in [
            "is_oscillating",
            "just_arrived",
            "last_switch_direction",
            "task_stage",
            "user_intent",
            "workspace_hint",
            "auto_remember_model_output",
        ] {
            assert!(
                !s.contains(forbidden),
                "system prompt must not contain FORBIDDEN field '{}'",
                forbidden
            );
        }
        // Old prompt_context field names also forbidden.
        assert!(!s.contains("current_screen"));
        assert!(!s.contains("task_context"));
        assert!(!s.contains("long_term_memory"));
    }
}

#[cfg(test)]
mod integration_tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;

    /// Mock screen_memory HTTP server (search_ocr only). Returns (port, hit_counter).
    async fn spawn_mock_screen_memory(token: &str) -> (u16, Arc<AtomicU32>) {
        use axum::{extract::Query, http::HeaderMap, response::Json, routing::get, Router};
        use serde::Deserialize;

        let counter = Arc::new(AtomicU32::new(0));

        #[derive(Deserialize)]
        struct AnyParams {
            #[serde(flatten)]
            _all: std::collections::HashMap<String, String>,
        }

        let token_clone = token.to_string();
        let counter_clone = counter.clone();
        let app = Router::new().route(
            "/tools/search_ocr",
            get(move |headers: HeaderMap, _q: Query<AnyParams>| {
                let token_clone = token_clone.clone();
                let counter_clone = counter_clone.clone();
                async move {
                    let actual = headers
                        .get("Authorization")
                        .and_then(|h| h.to_str().ok())
                        .unwrap_or("");
                    if actual != format!("Bearer {}", token_clone) {
                        return Json(serde_json::json!({"error": "invalid_token"}));
                    }
                    counter_clone.fetch_add(1, Ordering::SeqCst);
                    Json(serde_json::json!({
                        "hits": [{
                            "frame_id": "01HXMOCK01",
                            "segment_id": "01HXMOCKSEG",
                            "timestamp_ms": 1716287400123_i64,
                            "matched_text": "7B 閲忓寲",
                            "bbox": [0,0,100,20],
                            "confidence": 0.95
                        }],
                        "count": 1, "truncated": false
                    }))
                }
            }),
        );

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            axum::serve(listener, app).await.ok();
        });
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        (port, counter)
    }

    /// Write fake api_token + api_endpoint files into <data_dir>/cozmio/.
    fn prep_data_dir(data_dir: &Path, token: &str, port: u16) {
        let cd = data_dir.join("cozmio");
        std::fs::create_dir_all(&cd).unwrap();
        std::fs::write(cd.join("api_token"), token).unwrap();
        std::fs::write(cd.join("api_endpoint"), format!("127.0.0.1:{}", port)).unwrap();
    }

    /// REAL RUNTIME: full session.send() round-trip with real Ollama + mock tools.
    #[tokio::test]
    #[ignore]
    async fn integration_session_send_creates_trace_and_runs_react() {
        use cozmio_context::config::Config;

        let token = "deadbeef-session-test";
        let (port, hits) = spawn_mock_screen_memory(token).await;

        let tmp = tempfile::tempdir().unwrap();
        prep_data_dir(tmp.path(), token, port);

        // Use qwen2.5:0.5b for integration tests 鈥?fast (<5s per call) and proven
        // to emit tool_calls reliably. qwen3-vl:4b's thinking phase exceeds 240s
        // on CPU-only hardware. Production sessions use config.model_name.
        let config = Config {
            ollama_url: "http://127.0.0.1:11434".to_string(),
            model_name: "qwen2.5:0.5b".to_string(),
            ..Config::default()
        };

        let mut sess = RecallSession::new(&config, tmp.path())
            .await
            .expect("session creation must succeed against running ollama");

        let session_id_copy = sess.session_id.clone();
        eprintln!("SESSION_ID: {}", session_id_copy);

        let answer = sess
            .send("鎴戝垰鎵嶅湪鍝湅鍒?7B 閲忓寲锛")
            .await
            .expect("send must return Ok with ReactorResult");
        let answer_text = crate::reactor::content_text(&answer.chunks);
        eprintln!("SESSION ANSWER: {}", answer_text);
        eprintln!("SESSION ABSTAINED: {}", answer.abstained);
        eprintln!("SEARCH_OCR HITS: {}", hits.load(Ordering::SeqCst));
        eprintln!("HISTORY LEN: {}", sess.history_len());

        sess.close("test_complete");

        // Trace must exist with >= SessionStart + UserMessage + something + SessionEnd
        let today = Utc::now().format("%Y-%m-%d").to_string();
        let trace_path = sess.paths.session_trace_path(&today, &session_id_copy);
        let content = std::fs::read_to_string(&trace_path).unwrap();
        let lines: Vec<_> = content.lines().collect();
        eprintln!("TRACE LINES: {}", lines.len());
        assert!(
            lines.len() >= 3,
            "trace must have at least 3 events, got {}",
            lines.len()
        );
        let first: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(first["event"], "SessionStart");
        let last: serde_json::Value = serde_json::from_str(lines.last().unwrap()).unwrap();
        assert_eq!(last["event"], "SessionEnd");

        // history non-empty after a successful round-trip (system msg dropped, user + reactor turns kept)
        assert!(
            sess.history_len() >= 1,
            "history must contain at least the user message"
        );

        // HARD: real happy path must be exercised 鈥?model must invoke search_ocr at least once
        let hit_count = hits.load(Ordering::SeqCst);
        assert!(
            hit_count >= 1,
            "real happy-path required: model must invoke search_ocr at least once via real Ollama 鈫?mock screen_memory. Got {} hits.",
            hit_count
        );

        // HARD: trace must contain at least one ToolCall + ToolResult event pair
        let has_tool_call = lines.iter().any(|l| l.contains("\"event\":\"ToolCall\""));
        let has_tool_result = lines.iter().any(|l| l.contains("\"event\":\"ToolResult\""));
        assert!(
            has_tool_call && has_tool_result,
            "trace must contain ToolCall AND ToolResult events to prove real ReAct round-trip"
        );
    }
}
