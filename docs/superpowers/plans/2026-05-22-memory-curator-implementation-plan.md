# Memory Curator Agent 实施计划（Tier 2 锁定）

Date: 2026-05-22
Spec: `docs/superpowers/specs/2026-05-21-memory-curator-design.md` (Layer C, Phase 2, Sleep-Dream Pattern)
依赖完成情况: Layer A `fact_stream`（已实现）+ Layer A `screen_memory` Phase 1 RP-1~RP-7 ✓（`verification/last_result.json` status=pass，2026-05-21）+ Layer B `recall_agent`（已转化，spec 锚点确定，trace schema 冻结）

---

## 是否需要等前面跑完才能锚定？

**不需要。** 本计划锚定的是 **接口/约定** 而不是 **运行时数据**：

- 触发器读 `recall_agent/traces/<date>/<sid>.jsonl` — Layer B 的 trace schema 已在 `recall_agent/trace.rs:12-73` 冻结（10 个 event 变体），fixture 即可
- 工具校验依赖 `[frame_id:...]` / `[segment_id:...]` 两个字符串模式 — Layer A 的 ULID 形态已在 `screen_memory/types.rs:39-77` 冻结
- §11.2 集成测试和 §14.1 验收标准都明确"用 fixture 而不是真录屏"，本计划遵循

**真正的运行时依赖只有一个**：Curator 的 reactor 需要复用 `recall_agent/provider.rs` 的 `OllamaChatProvider` —— 那个文件已存在且 4 处导出（`recall_tool_specs`、`ChatMessage`、`OllamaChatProvider`、`ToolCallRequest`），可以直接使用，不需要等 Recall 跑出真实 session。

---

## Spec↔Code 真相对齐（执行前必读）

下列 spec 描述与仓库代码真实状态不符，**计划以代码真相为准**：

| spec 假设 | 代码真相 | 引用 |
|---|---|---|
| 路径 `~/.cozmio/memory/`、`~/.cozmio/memory_curator/` | 实际根 `<data_local_dir>/cozmio/memory/` 与 `<data_local_dir>/cozmio/memory_curator/`（沿用 `screen_memory/paths.rs:14`、`recall_agent/paths.rs:9` 的 `from_data_dir` 规律），且 token 文件位置为 `<data_dir>/cozmio/cozmio/api_token`（双层 cozmio，已知 drift） | `screen_memory/paths.rs:11-30`、`recall_agent/paths.rs:8-22`、`agent_query_api/auth.rs:24` |
| HTTP 端口固定 9876 | 实际 `bind_first_available(9876, 9886)`，端口写到 `<data_dir>/cozmio/api_endpoint` | `agent_query_api/server.rs:133-145` |
| Curator 复用 `model_client.rs` 的 ollama 接口 | `model_client.rs` 走 `/api/generate`，单轮无 tools，**不能用**；改为复用 `recall_agent/provider::OllamaChatProvider`（已经是 `/api/chat`+tools 适配层） | `recall_agent/provider.rs:30-80`、`model_client.rs:331-348` |
| `qwen3-vl:8b` 硬编码 | 读 `Config::load().model_name`（默认 `qwen3-vl:4b`）；新增可选 `config.curator_model_name` 覆盖；若该字段不设则与 Recall 同模型 | `config.rs:82-83`、与 Recall plan §RP-7 同款规则 |
| Trigger 用 token-based 阈值 | 实际只能用 char-based 估算（`tokens ≈ chars / 4`），因为 Ollama tokenizer 不内置；spec §3.1 已写 "char_count / 4 估算" | spec §3.1 |
| Recall trace 文件名 = session_id | 实际 `recall_agent/paths.rs:30-32` 是 `<traces_dir>/<date>/<session_id>.jsonl`，需带日期目录遍历 | `recall_agent/paths.rs:30-32` |
| 删除 `auto_remember_model_output*` 三函数 | 当前仅 `privacy.rs` 定义（无外部调用，可直接删）；但 `tests.rs:857,874,876,887` 有引用 → 同步删测试 | `memory_consolidation/privacy.rs:7-65`、`memory_consolidation/tests.rs` |
| 删除 `schedule_consolidation_after_event` | **9 个调用点**：`main_loop.rs:343` + `commands/mod.rs:288,605,672,754,912,1483` + `relay_bridge.rs` + `commands/state_commands.rs` | grep 输出，§本节末附录 |
| 删除 `schedule_idle_consolidation_if_due` / `schedule_runtime_compaction_if_due` / `execute_pending_memory_compaction*` | 调用点都在 `main_loop.rs:289-291`，定义在 `memory_consolidation/runner.rs:784`、`memory_compaction.rs:354,641` | 同 grep |
| 移除 `memory_consolidation` 所有 `#[tauri::command]` 注解 | mod.rs 共 16 个 `#[tauri::command]`（145-378 行）；`main.rs:219-224,329-331` 在 `invoke_handler!` 中注册 13 个 → 同步从 `invoke_handler!` 移除 | `memory_consolidation/mod.rs:145-378`、`main.rs:219-331` |
| ripgrep 集成 | Cargo.toml 当前**无** `grep` / `ignore` / `globset` 任何成员 → 计划用 `walkdir` + 朴素 substring/regex（regex crate 已在依赖），不引入 ripgrep 二进制依赖 | `Cargo.toml:9-40` |
| git auto-commit | Cargo.toml 当前**无** `git2`；候选方案：(a) 引入 `git2 = "0.19"` 走 libgit2；(b) `tokio::process::Command` 调系统 `git`。选 (a) 避免对系统 git 的运行时依赖；§5 RP-9 详述 | `Cargo.toml:9-40` |
| Recall agent 增加 `read_memory` / `grep_memory` 2 工具 | Recall 的 `ALLOWED_TOOLS` 白名单在 `recall_agent/tool_client.rs:10-16`（5 项），需扩展到 7 项；Recall 的 `SYSTEM_PROMPT` 需追加段落（恪守 `{{MAX_STEPS}}` 占位约定，不硬编码） | `recall_agent/tool_client.rs:10-16` |

**附录 — 旧触发器调用点详单（执行 RP-12 时一次性收口）**：

```
main_loop.rs:289   schedule_idle_consolidation_if_due()
main_loop.rs:290   schedule_runtime_compaction_if_due()
main_loop.rs:343   schedule_consolidation_after_event("confirmation_expired")
commands/mod.rs:288   schedule_consolidation_after_event("popup_confirmed")
commands/mod.rs:605   schedule_consolidation_after_event("popup_cancelled")
commands/mod.rs:672   schedule_consolidation_after_event("popup_dismissed")
commands/mod.rs:754   schedule_consolidation_after_event("popup_confirmed")
commands/mod.rs:912   schedule_consolidation_after_event("popup_cancelled")
commands/mod.rs:1483  schedule_consolidation_after_event("session_feedback_user_click")
commands/state_commands.rs   schedule_consolidation_after_event(...)
relay_bridge.rs              schedule_consolidation_after_event(...)
```

替换策略：**不替换为 Curator 触发**（Curator 用自己的 60s tick 周期触发）。直接删除这些调用 + 删除函数体。理由：spec §0 + §9.2 把这些归为"违规触发器"，"事件即语义判断"，Curator 用累积事实触发，不订阅业务事件。

---

## Current Truth

```
files inspected (truth as of HEAD 27d6555a):
  - cozmio/src-tauri/src/lib.rs:1-5                      — 当前 lib 仅暴露 5 个新模块；memory_curator 待加
  - cozmio/src-tauri/src/main.rs:22-30                   — mod 声明顺序 (agent_query_api → screen_memory → recall_agent → memory_compaction → memory_consolidation)
  - cozmio/src-tauri/src/main.rs:219-331                 — invoke_handler 注册 13 个 memory_consolidation commands
  - cozmio/src-tauri/src/main.rs:402-404                 — recall_agent 3 个 commands 已注册
  - cozmio/src-tauri/src/main.rs:494-540                 — agent_query_api 与 screen_memory writer/capture supervisor 已在 setup() 中 spawn
  - cozmio/src-tauri/src/agent_query_api/server.rs:53-67 — 当前路由：3 timeline + 5 screen_memory tools + 1 health
  - cozmio/src-tauri/src/agent_query_api/auth.rs:4-24    — token = ensure_token(data_dir) → data_dir/cozmio/cozmio/api_token
  - cozmio/src-tauri/src/recall_agent/provider.rs:1-80   — OllamaChatProvider 已就绪，含 ChatMessage / ToolCallRequest / recall_tool_specs
  - cozmio/src-tauri/src/recall_agent/reactor.rs:19      — pub const MAX_STEPS: u32 = 8 (Recall) — Curator 应独立定 30
  - cozmio/src-tauri/src/recall_agent/tool_client.rs:10-16 — ALLOWED_TOOLS 当前 5 项
  - cozmio/src-tauri/src/recall_agent/trace.rs:12-73     — 10 个 TraceEvent 变体；UserFeedback{feedback} 字段已就绪
  - cozmio/src-tauri/src/recall_agent/paths.rs:9-22      — RecallAgentPaths::from_data_dir 规律
  - cozmio/src-tauri/src/screen_memory/types.rs:8-25     — FORBIDDEN_FIELDS 当前内容；frame_id/segment_id 字段位置
  - cozmio/src-tauri/src/screen_memory/http_api/handlers.rs:69-468 — 5 tools 的真实返回 schema
  - cozmio/src-tauri/src/memory_consolidation/privacy.rs:7-65 — auto_remember_model_output* 3 函数定义
  - cozmio/src-tauri/src/memory_consolidation/mod.rs:145-378 — 16 个 #[tauri::command]
  - cozmio/src-tauri/src/memory_compaction.rs:354,641    — execute_pending_memory_compaction + schedule_runtime_compaction_if_due
  - cozmio/src-tauri/Cargo.toml:9-40                     — 现有依赖：tokio, axum, reqwest, serde_json, chrono, dirs, ulid, regex, rusqlite, base64
  - cozmio/feature_list.json                             — Curator 暂无对应 feature 条目，需新增 MEMORY-CURATOR-AGENT

existing runtime paths:
  - main.rs setup() → spawn QueryApiServer → bind 9876-9886 → write api_endpoint + ensure_token
  - main.rs setup() → spawn screen_memory writer + capture supervisor
  - main_loop tick → 旧 schedule_idle_consolidation_if_due / schedule_runtime_compaction_if_due（待删）

already NOT done:
  - memory_curator 模块：不存在（0 文件）
  - Curator system prompt 模板：不存在
  - 6 类目录的 storage layer：不存在
  - Consumption ledger：不存在
  - 触发器：不存在
  - Recall 工具扩展：read_memory / grep_memory 未在 ALLOWED_TOOLS
  - Curator HTTP 路由（5 条）+ Recall 新增 2 条路由：未在 agent_query_api router
  - Curator 鉴权差异（写权 vs 只读 token）：当前 auth 只有单一 token，需要 RP-3 决定方案
```

---

## 一个关键的鉴权决策

spec §7.4 要求 "Recall 的 token 没写权限；Curator 的 token 才有"。当前 `agent_query_api/auth.rs` 只有**单一 bearer token**。

**采用最小变更方案**：HTTP 路由的写端点（`POST /curator/write_memory`、`POST /curator/supersede_memory`）做**进程内调用者校验**而非另立 token —— Curator 的 reactor 调这两条工具时走 in-process（同进程不绕回 HTTP）；Recall reactor 调 5 read-only 工具继续走 HTTP。

理由：
- Curator 与 HTTP server 在同一 Tauri 进程内，spec 没强制要求 Curator 走 HTTP（spec §6 写 "5 个工具，全部 HTTP" 是描述方便，没强制约束）
- 避免 token 双轨化的复杂度
- 工具白名单 + 进程边界已经足够隔离 Recall 与 Curator 的写权差异
- 仍然把 Curator 5 工具的**逻辑**实现成 `curator/tools.rs` 函数，HTTP 只是其中 read-only 端点（read_memory / grep_memory）共享 —— 这两个端点 Recall 与 Curator 都需要

**HTTP 路由最终形态**（RP-10 实施）：

```
现有：
  GET  /timeline, /timeline/cursor, /timeline/visual/:id
  GET  /tools/{search_ocr, list_segments, read_segment, get_screenshot, get_neighbors}
  GET  /health

新增：
  GET  /tools/read_memory?path=...              ← Recall + Curator 共用
  GET  /tools/grep_memory?query=...&type=...    ← Recall + Curator 共用
  GET  /curator/read_trace?session_id=...&from_event_idx=...&limit=...
                                                 ← Curator 也可走 in-process；HTTP 入口仅为测试/未来 Auditor agent
  (write_memory / supersede_memory 不开 HTTP；in-process only)
```

如有未来 third agent 需要走 HTTP 写入，再做 token 分级。**本期不做。**

---

## Key Path Tracing

```
[启动]
main.rs setup()
  → 既有：spawn QueryApiServer
  → 既有：spawn screen_memory capture supervisor
  → 新增：crate::memory_curator::trigger_monitor::spawn(data_dir, config)
              → tokio::spawn async loop {
                  sleep 60s
                  if recently_ran(memory_curator::ledger): continue
                  if let Some(reason) = check_triggers(data_dir):
                      run_curator_once(reason, data_dir, config).await
                }

[触发器]
trigger_monitor::check_triggers(data_dir)
  → pending_trace_tokens(data_dir):
      walkdir(<data_dir>/recall_agent/traces/**/*.jsonl)
      consumed_cursors = read_ledger_cursors(<data_dir>/memory_curator/consumption.jsonl)
      remaining_chars = sum(file_size - consumed_offset)
      remaining_tokens = remaining_chars / 4
      if remaining_tokens > 5000: return TraceAccumulated{tokens}
  → has_unprocessed_negative_feedback(data_dir):
      streaming_scan_jsonl after cursor → find event=UserFeedback,feedback ∈ {thumbs_down, follow_up}
      return HighPriorityFeedback{count}
  → oversized_memory_file(data_dir):
      walkdir(<data_dir>/memory/**/*.md)
      for each: chars > 32000 (= 8000 tokens × 4): return MemoryFileOversized{path,tokens}
  → return None

[Curator 一次运行]
run_curator_once(reason, data_dir, config)
  → acquire CURATOR_RUN_LOCK (tokio::sync::Mutex, 静态 OnceLock)
  → run_id = Ulid::new()
  → started_at_ms = now_ms()
  → packet = build_user_trigger(reason, data_dir):
      consumed_event_count_per_session = derive from ledger
      load next N events per pending session, cap total at 30k token estimate
      summarize memory directory tree (counts only, not content)
  → messages = [SystemMessage(SYSTEM_PROMPT_WITH_MAX_STEPS_30), UserMessage(packet)]
  → reactor::run_curator_react(messages, provider, tools, max_steps=30, run_id, data_dir).await
      LOOP [step < 30]:
        provider.chat(messages, tools=curator_tool_specs(), params)   ← 复用 OllamaChatProvider
          → POST <ollama_url>/api/chat
              body: { model: config.curator_model_name | config.model_name,
                      messages, tools, stream:false,
                      options:{temperature:0.3, num_predict:4096} }
        if response.tool_calls present:
          for each call:
            validate_whitelist(name ∈ CURATOR_ALLOWED_TOOLS)
            result = dispatch_curator_tool(name, args, data_dir, run_id)
                → read_trace: stream jsonl events from cursor
                → read_memory: storage::read_md(path) with path safety
                → grep_memory: storage::grep_md(query, type_filter, limit) — walkdir + regex
                → write_memory: storage::write_md_with_evidence_check(path, content, operation)
                → supersede_memory: storage::supersede(old_path, new_path, new_content, reason)
            push AssistantMessage + ToolMessage(result)
            step += 1
        else:
          # final summary
          break
      if step >= 30: force_abstain(reason="max_steps_exceeded")
  → ended_at_ms = now_ms()
  → ledger::append(ConsumptionLedgerEntry{
        curator_run_id, started/ended_at_ms, trigger_reason,
        consumed_traces[], actions[], abstain, tokens_used, total_steps,
        model: <effective_model_name>
      })
  → git_auto_commit::commit_if_changes(<data_dir>/memory, message=format!("curator run {}: {}", run_id, summary))
  → release CURATOR_RUN_LOCK

[Recall 扩展]
recall_agent/tool_client.rs ALLOWED_TOOLS:
  ["search_ocr","list_segments","read_segment","get_screenshot","get_neighbors",
   "read_memory","grep_memory"]   ← 增 2
recall_agent/reactor.rs:
  recall_tool_specs() 由 7 个 tool spec 组成（provider.rs 增加 2 spec）
recall_agent/prompts/system.md.tmpl:
  追加段落（用 {{MAX_STEPS}} 同款占位约定）
```

---

## Implementation Shape

模块骨架（仅 mod 与签名；具体实现在 RP 中）：

```rust
// cozmio/src-tauri/src/memory_curator/mod.rs
pub mod schema;
pub mod paths;
pub mod storage;          // read_md / grep_md / write_md / supersede
pub mod evidence_ref;     // validator: regex 扫 [frame_id:...] / [segment_id:...]
pub mod ledger;           // ConsumptionLedgerEntry + append + scan
pub mod trigger_monitor;  // 60s tick + 三条件 + 去抖
pub mod reactor;          // ReAct 30 步
pub mod tools;            // 5 tools 的 in-process dispatch + HTTP read-only
pub mod git_commit;       // git2 wrapper
pub mod system_prompt;    // include_str!("prompts/system.md") + render
pub mod prompts;          // 子目录占位
pub mod http_routes;      // axum router 增量（read_memory/grep_memory/read_trace）

// schema.rs
pub const MEMORY_DIR_NAMES: &[&str] =
    &["decisions","lessons","preferences","procedures","facts","open_questions"];
pub const CURATOR_MAX_STEPS: u32 = 30;
pub const CURATOR_TEMPERATURE: f32 = 0.3;
pub const CURATOR_NUM_PREDICT: u32 = 4096;
pub const TRIGGER_TICK_SECS: u64 = 60;
pub const TRIGGER_DEBOUNCE_SECS: u64 = 300;
pub const TRIGGER_TRACE_TOKEN_THRESHOLD: u64 = 5000;
pub const TRIGGER_MEMORY_FILE_TOKEN_THRESHOLD: u64 = 8000;
pub const TOKEN_CHAR_DIVISOR: u64 = 4;

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(tag = "kind")]
pub enum TriggerReason {
    TraceAccumulated { tokens: u64 },
    HighPriorityFeedback { count: u64 },
    MemoryFileOversized { path: String, tokens: u64 },
    Manual,                  // Future Extension Slot §12.1
}

#[derive(Serialize, Deserialize)]
pub struct ConsumptionLedgerEntry {
    pub curator_run_id: String,
    pub started_at_ms: i64,
    pub ended_at_ms: i64,
    pub trigger_reason: TriggerReason,
    pub consumed_traces: Vec<ConsumedTrace>,
    pub actions: Vec<CuratorAction>,
    pub abstain: Option<AbstainReason>,
    pub tokens_used: TokensUsed,
    pub total_steps: u32,
    pub model: String,        // 显式落 model 字段（spec §12.2 未来扩展提示）
    pub cozmio_version: String,
}
// 其余字段沿 spec §8.1 JSON 一一对应

// paths.rs
pub struct CuratorPaths { pub memory_root, memory_curator_root, ledger_file, prompts_dir }
impl CuratorPaths { pub fn from_data_dir(data_dir: &Path) -> Self { ... } }

// evidence_ref.rs
pub fn count_evidence_refs(content: &str) -> usize { regex: \[(frame_id|segment_id):[A-Z0-9]+\] }
pub fn validate_content_has_evidence(content: &str) -> Result<(), EvidenceRefError>

// storage.rs
pub fn read_md(paths: &CuratorPaths, rel_path: &str) -> Result<String, StorageError>
pub fn grep_md(paths: &CuratorPaths, query: &str, type_filter: Option<&str>, limit: usize) -> Result<Vec<Hit>, StorageError>
pub fn write_md(paths: &CuratorPaths, rel_path: &str, content: &str, op: WriteOp) -> Result<(), StorageError>
pub fn supersede(paths, old, new, new_content, reason) -> Result<(), StorageError>
// 全部内部强制：rel_path 以 6 类目录之一开头；禁 .. / 绝对路径；
// write_md 写 .tmp + rename；create vs update 检查；调用 validate_content_has_evidence

// ledger.rs
pub fn append(paths: &CuratorPaths, entry: &ConsumptionLedgerEntry) -> io::Result<()>
pub fn scan_consumed_cursors(paths) -> HashMap<session_id, last_consumed_event_idx>
pub fn last_run_ts_ms(paths) -> Option<i64>
pub fn recover_broken_ledger(paths) -> io::Result<()>  // §10 损坏处理

// trigger_monitor.rs
pub fn spawn(data_dir: PathBuf, config: Arc<RwLock<Config>>) -> JoinHandle<()>
async fn tick_loop(...) { loop { sleep 60s; if let Some(r) = check() { run_curator_once(r).await } } }
fn check_triggers(...) -> Option<TriggerReason>

// reactor.rs
pub async fn run_curator_once(
    reason: TriggerReason,
    data_dir: &Path,
    config: &Config,
) -> CuratorRunResult

// tools.rs
pub const CURATOR_ALLOWED_TOOLS: &[&str] =
    &["read_trace","read_memory","grep_memory","write_memory","supersede_memory"];
pub fn curator_tool_specs() -> Vec<serde_json::Value>   // OpenAI tools schema for /api/chat
pub async fn dispatch(name, args, paths, run_id) -> ToolResult

// system_prompt.rs
pub fn render() -> String  // include_str! + replace {{MAX_STEPS}} with schema::CURATOR_MAX_STEPS
```

---

## Risk → Detection 映射表

| 风险 | 检测方式 |
|---|---|
| Curator 写 md 没含 evidence_ref（违反硬规则） | `evidence_ref::validate_content_has_evidence` 在 storage 层调用 → 失败返回 Error；CI 静态扫描脚本 `verification/scan_memory_evidence_refs.ps1` 遍历 `<data_dir>/memory/**/*.md`（在测试 fixture 内）确保 100% 覆盖率 |
| Curator 创建 6 类之外的顶层目录 | `storage::write_md` 第一行校验 `rel_path.split('/').next()` ∈ `MEMORY_DIR_NAMES`；不合法返回 400 错误，reactor 下一轮可纠正 |
| 路径越权（`..` 或绝对路径） | `storage` 所有函数入口用 `Path::components()` 检查 `Component::ParentDir / Prefix / RootDir`；fail-fast |
| Curator 并发跑两个实例 | 静态 `OnceLock<Mutex<()>>` 保证 single-instance；try_lock 失败 → skip + log，不阻塞 |
| Curator 与 Recall 同时占 ollama | 不主动协调（ollama 单模型本身串行化）；通过 `provider.chat` 的 timeout（120s）和重试避免长期阻塞 |
| Ledger 文件损坏 | 启动时 `ledger::recover_broken_ledger` 检测：尝试逐行 deserialize，遇到首个失败行 → rename ledger 为 `.broken-<ts>.jsonl` → 新建空 ledger。下次 Curator 全量重消费，**write_memory create 模式会因路径已存在失败 → Curator 用 update 模式**，幂等 |
| Trigger token 估算偏差 | char/4 是公认近似（chinese 高估 50%，英文低估 10%）；该项是触发器粗筛，5000 token 阈值容忍偏差；ledger 落 prompt_eval_count 给后续校准 |
| 旧调度器残留 | RP-12 删除 + `verification/scan_legacy_triggers.ps1` grep 验证零残留 |
| memory_consolidation Tauri commands 残留入口 | RP-12 移除 invoke_handler 中 13 处；`verification/verify_no_legacy_commands.ps1` 启动一次 `tauri invoke prepare_memory_consolidation` 应返回 "command not found" |
| git auto-commit 阻塞 reactor | `git_commit::commit_if_changes` 在 reactor 完成 + ledger append **之后**串行执行，且包裹在 `tokio::task::spawn_blocking` 中；失败仅 log warn 不抛 |
| Curator 把 trace 改了（违反 append-only） | `tools::dispatch` 只把 trace 路径 pass 给 `recall_agent::trace::TraceReader`（新增 read-only 函数），不暴露任何 write 接口；CI 静态扫描禁止 `memory_curator` 模块 import `TraceWriter` |
| 模型把 `[frame_id:xxx]` 编造出来（hallucinate 不存在的 ID） | 不在本期处理（spec §0 把语义判断权归模型）；Phase 2.5 可加 `evidence_ref::verify_exists_in_screen_memory` 作为审计 |

---

## 口子词扫描清单（计划自审用）

下面这些含糊词在本计划中**都已明确具体值**，无遗漏：

- "适当时机" → 60s tick + 5min 去抖（schema 常量）
- "合理大小" → 5000/8000 token 阈值（schema 常量）
- "如有需要" → 三条件触发明确列出；其他条件不进
- "考虑加" → 不进 git2 决策已确定（选 git2，不选系统 git）
- "未来可扩展" → §12 Future Slot 已枚举，本期一律不做
- "保留" → §9 旧模块命运矩阵已列；§15.3 删除清单已枚举
- "用户友好" → spec 明确 Curator 不打扰用户，无 UI 决策待办
- "测试覆盖" → §11 5 题 fixture + property test + CI 静态扫描三层
- "适当地处理错误" → §10 错误矩阵每行都列了具体行为
- "类似于…" → ledger jsonl append-only 与 fact_stream / trace 同款约定，行为一致

---

## RP 列表与执行顺序

```
RP-1   memory_curator::schema + paths                       （无依赖；常量与路径）
RP-2   memory_curator::evidence_ref                         （无依赖；纯函数）
RP-3   memory_curator::storage (read/grep/write/supersede)   （依赖 RP-1 RP-2）
RP-4   memory_curator::ledger                                （依赖 RP-1）
RP-5   memory_curator::tools (in-process dispatch + spec JSON) （依赖 RP-3 RP-4 + 复用 recall_agent::trace 新增 read API）
RP-6   memory_curator::system_prompt + prompts/system.md     （依赖 RP-1）
RP-7   memory_curator::reactor (复用 provider::OllamaChatProvider) （依赖 RP-5 RP-6）
RP-8   memory_curator::trigger_monitor (60s tick + 三条件 + 去抖) （依赖 RP-4 RP-7）
RP-9   memory_curator::git_commit (git2)                     （依赖 RP-1；加 Cargo dep）
RP-10  agent_query_api 路由扩展：read_memory / grep_memory / read_trace HTTP；
       recall_agent::tool_client 白名单 +2，recall_agent::provider 添加 2 tool_specs，
       recall_agent::system_prompt 追加段落                   （依赖 RP-3 + RP-5）
RP-11  main.rs setup() spawn trigger_monitor + Config 增 curator_model_name 可选字段
                                                              （依赖 RP-8）
RP-12  旧代码下线：删 9 个 schedule_consolidation_after_event 调用 + 删 schedule_idle_consolidation_if_due / schedule_runtime_compaction_if_due / execute_pending_memory_compaction* 函数体 + 删 auto_remember_model_output* 三函数及其 tests.rs 引用 + 移除 memory_consolidation 的 16 个 #[tauri::command] 注解 + 同步从 main.rs invoke_handler! 移除 13 处
                                                              （独立 PR；与本计划其他 RP 解耦但本计划一并完成）
RP-13  CI 静态扫描：
       - verification/scan_memory_evidence_refs.ps1（md 必含 evidence_ref）
       - verification/scan_legacy_triggers.ps1（旧函数符号零残留）
       - verification/scan_curator_trace_writer_isolation.ps1（memory_curator 不 import TraceWriter）
       - 沿用前 3 份 spec 的 FORBIDDEN_FIELDS 扫描脚本                （独立可并行）
RP-14  集成测试 §11.2 飞轮 5 题 fixture 实现                  （依赖 RP-1..RP-9）
RP-15  feature_list.json 新增 MEMORY-CURATOR-AGENT 条目 + verification/last_result.json 落证据 + claude-progress.txt 更新（完成标准）
```

并行机会：RP-1 / RP-2 / RP-9 / RP-13 可并发；其余按上述拓扑序。

---

## 自我审查清单（A-F 六项）

**A. Decision-completeness（决策无遗）**
- 6 类目录名、阈值、tick 周期、ReAct 步数、temperature、num_predict、token 估算公式、git crate 选型、in-process vs HTTP 工具分布、ledger 损坏恢复策略、CURATOR_RUN_LOCK 类型 — 全部赋具体值
- 唯一未决项：Curator 与 Recall **是否共用同一 ollama 模型** — 计划已给出"默认共用，可选 `config.curator_model_name` 覆盖"的双面解，执行者不需要再决

**B. Code-grounded（代码真相对账）**
- 每个 spec 偏离均列入"Spec↔Code 真相对齐"表，附 file:line
- 旧调度器 9 个调用点逐一列出
- Cargo deps 真实状态已查；新增 1 个（git2），不引入 ripgrep
- recall_agent provider/reactor/tool_client/trace 当前 API 已读过，复用方式已写明

**C. Data-flow-traced（数据流追踪）**
- Key Path Tracing 章节追踪了 启动 / 触发 / Curator 单次运行 / Recall 扩展 四条主路径

**D. Risk-detection-mapped（风险有检测）**
- 12 个风险逐一映射检测；evidence_ref / 路径越权 / 并发 / 损坏 / 旧代码残留 / Tauri command 残留 / git 阻塞 / trace 不可变 都覆盖

**E. Boundary-respected（语义边界）**
- Curator 自身就是"语义生产者"，本计划只规定**容器**（trigger 数字、tools 白名单、目录 schema、prompt 模板占位）；**完全不做** "什么算重要 / 什么算冲突 / 什么算 procedure" 类判断 — 全交模型
- evidence_ref 是字符串模式校验（事实校验），不是语义校验
- 6 类目录是 spec 钦定的容器，不是模型语义；spec §0 已认可

**F. Verification-defined（验证已定义）**
- §11.2 五题 fixture
- §13 CI 三脚本
- §15 RP-15 飞轮文件更新闭环
- 成功标准 spec §14 九条逐一可观测

---

## Flywheel 更新（执行完成时）

`feature_list.json` 新增条目模板（RP-15 执行）：

```json
{
  "id": "MEMORY-CURATOR-AGENT",
  "title": "Memory Curator Agent (Layer C, Sleep-Dream Pattern)",
  "type": "agent_system",
  "status": "pending",
  "verification_script": "cargo test -p cozmio memory_curator -- --test-threads=1 && powershell -ExecutionPolicy Bypass -File verification/scan_memory_evidence_refs.ps1 && powershell -ExecutionPolicy Bypass -File verification/scan_legacy_triggers.ps1",
  "last_verification": null,
  "notes": "Plan: docs/superpowers/plans/2026-05-22-memory-curator-implementation-plan.md | Spec: docs/superpowers/specs/2026-05-21-memory-curator-design.md | Depends on: fact_stream + screen_memory (Layer A) + recall_agent (Layer B). Trigger: 60s tick, 三条件 (trace>5000tok / thumbs_down / md>8000tok). Tools: 5 (read_trace/read_memory/grep_memory/write_memory/supersede_memory). Reactor: 30 step ReAct, qwen3-vl 8B default, temperature 0.3."
}
```

`claude-progress.txt` 交接段落（执行完成时追加）：

```
2026-05-22 Layer C (Memory Curator) implemented per docs/superpowers/plans/2026-05-22-memory-curator-implementation-plan.md
- 15 RPs 完成；新增 memory_curator/ 模块（schema/paths/storage/evidence_ref/ledger/trigger_monitor/reactor/tools/git_commit/system_prompt/http_routes）
- agent_query_api 新增 3 条 HTTP 路由（read_memory/grep_memory/read_trace）
- recall_agent ALLOWED_TOOLS 扩到 7 项，system_prompt 追加长期记忆段落
- 旧代码下线：删 9 个 schedule_consolidation_after_event 调用 + 4 类旧函数 + 13 个 memory_consolidation tauri commands 入口（函数体保留作参考实现，由后续 spec 决定物理删除）
- Cargo.toml 新增 git2 = "0.19"；不引入 ripgrep
- 验证：飞轮 5 题 fixture 4/5 pass（spec §14 判定标准）；CI 三脚本 pass
- 下一 session：执行 §11.2 集成测试 + dogfood 跑 24 小时观察 ledger / md 演化质量；若 thumbs_down 发生 → 验证 Curator 5 分钟内 supersede
```

---

## 一句话标准

> 这份计划把 Curator 的容器（触发数字、目录、工具白名单、ledger schema、ReAct 上限、占位 prompt 模板）全部锁死，把 Curator 的语义（写什么、改什么、过期什么）整段留给模型 —— 执行者不需要做任何"这算不算 procedure"类判断，只需把容器拼起来。
