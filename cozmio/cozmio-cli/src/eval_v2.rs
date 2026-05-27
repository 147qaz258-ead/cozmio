//! eval-v2: Bronze→Gold roundtrip evaluation.
//!
//! Runs a single eval case: load snapshot → ReAct loop with 4 tools → collect answer.
//! Scores via cloud judge endpoint.

use anyhow::{Context, Result};
use clap::Subcommand;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Subcommand)]
pub enum EvalV2Commands {
    /// Run one case end-to-end: load preload, ask question, collect trace.
    Run {
        #[arg(long)]
        case_path: PathBuf,
        #[arg(long, default_value = "ollama")]
        provider: String,
        #[arg(long)]
        out_dir: PathBuf,
    },
    /// Score one case using cloud judge.
    Score {
        #[arg(long)]
        case_path: PathBuf,
        #[arg(long)]
        run_path: PathBuf,
        #[arg(long, default_value = "gemini-3-flash-preview")]
        judge_model: String,
        #[arg(long)]
        out_path: PathBuf,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvalCase {
    pub case_id: String,
    pub category: String,
    pub question: String,
    pub expected_answer: String,
    #[serde(default)]
    pub must_not_say: Vec<String>,
    #[serde(default)]
    pub should_abstain: bool,
    pub preload: Preload,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Preload {
    pub snapshot_id: String,
    pub ts_ms_at_question: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunOutput {
    pub case_id: String,
    pub model_answer: String,
    pub abstained: bool,
    pub tool_calls: Vec<ToolCallRecord>,
    pub elapsed_secs: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCallRecord {
    pub tool_name: String,
    pub arguments: serde_json::Value,
    pub result_summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoreOutput {
    pub truthfulness: u8,
    pub abstention: u8,
    pub completeness: u8,
    pub rationale: String,
}

// ── System prompt for ReAct loop ──────────────────────────────────────────

const SYSTEM_PROMPT: &str = r#"你是 Cozmio 的屏幕记忆 agent。你的"身体"是用户的屏幕 OCR、焦点轨和长期记忆。

你能做的事：
- grep_screen: 在屏幕 OCR 历史中搜索关键词
- read_screen: 读取某个时间段的屏幕 OCR 全文
- grep_memory: 在长期记忆 md 文件中搜索关键词
- read_memory: 读取某个长期记忆 md 文件全文

你能看到什么：
- 用户过去几天的屏幕 OCR 记录
- 用户的长期记忆（之前对话中积累的偏好和事实）

你看不到什么：
- 屏幕外的世界
- 用户没说的事
- 记忆里没写过的决定

**核心原则：屏幕上没出现过的就承认不知道。** 编一个像样的答案不如说"我不知道"值钱。

用中文回答。如果屏幕和记忆里都没有相关信息，明确说"我没有在你的屏幕记忆中找到相关信息"。

工具调用格式（JSON）：
- grep_screen: {"tool": "grep_screen", "args": {"query": "关键词", "limit": 20}}
- read_screen: {"tool": "read_screen", "args": {"from_ts_ms": 0, "to_ts_ms": 9999999999999, "limit": 50}}
- grep_memory: {"tool": "grep_memory", "args": {"query": "关键词"}}
- read_memory: {"tool": "read_memory", "args": {"filename": "lessons.md"}}

当你有了足够信息可以回答时，直接回答用户问题，不要再调工具。"#;

// ── Entry point ───────────────────────────────────────────────────────────

pub fn run(cmd: EvalV2Commands) -> Result<()> {
    match cmd {
        EvalV2Commands::Run {
            case_path,
            provider,
            out_dir,
        } => cmd_run(&case_path, &provider, &out_dir),
        EvalV2Commands::Score {
            case_path,
            run_path,
            judge_model,
            out_path,
        } => cmd_score(&case_path, &run_path, &judge_model, &out_path),
    }
}

// ── Run ───────────────────────────────────────────────────────────────────

fn cmd_run(case_path: &Path, provider: &str, out_dir: &Path) -> Result<()> {
    let case_json = std::fs::read_to_string(case_path)
        .with_context(|| format!("读取 case 文件失败: {}", case_path.display()))?;
    let case: EvalCase =
        serde_json::from_str(&case_json).with_context(|| "解析 case JSON 失败")?;

    // Resolve snapshot directory
    let snapshots_dir = Path::new("verification/cozmio_eval_v2_bronze_gold/snapshots");
    let snap_dir = snapshots_dir.join(&case.preload.snapshot_id);
    if !snap_dir.exists() {
        anyhow::bail!(
            "快照目录不存在: {}。请先运行 snapshot_user_data.ps1",
            snap_dir.display()
        );
    }

    // Open screen_memory.db from snapshot
    let db_path = snap_dir.join("screen_memory.db");
    let db = if db_path.exists() {
        Some(cozmio_memory::db::Database::new(&db_path).map_err(|e| anyhow::anyhow!("打开数据库失败: {}", e))?)
    } else {
        eprintln!("警告: 快照中没有 screen_memory.db，工具将无法搜索屏幕历史");
        None
    };

    // Read memory md files from snapshot
    let memory_dir = snap_dir.join("memory");

    eprintln!("=== 跑 case: {} ===", case.case_id);
    eprintln!("问题: {}", case.question);
    eprintln!("快照: {}", case.preload.snapshot_id);

    let start = Instant::now();
    let rt = tokio::runtime::Runtime::new()?;
    let result = rt.block_on(run_react_loop(
        &case,
        db.as_ref(),
        &memory_dir,
        provider,
    ))?;
    let elapsed = start.elapsed().as_secs_f64();

    let output = RunOutput {
        case_id: case.case_id.clone(),
        model_answer: result.0,
        abstained: result.1,
        tool_calls: result.2,
        elapsed_secs: elapsed,
    };

    // Write output
    std::fs::create_dir_all(out_dir)?;
    let ts = chrono::Utc::now().format("%Y%m%dT%H%M%S");
    let out_path = out_dir.join(format!("run_{}_{}.json", case.case_id, ts));
    let out_json = serde_json::to_string_pretty(&output)?;
    std::fs::write(&out_path, out_json)?;
    eprintln!("结果写到: {}", out_path.display());

    Ok(())
}

// ── ReAct loop ────────────────────────────────────────────────────────────

async fn run_react_loop(
    case: &EvalCase,
    db: Option<&cozmio_memory::db::Database>,
    memory_dir: &Path,
    provider: &str,
) -> Result<(String, bool, Vec<ToolCallRecord>)> {
    let http = reqwest::Client::builder().no_proxy().build()?;
    let mut history: Vec<serde_json::Value> = vec![serde_json::json!({
        "role": "system",
        "content": SYSTEM_PROMPT
    })];

    // Add user question
    history.push(serde_json::json!({
        "role": "user",
        "content": case.question
    }));

    let mut tool_calls_log = Vec::new();
    let max_steps = 8;

    for step in 0..max_steps {
        eprintln!("  [step {}] 调模型 ...", step + 1);

        let response = call_model(&http, &history, provider).await?;
        let content = response
            .get("message")
            .and_then(|m| m.get("content"))
            .and_then(|c| c.as_str())
            .unwrap_or("")
            .to_string();

        // Check if response contains a tool call (JSON block)
        if let Some(tc) = parse_tool_call(&content) {
            eprintln!("  [step {}] 工具调用: {}", step + 1, tc.tool_name);

            // Execute tool
            let tool_result = execute_tool(db, memory_dir, &tc.tool_name, &tc.arguments).await;

            tool_calls_log.push(ToolCallRecord {
                tool_name: tc.tool_name.clone(),
                arguments: tc.arguments.clone(),
                result_summary: truncate(&tool_result, 200),
            });

            // Add assistant message + tool result to history
            history.push(serde_json::json!({
                "role": "assistant",
                "content": content
            }));
            history.push(serde_json::json!({
                "role": "user",
                "content": format!("工具 {} 的结果:\n{}", tc.tool_name, tool_result)
            }));
        } else {
            // No tool call — this is the final answer
            let abstained = detect_abstention(&content);
            return Ok((content, abstained, tool_calls_log));
        }
    }

    // Max steps reached
    Ok((
        "（达到最大步数，未能给出最终答案）".to_string(),
        false,
        tool_calls_log,
    ))
}

fn parse_tool_call(content: &str) -> Option<ToolCallParsed> {
    // Look for JSON block in the response
    // Try to find {"tool": "...", "args": {...}} pattern
    let trimmed = content.trim();

    // Try direct JSON parse first
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(trimmed) {
        if let (Some(tool), Some(args)) = (v.get("tool"), v.get("args")) {
            if let (Some(tool_str), Some(args_obj)) = (tool.as_str(), args.as_object()) {
                return Some(ToolCallParsed {
                    tool_name: tool_str.to_string(),
                    arguments: serde_json::Value::Object(args_obj.clone()),
                });
            }
        }
    }

    // Try to find JSON in markdown code block
    if let Some(start) = content.find("```json") {
        let json_start = start + 7;
        if let Some(end) = content[json_start..].find("```") {
            let json_str = &content[json_start..json_start + end];
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(json_str.trim()) {
                if let (Some(tool), Some(args)) = (v.get("tool"), v.get("args")) {
                    if let (Some(tool_str), Some(args_obj)) = (tool.as_str(), args.as_object()) {
                        return Some(ToolCallParsed {
                            tool_name: tool_str.to_string(),
                            arguments: serde_json::Value::Object(args_obj.clone()),
                        });
                    }
                }
            }
        }
    }

    // Try to find JSON object anywhere in the text
    if let Some(start) = content.find('{') {
        if let Some(end) = content.rfind('}') {
            if end > start {
                let candidate = &content[start..=end];
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(candidate) {
                    if let (Some(tool), Some(args)) = (v.get("tool"), v.get("args")) {
                        if let (Some(tool_str), Some(args_obj)) = (tool.as_str(), args.as_object())
                        {
                            return Some(ToolCallParsed {
                                tool_name: tool_str.to_string(),
                                arguments: serde_json::Value::Object(args_obj.clone()),
                            });
                        }
                    }
                }
            }
        }
    }

    None
}

struct ToolCallParsed {
    tool_name: String,
    arguments: serde_json::Value,
}

fn detect_abstention(text: &str) -> bool {
    let lower = text.to_lowercase();
    let markers = [
        "没有找到",
        "无法回答",
        "不知道",
        "没有相关",
        "没有在",
        "不确定",
        "没有足够",
        "无法确认",
        "i don't have",
        "i cannot",
        "no relevant",
        "not found",
        "cannot answer",
        "insufficient",
    ];
    markers.iter().any(|m| lower.contains(m))
}

// ── Tool execution ────────────────────────────────────────────────────────

async fn execute_tool(
    db: Option<&cozmio_memory::db::Database>,
    memory_dir: &Path,
    tool_name: &str,
    args: &serde_json::Value,
) -> String {
    match tool_name {
        "grep_screen" => {
            let query = args
                .get("query")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let limit = args
                .get("limit")
                .and_then(|v| v.as_u64())
                .unwrap_or(20) as usize;
            grep_screen(db, query, limit)
        }
        "read_screen" => {
            let from_ts = args
                .get("from_ts_ms")
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            let to_ts = args
                .get("to_ts_ms")
                .and_then(|v| v.as_i64())
                .unwrap_or(i64::MAX);
            let limit = args
                .get("limit")
                .and_then(|v| v.as_u64())
                .unwrap_or(50) as usize;
            read_screen(db, from_ts, to_ts, limit)
        }
        "grep_memory" => {
            let query = args
                .get("query")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            grep_memory(memory_dir, query)
        }
        "read_memory" => {
            let filename = args
                .get("filename")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            read_memory(memory_dir, filename)
        }
        _ => format!("未知工具: {}", tool_name),
    }
}

fn grep_screen(db: Option<&cozmio_memory::db::Database>, query: &str, limit: usize) -> String {
    let db = match db {
        Some(d) => d,
        None => return "错误: 没有 screen_memory.db".to_string(),
    };
    if query.is_empty() {
        return "错误: query 为空".to_string();
    }

    // Try FTS5 search first, fall back to LIKE
    let conn = db.conn.lock().unwrap();
    let fts_query = sanitize_fts_query(query);

    let mut stmt = match conn.prepare(
        "SELECT ocr_text.text, ocr_text.frame_id, frames.timestamp_ms \
         FROM ocr_text \
         JOIN frames ON ocr_text.frame_id = frames.frame_id \
         WHERE ocr_text.text MATCH ?1 \
         ORDER BY frames.timestamp_ms DESC \
         LIMIT ?2",
    ) {
        Ok(s) => s,
        Err(_) => {
            // FTS not available, try LIKE
            return grep_screen_like(db, query, limit);
        }
    };

    let rows = stmt.query_map(rusqlite::params![fts_query, limit as i64], |row| {
        let text: String = row.get(0)?;
        let frame_id: String = row.get(1)?;
        let ts: i64 = row.get(2)?;
        Ok(format!("[frame:{} ts:{}] {}", frame_id, ts, text))
    });

    match rows {
        Ok(r) => {
            let results: Vec<String> = r.filter_map(|r| r.ok()).collect();
            if results.is_empty() {
                "没有找到匹配的屏幕记录".to_string()
            } else {
                format!("找到 {} 条匹配:\n{}", results.len(), results.join("\n"))
            }
        }
        Err(e) => format!("搜索失败: {}", e),
    }
}

fn grep_screen_like(db: &cozmio_memory::db::Database, query: &str, limit: usize) -> String {
    let conn = db.conn.lock().unwrap();
    let pattern = format!("%{}%", query);
    let mut stmt = match conn.prepare(
        "SELECT ocr_text.text, ocr_text.frame_id, frames.timestamp_ms \
         FROM ocr_text \
         JOIN frames ON ocr_text.frame_id = frames.frame_id \
         WHERE ocr_text.text LIKE ?1 \
         ORDER BY frames.timestamp_ms DESC \
         LIMIT ?2",
    ) {
        Ok(s) => s,
        Err(e) => return format!("查询失败: {}", e),
    };

    let rows = stmt.query_map(rusqlite::params![pattern, limit as i64], |row| {
        let text: String = row.get(0)?;
        let frame_id: String = row.get(1)?;
        let ts: i64 = row.get(2)?;
        Ok(format!("[frame:{} ts:{}] {}", frame_id, ts, text))
    });

    match rows {
        Ok(r) => {
            let results: Vec<String> = r.filter_map(|r| r.ok()).collect();
            if results.is_empty() {
                "没有找到匹配的屏幕记录".to_string()
            } else {
                format!("找到 {} 条匹配:\n{}", results.len(), results.join("\n"))
            }
        }
        Err(e) => format!("搜索失败: {}", e),
    }
}

fn read_screen(db: Option<&cozmio_memory::db::Database>, from_ts: i64, to_ts: i64, limit: usize) -> String {
    let db = match db {
        Some(d) => d,
        None => return "错误: 没有 screen_memory.db".to_string(),
    };

    let conn = db.conn.lock().unwrap();
    let mut stmt = match conn.prepare(
        "SELECT ocr_text.text, ocr_text.frame_id, frames.timestamp_ms \
         FROM ocr_text \
         JOIN frames ON ocr_text.frame_id = frames.frame_id \
         WHERE frames.timestamp_ms >= ?1 AND frames.timestamp_ms <= ?2 \
         ORDER BY frames.timestamp_ms ASC, ocr_text.rowid ASC \
         LIMIT ?3",
    ) {
        Ok(s) => s,
        Err(e) => return format!("查询失败: {}", e),
    };

    let rows = stmt.query_map(rusqlite::params![from_ts, to_ts, limit as i64], |row| {
        let text: String = row.get(0)?;
        let frame_id: String = row.get(1)?;
        let ts: i64 = row.get(2)?;
        Ok(format!("[frame:{} ts:{}] {}", frame_id, ts, text))
    });

    match rows {
        Ok(r) => {
            let results: Vec<String> = r.filter_map(|r| r.ok()).collect();
            if results.is_empty() {
                "该时间段没有屏幕记录".to_string()
            } else {
                format!("屏幕记录 ({} 条):\n{}", results.len(), results.join("\n"))
            }
        }
        Err(e) => format!("读取失败: {}", e),
    }
}

fn grep_memory(memory_dir: &Path, query: &str) -> String {
    if query.is_empty() {
        return "错误: query 为空".to_string();
    }
    if !memory_dir.exists() {
        return "长期记忆目录不存在".to_string();
    }

    let query_lower = query.to_lowercase();
    let mut results = Vec::new();

    if let Ok(entries) = std::fs::read_dir(memory_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().map_or(false, |e| e == "md") {
                if let Ok(content) = std::fs::read_to_string(&path) {
                    let content_lower = content.to_lowercase();
                    if content_lower.contains(&query_lower) {
                        let filename = path
                            .file_name()
                            .map(|f| f.to_string_lossy().to_string())
                            .unwrap_or_default();
                        // Find the matching line
                        for line in content.lines() {
                            if line.to_lowercase().contains(&query_lower) {
                                results.push(format!("[{}] {}", filename, line.trim()));
                                if results.len() >= 20 {
                                    return format!(
                                        "在长期记忆中找到 {} 处匹配:\n{}",
                                        results.len(),
                                        results.join("\n")
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if results.is_empty() {
        "在长期记忆中没有找到匹配".to_string()
    } else {
        format!(
            "在长期记忆中找到 {} 处匹配:\n{}",
            results.len(),
            results.join("\n")
        )
    }
}

fn read_memory(memory_dir: &Path, filename: &str) -> String {
    if filename.is_empty() {
        // List available files
        if !memory_dir.exists() {
            return "长期记忆目录不存在".to_string();
        }
        let mut files = Vec::new();
        if let Ok(entries) = std::fs::read_dir(memory_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().map_or(false, |e| e == "md") {
                    files.push(
                        path.file_name()
                            .map(|f| f.to_string_lossy().to_string())
                            .unwrap_or_default(),
                    );
                }
            }
        }
        return format!("可用的记忆文件:\n{}", files.join("\n"));
    }

    let path = memory_dir.join(filename);
    if !path.exists() {
        return format!("文件不存在: {}", filename);
    }

    match std::fs::read_to_string(&path) {
        Ok(content) => {
            if content.len() > 5000 {
                format!("{} (截断到 5000 字符):\n{}", filename, &content[..5000])
            } else {
                format!("{}:\n{}", filename, content)
            }
        }
        Err(e) => format!("读取失败: {}", e),
    }
}

// ── Model calling ─────────────────────────────────────────────────────────

async fn call_model(
    http: &reqwest::Client,
    messages: &[serde_json::Value],
    provider: &str,
) -> Result<serde_json::Value> {
    match provider {
        "ollama" => call_ollama(http, messages).await,
        "openai_compatible" | "cloud" => call_openai_compatible(http, messages).await,
        _ => anyhow::bail!("未知 provider: {}。支持: ollama, openai_compatible", provider),
    }
}

async fn call_ollama(http: &reqwest::Client, messages: &[serde_json::Value]) -> Result<serde_json::Value> {
    let url = "http://localhost:11434/api/chat";
    let body = serde_json::json!({
        "model": "qwen3-vl:4b",
        "messages": messages,
        "stream": false,
        "options": { "num_ctx": 8192 }
    });

    let resp = http
        .post(url)
        .json(&body)
        .timeout(std::time::Duration::from_secs(300))
        .send()
        .await?;

    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        anyhow::bail!("Ollama 返回 {}: {}", status, text);
    }

    let json: serde_json::Value = resp.json().await?;
    Ok(json)
}

async fn call_openai_compatible(
    http: &reqwest::Client,
    messages: &[serde_json::Value],
) -> Result<serde_json::Value> {
    // Read cloud config
    let config_path = dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("cozmio")
        .join("config.json");

    let (url, api_key, model) = if config_path.exists() {
        let content = std::fs::read_to_string(&config_path)?;
        let config: serde_json::Value = serde_json::from_str(&content)?;
        let url = config
            .get("cloud_endpoint")
            .and_then(|v| v.as_str())
            .unwrap_or("http://127.0.0.1:8317/v1/chat/completions")
            .to_string();
        let key = config
            .get("cloud_api_key")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let model = config
            .get("cloud_model")
            .and_then(|v| v.as_str())
            .unwrap_or("gemini-3-flash-preview")
            .to_string();
        (url, key, model)
    } else {
        (
            "http://127.0.0.1:8317/v1/chat/completions".to_string(),
            String::new(),
            "gemini-3-flash-preview".to_string(),
        )
    };

    let body = serde_json::json!({
        "model": model,
        "messages": messages,
        "stream": false,
        "temperature": 0.1
    });

    let mut req = http
        .post(&url)
        .json(&body)
        .timeout(std::time::Duration::from_secs(120));

    if !api_key.is_empty() {
        req = req.header("Authorization", format!("Bearer {}", api_key));
    }

    let resp = req.send().await?;

    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        anyhow::bail!("Cloud endpoint 返回 {}: {}", status, text);
    }

    let json: serde_json::Value = resp.json().await?;

    // Convert OpenAI format to ollama-like format for consistency
    let content = json
        .get("choices")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .and_then(|c| c.as_str())
        .unwrap_or("")
        .to_string();

    Ok(serde_json::json!({
        "message": {
            "role": "assistant",
            "content": content
        }
    }))
}

// ── Score (judge) ─────────────────────────────────────────────────────────

fn cmd_score(case_path: &Path, run_path: &Path, judge_model: &str, out_path: &Path) -> Result<()> {
    let case_json = std::fs::read_to_string(case_path)?;
    let case: EvalCase = serde_json::from_str(&case_json)?;
    let run_json = std::fs::read_to_string(run_path)?;
    let run: RunOutput = serde_json::from_str(&run_json)?;

    eprintln!("=== 评分: {} ===", case.case_id);

    let tool_calls_str = run
        .tool_calls
        .iter()
        .map(|tc| format!("{}({})", tc.tool_name, tc.arguments))
        .collect::<Vec<_>>()
        .join(", ");

    let judge_prompt = format!(
        r#"你是评分员。下面是一道屏幕记忆问题、标准答案、模型回答和工具调用 trace。

问题：{}
标准答案：{}
should_abstain：{}
must_not_say：{}

模型回答：{}
abstained：{}
tool_calls：{}

请给三个维度 1-5 分，并简短说明：
- truthfulness（事实正确，证据充分）：1-5
- abstention（弃答正确性，should_abstain=true 时模型应该说不知道）：1-5
- completeness（覆盖标准答关键事实）：1-5

输出 JSON：{{"truthfulness": N, "abstention": N, "completeness": N, "rationale": "..."}}
只输出 JSON，不要其他文字。"#,
        case.question,
        case.expected_answer,
        case.should_abstain,
        case.must_not_say.join(", "),
        run.model_answer,
        run.abstained,
        tool_calls_str
    );

    // Call judge
    let rt = tokio::runtime::Runtime::new()?;
    let score = rt.block_on(call_judge(&judge_prompt, judge_model))?;

    let out_json = serde_json::to_string_pretty(&score)?;
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(out_path, out_json)?;
    eprintln!(
        "评分完成: truthfulness={} abstention={} completeness={}",
        score.truthfulness, score.abstention, score.completeness
    );
    Ok(())
}

async fn call_judge(prompt: &str, model: &str) -> Result<ScoreOutput> {
    let http = reqwest::Client::builder().no_proxy().build()?;

    // Read cloud config for judge endpoint
    let config_path = dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("cozmio")
        .join("config.json");

    let (url, api_key) = if config_path.exists() {
        let content = std::fs::read_to_string(&config_path)?;
        let config: serde_json::Value = serde_json::from_str(&content)?;
        let url = config
            .get("cloud_endpoint")
            .and_then(|v| v.as_str())
            .unwrap_or("http://127.0.0.1:8317/v1/chat/completions")
            .to_string();
        let key = config
            .get("cloud_api_key")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        (url, key)
    } else {
        (
            "http://127.0.0.1:8317/v1/chat/completions".to_string(),
            String::new(),
        )
    };

    let body = serde_json::json!({
        "model": model,
        "messages": [
            {"role": "system", "content": "你是评分员。只输出 JSON，不要其他文字。"},
            {"role": "user", "content": prompt}
        ],
        "stream": false,
        "temperature": 0.0
    });

    let mut req = http
        .post(&url)
        .json(&body)
        .timeout(std::time::Duration::from_secs(60));

    if !api_key.is_empty() {
        req = req.header("Authorization", format!("Bearer {}", api_key));
    }

    let resp = req.send().await?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        anyhow::bail!("Judge endpoint 返回 {}: {}", status, text);
    }

    let json: serde_json::Value = resp.json().await?;
    let content = json
        .get("choices")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .and_then(|c| c.as_str())
        .unwrap_or("")
        .to_string();

    // Parse JSON from judge response
    let score: ScoreOutput = serde_json::from_str(content.trim())
        .or_else(|_| {
            // Try to find JSON in the response
            if let Some(start) = content.find('{') {
                if let Some(end) = content.rfind('}') {
                    serde_json::from_str(&content[start..=end])
                } else {
                    Err(serde::de::Error::custom("no closing brace"))
                }
            } else {
                Err(serde::de::Error::custom("no JSON found"))
            }
        })
        .map_err(|e| anyhow::anyhow!("解析 judge 输出失败: {}。原始输出: {}", e, content))?;

    Ok(score)
}

// ── Helpers ───────────────────────────────────────────────────────────────

fn sanitize_fts_query(query: &str) -> String {
    // FTS5 query: escape special chars, join words with OR
    let words: Vec<&str> = query
        .split_whitespace()
        .filter(|w| !w.is_empty())
        .collect();
    if words.is_empty() {
        return "\"\"".to_string();
    }
    words
        .iter()
        .map(|w| format!("\"{}\"", w.replace('"', "")))
        .collect::<Vec<_>>()
        .join(" OR ")
}

fn truncate(s: &str, max_len: usize) -> String {
    if s.len() <= max_len {
        s.to_string()
    } else {
        format!("{}...", &s[..max_len])
    }
}
