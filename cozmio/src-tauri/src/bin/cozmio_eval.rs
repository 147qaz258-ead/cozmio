//! Headless eval CLI for the Recall Agent.
//!
//! 直接跑 Recall agent，不需要打开桌面端。三种用法：
//!
//!   cargo run --bin cozmio-eval -- ask "我刚才在哪里看到 7B 量化"
//!   cargo run --bin cozmio-eval -- batch verification/recall_chat_eval/cases.smoke.json --out result.json
//!   cargo run --bin cozmio-eval -- bench
//!
//! 关键点：
//! - 不开 Tauri webview / 不弹窗
//! - 自己启动 agent_query_api HTTP server，跟桌面端跑同一段代码
//! - 输出结构化 JSON 到 stdout；所有 log 走 stderr，方便 jq/grep 管道
//!
//! `bench` 子命令是「一条命令出报表」：跑一份完整 case 套件，对每个维度算
//! precision/recall/F1/error-rate，跟阈值对比给 PASS/WARN/FAIL，把全部 trace
//! 路径 + report card 落盘到 verification/bench_runs/<timestamp>/。

use std::error::Error;
use std::path::{Path, PathBuf};
use std::time::Duration;

use clap::{Parser, Subcommand};
use serde::Serialize;

use cozmio::fact_stream::{reader::FactStreamReader, storage::FactStreamStorage};
use cozmio::query::api_server::QueryApiServer;
use cozmio::recall::reactor::content_text;
use cozmio::recall::session::RecallSession;

mod bench;
mod capture_probe;
mod stage1_bench;

pub(crate) type EvalError = Box<dyn Error + Send + Sync + 'static>;
pub(crate) type EvalResult<T> = Result<T, EvalError>;

#[derive(Parser)]
#[command(name = "cozmio-eval")]
#[command(about = "Headless Recall Agent runner for batch eval / debugging")]
struct Cli {
    /// Override data dir. Default: <local-data>/cozmio (same as desktop app).
    #[arg(long)]
    data_dir: Option<PathBuf>,

    /// Override runtime config path. With --data-dir and no --config, defaults
    /// to <data-dir>/cozmio.json so eval runs can stay self-contained.
    #[arg(long)]
    config: Option<PathBuf>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Send one question to the recall agent and print the answer.
    Ask {
        /// User question, in any language.
        question: String,

        /// Optional path to write the JSON result to (default stdout only).
        #[arg(long)]
        out: Option<PathBuf>,
    },

    /// Batch-run a JSON list of cases and aggregate raw results.
    Batch {
        /// Path to a JSON file: either a string array, or an array of
        /// {case_id, question} objects.
        cases: PathBuf,

        /// Optional path to write the aggregate JSON report to.
        #[arg(long)]
        out: Option<PathBuf>,
    },

    /// Run the full benchmark suite and produce a multi-metric report card.
    /// Metrics: tool_call_correctness, evidence_grounding, time_anchor,
    /// abstain_correctness, tool_failure_rate, latency, ocr_accuracy,
    /// info_retention.
    Bench {
        /// Path to a bench-suite JSON file. Default:
        /// verification/recall_bench/suite.default.json (created if missing).
        #[arg(long)]
        suite: Option<PathBuf>,

        /// Output directory for this run. Default:
        /// verification/bench_runs/<UTC-timestamp>/
        #[arg(long)]
        out: Option<PathBuf>,
    },

    /// Compare two bench runs (each is a directory containing report.json).
    Compare { run_a: PathBuf, run_b: PathBuf },

    /// Capture probe — run the screen_memory capture pipeline headless for
    /// N seconds, then verify the 4 SQLite tables (frames / segments /
    /// window_events / ocr_text) and ffprobe-decode one mp4 sample.
    /// Does NOT require the Tauri desktop app — spawns ffmpeg + OCR daemon
    /// directly. Used to validate the data layer in <90s without a real
    /// desktop run.
    CaptureProbe {
        /// Seconds to run capture (default: 60). Recommend 60-180s.
        #[arg(long, default_value = "60")]
        secs: u32,

        /// Output JSON path (default: stdout only).
        #[arg(long)]
        out: Option<PathBuf>,
    },

    /// Run the Stage 1 extraction benchmark (mechanical checks only).
    Stage1 {
        /// Output directory for the report. Default: verification/stage1/
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

#[derive(Serialize)]
pub(crate) struct AskResult {
    pub case_id: String,
    pub question: String,
    pub session_id: String,
    pub answer: String,
    pub trace_path: String,
    pub history_len: usize,
    pub elapsed_ms: u128,
    /// `error` is the user-friendly error string if the call failed; `null` on success.
    pub error: Option<String>,
}

#[derive(Serialize)]
struct BatchReport {
    cases: Vec<AskResult>,
    total: usize,
    succeeded: usize,
    failed: usize,
    total_elapsed_ms: u128,
}

#[tokio::main]
async fn main() -> EvalResult<()> {
    // Compact logging that doesn't drown stdout (which we use for JSON output).
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn"))
        .target(env_logger::Target::Stderr)
        .init();

    let cli = Cli::parse();

    let data_dir = cli.data_dir.clone().unwrap_or_else(|| {
        dirs::data_local_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("cozmio")
    });
    let config_path =
        resolve_eval_config_path(cli.config.as_deref(), cli.data_dir.as_deref(), &data_dir);
    let config = load_eval_context_config(config_path.as_deref())?;
    if let Some(path) = &config_path {
        eprintln!("[cozmio-eval] using runtime config {}", path.display());
    }

    // Spawn the agent_query_api HTTP server in the background.
    let api_data_dir = data_dir.clone();
    let _api_handle = tokio::spawn(async move {
        let storage = FactStreamStorage::new(&api_data_dir);
        let reader = FactStreamReader::new(storage);
        let server = QueryApiServer::new(reader, api_data_dir.clone());
        if let Err(e) = server.serve().await {
            eprintln!("[cozmio-eval] agent_query_api stopped: {}", e);
        }
    });

    wait_for_api_endpoint(&data_dir).await?;

    match cli.command {
        Command::Ask { question, out } => {
            let result = run_one(&data_dir, &config, "single", &question).await;
            let json = serde_json::to_string_pretty(&result)?;
            println!("{}", json);
            if let Some(path) = out {
                std::fs::write(&path, &json)?;
                eprintln!("[cozmio-eval] Wrote result to {}", path.display());
            }
            if result.error.is_some() {
                std::process::exit(1);
            }
        }
        Command::Batch { cases, out } => {
            let cases_list = parse_cases_file(&cases)?;
            let started = std::time::Instant::now();
            let mut results = Vec::new();
            for (case_id, question) in cases_list {
                eprintln!("[cozmio-eval] Running case '{}'...", case_id);
                let r = run_one(&data_dir, &config, &case_id, &question).await;
                let status = if r.error.is_some() { "FAIL" } else { "OK" };
                eprintln!(
                    "[cozmio-eval] Case '{}' {} ({} ms, history_len={})",
                    case_id, status, r.elapsed_ms, r.history_len
                );
                results.push(r);
            }
            let total = results.len();
            let failed = results.iter().filter(|r| r.error.is_some()).count();
            let report = BatchReport {
                total,
                succeeded: total - failed,
                failed,
                total_elapsed_ms: started.elapsed().as_millis(),
                cases: results,
            };
            let json = serde_json::to_string_pretty(&report)?;
            println!("{}", json);
            if let Some(path) = out {
                std::fs::write(&path, &json)?;
                eprintln!("[cozmio-eval] Wrote batch report to {}", path.display());
            }
            if report.failed > 0 {
                std::process::exit(1);
            }
        }
        Command::Bench { suite, out } => {
            let exit_code =
                bench::run_bench(&data_dir, &config, suite.as_deref(), out.as_deref()).await?;
            std::process::exit(exit_code);
        }
        Command::Compare { run_a, run_b } => {
            let exit_code = bench::compare_runs(&run_a, &run_b)?;
            std::process::exit(exit_code);
        }
        Command::CaptureProbe { secs, out } => {
            let exit_code =
                capture_probe::run_capture_probe(&data_dir, secs, out.as_deref()).await?;
            std::process::exit(exit_code);
        }
        Command::Stage1 { out } => {
            let exit_code =
                stage1_bench::run_stage1_bench(&data_dir, &config, out.as_deref()).await?;
            std::process::exit(exit_code);
        }
    }

    Ok(())
}

fn resolve_eval_config_path(
    explicit_config: Option<&Path>,
    data_dir_override: Option<&Path>,
    data_dir: &Path,
) -> Option<PathBuf> {
    explicit_config
        .map(Path::to_path_buf)
        .or_else(|| data_dir_override.map(|_| data_dir.join("cozmio.json")))
}

fn load_eval_context_config(
    config_path: Option<&Path>,
) -> EvalResult<cozmio::context::config::Config> {
    let effective = match config_path {
        Some(path) => {
            let root = cozmio::runtime::config::load_from_path(path)?;
            cozmio::runtime::config::EffectiveConfig { root }
        }
        None => cozmio::runtime::config::load_effective_config()?,
    };

    serde_json::to_value(effective.to_legacy_config())
        .and_then(serde_json::from_value::<cozmio::context::config::Config>)
        .map_err(|error| format!("failed to bridge runtime config for eval: {}", error).into())
}

async fn wait_for_api_endpoint(data_dir: &Path) -> EvalResult<()> {
    let endpoint_file = data_dir.join("cozmio").join("api_endpoint");
    let token_file = data_dir.join("cozmio").join("api_token");
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while std::time::Instant::now() < deadline {
        if endpoint_file.exists() && token_file.exists() {
            if let Ok(addr_str) = std::fs::read_to_string(&endpoint_file) {
                if let Ok(addr) = addr_str.trim().parse::<std::net::SocketAddr>() {
                    if tokio::net::TcpStream::connect(addr).await.is_ok() {
                        return Ok(());
                    }
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    Err(format!(
        "agent_query_api did not write api_endpoint within 5s; expected at {}",
        endpoint_file.display()
    )
    .into())
}

pub(crate) async fn run_one(
    data_dir: &Path,
    config: &cozmio::context::config::Config,
    case_id: &str,
    question: &str,
) -> AskResult {
    let started = std::time::Instant::now();

    let mut sess = match RecallSession::new(config, data_dir).await {
        Ok(s) => s,
        Err(e) => {
            return AskResult {
                case_id: case_id.to_string(),
                question: question.to_string(),
                session_id: String::new(),
                answer: String::new(),
                trace_path: String::new(),
                history_len: 0,
                elapsed_ms: started.elapsed().as_millis(),
                error: Some(format!("session_init_failed: {}", e)),
            };
        }
    };

    let session_id = sess.session_id.clone();
    let trace_path = recall_trace_path(data_dir, &session_id)
        .display()
        .to_string();

    let send_result = sess.send(question).await;
    let history_len = sess.history_len();
    sess.close("eval_complete");

    match send_result {
        Ok(answer) => AskResult {
            case_id: case_id.to_string(),
            question: question.to_string(),
            session_id,
            answer: content_text(&answer.chunks),
            trace_path,
            history_len,
            elapsed_ms: started.elapsed().as_millis(),
            error: None,
        },
        Err(e) => AskResult {
            case_id: case_id.to_string(),
            question: question.to_string(),
            session_id,
            answer: String::new(),
            trace_path,
            history_len,
            elapsed_ms: started.elapsed().as_millis(),
            error: Some(format!("send_failed: {}", e)),
        },
    }
}

fn recall_trace_path(data_dir: &Path, session_id: &str) -> PathBuf {
    let recall_paths = cozmio::recall::paths::RecallAgentPaths::from_data_dir(data_dir);
    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
    recall_paths.session_trace_path(&today, session_id)
}

fn parse_cases_file(path: &Path) -> EvalResult<Vec<(String, String)>> {
    let content = std::fs::read_to_string(path)?;
    let v: serde_json::Value = serde_json::from_str(&content).map_err(|e| -> EvalError {
        format!("could not parse cases file as JSON ({})", e).into()
    })?;
    cases_from_json_value(&v)
}

fn cases_from_json_value(v: &serde_json::Value) -> EvalResult<Vec<(String, String)>> {
    let arr = v
        .as_array()
        .ok_or_else(|| -> EvalError { "cases file must be a JSON array at top level".into() })?;
    let mut out = Vec::new();
    for (idx, item) in arr.iter().enumerate() {
        if let Some(s) = item.as_str() {
            out.push((format!("case_{:03}", idx + 1), s.to_string()));
            continue;
        }
        if let Some(obj) = item.as_object() {
            let case_id = obj
                .get("case_id")
                .and_then(serde_json::Value::as_str)
                .map(String::from)
                .unwrap_or_else(|| format!("case_{:03}", idx + 1));
            let question = obj
                .get("question")
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| -> EvalError {
                    format!("case at index {} missing required 'question' field", idx).into()
                })?
                .to_string();
            out.push((case_id, question));
            continue;
        }
        return Err(format!(
            "case at index {} is neither a string nor an object with 'question'",
            idx
        )
        .into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_eval_config_path_prefers_explicit_config() {
        let data_dir = Path::new("D:/tmp/data");
        let explicit = Path::new("D:/tmp/eval-config.json");

        let resolved = resolve_eval_config_path(Some(explicit), Some(data_dir), data_dir).unwrap();

        assert_eq!(resolved, explicit);
    }

    #[test]
    fn resolve_eval_config_path_uses_data_dir_config_for_data_dir_override() {
        let data_dir = Path::new("D:/tmp/data");

        let resolved = resolve_eval_config_path(None, Some(data_dir), data_dir).unwrap();

        assert_eq!(resolved, data_dir.join("cozmio.json"));
    }

    #[test]
    fn resolve_eval_config_path_uses_global_config_without_overrides() {
        let data_dir = Path::new("D:/tmp/data");

        assert!(resolve_eval_config_path(None, None, data_dir).is_none());
    }

    #[test]
    fn load_eval_context_config_uses_explicit_model_route() {
        let temp = tempfile::tempdir().unwrap();
        let config_path = temp.path().join("cozmio-eval.json");
        std::fs::write(
            &config_path,
            r#"{
                "schema_version": 1,
                "models": {
                    "providers": {
                        "local_ollama": {
                            "provider_type": "ollama",
                            "endpoint": "http://127.0.0.1:11434",
                            "api_key_env": null
                        }
                    },
                    "routes": {
                        "eval_local": {
                            "provider": "local_ollama",
                            "model": "qwen3-vl:4b",
                            "timeout_secs": 600
                        }
                    },
                    "default_route": "eval_local"
                },
                "agents": {
                    "routes": {
                        "recall_agent": "eval_local"
                    },
                    "default_route": "eval_local"
                }
            }"#,
        )
        .unwrap();

        let config = load_eval_context_config(Some(&config_path)).unwrap();
        let router = cozmio::context::model_router::AgentModelRouter::new(&config).unwrap();
        let route = router.resolve("recall_agent").unwrap();

        assert_eq!(route.provider_type, "ollama");
        assert_eq!(route.endpoint, "http://127.0.0.1:11434");
        assert_eq!(route.model, "qwen3-vl:4b");
        assert_eq!(route.route_name, "eval_local");
    }
}
