//! Helper binary for verifying the curator spool cycle.
//!
//! Accepts `--data-dir` pointing to a temp directory with pre-created fixtures
//! (world/days/<today>.md, memory/MEMORY.md, memory/USER.md). By default it uses
//! a mock provider that drives the curator through a 4-step tool-call sequence:
//!   1. read source_slice.md
//!   2. read memory/USER.md
//!   3. append memory/USER.md with deterministic fixture text
//!   4. final summary (no tool calls)
//!
//! The spool cycle's generic_tools::call dispatches real file I/O, so the mock
//! only provides model-side responses. The script then asserts on the files
//! produced.
//!
//! Pass `--real-provider` to resolve the configured `memory_curator` model route
//! and run the same spool cycle against a real provider. That mode is intended
//! for live memory-write validation, not deterministic fixture regression.

use std::path::PathBuf;

use cozmio::recall::provider::{
    ChatChunkSink, ChatMessage, ChatProvider, ChatResponse, ChatResponseStatus, ToolCallFunction,
    ToolCallRequest,
};

// ---------------------------------------------------------------------------
// Mock provider
// ---------------------------------------------------------------------------

struct FixtureProvider {
    step: std::sync::Mutex<u32>,
}

impl FixtureProvider {
    /// Extract the source_slice_path from the user message (sent by the spool prompt).
    fn extract_source_slice_path(messages: &[ChatMessage]) -> String {
        for msg in messages {
            if msg.role == "user" {
                // The prompt contains "source slice path: memory/curator_spool/runs/<id>/source_slice.md"
                if let Some(start) = msg.content.find("source slice path: ") {
                    let rest = &msg.content[start + "source slice path: ".len()..];
                    if let Some(end) = rest.find('\n') {
                        return rest[..end].trim().to_string();
                    }
                }
            }
        }
        // Fallback — should not happen
        "memory/curator_spool/runs/unknown/source_slice.md".to_string()
    }
}

#[async_trait::async_trait]
impl ChatProvider for FixtureProvider {
    fn provider_type(&self) -> &'static str {
        "fixture"
    }

    async fn chat_with_chunks(
        &self,
        messages: &[ChatMessage],
        _tools: &[serde_json::Value],
        _sink: &mut dyn ChatChunkSink,
    ) -> Result<ChatResponse, String> {
        let mut step = self.step.lock().unwrap();
        *step += 1;

        match *step {
            1 => {
                // Read the source slice — extract the actual path from the prompt.
                let source_path = Self::extract_source_slice_path(messages);
                Ok(ChatResponse {
                    status: ChatResponseStatus::ToolCallsRequested,
                    content: String::new(),
                    tool_calls: vec![ToolCallRequest {
                        id: Some("tc1".to_string()),
                        function: ToolCallFunction {
                            name: "read".to_string(),
                            arguments: serde_json::json!({
                                "path": source_path
                            }),
                        },
                    }],
                    finish_reason: "tool_calls".to_string(),
                    prompt_tokens: 100,
                    completion_tokens: 50,
                    thinking: String::new(),
                    raw_content: String::new(),
                })
            }
            2 => {
                // Read USER.md.
                Ok(ChatResponse {
                    status: ChatResponseStatus::ToolCallsRequested,
                    content: String::new(),
                    tool_calls: vec![ToolCallRequest {
                        id: Some("tc2".to_string()),
                        function: ToolCallFunction {
                            name: "read".to_string(),
                            arguments: serde_json::json!({
                                "path": "memory/USER.md"
                            }),
                        },
                    }],
                    finish_reason: "tool_calls".to_string(),
                    prompt_tokens: 100,
                    completion_tokens: 50,
                    thinking: String::new(),
                    raw_content: String::new(),
                })
            }
            3 => {
                // Append USER.md with deterministic fixture text. CuratorPaths
                // now bootstraps USER.md, so replace would need the current
                // hash from the preceding read result.
                Ok(ChatResponse {
                    status: ChatResponseStatus::ToolCallsRequested,
                    content: String::new(),
                    tool_calls: vec![ToolCallRequest {
                        id: Some("tc3".to_string()),
                        function: ToolCallFunction {
                            name: "write".to_string(),
                            arguments: serde_json::json!({
                                "path": "memory/USER.md",
                                "mode": "append",
                                "content": "\n- Curator spool fixture wrote this USER memory.\n"
                            }),
                        },
                    }],
                    finish_reason: "tool_calls".to_string(),
                    prompt_tokens: 100,
                    completion_tokens: 50,
                    thinking: String::new(),
                    raw_content: String::new(),
                })
            }
            _ => {
                // Final summary — no tool calls.
                Ok(ChatResponse {
                    status: ChatResponseStatus::Complete,
                    content: "I read the source slice and updated USER.md with relevant content."
                        .to_string(),
                    tool_calls: vec![],
                    finish_reason: "stop".to_string(),
                    prompt_tokens: 100,
                    completion_tokens: 80,
                    thinking: String::new(),
                    raw_content: String::new(),
                })
            }
        }
    }

    async fn health_check(&self) -> Result<(), String> {
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Main
// ---------------------------------------------------------------------------

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let data_dir_idx = args
        .iter()
        .position(|a| a == "--data-dir")
        .expect("--data-dir required");
    let data_dir = PathBuf::from(&args[data_dir_idx + 1]);
    let use_real_provider = args.iter().any(|a| a == "--real-provider");

    // Initialize logging.
    let _ = env_logger::try_init();

    // Create tokio runtime.
    let rt = tokio::runtime::Runtime::new().unwrap();

    let result = rt.block_on(async {
        let curator_paths = cozmio::curator::paths::from_app_paths(
            &cozmio::memory::utils::paths::AppPaths::new(&data_dir),
        );
        curator_paths.ensure_dirs().unwrap();
        let recall_paths = cozmio::recall::paths::RecallAgentPaths::from_data_dir(&data_dir);
        recall_paths.ensure_dirs().unwrap();

        if use_real_provider {
            let _root_config = cozmio::runtime::config::ensure_root_config()
                .map_err(|e| format!("ensure root config: {e}"))?;
            let cfg = cozmio::runtime::config::load_effective_config()
                .map_err(|e| format!("load effective config: {e}"))?
                .to_legacy_config();
            let context_cfg: cozmio::context::config::Config =
                serde_json::from_value(serde_json::to_value(&cfg).unwrap_or_default())
                    .map_err(|e| format!("config conversion: {e}"))?;
            let router = cozmio::context::model_router::AgentModelRouter::new(&context_cfg)
                .map_err(|e| format!("build model router: {e}"))?;
            let snapshot = router
                .resolve("memory_curator")
                .ok_or_else(|| "no model route resolved for memory_curator".to_string())?
                .clone();
            eprintln!(
                "[MODE] real_provider route={} provider={} provider_type={} model={}",
                snapshot.route_name, snapshot.provider_name, snapshot.provider_type, snapshot.model
            );
            let provider = cozmio::recall::provider::create_provider_from_snapshot(
                &snapshot,
                "memory_curator",
            )
            .map_err(|e| format!("create real provider: {e}"))?;

            return cozmio::curator::spool::run_one_spool_cycle(
                data_dir,
                &curator_paths,
                &recall_paths,
                provider.as_ref(),
                &snapshot.model,
                "0.1.0",
                cozmio::curator::spool::CuratorWakeup::Tick,
            )
            .await;
        }

        let provider = FixtureProvider {
            step: std::sync::Mutex::new(0),
        };
        cozmio::curator::spool::run_one_spool_cycle(
            data_dir,
            &curator_paths,
            &recall_paths,
            &provider,
            "fixture-model",
            "0.1.0",
            cozmio::curator::spool::CuratorWakeup::Tick,
        )
        .await
    });

    match result {
        Ok(Some(r)) => {
            println!(
                "[OK] run_id={} status={:?} advanced_watermark={} read_assigned_source={} written_paths={:?}",
                r.run_id, r.status, r.advanced_watermark, r.read_assigned_source, r.written_paths
            );
        }
        Ok(None) => {
            println!("[OK] no eligible sources");
        }
        Err(e) => {
            eprintln!("[ERROR] {}", e);
            std::process::exit(1);
        }
    }
}
