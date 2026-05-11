# Vector Cognition Loop Design

**Date**: 2026-05-11  
**Status**: Design complete, implementation pending  
**Parent plan**: `docs/superpowers/plans/2026-05-11-closed-loop-repair-master-plan.md`  
**Core claim**: 向量模型不是“搜索增强”，而是 Cozmio 的认知竞争层。现在项目只有零散 embedding 能力，没有形成闭环。

---

## 0. Current Truth

### What exists

- `cozmio/batch_embed_qwen3.py`
  - 手动脚本。
  - 硬编码 `C:/Users/29913/AppData/Local/cozmio/memory/memory.db`。
  - 硬编码本地 Qwen3-Embedding-0.6B snapshot 路径。
  - 给 `memory_events` 和 `context_slices` 写 embedding。
  - 不在主循环中运行。
  - 不在后台循环中运行。
  - 不对其他 agent 提供稳定接口。

- `cozmio/cozmio_memory/src/search.rs`
  - 有 `SearchEngine`。
  - 支持 FTS + optional vector search。
  - vector search 依赖 `EmbeddingProvider` 可用。

- `cozmio/cozmio_memory/src/embed_provider.rs`
  - 有 `FastEmbed` / `Mock` / `Disabled` provider。
  - 默认维度逻辑偏向 384，而手动 Qwen3 脚本写入的是 1024。

- `cozmio/src-tauri/src/competition_commands.rs`
  - `compete_for_context` 会尝试 `ProviderType::FastEmbed`。
  - 这是局部 IPC，不是主循环认知层。

- `cozmio/src-tauri/src/memory_commands.rs`
  - `search_memory` / `build_activity_context` / `run_suggestion_replay` 使用 `MemoryCore::new(&db, None)`。
  - 也就是桌面 memory 搜索默认没有向量 provider。

- `cozmio/memory-cli/src/main.rs`
  - `cmd_search` / `cmd_replay` 使用 `ProviderType::Disabled`。
  - CLI 作为“给其他 agent 用的入口”时，默认没有语义检索。

- `cozmio/src-tauri/src/prompt_context.rs`
  - 主循环 popup context 调用 `AgentMemoryStore::recall_active_by_text()`。
  - 这条路径不使用 `SearchEngine`，也不使用 embedding provider。

### Current failure

向量模型目前既不是：

- 主循环的一环。
- 后台维护循环。
- 记忆压缩的一环。
- 意图竞争的一环。
- 多 agent 可调用的上下文基础设施。

它只是：

- 一个曾经手动跑过的 embedding backfill。
- 一个局部 competition command 的可选 provider。
- 一个 search.rs 中尚未成为主路径的能力。

---

## 1. Product Reframe

旧理解：

```text
向量模型 = 让记忆搜索更准
```

新理解：

```text
向量模型 = 把“当前现场”映射到“历史经验 / 当前目标 / 可用技能 / 执行端能力 / 用户反馈”的竞争空间
```

也就是说，向量模型不只是找记忆。它负责让这些候选互相竞争：

- 当前用户目标候选。
- 相关历史 episode。
- 有效/无效反馈。
- 已学到的 procedure/skill。
- 当前执行端能力。
- 最近失败与 recovery 经验。
- 当前 session/trace 证据。

最终不是直接输出“用户意图”，而是输出：

```text
哪些候选上下文应该进入下一轮模型调用，以及为什么被选中/淘汰。
```

语义解释仍属于模型/agent。向量层只做候选召回、相似度、去重、预算竞争、来源证明。

---

## 2. New Core Object: Cognition Candidate

向量层统一处理 `CognitionCandidate`，而不是只处理 `memory_event`。

```rust
pub struct CognitionCandidate {
    pub id: String,
    pub source_type: String,
    pub source_ref: String,
    pub body: String,
    pub embedding_text: String,
    pub embedding_model: Option<String>,
    pub embedding_dimension: Option<usize>,
    pub embedding_generated_at: Option<i64>,
    pub lifecycle: String,
    pub producer: String,
    pub created_at: i64,
    pub expires_at: Option<i64>,
    pub source_refs: Vec<String>,
}
```

Allowed `source_type`:

- `screen_observation`
- `session_episode`
- `user_declared_goal`
- `agent_inferred_goal_candidate`
- `feedback_memory`
- `procedure_memory`
- `recovery_record`
- `eval_case`
- `executor_capability`
- `project_note`

Important:

- `agent_inferred_goal_candidate` is a candidate, not truth.
- Code may rank it, expire it, and show evidence.
- Code must not treat it as the user’s actual intent without model/user confirmation.

---

## 3. Vector Loop Architecture

```mermaid
flowchart LR
  A["Experience Intake<br/>trace / hooks / sessions / feedback"] --> B["Distillation<br/>episode / memory / goal candidates"]
  B --> C["Embedding Worker<br/>stable model + schema version"]
  C --> D["Cognition Store<br/>vectors + provenance + lifecycle"]
  E["Current Scene<br/>window + screen + run guide"] --> F["Cognition Query"]
  D --> G["Candidate Competition"]
  F --> G
  G --> H["Prompt Context Admission"]
  H --> I["Model Help Candidate"]
  I --> J["Action / Feedback / Eval"]
  J --> A
```

### Loop A: Intake Loop

Consumes:

- trace ledger events
- Claude Code hook/transcript events
- relay progress/results
- user feedback
- recovery records
- eval results

Produces:

- raw experience sources with source refs
- session episode source material

### Loop B: Distillation Loop

Consumes:

- raw experience sources
- session event ranges
- user feedback

Produces:

- natural-language memory candidates
- session episode summaries
- procedure candidates
- goal candidates with TTL

This loop needs its own prompt. Do not use the same prompt as popup judgment.

### Loop C: Embedding Loop

Consumes:

- candidate rows with `embedding IS NULL`
- changed body/schema/model version

Produces:

- normalized embeddings
- embedding metadata
- failure records if provider unavailable

Rules:

- embedding provider must be configured centrally.
- dimensions must be consistent per index.
- Qwen3 1024-dim and FastEmbed 384-dim cannot silently share the same index.
- manual scripts may be retained as migration utilities, not product runtime.

### Loop D: Competition Loop

Consumes:

- current scene query packet
- user run guide
- candidate vectors
- recency/lifecycle/source filters
- token budget

Produces:

- `CognitionCompetitionTrace`
- selected context entries
- skipped reasons

It does not produce final meaning. It only says “these are the best candidates to show the model.”

### Loop E: Feedback Loop

Consumes:

- user useful/not useful/correction
- executor success/failure
- model abstain/action result

Produces:

- feedback candidate
- eval case
- procedural memory candidate
- future retrieval signal

---

## 4. Intent Competition

“意图竞争”不能由 Rust 写死为 `user_intent`。正确设计是：

```text
当前事实 + 用户声明 + 历史行为 + 当前会话 + 反馈记忆
-> 生成多个 goal candidates
-> 向量/规则做候选竞争
-> prompt 中呈现 top candidates + evidence
-> 模型判断当前更像哪一个，或承认不确定
```

Example candidates:

```markdown
Candidate A
source_type: user_declared_goal
body: 用户正在修复 Cozmio 闭环功能，优先关注向量模型是否进入主循环。
evidence_refs: chat:2026-05-11
expires_at: 2h

Candidate B
source_type: session_episode
body: 用户最近多次查看 Claude Code session 页面，关注 raw log 过多和无法形成训练反馈。
evidence_refs: session:...
expires_at: 24h

Candidate C
source_type: feedback_memory
body: 用户认为“只做弹窗”方向错误，真正需要可自我迭代的本地 agent workstation。
evidence_refs: memory:...
expires_at: none
```

Competition output:

```markdown
cognition_competition:
- selected: Candidate A, reason=explicit_user_declared_recent_goal
- selected: Candidate C, reason=stable_feedback_memory
- skipped: Candidate B, reason=lower relevance than explicit current goal
```

Prompt gets natural language:

```text
当前最强目标候选：
1. 用户正在修复 Cozmio 闭环功能，尤其关注向量模型是否进入主循环。（来源：本次聊天）
2. 用户长期认为弹窗不是产品中心，Cozmio 应该是可自我迭代的本地 Agent 工位。（来源：历史反馈）
```

This lets the model reason without code claiming intent as fact.

---

## 5. Multi-Party Closed Loop

向量层必须服务多方，而不是只服务桌面主循环。

### Party 1: Desktop Observer

Uses:

- current scene -> retrieve relevant memories/goals/skills.

Needs:

- low latency.
- small context budget.
- strong provenance.

### Party 2: Session Center

Uses:

- session events -> episode summary -> feedback/memory/eval.

Needs:

- raw logs hidden by default.
- episode embeddings.
- feedback embeddings.

### Party 3: Executor Adapter

Uses:

- executor output/errors -> recovery/skill/procedure candidates.

Needs:

- provider-specific raw refs.
- common episode body.

### Party 4: External Agents / CLI

Uses:

- `memory-cli recall` / future MCP/CLI to retrieve context.

Needs:

- same retrieval path as desktop.
- no hardcoded disabled provider.
- clear source refs and scores.

### Party 5: Evaluation Harness

Uses:

- baseline/variant scene queries -> selected candidates -> model outputs.

Needs:

- competition trace.
- reproducible query packet.
- proof that feedback changed next retrieval.

---

## 6. Required Runtime Interfaces

### 6.1 Central Embedding Provider Config

Add one canonical config:

```toml
[embedding]
enabled = true
provider = "fastembed" # fastembed | qwen3_local | ollama | disabled
model = "BAAI/bge-small-zh-v1.5"
dimension = 384
normalize = true
max_batch = 32
```

If Qwen3 is used:

```toml
provider = "qwen3_local"
model_path = "..."
dimension = 1024
```

Do not mix dimensions in one vector index.

### 6.2 `embed_pending_candidates`

Input:

- limit
- source types
- model version

Output:

- embedded count
- skipped count
- failed count
- provider status

### 6.3 `run_cognition_competition`

Input:

```rust
pub struct CognitionQuery {
    pub query_id: String,
    pub current_window_title: String,
    pub process_name: String,
    pub screen_observation_text: Option<String>,
    pub user_declared_goal: Option<String>,
    pub recent_event_refs: Vec<String>,
    pub max_candidates: usize,
    pub token_budget: usize,
}
```

Output:

```rust
pub struct CognitionCompetitionTrace {
    pub query_id: String,
    pub vector_available: bool,
    pub provider: Option<String>,
    pub candidate_pool_size: usize,
    pub selected: Vec<SelectedCognitionCandidate>,
    pub skipped_reasons: Vec<String>,
    pub created_at: i64,
}
```

### 6.4 `recall_for_agent`

For external agents / CLI:

```text
memory-cli recall --query "..." --semantic --format markdown --limit 8
```

Must return:

- body
- source refs
- source type
- score
- lifecycle
- generated_at
- why selected

---

## 7. Implementation RPs

### RP-VEC0: Freeze vector model role

Update docs and `feature_list.json` so vector is not described as “memory search only”.

Acceptance:

- This document exists.
- Master plan references this document.
- Feature list includes `VECTOR-COGNITION-LOOP`.

### RP-VEC1: Central embedding provider

Files:

- `cozmio/src-tauri/src/config.rs`
- `cozmio/cozmio_memory/src/embed_provider.rs`
- `cozmio/memory-cli/src/main.rs`
- `cozmio/src-tauri/src/memory_commands.rs`

Acceptance:

- Desktop memory search and CLI recall no longer hardcode `ProviderType::Disabled`.
- Provider status is visible in UI/IPC.
- Dimension mismatch produces explicit error, not silent zero vector search.

### RP-VEC2: CognitionCandidate store

Files:

- `cozmio/cozmio_memory/src/schema.rs`
- new `cozmio/cozmio_memory/src/cognition_candidates.rs`

Acceptance:

- Can insert candidates from session episode, feedback, goal, procedure, recovery.
- Can mark lifecycle active/rejected/superseded/expired.
- Has source refs and embedding metadata.

### RP-VEC3: Embedding worker

Files:

- new `cozmio/src-tauri/src/cognition_embedding.rs`
- commands in `commands.rs` or dedicated command module.

Acceptance:

- `embed_pending_candidates(limit)` embeds active unembedded candidates.
- It records provider/model/dimension.
- It fails gracefully if model unavailable.

### RP-VEC4: Cognition competition

Files:

- new `cozmio/cozmio_memory/src/cognition_competition.rs`
- `cozmio/src-tauri/src/prompt_context.rs`

Acceptance:

- Main loop calls competition before model prompt assembly.
- Prompt context includes selected candidates with source refs.
- Trace records selected/skipped candidates.

### RP-VEC5: Intent competition

Files:

- `human_memory.rs`
- `prompt_context.rs`
- new goal candidate store or `CognitionCandidate` source type.

Acceptance:

- User-declared current goal becomes a high-priority candidate.
- Agent-inferred goal candidate is stored only with TTL and evidence refs.
- Model receives “goal candidates”, not a code-owned `user_intent`.

### RP-VEC6: Feedback semantic loop

Files:

- `Sessions.js`
- `commands.rs`
- `cozmio_memory` candidate store
- eval fixture

Acceptance:

- User marks session “没用”.
- Feedback candidate is embedded.
- Similar future query retrieves it.
- Behavior eval proves the next output changes.

### RP-VEC7: External agent recall API

Files:

- `memory-cli/src/main.rs`
- future MCP/IPC command if needed.

Acceptance:

- External agent can call one command and receive useful markdown context.
- It uses same cognition competition path as desktop, not a separate disabled FTS path.

---

## 8. What Not To Do

- Do not keep `batch_embed_qwen3.py` as the product embedding path.
- Do not use vector similarity as truth of user intent.
- Do not merge Qwen3 1024-dim and FastEmbed 384-dim embeddings in one index.
- Do not call a feature “vector recall” if it only runs from a manual script.
- Do not feed raw JSON logs into embedding without distillation; raw logs are evidence, not memory.
- Do not store every screenshot text forever as memory; first distill into episode/candidate.

---

## 9. Final Product Shape

When complete, Cozmio’s vector model should support this sentence:

> 当前屏幕像哪些历史工作现场？当前目标候选是什么？以前用户对类似建议满意还是烦躁？哪些执行端或 procedure 曾经解决过这类问题？在 token 预算内，哪些证据最应该进入下一轮模型判断？

That is the real value of the vector model.

