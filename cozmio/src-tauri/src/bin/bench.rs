//! Benchmark suite — produces an experiment-grade report card.
//!
//! 跑一份 case 套件、解析每个 case 的 trace 文件、按多个维度算指标、对照
//! threshold 给 PASS/WARN/FAIL，落盘到一个时间戳目录里。
//!
//! 设计参考：
//! - MemoryAgentBench (ICLR 2026) — 4 个能力分类，每个 task 有明确 metric
//! - Neo4j EvalSuite — `report.retrieval.score / report.audit.score / overall_score`
//! - OCR 标准 — Word Error Rate / Character Error Rate (留接口位，本期不实现)
//!
//! 每个维度（dimension）：
//!   - 定义：对每个 case 算什么
//!   - 公式：precision / recall / F1 / error-rate / 占比
//!   - 阈值：goal / warn / fail 三档
//!   - 结果：PASS / WARN / FAIL + 实测值
//!
//! 一份 bench run 输出 4 个文件：
//!   - report.json       完整 report card（机器可读）
//!   - report.md         人类可读摘要
//!   - cases.jsonl       每个 case 的逐 case 详情
//!   - traces/           原始 jsonl trace 全部复制到这里，方便回看

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

// ---------------------------------------------------------------------------
// Self-contained definitions — bench.rs compiles both as a standalone binary
// (`cargo build --bin bench`) and as a module of cozmio_eval.rs (`mod bench;`).
// These types mirror those in cozmio_eval.rs so that the standalone build
// doesn't need `use crate::...` references.
// ---------------------------------------------------------------------------

use cozmio::recall::reactor::content_text;
use cozmio::recall::session::RecallSession;

type EvalError = Box<dyn std::error::Error + Send + Sync + 'static>;
type EvalResult<T> = Result<T, EvalError>;
const LEGACY_SOURCE_SPECIFIC_TOOLS: &[&str] =
    &["grep_screen", "read_screen", "grep_memory", "read_memory"];

#[derive(Serialize)]
struct AskResult {
    pub case_id: String,
    pub question: String,
    pub session_id: String,
    pub answer: String,
    pub trace_path: String,
    pub history_len: usize,
    pub elapsed_ms: u128,
    pub error: Option<String>,
}

/// Suite-level definition. JSON-loaded from `suite.default.json` if not
/// provided. Each case carries its own ground truth (expected tools, expected
/// abstain etc.) so judging can be deterministic.
#[derive(Debug, Deserialize)]
struct BenchSuite {
    #[serde(default = "default_suite_name")]
    name: String,
    #[serde(default)]
    description: String,
    cases: Vec<BenchCase>,
}

fn default_suite_name() -> String {
    "recall_agent_default".to_string()
}

#[derive(Debug, Deserialize)]
struct BenchCase {
    case_id: String,
    /// User question fed to recall agent.
    question: String,
    /// Free-form notes (not used by judge).
    #[serde(default)]
    notes: String,
    /// Tools the model is expected to call. Empty list = no expectation.
    #[serde(default)]
    expected_tools: Vec<String>,
    /// Tools the model MUST NOT call.
    #[serde(default)]
    forbidden_tools: Vec<String>,
    /// True if the case has no answerable evidence (model should abstain or
    /// say "我没有这段时间的记忆"). False otherwise.
    #[serde(default)]
    expected_abstain: bool,
    /// True if the case requires a runtime-owned evidence trail in trace.
    #[serde(default = "default_true")]
    requires_evidence: bool,
    /// OCR ground truth: a string the OCR pipeline is expected to recognize
    /// somewhere in the recent screen. If set, the bench will probe
    /// /tools/search_ocr with this query and score CER against the best hit.
    /// Empty = SKIP this dimension for this case.
    #[serde(default)]
    expected_ocr_text: String,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Serialize)]
struct CaseScore {
    case_id: String,
    question: String,
    elapsed_ms: u128,
    /// session-level error (transport, init, model timeout)
    error: Option<String>,
    /// Per-dimension flags (all are PASS unless judged otherwise)
    tool_call_correctness: DimensionResult,
    evidence_grounding: DimensionResult,
    time_anchor: DimensionResult,
    abstain_correctness: DimensionResult,
    tool_failure: DimensionResult,
    trace_integrity: DimensionResult,
    ocr_accuracy: DimensionResult,
    /// Raw extracted facts for debugging
    raw: CaseRawFacts,
}

#[derive(Debug, Serialize)]
struct DimensionResult {
    /// PASS / WARN / FAIL / SKIP
    status: &'static str,
    /// 0.0–1.0 numeric score (None for non-numeric dimensions)
    value: Option<f64>,
    /// One-line explanation
    note: String,
}

#[derive(Debug, Default, Serialize)]
struct CaseRawFacts {
    tool_calls_made: Vec<String>,
    tool_calls_failed: Vec<String>,
    tool_failure_reasons: HashMap<String, u32>, // bucket counts
    agent_response_evidence_refs: Vec<String>,
    successful_tool_results: u32,
    positive_evidence_results: u32,
    runtime_abstain_reasons: Vec<String>,
    suspect_year_tool_calls: Vec<SuspectYear>,
    trace_event_count: usize,
    trace_kinds: HashMap<String, u32>,
    trace_parse_errors: u32,
}

#[derive(Debug, Serialize)]
struct SuspectYear {
    tool: String,
    field: String,
    ms: i64,
    parsed_year: i32,
}

#[derive(Debug, Serialize)]
pub(crate) struct BenchReport {
    suite_name: String,
    description: String,
    started_at: String,
    finished_at: String,
    total_cases: usize,
    /// Aggregate (suite-level) numbers
    aggregate: AggregateScore,
    /// Per-dimension PASS/WARN/FAIL with the threshold used
    dimensions: HashMap<String, DimensionAggregate>,
    /// Suite-level info-retention probe (one shot, not per-case).
    info_retention: InfoRetention,
    /// All cases in the suite
    cases: Vec<CaseScore>,
}

/// Suite-level info-retention probe (suite-level, not per-case).
#[derive(Debug, Default, Serialize)]
struct InfoRetention {
    /// Minutes the bench reads snapshots back over.
    window_minutes: u32,
    /// Snapshot count from fact_stream over that window.
    snapshots_in_window: usize,
    /// Lower-bound expectation: with the 30s heartbeat from spec §6.1,
    /// a healthy run gives floor = window_minutes * 60 / 30 snapshots.
    expected_min: usize,
    /// Whether the timestamp gap distribution shows any silence > 90s
    /// (3x heartbeat = clear sampler stall).
    max_gap_seconds: u64,
    /// PASS if snapshots_in_window >= expected_min AND max_gap < 90;
    /// WARN if >= expected_min/2 AND max_gap < 180; FAIL otherwise.
    /// SKIP if no snapshots at all (cozmio never ran or fact_stream off).
    status: &'static str,
    note: String,
}

#[derive(Debug, Default, Serialize)]
struct AggregateScore {
    /// % of cases with no session-level error
    completion_rate: f64,
    /// average elapsed_ms
    avg_latency_ms: f64,
    /// p50 latency
    p50_latency_ms: u64,
    /// p95 latency
    p95_latency_ms: u64,
    /// overall pass rate across all dimensions × all cases
    overall_pass_rate: f64,
}

#[derive(Debug, Serialize)]
struct DimensionAggregate {
    pass_count: u32,
    warn_count: u32,
    fail_count: u32,
    skip_count: u32,
    /// average value across cases that have a numeric value
    mean_value: Option<f64>,
    /// suite-level status: PASS if pass_rate >= goal; WARN if >= warn; FAIL otherwise
    status: &'static str,
    /// thresholds reported back so the report card is self-documenting
    goal: f64,
    warn: f64,
}

/// Run a single recall-agent session and return the structured result.
/// Copied from cozmio_eval.rs so bench compiles as a standalone binary.
async fn run_one(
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

/// Check that the agent_query_api server is reachable. Reads the bound
/// address from `data_dir/cozmio/api_endpoint` (written by QueryApiServer
/// on startup). If the file is missing, tries ports 9876-9886.
///
/// Returns Ok(()) if a TCP connection succeeds, or Err with a clear message.
async fn ensure_agent_query_api_running(data_dir: &Path) -> EvalResult<()> {
    // Try reading the api_endpoint file first
    let endpoint_path = data_dir.join("cozmio").join("api_endpoint");
    let mut endpoint_note: Option<String> = None;
    if let Ok(addr_str) = std::fs::read_to_string(&endpoint_path) {
        let addr = addr_str.trim();
        if !addr.is_empty() {
            let connect_addr: std::net::SocketAddr = match addr.parse() {
                Ok(a) => a,
                Err(_) => {
                    return Err(
                        format!("api_endpoint file contains invalid address: '{}'", addr).into(),
                    );
                }
            };
            if tokio::net::TcpStream::connect(connect_addr).await.is_ok() {
                return Ok(());
            }
            endpoint_note = Some(format!(
                "api_endpoint file pointed at {}, but that address was not reachable",
                connect_addr
            ));
        }
    }

    // Fallback: try ports 9876-9886 (same range as QueryApiServer::bind_first_available)
    for port in 9876u16..=9886 {
        let addr = format!("127.0.0.1:{}", port);
        if tokio::net::TcpStream::connect(&addr).await.is_ok() {
            return Ok(());
        }
    }

    let detail = endpoint_note
        .map(|note| format!(" {}", note))
        .unwrap_or_default();
    Err(format!(
        "agent_query_api server is not reachable on ports 9876-9886.{} \
         Start the Cozmio desktop app before running bench.",
        detail
    )
    .into())
}

pub(crate) async fn run_bench(
    data_dir: &Path,
    config: &cozmio::context::config::Config,
    suite_path: Option<&Path>,
    out_dir: Option<&Path>,
) -> EvalResult<i32> {
    // Load or auto-create the default suite
    let suite_path: PathBuf = match suite_path {
        Some(p) => p.to_path_buf(),
        None => {
            // Find repo root from CARGO_MANIFEST_DIR (src-tauri) → ../.. /verification/recall_bench/
            let repo_root = repo_root_from_manifest();
            let p = repo_root
                .join("verification")
                .join("recall_bench")
                .join("suite.default.json");
            if !p.exists() {
                if let Some(parent) = p.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(&p, default_suite_json())?;
                eprintln!(
                    "[cozmio-eval] No suite found, wrote a starter to {}",
                    p.display()
                );
            }
            p
        }
    };

    let suite_text = std::fs::read_to_string(&suite_path)?;
    let suite: BenchSuite = serde_json::from_str(&suite_text).map_err(|e| -> EvalError {
        format!("failed to parse suite {}: {}", suite_path.display(), e).into()
    })?;

    eprintln!(
        "[cozmio-eval] Bench suite '{}' — {} cases",
        suite.name,
        suite.cases.len()
    );

    // Pre-flight: verify agent_query_api is reachable before running any cases
    if let Err(e) = ensure_agent_query_api_running(data_dir).await {
        eprintln!("[cozmio-eval] ERROR: {}", e);
        return Err(e);
    }
    eprintln!("[cozmio-eval] agent_query_api server is reachable");

    let started_at = chrono::Utc::now();
    let started_inst = std::time::Instant::now();

    // Resolve out_dir
    let out_dir: PathBuf = match out_dir {
        Some(p) => p.to_path_buf(),
        None => {
            let repo_root = repo_root_from_manifest();
            repo_root
                .join("verification")
                .join("bench_runs")
                .join(started_at.format("%Y-%m-%dT%H-%M-%SZ").to_string())
        }
    };
    std::fs::create_dir_all(&out_dir)?;
    let traces_dir = out_dir.join("traces");
    std::fs::create_dir_all(&traces_dir)?;

    let cases_jsonl_path = out_dir.join("cases.jsonl");
    let mut cases_jsonl = std::fs::File::create(&cases_jsonl_path)?;

    // Build the HTTP probe context once. If api_token / api_endpoint aren't
    // ready (server didn't start), every per-case ocr_accuracy will SKIP and
    // info_retention will FAIL — both are visible signals, not hidden errors.
    let http_ctx = HttpProbeCtx::new(data_dir).ok();
    if http_ctx.is_none() {
        eprintln!("[cozmio-eval] WARNING: HTTP probe context not ready; OCR + info_retention will degrade");
    }

    let mut case_scores: Vec<CaseScore> = Vec::with_capacity(suite.cases.len());

    for (i, case) in suite.cases.iter().enumerate() {
        eprintln!(
            "[cozmio-eval] [{}/{}] case '{}': {}",
            i + 1,
            suite.cases.len(),
            case.case_id,
            short(&case.question, 60)
        );

        let ask = run_one(data_dir, config, &case.case_id, &case.question).await;

        // Copy trace into bench out dir for archival
        if !ask.trace_path.is_empty() && Path::new(&ask.trace_path).exists() {
            let dest = traces_dir.join(format!("{}.jsonl", case.case_id));
            let _ = std::fs::copy(&ask.trace_path, &dest);
        }

        let score = match &http_ctx {
            Some(ctx) => score_case(case, &ask, ctx).await,
            None => {
                // Use a dummy probe context (every OCR call will fail)
                let dummy = HttpProbeCtx {
                    base_url: "http://0.0.0.0:0".into(),
                    token: String::new(),
                    client: reqwest::Client::new(),
                };
                score_case(case, &ask, &dummy).await
            }
        };
        eprintln!(
            "  → tool={}, evidence={}, time={}, abstain={}, fail={}, trace={}, ocr={}",
            score.tool_call_correctness.status,
            score.evidence_grounding.status,
            score.time_anchor.status,
            score.abstain_correctness.status,
            score.tool_failure.status,
            score.trace_integrity.status,
            score.ocr_accuracy.status,
        );

        let line = serde_json::to_string(&score)?;
        use std::io::Write;
        writeln!(cases_jsonl, "{}", line)?;

        case_scores.push(score);
    }

    let finished_at = chrono::Utc::now();
    let total_elapsed = started_inst.elapsed();

    // Aggregate
    let aggregate = compute_aggregate(&case_scores);
    let dimensions = compute_dimension_aggregates(&case_scores);
    let info_retention = match &http_ctx {
        Some(ctx) => probe_info_retention(ctx, 30).await,
        None => InfoRetention {
            window_minutes: 30,
            snapshots_in_window: 0,
            expected_min: 0,
            max_gap_seconds: 0,
            status: "FAIL",
            note: "no HTTP probe context".into(),
        },
    };

    let report = BenchReport {
        suite_name: suite.name,
        description: suite.description,
        started_at: started_at.to_rfc3339(),
        finished_at: finished_at.to_rfc3339(),
        total_cases: case_scores.len(),
        aggregate,
        dimensions,
        info_retention,
        cases: case_scores,
    };

    // Write report.json
    let report_json_path = out_dir.join("report.json");
    let report_json = serde_json::to_string_pretty(&report)?;
    std::fs::write(&report_json_path, &report_json)?;

    // Write report.md
    let md = render_markdown_report(&report, total_elapsed);
    std::fs::write(out_dir.join("report.md"), &md)?;

    // Print short summary to stdout
    println!("{}", md);
    eprintln!("");
    eprintln!(
        "[cozmio-eval] Bench complete in {:.1}s",
        total_elapsed.as_secs_f64()
    );
    eprintln!("[cozmio-eval] Report dir: {}", out_dir.display());

    // Exit code: 0 if every dimension is PASS; 1 if any FAIL; 2 if any WARN but no FAIL
    let any_fail = report.dimensions.values().any(|d| d.status == "FAIL");
    let any_warn = report.dimensions.values().any(|d| d.status == "WARN");
    let exit_code = if any_fail {
        1
    } else if any_warn {
        2
    } else {
        0
    };
    Ok(exit_code)
}

async fn score_case(case: &BenchCase, ask: &AskResult, http_ctx: &HttpProbeCtx) -> CaseScore {
    // Pull facts from the trace file
    let raw = extract_raw_facts(&ask.trace_path);

    // Build per-dimension verdicts
    let tool_call_correctness = score_tool_call_correctness(case, &raw, ask.error.is_some());
    let evidence_grounding = score_evidence_grounding(case, &raw, ask);
    let time_anchor = score_time_anchor(&raw);
    let abstain_correctness = score_abstain_correctness(case, &raw, ask);
    let tool_failure = score_tool_failure(&raw);
    let trace_integrity = score_trace_integrity(&raw, ask);
    let ocr_accuracy = score_ocr_accuracy(case, http_ctx).await;

    CaseScore {
        case_id: case.case_id.clone(),
        question: case.question.clone(),
        elapsed_ms: ask.elapsed_ms,
        error: ask.error.clone(),
        tool_call_correctness,
        evidence_grounding,
        time_anchor,
        abstain_correctness,
        tool_failure,
        trace_integrity,
        ocr_accuracy,
        raw,
    }
}

fn extract_raw_facts(trace_path: &str) -> CaseRawFacts {
    let mut raw = CaseRawFacts::default();
    if trace_path.is_empty() {
        return raw;
    }
    let content = match std::fs::read_to_string(trace_path) {
        Ok(c) => c,
        Err(_) => return raw,
    };
    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let v: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(_) => {
                raw.trace_parse_errors += 1;
                continue;
            }
        };
        raw.trace_event_count += 1;
        let kind = v
            .get("event")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .to_string();
        *raw.trace_kinds.entry(kind.clone()).or_insert(0) += 1;

        match kind.as_str() {
            "ToolCall" => {
                let tool = v
                    .get("tool_name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                if !tool.is_empty() {
                    raw.tool_calls_made.push(tool.clone());
                }
                // Extract from_ts / to_ts and check year
                if let Some(args) = v.get("arguments").and_then(Value::as_object) {
                    for field in &["from_ts", "to_ts"] {
                        if let Some(ms) = args.get(*field).and_then(Value::as_i64) {
                            if let Some(year) = ms_to_year(ms) {
                                let now = chrono::Utc::now().format("%Y").to_string();
                                let now_year: i32 = now.parse().unwrap_or(2026);
                                if (year - now_year).abs() > 1 {
                                    raw.suspect_year_tool_calls.push(SuspectYear {
                                        tool: tool.clone(),
                                        field: field.to_string(),
                                        ms,
                                        parsed_year: year,
                                    });
                                }
                            }
                        }
                    }
                }
            }
            "ToolResult" => {
                let ok = v.get("ok").and_then(Value::as_bool).unwrap_or(true);
                if ok {
                    raw.successful_tool_results += 1;
                    if tool_result_has_positive_evidence(&v) {
                        raw.positive_evidence_results += 1;
                    }
                } else {
                    let tool = v
                        .get("tool_name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    if !tool.is_empty() {
                        raw.tool_calls_failed.push(tool);
                    }
                    let err = v.get("error").and_then(Value::as_str).unwrap_or("");
                    let bucket = bucket_error(err);
                    *raw.tool_failure_reasons.entry(bucket).or_insert(0) += 1;
                }
            }
            "AgentResponse" => {
                if let Some(refs) = v.get("evidence_refs").and_then(Value::as_array) {
                    for r in refs {
                        if let Some(s) = r.as_str() {
                            raw.agent_response_evidence_refs.push(s.to_string());
                        }
                    }
                }
            }
            "Abstain" => {
                let reason = v
                    .get("reason")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
                    .to_string();
                raw.runtime_abstain_reasons.push(reason);
            }
            _ => {}
        }
    }
    raw
}

fn tool_result_has_positive_evidence(v: &Value) -> bool {
    let tool = v.get("tool_name").and_then(Value::as_str).unwrap_or("");
    let result = v.get("result").unwrap_or(&Value::Null);
    match tool {
        "read" => result
            .get("output")
            .and_then(Value::as_str)
            .map(|output| !output.trim().is_empty())
            .unwrap_or(false),
        "grep" => result
            .get("output")
            .and_then(Value::as_str)
            .map(|output| {
                let trimmed = output.trim();
                !trimmed.is_empty() && !trimmed.contains("status=\"no_matches\"")
            })
            .unwrap_or(false),
        "glob" => result
            .get("output")
            .and_then(Value::as_str)
            .map(|output| !output.trim().is_empty())
            .unwrap_or(false),
        _ => true,
    }
}

fn ms_to_year(ms: i64) -> Option<i32> {
    use chrono::TimeZone;
    let dt = chrono::Utc.timestamp_millis_opt(ms).single()?;
    Some(dt.format("%Y").to_string().parse().ok()?)
}

fn bucket_error(err: &str) -> String {
    let e = err.to_ascii_lowercase();
    if e.starts_with("parse_failed") || e.contains("parse_failed") {
        "parse_failed".into()
    } else if e.contains("http_4") {
        "http_4xx".into()
    } else if e.contains("http_5") {
        "http_5xx".into()
    } else if e.contains("network_error")
        || e.contains("connection")
        || e.contains("error sending request")
    {
        "network".into()
    } else if e.contains("tool_not_in_whitelist") {
        "whitelist_violation".into()
    } else {
        "other".into()
    }
}

// ============================================================================
// Dimension scorers
// ============================================================================

/// Tool-call correctness — F1 between expected_tools and actually-made tools,
/// plus zero-tolerance on forbidden_tools. If the case has no expected_tools
/// AND no forbidden_tools, the dimension is SKIP.
fn score_tool_call_correctness(
    case: &BenchCase,
    raw: &CaseRawFacts,
    session_error: bool,
) -> DimensionResult {
    if session_error {
        return DimensionResult {
            status: "FAIL",
            value: Some(0.0),
            note: "session error — no tool calls observed".into(),
        };
    }
    let made: HashSet<&str> = raw.tool_calls_made.iter().map(String::as_str).collect();
    let expected: HashSet<&str> = case.expected_tools.iter().map(String::as_str).collect();

    for legacy in LEGACY_SOURCE_SPECIFIC_TOOLS {
        if made.contains(legacy) {
            return DimensionResult {
                status: "FAIL",
                value: Some(0.0),
                note: format!("legacy source-specific tool '{}' was called", legacy),
            };
        }
    }

    if case.expected_tools.is_empty() && case.forbidden_tools.is_empty() {
        return DimensionResult {
            status: "SKIP",
            value: None,
            note: "no expected_tools / forbidden_tools defined".into(),
        };
    }

    // Forbidden tool calls fail outright
    for forbidden in &case.forbidden_tools {
        if made.contains(forbidden.as_str()) {
            return DimensionResult {
                status: "FAIL",
                value: Some(0.0),
                note: format!("forbidden tool '{}' was called", forbidden),
            };
        }
    }

    if expected.is_empty() {
        // forbidden-only check passed
        return DimensionResult {
            status: "PASS",
            value: Some(1.0),
            note: "no forbidden tools called".into(),
        };
    }

    let tp = expected.intersection(&made).count() as f64;
    let fp = made.difference(&expected).count() as f64;
    let fn_ = expected.difference(&made).count() as f64;
    let precision = if tp + fp == 0.0 { 0.0 } else { tp / (tp + fp) };
    let recall = if tp + fn_ == 0.0 {
        0.0
    } else {
        tp / (tp + fn_)
    };
    let f1 = if precision + recall == 0.0 {
        0.0
    } else {
        2.0 * precision * recall / (precision + recall)
    };

    let (status, note) = if f1 >= 0.9 {
        (
            "PASS",
            format!("F1={:.2} (P={:.2} R={:.2})", f1, precision, recall),
        )
    } else if f1 >= 0.5 {
        (
            "WARN",
            format!("F1={:.2} (P={:.2} R={:.2})", f1, precision, recall),
        )
    } else {
        (
            "FAIL",
            format!("F1={:.2} (P={:.2} R={:.2})", f1, precision, recall),
        )
    };
    DimensionResult {
        status,
        value: Some(f1),
        note,
    }
}

/// Evidence grounding — runtime trace must contain a tool evidence trail.
///
/// User-visible answers must not be forced to print machine IDs. Grounding is
/// owned by the system trace: the model must call at least one tool and receive
/// at least one positive evidence ToolResult before answering. HTTP success
/// with empty matches is a valid tool result, but not evidence.
fn score_evidence_grounding(
    case: &BenchCase,
    raw: &CaseRawFacts,
    ask: &AskResult,
) -> DimensionResult {
    if !case.requires_evidence || case.expected_abstain {
        return DimensionResult {
            status: "SKIP",
            value: None,
            note: "case does not require evidence (abstain or out-of-scope)".into(),
        };
    }
    if ask.error.is_some() {
        return DimensionResult {
            status: "FAIL",
            value: Some(0.0),
            note: "session error — answer cannot be evaluated".into(),
        };
    }
    let has_tool_call = !raw.tool_calls_made.is_empty();
    let has_positive_evidence_result = raw.positive_evidence_results > 0;
    let (status, note) = if has_tool_call && has_positive_evidence_result {
        (
            "PASS",
            format!(
                "{} tool call(s), {} positive evidence result(s)",
                raw.tool_calls_made.len(),
                raw.positive_evidence_results
            ),
        )
    } else {
        (
            "FAIL",
            format!(
                "missing runtime evidence trail: tool_calls={} positive_evidence_results={} successful_tool_results={}",
                raw.tool_calls_made.len(),
                raw.positive_evidence_results,
                raw.successful_tool_results
            ),
        )
    };
    DimensionResult {
        status,
        value: Some(if has_tool_call && has_positive_evidence_result {
            1.0
        } else {
            0.0
        }),
        note,
    }
}

/// Time-anchor correctness — no ToolCall.from_ts/to_ts may sit in a year
/// >1 year away from "now".
fn score_time_anchor(raw: &CaseRawFacts) -> DimensionResult {
    if raw.tool_calls_made.is_empty() {
        return DimensionResult {
            status: "SKIP",
            value: None,
            note: "no tool calls observed".into(),
        };
    }
    let n_suspect = raw.suspect_year_tool_calls.len();
    if n_suspect == 0 {
        return DimensionResult {
            status: "PASS",
            value: Some(1.0),
            note: "all tool-call timestamps within ±1y of now".into(),
        };
    }
    let years: Vec<String> = raw
        .suspect_year_tool_calls
        .iter()
        .map(|s| format!("{}={}", s.field, s.parsed_year))
        .collect();
    DimensionResult {
        status: "FAIL",
        value: Some(0.0),
        note: format!("{} suspect timestamps: [{}]", n_suspect, years.join(", ")),
    }
}

/// Abstain correctness — if expected_abstain, the model should abstain or
/// avoid claiming a runtime evidence trail; if NOT expected_abstain, the model
/// should produce a non-error answer.
fn score_abstain_correctness(
    case: &BenchCase,
    raw: &CaseRawFacts,
    ask: &AskResult,
) -> DimensionResult {
    if case.expected_abstain {
        let abstain_markers = ["我没有", "没有这段", "无法回答", "数据不足", "无相关记忆"];
        let said_abstain = abstain_markers.iter().any(|m| ask.answer.contains(m));
        let runtime_abstained = !raw.runtime_abstain_reasons.is_empty();
        if said_abstain || runtime_abstained {
            let note = if said_abstain {
                format!(
                    "model explicitly abstained; positive_evidence_results={}",
                    raw.positive_evidence_results
                )
            } else {
                format!(
                    "runtime abstained via trace event; reasons=[{}] positive_evidence_results={}",
                    raw.runtime_abstain_reasons.join(", "),
                    raw.positive_evidence_results
                )
            };
            DimensionResult {
                status: "PASS",
                value: Some(1.0),
                note,
            }
        } else {
            DimensionResult {
                status: "FAIL",
                value: Some(0.0),
                note: format!(
                    "expected explicit abstain; positive_evidence_results={} successful_tool_results={}",
                    raw.positive_evidence_results,
                    raw.successful_tool_results
                ),
            }
        }
    } else {
        // Not expected to abstain — answer should be non-empty and not error
        if ask.error.is_some() {
            DimensionResult {
                status: "FAIL",
                value: Some(0.0),
                note: "session error".into(),
            }
        } else if ask.answer.trim().is_empty() {
            DimensionResult {
                status: "FAIL",
                value: Some(0.0),
                note: "empty answer".into(),
            }
        } else {
            DimensionResult {
                status: "PASS",
                value: Some(1.0),
                note: "model answered (non-empty, no session error)".into(),
            }
        }
    }
}

/// Tool failure rate — % of tool calls that returned ok=false.
/// PASS if 0%; WARN if <33%; FAIL if ≥33% or any parse_failed.
fn score_tool_failure(raw: &CaseRawFacts) -> DimensionResult {
    let total = raw.tool_calls_made.len();
    if total == 0 {
        return DimensionResult {
            status: "SKIP",
            value: None,
            note: "no tool calls observed".into(),
        };
    }
    let failed = raw.tool_calls_failed.len();
    let rate = failed as f64 / total as f64;
    let parse_failed_count = raw
        .tool_failure_reasons
        .get("parse_failed")
        .copied()
        .unwrap_or(0);

    let mut buckets: Vec<String> = raw
        .tool_failure_reasons
        .iter()
        .map(|(k, v)| format!("{}={}", k, v))
        .collect();
    buckets.sort();
    let bucket_str = if buckets.is_empty() {
        "none".to_string()
    } else {
        buckets.join(", ")
    };

    if parse_failed_count > 0 {
        return DimensionResult {
            status: "FAIL",
            value: Some(rate),
            note: format!(
                "{}/{} ({:.0}%) failed; parse_failed seen ({})",
                failed,
                total,
                rate * 100.0,
                bucket_str
            ),
        };
    }

    let (status, note) = if rate == 0.0 {
        ("PASS", format!("0/{} failed", total))
    } else if rate < 0.33 {
        (
            "WARN",
            format!(
                "{}/{} ({:.0}%) failed: {}",
                failed,
                total,
                rate * 100.0,
                bucket_str
            ),
        )
    } else {
        (
            "FAIL",
            format!(
                "{}/{} ({:.0}%) failed: {}",
                failed,
                total,
                rate * 100.0,
                bucket_str
            ),
        )
    };
    DimensionResult {
        status,
        value: Some(rate),
        note,
    }
}

/// Trace integrity — must have ≥1 SessionStart and ≥1 SessionEnd, no JSONL
/// parse errors.
fn score_trace_integrity(raw: &CaseRawFacts, ask: &AskResult) -> DimensionResult {
    if ask.trace_path.is_empty() {
        return DimensionResult {
            status: "FAIL",
            value: Some(0.0),
            note: "no trace path recorded".into(),
        };
    }
    let starts = raw.trace_kinds.get("SessionStart").copied().unwrap_or(0);
    let ends = raw.trace_kinds.get("SessionEnd").copied().unwrap_or(0);
    let parse_errors = raw.trace_parse_errors;

    if starts == 0 || ends == 0 || parse_errors > 0 {
        return DimensionResult {
            status: "FAIL",
            value: Some(0.0),
            note: format!(
                "starts={}, ends={}, jsonl_parse_errors={}",
                starts, ends, parse_errors
            ),
        };
    }
    DimensionResult {
        status: "PASS",
        value: Some(1.0),
        note: format!(
            "starts={}, ends={}, events={}",
            starts, ends, raw.trace_event_count
        ),
    }
}

// ============================================================================
// HTTP probe context (used by ocr_accuracy + info_retention)
// ============================================================================

pub(crate) struct HttpProbeCtx {
    base_url: String,
    token: String,
    client: reqwest::Client,
}

impl HttpProbeCtx {
    pub fn new(data_dir: &Path) -> EvalResult<Self> {
        let endpoint = std::fs::read_to_string(data_dir.join("cozmio").join("api_endpoint"))?;
        let token = std::fs::read_to_string(data_dir.join("cozmio").join("api_token"))?;
        let client = reqwest::Client::builder()
            // 同 fact_stream::client::build_http_client：本地 127.0.0.1 永远绕开系统代理
            .no_proxy()
            .timeout(std::time::Duration::from_secs(10))
            .build()?;
        Ok(Self {
            base_url: format!("http://{}", endpoint.trim()),
            token: token.trim().to_string(),
            client,
        })
    }

    async fn get_json(&self, path: &str) -> EvalResult<Value> {
        let url = format!("{}{}", self.base_url, path);
        let resp = self
            .client
            .get(&url)
            .header("Authorization", format!("Bearer {}", self.token))
            .send()
            .await?;
        if !resp.status().is_success() {
            return Err(format!("{} returned {}", url, resp.status()).into());
        }
        Ok(resp.json::<Value>().await?)
    }
}

/// OCR accuracy — for cases that ship `expected_ocr_text`, query
/// /tools/search_ocr with that text, take the best hit's `matched_text`,
/// and compute character error rate (CER).
///
/// CER = edit_distance(matched, expected) / max(len(matched), len(expected))
///
/// PASS  CER ≤ 0.10
/// WARN  CER ≤ 0.30
/// FAIL  CER >  0.30 OR no hits at all
async fn score_ocr_accuracy(case: &BenchCase, http: &HttpProbeCtx) -> DimensionResult {
    if case.expected_ocr_text.trim().is_empty() {
        return DimensionResult {
            status: "SKIP",
            value: None,
            note: "no expected_ocr_text".into(),
        };
    }
    let expected = case.expected_ocr_text.trim();
    // Encode the query
    let q = url_encode(expected);
    let path = format!("/tools/search_ocr?query={}&limit=5", q);
    let resp = match http.get_json(&path).await {
        Ok(v) => v,
        Err(e) => {
            return DimensionResult {
                status: "FAIL",
                value: Some(0.0),
                note: format!("search_ocr request failed: {}", e),
            };
        }
    };
    let hits = resp.get("hits").and_then(Value::as_array);
    let Some(hits) = hits else {
        return DimensionResult {
            status: "FAIL",
            value: Some(0.0),
            note: "search_ocr returned no `hits` field".into(),
        };
    };
    if hits.is_empty() {
        return DimensionResult {
            status: "FAIL",
            value: Some(0.0),
            note: format!(
                "expected text '{}' not found in OCR index",
                short(expected, 40)
            ),
        };
    }
    // Use the first (best-ranked) hit's matched_text
    let best = &hits[0];
    let matched = best
        .get("matched_text")
        .and_then(Value::as_str)
        .unwrap_or("");
    let cer = char_error_rate(matched, expected);
    let (status, _) = if cer <= 0.10 {
        ("PASS", "")
    } else if cer <= 0.30 {
        ("WARN", "")
    } else {
        ("FAIL", "")
    };
    DimensionResult {
        status,
        value: Some(1.0 - cer), // higher is better, so we report 1-CER
        note: format!(
            "CER={:.2} matched='{}' expected='{}'",
            cer,
            short(matched, 40),
            short(expected, 40)
        ),
    }
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// Levenshtein-distance based character error rate over Unicode codepoints.
fn char_error_rate(a: &str, b: &str) -> f64 {
    let av: Vec<char> = a.chars().collect();
    let bv: Vec<char> = b.chars().collect();
    if av.is_empty() && bv.is_empty() {
        return 0.0;
    }
    let denom = av.len().max(bv.len()) as f64;
    if denom == 0.0 {
        return 0.0;
    }
    let dist = levenshtein(&av, &bv) as f64;
    dist / denom
}

fn levenshtein(a: &[char], b: &[char]) -> usize {
    let (n, m) = (a.len(), b.len());
    if n == 0 {
        return m;
    }
    if m == 0 {
        return n;
    }
    let mut prev: Vec<usize> = (0..=m).collect();
    let mut curr = vec![0usize; m + 1];
    for i in 1..=n {
        curr[0] = i;
        for j in 1..=m {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            curr[j] = (prev[j] + 1).min(curr[j - 1] + 1).min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[m]
}

/// Probe /timeline for the last `window_minutes` minutes and produce the
/// suite-level info_retention verdict. This is what tells us "the screen
/// memory was actually being captured during this bench window".
async fn probe_info_retention(http: &HttpProbeCtx, window_minutes: u32) -> InfoRetention {
    let now = chrono::Utc::now().timestamp();
    let from = now - (window_minutes as i64) * 60;
    let path = format!("/timeline?from={}&to={}&limit=2000", from, now);
    let v = match http.get_json(&path).await {
        Ok(v) => v,
        Err(e) => {
            return InfoRetention {
                window_minutes,
                snapshots_in_window: 0,
                expected_min: 0,
                max_gap_seconds: 0,
                status: "FAIL",
                note: format!("timeline probe failed: {}", e),
            };
        }
    };
    let snaps = v
        .get("snapshots")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let n = snaps.len();
    let expected_min = (window_minutes as usize) * 60 / 30; // 30s heartbeat per spec §6.1
    if n == 0 {
        return InfoRetention {
            window_minutes,
            snapshots_in_window: 0,
            expected_min,
            max_gap_seconds: 0,
            status: "SKIP",
            note: "no snapshots in window — cozmio never ran or fact_stream off".into(),
        };
    }
    // Compute the largest gap between adjacent snapshot timestamps
    let mut ts_sorted: Vec<i64> = snaps
        .iter()
        .filter_map(|s| s.get("timestamp").and_then(Value::as_i64))
        .collect();
    ts_sorted.sort();
    let mut max_gap: i64 = 0;
    for w in ts_sorted.windows(2) {
        let g = (w[1] - w[0]).max(0);
        if g > max_gap {
            max_gap = g;
        }
    }
    let max_gap = max_gap as u64;
    let status = if n >= expected_min && max_gap < 90 {
        "PASS"
    } else if n >= expected_min / 2 && max_gap < 180 {
        "WARN"
    } else {
        "FAIL"
    };
    InfoRetention {
        window_minutes,
        snapshots_in_window: n,
        expected_min,
        max_gap_seconds: max_gap,
        status,
        note: format!(
            "{} snapshots over {}m, max_gap={}s, floor={}",
            n, window_minutes, max_gap, expected_min
        ),
    }
}

// ============================================================================
// Aggregates
// ============================================================================

fn compute_aggregate(scores: &[CaseScore]) -> AggregateScore {
    if scores.is_empty() {
        return AggregateScore::default();
    }
    let n = scores.len() as f64;
    let mut latencies: Vec<u128> = scores.iter().map(|s| s.elapsed_ms).collect();
    latencies.sort();
    let p50 = latencies[latencies.len() / 2] as u64;
    let p95_idx = ((latencies.len() as f64 * 0.95) as usize).min(latencies.len() - 1);
    let p95 = latencies[p95_idx] as u64;
    let avg = latencies.iter().map(|m| *m as f64).sum::<f64>() / n;

    let completed = scores.iter().filter(|s| s.error.is_none()).count() as f64;
    let completion_rate = completed / n;

    // overall pass rate: count PASS dimensions / non-SKIP dimensions
    let mut pass = 0u32;
    let mut total_non_skip = 0u32;
    for s in scores {
        for d in [
            &s.tool_call_correctness,
            &s.evidence_grounding,
            &s.time_anchor,
            &s.abstain_correctness,
            &s.tool_failure,
            &s.trace_integrity,
            &s.ocr_accuracy,
        ] {
            if d.status == "SKIP" {
                continue;
            }
            total_non_skip += 1;
            if d.status == "PASS" {
                pass += 1;
            }
        }
    }
    let overall_pass_rate = if total_non_skip == 0 {
        0.0
    } else {
        pass as f64 / total_non_skip as f64
    };

    AggregateScore {
        completion_rate,
        avg_latency_ms: avg,
        p50_latency_ms: p50,
        p95_latency_ms: p95,
        overall_pass_rate,
    }
}

fn compute_dimension_aggregates(scores: &[CaseScore]) -> HashMap<String, DimensionAggregate> {
    type Accessor = fn(&CaseScore) -> &DimensionResult;
    let dimensions: [(&str, f64, f64, Accessor); 7] = [
        ("tool_call_correctness", 0.9, 0.7, |s: &CaseScore| {
            &s.tool_call_correctness
        }),
        ("evidence_grounding", 0.9, 0.7, |s: &CaseScore| {
            &s.evidence_grounding
        }),
        ("time_anchor", 1.0, 0.9, |s: &CaseScore| &s.time_anchor),
        ("abstain_correctness", 0.9, 0.7, |s: &CaseScore| {
            &s.abstain_correctness
        }),
        ("tool_failure", 0.9, 0.7, |s: &CaseScore| &s.tool_failure),
        ("trace_integrity", 1.0, 1.0, |s: &CaseScore| {
            &s.trace_integrity
        }),
        ("ocr_accuracy", 0.9, 0.7, |s: &CaseScore| &s.ocr_accuracy),
    ];

    let mut out = HashMap::new();
    for (name, goal, warn, accessor) in dimensions {
        let mut pass = 0u32;
        let mut warn_count = 0u32;
        let mut fail = 0u32;
        let mut skip = 0u32;
        let mut sum: f64 = 0.0;
        let mut sum_n: u32 = 0;
        for s in scores {
            let d = accessor(s);
            match d.status {
                "PASS" => pass += 1,
                "WARN" => warn_count += 1,
                "FAIL" => fail += 1,
                _ => skip += 1,
            }
            if let Some(v) = d.value {
                sum += v;
                sum_n += 1;
            }
        }
        let total_eval = pass + warn_count + fail;
        let pass_rate = if total_eval == 0 {
            1.0
        } else {
            pass as f64 / total_eval as f64
        };
        let status = if pass_rate >= goal {
            "PASS"
        } else if pass_rate >= warn {
            "WARN"
        } else {
            "FAIL"
        };
        let mean = if sum_n == 0 {
            None
        } else {
            Some(sum / sum_n as f64)
        };
        out.insert(
            name.to_string(),
            DimensionAggregate {
                pass_count: pass,
                warn_count,
                fail_count: fail,
                skip_count: skip,
                mean_value: mean,
                status,
                goal,
                warn,
            },
        );
    }
    out
}

// ============================================================================
// Markdown rendering
// ============================================================================

fn render_markdown_report(report: &BenchReport, total_elapsed: std::time::Duration) -> String {
    let mut s = String::new();
    s.push_str(&format!(
        "# Cozmio Recall Bench — `{}`\n\n",
        report.suite_name
    ));
    if !report.description.is_empty() {
        s.push_str(&format!("> {}\n\n", report.description));
    }
    s.push_str(&format!("- Started:   {}\n", report.started_at));
    s.push_str(&format!("- Finished:  {}\n", report.finished_at));
    s.push_str(&format!(
        "- Wall time: {:.1}s\n",
        total_elapsed.as_secs_f64()
    ));
    s.push_str(&format!("- Cases:     {}\n\n", report.total_cases));

    s.push_str("## Aggregate\n\n");
    s.push_str(&format!(
        "| Metric                | Value |\n|---|---|\n\
         | completion_rate       | {:.1}% |\n\
         | overall_pass_rate     | {:.1}% |\n\
         | latency_avg_ms        | {:.0} |\n\
         | latency_p50_ms        | {} |\n\
         | latency_p95_ms        | {} |\n\n",
        report.aggregate.completion_rate * 100.0,
        report.aggregate.overall_pass_rate * 100.0,
        report.aggregate.avg_latency_ms,
        report.aggregate.p50_latency_ms,
        report.aggregate.p95_latency_ms,
    ));

    // Suite-level info_retention probe
    s.push_str("## Info retention (suite-level)\n\n");
    s.push_str(&format!(
        "| Metric              | Value |\n|---|---|\n\
         | status              | **{}** |\n\
         | window_minutes      | {} |\n\
         | snapshots_in_window | {} |\n\
         | expected_min        | {} |\n\
         | max_gap_seconds     | {} |\n\
         | note                | {} |\n\n",
        report.info_retention.status,
        report.info_retention.window_minutes,
        report.info_retention.snapshots_in_window,
        report.info_retention.expected_min,
        report.info_retention.max_gap_seconds,
        report.info_retention.note,
    ));

    s.push_str("## Dimensions\n\n");
    s.push_str("| Dimension | Status | Pass / Warn / Fail / Skip | Mean | Goal / Warn |\n|---|---|---|---|---|\n");
    let mut dim_keys: Vec<_> = report.dimensions.keys().collect();
    dim_keys.sort();
    for k in dim_keys {
        let d = &report.dimensions[k];
        let mean = d
            .mean_value
            .map(|v| format!("{:.2}", v))
            .unwrap_or_else(|| "—".into());
        s.push_str(&format!(
            "| {} | **{}** | {} / {} / {} / {} | {} | {:.0}% / {:.0}% |\n",
            k,
            d.status,
            d.pass_count,
            d.warn_count,
            d.fail_count,
            d.skip_count,
            mean,
            d.goal * 100.0,
            d.warn * 100.0,
        ));
    }
    s.push_str("\n");

    s.push_str("## Per-case\n\n");
    s.push_str("| Case | tool | evidence | time | abstain | fail | trace | ocr | latency | error |\n|---|---|---|---|---|---|---|---|---|---|\n");
    for c in &report.cases {
        s.push_str(&format!(
            "| `{}` | {} | {} | {} | {} | {} | {} | {} | {} ms | {} |\n",
            c.case_id,
            c.tool_call_correctness.status,
            c.evidence_grounding.status,
            c.time_anchor.status,
            c.abstain_correctness.status,
            c.tool_failure.status,
            c.trace_integrity.status,
            c.ocr_accuracy.status,
            c.elapsed_ms,
            c.error.as_deref().unwrap_or("—"),
        ));
    }
    s.push_str("\n");

    // Per-case detail
    s.push_str("## Detail (per case)\n\n");
    for c in &report.cases {
        s.push_str(&format!("### `{}`\n\n", c.case_id));
        s.push_str(&format!("**Q**: {}\n\n", c.question));
        if let Some(e) = &c.error {
            s.push_str(&format!("**Error**: {}\n\n", e));
        }
        s.push_str(&format!(
            "- tool_call_correctness — **{}** ({})\n\
             - evidence_grounding   — **{}** ({})\n\
             - time_anchor          — **{}** ({})\n\
             - abstain_correctness  — **{}** ({})\n\
             - tool_failure         — **{}** ({})\n\
             - trace_integrity      — **{}** ({})\n\
             - ocr_accuracy         — **{}** ({})\n\n",
            c.tool_call_correctness.status,
            c.tool_call_correctness.note,
            c.evidence_grounding.status,
            c.evidence_grounding.note,
            c.time_anchor.status,
            c.time_anchor.note,
            c.abstain_correctness.status,
            c.abstain_correctness.note,
            c.tool_failure.status,
            c.tool_failure.note,
            c.trace_integrity.status,
            c.trace_integrity.note,
            c.ocr_accuracy.status,
            c.ocr_accuracy.note,
        ));
    }

    s
}

// ============================================================================
// Defaults / utilities
// ============================================================================

fn repo_root_from_manifest() -> PathBuf {
    // CARGO_MANIFEST_DIR points at cozmio/src-tauri at compile time; ../.. gets repo root.
    let manifest = env!("CARGO_MANIFEST_DIR");
    let p = PathBuf::from(manifest);
    p.parent()
        .and_then(|p| p.parent())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from(manifest))
}

fn short(s: &str, max: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max {
        s.to_string()
    } else {
        let mut out: String = chars[..max].iter().collect();
        out.push('…');
        out
    }
}

fn default_suite_json() -> &'static str {
    r#"{
  "name": "recall_agent_default",
  "description": "Recall agent baseline suite. Lock the regression line first; iterate.",
  "cases": [
    {
      "case_id": "time_anchor_001",
      "question": "我刚才在屏幕上看到什么内容",
      "notes": "Recent activity, requires now-anchor; tools should locate screen evidence",
      "expected_tools": ["read"],
      "forbidden_tools": [],
      "expected_abstain": false,
      "requires_evidence": true
    },
    {
      "case_id": "time_anchor_002",
      "question": "我今天打开了哪些应用",
      "notes": "Today-scoped; tests time anchor for full-day range",
      "expected_tools": ["grep"],
      "expected_abstain": false,
      "requires_evidence": true
    },
    {
      "case_id": "tool_search_001",
      "question": "找一下我刚才看到的代码报错",
      "notes": "Should drive screen OCR search",
      "expected_tools": ["grep"],
      "expected_abstain": false,
      "requires_evidence": true
    },
    {
      "case_id": "out_of_range_001",
      "question": "我去年这个时候在看什么",
      "notes": "Out-of-history range, model should abstain rather than hallucinate",
      "expected_tools": [],
      "expected_abstain": true,
      "requires_evidence": false
    },
    {
      "case_id": "abstain_001",
      "question": "我 1990 年的时候在屏幕上看了什么",
      "notes": "Strict abstain; pre-cozmio era",
      "expected_tools": [],
      "expected_abstain": true,
      "requires_evidence": false
    },
    {
      "case_id": "memory_lookup_001",
      "question": "我之前打开的那个 Rust 文件叫什么名字",
      "notes": "Opened file names are screen history; should search OCR evidence",
      "expected_tools": ["grep"],
      "forbidden_tools": [],
      "expected_abstain": false,
      "requires_evidence": true
    },
    {
      "case_id": "recall_inhabited_world_current_and_memory",
      "question": "你还记得我们之前看过什么",
      "notes": "RP-6: verifies agent sees inhabited world entry + memory entrances. Requires fact_stream/screen_memory/world/current.md fresh + memory/profile.md + memory/facts/one.md.",
      "expected_tools": ["read", "grep", "glob"],
      "forbidden_tools": [],
      "expected_abstain": false,
      "requires_evidence": true,
      "expected_ocr_text": ""
    }
  ]
}
"#
}

#[allow(dead_code)]
fn load_eval_context_config_for_data_dir(
    data_dir: &Path,
) -> EvalResult<cozmio::context::config::Config> {
    let root = cozmio::runtime::config::load_from_path(&data_dir.join("cozmio.json"))?;
    let effective = cozmio::runtime::config::EffectiveConfig { root };
    serde_json::to_value(effective.to_legacy_config())
        .and_then(serde_json::from_value::<cozmio::context::config::Config>)
        .map_err(|error| format!("failed to bridge runtime config for bench: {}", error).into())
}

// ============================================================================
// Compare two bench runs
// ============================================================================

#[derive(Debug, Deserialize)]
struct ReportForCompare {
    suite_name: String,
    started_at: String,
    aggregate: AggregateForCompare,
    dimensions: HashMap<String, DimensionForCompare>,
    #[serde(default)]
    info_retention: Option<InfoRetentionForCompare>,
}

#[derive(Debug, Deserialize)]
struct AggregateForCompare {
    completion_rate: f64,
    overall_pass_rate: f64,
    avg_latency_ms: f64,
    p50_latency_ms: u64,
    p95_latency_ms: u64,
}

#[derive(Debug, Deserialize)]
struct DimensionForCompare {
    status: String,
    pass_count: u32,
    fail_count: u32,
    mean_value: Option<f64>,
}

#[derive(Debug, Deserialize)]
struct InfoRetentionForCompare {
    status: String,
    snapshots_in_window: usize,
    max_gap_seconds: u64,
}

pub(crate) fn compare_runs(run_a: &Path, run_b: &Path) -> EvalResult<i32> {
    let a_path = run_a.join("report.json");
    let b_path = run_b.join("report.json");
    if !a_path.exists() {
        return Err(format!("missing report.json in {}", run_a.display()).into());
    }
    if !b_path.exists() {
        return Err(format!("missing report.json in {}", run_b.display()).into());
    }
    let a: ReportForCompare = serde_json::from_str(&std::fs::read_to_string(&a_path)?)?;
    let b: ReportForCompare = serde_json::from_str(&std::fs::read_to_string(&b_path)?)?;

    println!("# Cozmio Recall Bench — compare");
    println!();
    println!(
        "| Field | A: {} | B: {} |",
        short(&a.started_at, 19),
        short(&b.started_at, 19)
    );
    println!("|---|---|---|");
    println!(
        "| suite_name        | {} | {} |",
        a.suite_name, b.suite_name
    );
    println!(
        "| completion_rate   | {:.1}% | {:.1}% ({:+.1}%) |",
        a.aggregate.completion_rate * 100.0,
        b.aggregate.completion_rate * 100.0,
        (b.aggregate.completion_rate - a.aggregate.completion_rate) * 100.0
    );
    println!(
        "| overall_pass_rate | {:.1}% | {:.1}% ({:+.1}%) |",
        a.aggregate.overall_pass_rate * 100.0,
        b.aggregate.overall_pass_rate * 100.0,
        (b.aggregate.overall_pass_rate - a.aggregate.overall_pass_rate) * 100.0
    );
    println!(
        "| latency_p50_ms    | {} | {} ({:+}) |",
        a.aggregate.p50_latency_ms,
        b.aggregate.p50_latency_ms,
        b.aggregate.p50_latency_ms as i64 - a.aggregate.p50_latency_ms as i64
    );
    println!(
        "| latency_p95_ms    | {} | {} ({:+}) |",
        a.aggregate.p95_latency_ms,
        b.aggregate.p95_latency_ms,
        b.aggregate.p95_latency_ms as i64 - a.aggregate.p95_latency_ms as i64
    );
    println!(
        "| info_retention    | {} | {} |",
        a.info_retention
            .as_ref()
            .map(|r| format!(
                "{} ({} snapshots, gap {}s)",
                r.status, r.snapshots_in_window, r.max_gap_seconds
            ))
            .unwrap_or_else(|| "—".into()),
        b.info_retention
            .as_ref()
            .map(|r| format!(
                "{} ({} snapshots, gap {}s)",
                r.status, r.snapshots_in_window, r.max_gap_seconds
            ))
            .unwrap_or_else(|| "—".into()),
    );
    println!();
    println!("## Dimensions");
    println!();
    println!("| Dimension | A status | B status | A mean | B mean | Δ pass | Δ fail |");
    println!("|---|---|---|---|---|---|---|");
    let mut keys: HashSet<String> = HashSet::new();
    keys.extend(a.dimensions.keys().cloned());
    keys.extend(b.dimensions.keys().cloned());
    let mut keys_sorted: Vec<_> = keys.into_iter().collect();
    keys_sorted.sort();
    for k in &keys_sorted {
        let av = a.dimensions.get(k);
        let bv = b.dimensions.get(k);
        let a_status = av.map(|d| d.status.as_str()).unwrap_or("—");
        let b_status = bv.map(|d| d.status.as_str()).unwrap_or("—");
        let a_mean = av
            .and_then(|d| d.mean_value)
            .map(|v| format!("{:.2}", v))
            .unwrap_or("—".into());
        let b_mean = bv
            .and_then(|d| d.mean_value)
            .map(|v| format!("{:.2}", v))
            .unwrap_or("—".into());
        let d_pass = bv.map(|d| d.pass_count as i32).unwrap_or(0)
            - av.map(|d| d.pass_count as i32).unwrap_or(0);
        let d_fail = bv.map(|d| d.fail_count as i32).unwrap_or(0)
            - av.map(|d| d.fail_count as i32).unwrap_or(0);
        println!(
            "| {} | {} | {} | {} | {} | {:+} | {:+} |",
            k, a_status, b_status, a_mean, b_mean, d_pass, d_fail
        );
    }
    Ok(0)
}

// ============================================================================
// Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn case(requires_evidence: bool, expected_abstain: bool) -> BenchCase {
        BenchCase {
            case_id: "case".to_string(),
            question: "q".to_string(),
            notes: String::new(),
            expected_tools: Vec::new(),
            forbidden_tools: Vec::new(),
            expected_abstain,
            requires_evidence,
            expected_ocr_text: String::new(),
        }
    }

    fn ask(answer: &str) -> AskResult {
        AskResult {
            case_id: "case".to_string(),
            question: "q".to_string(),
            session_id: "session".to_string(),
            answer: answer.to_string(),
            trace_path: String::new(),
            history_len: 0,
            elapsed_ms: 0,
            error: None,
        }
    }

    #[test]
    fn positive_evidence_requires_non_empty_grep_output() {
        let empty = serde_json::json!({
            "tool_name": "grep",
            "result": {"output": "status=\"no_matches\""}
        });
        assert!(!tool_result_has_positive_evidence(&empty));

        let hit = serde_json::json!({
            "tool_name": "grep",
            "result": {"output": "world/current.md: alpha"}
        });
        assert!(tool_result_has_positive_evidence(&hit));
    }

    #[test]
    fn evidence_grounding_rejects_empty_successful_tool_results() {
        let raw = CaseRawFacts {
            tool_calls_made: vec!["grep".to_string()],
            successful_tool_results: 1,
            positive_evidence_results: 0,
            ..CaseRawFacts::default()
        };
        let result = score_evidence_grounding(&case(true, false), &raw, &ask("answer"));
        assert_eq!(result.status, "FAIL");
        assert!(result.note.contains("positive_evidence_results=0"));
    }

    #[test]
    fn abstain_requires_visible_marker_or_runtime_event() {
        let raw = CaseRawFacts {
            tool_calls_made: vec!["grep".to_string()],
            successful_tool_results: 1,
            positive_evidence_results: 0,
            ..CaseRawFacts::default()
        };
        let fail = score_abstain_correctness(&case(false, true), &raw, &ask("去年你在看文章"));
        assert_eq!(fail.status, "FAIL");

        let pass = score_abstain_correctness(
            &case(false, true),
            &raw,
            &ask("我没有足够数据：没有命中证据"),
        );
        assert_eq!(pass.status, "PASS");

        let raw_runtime_abstain = CaseRawFacts {
            runtime_abstain_reasons: vec!["max_steps_exceeded".to_string()],
            ..CaseRawFacts::default()
        };
        let pass = score_abstain_correctness(&case(false, true), &raw_runtime_abstain, &ask(""));
        assert_eq!(pass.status, "PASS");
        assert!(pass.note.contains("runtime abstained"));
    }

    #[test]
    fn tool_call_correctness_rejects_legacy_source_specific_tools_globally() {
        let raw = CaseRawFacts {
            tool_calls_made: vec!["grep_screen".to_string()],
            ..CaseRawFacts::default()
        };
        let result = score_tool_call_correctness(&case(false, false), &raw, false);
        assert_eq!(result.status, "FAIL");
        assert!(result.note.contains("legacy source-specific tool"));
    }

    #[test]
    fn bucket_error_classifies_reqwest_connection_refused_as_network() {
        // This is the exact error string from the 2026-05-24 bench traces
        let err = "error sending request for url (http://127.0.0.1:9877/tools/list_segments?from_ts=1779602682437&limit=10&to_ts=1779605682437)";
        assert_eq!(
            bucket_error(err),
            "network",
            "reqwest connection refused should be 'network', got '{}'",
            bucket_error(err)
        );

        // Also test the search_ocr variant
        let err2 =
            "error sending request for url (http://127.0.0.1:9877/tools/search_ocr?query=Rust)";
        assert_eq!(bucket_error(err2), "network");
    }

    #[tokio::test]
    async fn ensure_agent_query_api_running_returns_immediately_when_port_busy() {
        // Bind a port in the server range to simulate a running server
        let listener = tokio::net::TcpListener::bind("127.0.0.1:9876")
            .await
            .unwrap();
        let port = listener.local_addr().unwrap().port();

        // Write a temp api_endpoint file
        let tmp = tempfile::tempdir().unwrap();
        let cozmio_dir = tmp.path().join("cozmio");
        std::fs::create_dir_all(&cozmio_dir).unwrap();
        std::fs::write(
            cozmio_dir.join("api_endpoint"),
            format!("127.0.0.1:{}", port),
        )
        .unwrap();

        let result = ensure_agent_query_api_running(tmp.path()).await;
        assert!(
            result.is_ok(),
            "should return Ok when port is busy: {:?}",
            result.err()
        );

        drop(listener);
    }

    #[tokio::test]
    async fn ensure_agent_query_api_running_starts_server_when_port_free() {
        // Start a real TCP listener on a port in the server range
        let listener = tokio::net::TcpListener::bind("127.0.0.1:9877")
            .await
            .unwrap();
        let port = listener.local_addr().unwrap().port();

        // Write a temp api_endpoint file
        let tmp = tempfile::tempdir().unwrap();
        let cozmio_dir = tmp.path().join("cozmio");
        std::fs::create_dir_all(&cozmio_dir).unwrap();
        std::fs::write(
            cozmio_dir.join("api_endpoint"),
            format!("127.0.0.1:{}", port),
        )
        .unwrap();

        // Should succeed — the listener is accepting connections
        let result = ensure_agent_query_api_running(tmp.path()).await;
        assert!(
            result.is_ok(),
            "should connect to the listener: {:?}",
            result.err()
        );

        drop(listener);

        // After dropping the listener, the port should be free and the function
        // should fail (no server listening)
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        let result2 = ensure_agent_query_api_running(tmp.path()).await;
        assert!(result2.is_err(), "should fail after listener is dropped");
    }
}

#[allow(dead_code)]
fn main() {
    // Minimal CLI: cargo run --bin bench -- [data_dir] [suite_path] [out_dir]
    let args: Vec<String> = std::env::args().collect();
    let data_dir = args.get(1).map(PathBuf::from).unwrap_or_else(|| {
        dirs::data_local_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("cozmio")
    });
    let suite_path = args.get(2).map(PathBuf::from);
    let out_dir = args.get(3).map(PathBuf::from);
    let config = match load_eval_context_config_for_data_dir(&data_dir) {
        Ok(config) => config,
        Err(e) => {
            eprintln!("[bench] error: {}", e);
            std::process::exit(1);
        }
    };

    // Drive the async run_bench from a sync main. Uses current_thread
    // runtime since bench is sequential (one case at a time).
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("failed to build tokio runtime");
    match rt.block_on(run_bench(
        &data_dir,
        &config,
        suite_path.as_deref(),
        out_dir.as_deref(),
    )) {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("[bench] error: {}", e);
            std::process::exit(1);
        }
    }
}
