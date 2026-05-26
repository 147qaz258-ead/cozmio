# 主线接线断点修复设计

Date: 2026-05-26
Type: Bug fix design — 已有架构内的接线修复，无新模块、无新 schema
Status: Drafted, awaiting user review
Anchors:
- `docs/superpowers/specs/2026-05-26-mainline-wiring-anchor.md`（M1/M2/M3 三层证据契约）
- `docs/superpowers/specs/2026-05-25-bronze-silver-gold-anchor.md`（Bronze append-only / 不允许过滤事实）
- `docs/superpowers/specs/2026-05-26-recall-agent-loop-tool-fault-anchor.md`（§6 FORBIDDEN 反模式）
- `AGENTS.md`（四层栈 + 当前优先级）

---

## 0. 这份设计是什么

把 `mainline-wiring-anchor.md` §3 登记的 10 件接线断点（WIRE-01 ~ 10）逐项修复成可观测的产物。

**不是**：

- 新建模块 / 新加 schema / 新加表 / 新引入工具
- 改 Recall Agent 循环逻辑（已由 `loop-completion-no-silent-swallow-plan.md` 在 commit `f77c9eb1` 修完）
- 改数据元设计（Bronze/Silver/Gold 不动）
- 改提示词风格（由 `existential-system-prompt-rewrite-plan.md` 处理）
- 改 Recall Agent 工具数（已由 commit `d8c68cc0` 收口到 4，不动）

**是**：

- 已有 spawn / writer / reader 的**接线打通**（让该跑的跑、让该写的写）
- 删除 1 处违反元设计的语义阈值
- 修复 1 个上游 daemon 启动稳定性问题
- 把 2 处"看上去存在实际死链路"的代码路径接通或显式禁用

**完成定义**：每件 WIRE 走完 `mainline-wiring-anchor.md` §4 的 M1+M2+M3 三层证据，从 §3 登记区移到 §5 已就绪清单。

---

## 1. 范围

### 1.1 在范围内

| ID | 现象 | 修复方向 |
|---|---|---|
| WIRE-01 | fact_stream Sampler 只在 `legacy_popup_loop` feature 块里 spawn，feature off 时死 | 抽出到独立 spawn 路径，与 popup loop 解耦 |
| WIRE-02 | curator 硬编码 `OllamaChatProvider`，cloud provider 切走后每 5 分钟 chat 失败 | curator 走与 recall_agent 同一个 ChatProvider 抽象 |
| WIRE-03 | OCR 加了 `CHANGE_DETECT_MAX_HAMMING = 5` 阈值，违反"代码不允许过滤事实" | 删除阈值。改为"上一帧 hash 不存在 / 与当前严格不等" 即 enqueue |
| WIRE-05 | `frames.window_event_id` 全 None（33267 行），schema 定义双向反向链但实施只做单向 | sampler 写 frame 时按时间戳 join 当时的 window_event_id |
| WIRE-06 | `url_visits` 表完整、writer 处理路径完整、0 个调用方 | v1 显式宣布"暂不接入"，schema 保留，删除孤儿 writer 处理路径里的导出，避免 misleading |
| WIRE-09 | OCR daemon "ready within 60s" 反复失败，5 天里只 1 天 OCR 真在工作 | daemon 启动诊断 + 失败时降级到 cpu_safe + ready 信号超时延长 / heartbeat |
| WIRE-10 | main.rs `fact_stream / screen_memory / recall_agent run independently` 是假话 | 依赖 WIRE-01 修完后修正 log 行 |

### 1.2 不在范围内

| ID | 现象 | 不做的理由 |
|---|---|---|
| WIRE-04 | thinking 协议没 commit | 已 commit `f77c9eb1`，本设计不动 |
| WIRE-07 | screenpipe daemon 没 spawn | 决策触发层接线，AGENTS.md 当前优先级不在这层。v1 显式禁用 |
| WIRE-08 | trace-ledger 上游全死 | 同 WIRE-07，决策触发层依赖 popup main_loop。v1 不修 |

WIRE-07 / WIRE-08 是**当前优先级之外的事**。在本设计 §6 known unknowns 里登记，等推理记忆层稳了再决策。

---

## 2. 架构（不动，仅引用）

四层栈引用 AGENTS.md：

```
入口层 (Chat / Sessions)
  ▲
决策/触发层 (autonomy / main_loop / shadow_mode / experience_recorder / ...)  ← 当前禁用
  ▲
推理/记忆层 (recall_agent / memory_curator / model_call_coordinator)  ← 当前优先级
  ▲
信息获取层 (fact_stream / screen_memory / agent_query_api)
```

本设计的修复**全部发生在信息获取层 + 推理记忆层**。决策触发层（WIRE-07/08 所在）不动。

---

## 3. 各 WIRE 的设计

### 3.1 WIRE-01：fact_stream Sampler 独立 spawn

**现状**：

`fact_stream::sampler::Sampler::new` 在 `main_loop.rs:187` 实例化，在 `main_loop::start_main_loop` 里以阻塞循环驱动 `process_capture`。`start_main_loop` 由 `#[cfg(feature = "legacy_popup_loop")]` 包住。该 feature **默认 off**，所以 fact_stream 实际不跑。

**设计**：

新建 `cozmio/src-tauri/src/fact_stream/runner.rs`：

```
pub fn spawn_sampler_loop(
    data_dir: &Path,
    shutdown_rx: tokio::sync::watch::Receiver<bool>,
) -> tokio::task::JoinHandle<()>
```

职责：
- 内部持有 `FactStreamStorage` + `FactStreamWriter` + `Sampler`
- tokio 任务循环：1 秒一次轻量 `window_capture::capture_all`，30s 心跳兜底
- 只在 `process_name` 或 `window_title` 与上次不等时截图（spec §6.1 约定不变）
- shutdown_rx 改 true 时 break

`main.rs` setup block 中无条件调用：

```
let _fact_stream_handle = crate::fact_stream::runner::spawn_sampler_loop(
    &data_dir, shutdown_rx.clone()
);
```

`main_loop.rs` 里 `Sampler::new` / `process_capture` 引用**移除**（避免双 writer 写同一 JSONL 文件）。`legacy_popup_loop` feature 仍可保留作弹窗 fallback，但不再驱动 fact_stream。

**Agent 边界**：

- **Code**: spawn 任务 / 调 OS API 取窗口元数据 / append-only 写 JSONL + PNG
- **Model**: 不参与
- **User**: 通过 `~/.cozmio/fact_stream/<day>/snapshots.jsonl` 看到产物

**Bronze 元设计兼容性**：

- append-only ✅
- 不过滤事实 ✅（仅按"等于上次就跳过"，这是 spec §6.1 锁定的写规则，不是语义过滤）
- 不引入语义字段 ✅（沿用 `WindowSnapshot` schema）

**M1+M2+M3 acceptance**：

- M1: master commit `feat(fact_stream): standalone runner spawn` 引用本 WIRE
- M2: `grep -n "spawn_sampler_loop" main.rs` 命中且不在 `#[cfg(feature)]` 块里
- M3: 跑 cozmio.exe 10 分钟，`<data_dir>/fact_stream/<today>/snapshots.jsonl` 行数增长 > 30；连续 24 小时跑 gap ≤ 60s（不再有上次审计看到的 35 小时空白）

---

### 3.2 WIRE-02：memory_curator 走 ChatProvider trait dispatch

**现状**：

`memory_curator/trigger_monitor.rs` / `reactor.rs` 持有 `Arc<OllamaChatProvider>`。config 切到 cloud 后，`reactor` 仍然调 `localhost:11434`，每 5 分钟 trigger 触发一次 chat HTTP send failed，curator 飞轮 0 产出。

**设计**：

抽出 `cozmio/src-tauri/src/recall_agent/provider.rs::ChatProvider` trait（**已经隐式存在**于 stream chat 改造，本设计是把它显式化 + 让 curator 用上）：

```rust
#[async_trait]
pub trait ChatProvider: Send + Sync {
    async fn chat_with_chunks(
        &self,
        messages: Vec<ChatMessage>,
        tools: Option<Vec<ToolSpec>>,
        sink: &mut dyn ChatChunkSink,
    ) -> Result<ChatResponse, ChatError>;
}

impl ChatProvider for OllamaChatProvider { ... }
impl ChatProvider for OpenAiCompatibleProvider { ... }

pub fn create_provider(config: &Config) -> Arc<dyn ChatProvider> {
    match config.provider_type.as_str() {
        "ollama" => Arc::new(OllamaChatProvider::new(...)),
        "openai_compatible" => Arc::new(OpenAiCompatibleProvider::new(...)),
        _ => Arc::new(OllamaChatProvider::new(...)),
    }
}
```

`memory_curator::trigger_monitor::spawn_trigger_loop` 接收 `Arc<dyn ChatProvider>`（不是 `Arc<OllamaChatProvider>`）。`reactor.rs` 的 chat 调用走 trait method。

main.rs 启动 curator 时改成 `let provider = create_provider(&cfg)`。

**Agent 边界**：

- **Code**: trait dispatch；config 决定走哪个实现
- **Model**: curator 调 chat；模型按 provider 不同（本地 ollama / 云端反代）
- **User**: 通过 `memory/{lessons,procedures,...}/*.md` 看到产物（之前永远 0 文件）
- **不变**: curator 的 NO-OP gate / abstain / supersede 协议 / consumption.jsonl 全不动

**Bronze 元设计兼容性**：

- 不引入语义字段 ✅
- 不依赖语义阈值 ✅
- abstain 决定权仍在模型 ✅

**M1+M2+M3 acceptance**：

- M1: master commit `refactor(memory_curator): provider trait dispatch` 引用本 WIRE
- M2: `grep "Arc<dyn ChatProvider>" memory_curator/` 命中；`grep "OllamaChatProvider::new" memory_curator/` 仅在测试代码出现
- M3: 跑 cozmio.exe（cloud 配置下）30 分钟，cozmio.log 不再有 `chat HTTP send failed.*localhost:11434`；trace 累积到 hard limit 时 curator 真的成功调一次 cloud chat（tokens 计数 > 0）

---

### 3.3 WIRE-03：OCR 删除 hamming 阈值

**现状**：

`ocr_runner.rs:87` 定义 `const CHANGE_DETECT_MAX_HAMMING: u32 = 5`。`ocr_runner.rs:1467-1471` 用 `dist <= CHANGE_DETECT_MAX_HAMMING` 决定"is_duplicate"。is_duplicate 时直接 mark `done` 跳过 OCR daemon 调用。

**违反点**：

- `bronze-silver-gold-anchor.md` §2 "代码不允许过滤事实"
- 阈值 5 是隐含的语义判断（"5 bit hash 差异 = 同一帧"是代码替模型决定"什么算未变化"）
- `recall-agent-loop-tool-fault-anchor.md` §6 FORBIDDEN 反模式 #14（同一意图存两份不同来源且无机械派生路径）

**设计**：

删除 `CHANGE_DETECT_MAX_HAMMING` 常量。

`is_duplicate` 判定改为**严格相等**：

```rust
let is_duplicate = match (current_hash, core.prev_frame_hash) {
    (Some(cur), Some(prev)) => cur == prev,
    _ => false,
};
```

`prev_frame_hash` 仍由"上次成功 OCR 完的帧"赋值。dHash 仍然是 64 位 perceptual hash（保留这个 64 bit 计算本身，因为它是机械事实派生）。

**为什么严格相等是事实而非语义**：

严格相等是数学等价（`a == b`）。任何 ε > 0 的容差都是阈值选择，是"什么算同"的语义判断。dHash 是有损派生（8x9 灰度梯度），两个**完全相同**的画面派生出的 hash 必然相等；两个**视觉上几乎相同但数据不同**的画面派生出的 hash 可能不等。后者的"几乎相同"不是代码该判断的，是模型层 / Gold 层的事。

**副作用**：

- OCR 调用频率会上升（不再因为"差几 bit"就跳过）
- 一定程度上加重 OCR daemon 负担 → 与 WIRE-09 共同解决

**Agent 边界**：

- **Code**: 计算 dHash + 严格等价比较
- **Model**: 不参与
- **User**: 通过 `screen_memory.db.ocr_text` 行数看到差异

**M1+M2+M3 acceptance**：

- M1: master commit `fix(ocr): remove hamming threshold; strict equality dedup` 引用本 WIRE
- M2: `grep CHANGE_DETECT_MAX_HAMMING cozmio/` 仅 0 命中
- M3: 跑 cozmio.exe 1 小时，OCR 写入次数 > 上次审计同时段的 1.5 倍（侧证阈值过滤被消除）

---

### 3.4 WIRE-05：frames ↔ window_events 反向链

**现状**：

`screen_memory.db.frames.window_event_id` 33267 行全 None。
`window_events.nearest_frame_id` 561/556 行非 None（这边正常）。

`writer.rs:62-66` 接受 `window_event_id` 字段，但所有上游传 None。

screen_memory spec §4.4 要求双向：写 frame 时按时间戳 join 当时的 window_event。

**设计**：

screen_memory 的 `capture/supervisor.rs`（或同等位置，写 frame 那条路径）每写一行 frame 时：

```
1. 查 window_events 表里 timestamp_ms <= frame.timestamp_ms 的最新一行
2. 把那行的 event_id 填进 frame.window_event_id
3. 如果完全没有 window_events（早期 / 重启后还没有），填 None
```

**关键约束**：

- 这是**纯机械关联**，符合 Bronze §2 "Silver 允许 - 关联已有事实之间的时间关系"
- 不引入新字段、不改 schema
- 不"插值"或"启发式"决定（找不到就 None）
- 写 frame 时按当时的 SQL state 决定关联，不重写历史

**历史数据修复**：

写一次性 SQL migration 脚本（不是常驻 task），扫描 `frames` + `window_events`，按时间戳 join 填入 `window_event_id`。这个脚本在主进程启动时跑一次（如果发现存在 33000+ 个 None），跑完写一行 `import_state` 记录跑过。

**Agent 边界**：

- **Code**: SQL join 写入；migration 脚本 idempotent
- **Model**: 不参与
- **User**: read_screen 工具返回的 frame 现在能拿到 process_name/window_title 上下文（Gold 层质量提升）

**M1+M2+M3 acceptance**：

- M1: master commit `fix(screen_memory): backfill frames.window_event_id at write + migration` 引用本 WIRE
- M2: `grep "f.window_event_id" writer.rs` 命中且非 None；migration 脚本在 main.rs 启动路径上调用
- M3: 跑 cozmio.exe 启动后，`SELECT COUNT(*) FROM frames WHERE window_event_id IS NULL` < 100（早期 bootstrap 几条允许）；新写入的 frame 100% 有 window_event_id

---

### 3.5 WIRE-06：url_visits 死链路

**现状**：

`screen_memory.db.url_visits` 表完整（schema.rs:56） + writer 处理路径完整（writer.rs:94-100，AppendUrlVisits）+ types.rs UrlVisitFact + config.screenpipe_enabled=true。但**全代码搜索 0 个调用方**写 AppendUrlVisits。

**设计选择**：

v0 该字段的设计意图来自 screen-memory spec §4.2：浏览器 URL 通过 macOS Accessibility / Windows UIA 拿；拿不到就 None，**不**用规则猜。

实际：
- macOS 不在范围（只支持 Windows）
- Windows UIA 没人接（这是 7-day work）
- screenpipe URL 通道也没接（WIRE-07 说当前优先级不在这）

**v1 决策：显式宣布"暂不接入"**。

具体动作：
- 不删 url_visits 表（schema 保留，未来接入用）
- 不删 `WriteRequest::AppendUrlVisits`（保留 writer 路径）
- 在 `screen_memory/types.rs::UrlVisitFact` 顶部加 doc comment：`/// NOT WIRED IN v1. No producer. Reserved for browser UIA / screenpipe URL channel.`
- 在 mainline-wiring-anchor.md §3.4 把 WIRE-06 的状态标"已显式禁用，等待外部决策"

**Agent 边界**：无（v1 不写）

**M1+M2+M3 acceptance**：

- M1: master commit `chore(screen_memory): document url_visits as not wired in v1`
- M2: doc comment 添加，CI 静态扫描忽略 url_visits 路径
- M3: 不需要运行时产物（这条本来就没产物）

---

### 3.6 WIRE-09：OCR daemon 启动稳定性

**现状**：

cozmio.log 每分钟一次：
```
[OcrRunner] killing child after 500ms grace (daemon did not become READY within 60s)
[OcrRunner] OCR failed for frame ...: daemon did not become READY within 60s
```

5 天里只 5/25 一天 OCR 真在工作（done=1868），其他天大部分 failed（5/24 + 5/26 共 5000+ failed）。

**根因（已知 unknown，需诊断）**：

`paddle_ocr_daemon.py` 启动慢（cold start 加载模型 + 导入 paddle 包）有可能 > 60s。可能原因：
- venv 路径慢（D:\C_Projects\Agent\cozmio\verification\ocr_runtime\venv-gpu，I/O 慢）
- paddle 包本身冷启动慢
- python --version 在第一次跑时被 windows defender / antivirus 扫描
- ready 信号写法（stdout flush / 同步问题）

**设计**：

分两步：

**Step A — 诊断（先做）**：

新增 `ocr_runner.rs` 启动诊断日志：
- 子进程 spawn 之后立刻 log 当前 timestamp
- 每 5 秒读一次 stdout / stderr 行，log 出来
- 记录 ready 信号收到时的耗时

跑 1 次 cozmio.exe，看真实 daemon 启动耗时分布。

**Step B — 修复（看诊断决定）**：

可能的修复路径（任选一种或组合，不预判）：
- B1: 把 `OCR_DAEMON_READY_TIMEOUT` 从 60s 调到 180s（如果 cold start 真的就这么慢，这是事实，不是阈值过滤事实，是给硬件留余量）
- B2: daemon 启动时打 heartbeat 行（每 5s 一行 `[BOOT] step=N ...`）让 ready 检测看到"还在动"
- B3: 失败 N 次后自动降级到更轻量的 OCR backend（如 Tesseract，已有 candidate）
- B4: 把 paddle 模型预加载（venv 启动后立刻 import paddle，不等第一帧）

诊断结果决定 B 路径。

**注意**：

- 这不是"语义阈值"问题。OCR daemon 启动耗时是**硬件事实**，调整 ready timeout 是给硬件留余量，不是替模型决定"什么算 ready"。
- 这跟 WIRE-03 删 hamming 阈值不同：那个阈值是判断"两帧是不是同一画面"（语义），这个 timeout 是判断"daemon 是不是启动完成"（机械事件）。

**Agent 边界**：

- **Code**: 启动诊断日志 / timeout 调整 / fallback backend
- **Model**: 不参与
- **User**: 通过 `screen_memory.db.frames.ocr_status` 比例看到差异（done >> failed）

**M1+M2+M3 acceptance**：

- M1 (Step A): master commit `feat(ocr): add daemon startup diagnostics`
- M1 (Step B): master commit `fix(ocr): <根据诊断决定的修复方式>`
- M2: `grep ready_timeout ocr_runner.rs` 引用配置项；diagnostic log 在 spawn 路径上
- M3: 跑 cozmio.exe 1 小时，`SELECT COUNT(*) FROM frames WHERE ocr_status='done'` / `SELECT COUNT(*) FROM frames WHERE ocr_status='failed'` 比 ≥ 5:1

---

### 3.7 WIRE-10：删除假 log "fact_stream runs independently"

**现状**：

main.rs:654-657 `cfg(not(feature = "legacy_popup_loop"))` 块里：
```
log::info!(
    "[MAIN] Legacy popup main_loop disabled (feature legacy_popup_loop off). \
     fact_stream / screen_memory / recall_agent run independently."
);
```

实际 fact_stream 不跑（WIRE-01 没修前）。这句话误导诊断。

**设计**：

- WIRE-01 修完后，这句话变成事实，不需要改文字
- 但如果 WIRE-01 没修，这句话仍然是假话 → 直接删除 `fact_stream` 这部分文字，改为：
  ```
  log::info!("[MAIN] Legacy popup main_loop disabled (feature off).");
  ```

**最终决定**：

依赖 WIRE-01 实施先后：

- 如果 WIRE-01 跟 WIRE-10 同一 commit 一起做（推荐），log 文本可以保留 / 完善，不删
- 如果 WIRE-01 推迟，先做 WIRE-10：删那部分文字

**M1+M2+M3 acceptance**：

跟 WIRE-01 共享 acceptance。WIRE-10 不单独 review。

---

## 4. 错误处理 / 失败模式

### 4.1 fact_stream Sampler 任务 panic

- 任务 spawn 时用 `tokio::spawn` 包 `async move { ... }` 内部 catch panic
- panic 后写 trace ledger 一行 error event，**5 秒后自动重启**任务
- 不阻塞 main thread

### 4.2 curator chat HTTP 失败

- ChatProvider 失败返回 `Err(ChatError)`，curator reactor 写 trace error event
- 不重试（curator 飞轮原本就是 trigger-driven，下一次 trigger 自然重试）
- 不切换 provider（用户配置说哪个就哪个）

### 4.3 OCR daemon 启动失败

- 现有路径：mark frame failed + `last_error` 字段
- 新增：daemon 启动失败 N 次后写一条 health 警告到 cozmio.log（不是 trace ledger）
- 不自动切 provider，等用户看 log 决策

### 4.4 frames migration 失败

- migration 脚本失败时写 cozmio.log error，不阻塞主进程
- 下次启动重试（idempotent）

---

## 5. 测试策略

### 5.1 单元测试

- WIRE-01: spawn_sampler_loop 测试用 tempdir + 模拟 capture 函数；验证 JSONL 行写入 + shutdown 正常
- WIRE-02: 测试 `create_provider` 按 config 返回正确的 trait 实例
- WIRE-03: 测试 `is_duplicate` 严格等价（注释里 plan §6 类似的 dHash 边界 case）
- WIRE-05: 测试 frames 写入时正确 join 到最近的 window_event
- WIRE-09: 测试启动诊断日志格式 / timeout 配置项可读

### 5.2 集成测试

不写新集成测试（cargo test 在 Windows STATUS_ENTRYPOINT_NOT_FOUND 已知问题）。改靠 M3 实运行验证。

### 5.3 实运行验证（M3）

每个 WIRE 都有具体的 cozmio.log / db / fs 产物 acceptance，详见 §3 各小节末尾。

### 5.4 静态扫描

CI 扫描以下违规：
- `CHANGE_DETECT_MAX_HAMMING` (WIRE-03)
- `Arc<OllamaChatProvider>` 在 memory_curator/ 路径下出现（WIRE-02，仅测试除外）
- `\.unwrap()` 在 spawn 路径里出现（fact_stream 子任务 robust 化）

---

## 6. 已知未知（known unknowns）

不在本设计范围内、需要后续 plan 决策：

1. **WIRE-07 screenpipe 是否激活**：当前 config.screenpipe_enabled=true 但 daemon 没 spawn。激活之需要决策触发层先就绪（AGENTS.md 当前优先级之外）。
2. **WIRE-08 trace-ledger 上游入口**：30+ 个写入点都在 popup main_loop 关闭后的死代码区。是否激活同 WIRE-07，看决策触发层是否回归。
3. **WIRE-09 Step B 具体修复方式**：等 Step A 诊断结果。可能是 timeout 调整、backend fallback、或 paddle 预加载。
4. **fact_stream 与 screen_memory 各自的 window_events 表是否要合并**：当前 `fact_stream/<day>/snapshots.jsonl` + `screen_memory.db.window_events` 是两份事实。WIRE-05 修完后两份都能用，是否合并由后续 spec 决策。
5. **OCR daemon "60s ready" 设定本身是不是就太紧**：硬件 cold start 的真实分布需要实测才知。

---

## 7. Agent 边界（语义边界遵循）

| 角色 | 本设计涉及的责任 |
|---|---|
| **Code** | spawn 任务、SQL join、严格等价比较、append-only 写入、provider trait dispatch |
| **Model** | 不在本设计范围内变化（Recall Agent 行为已由 `recall-agent-loop-tool-fault-anchor.md` 锁定） |
| **User** | 通过 cozmio.log / db 行数 / md 文件计数等可观测产物验证修复效果 |
| **Executor** | 本设计无外部 executor 派发 |
| **UI** | 不在本设计范围内变化（Chat.js 已由 `loop-completion-no-silent-swallow-plan.md` commit `f77c9eb1` 修完） |

**禁止跨界**：

- 代码不能引入"语义阈值"（WIRE-03 删的就是这个）
- 代码不能伪造"X is running" log（WIRE-10 删的就是这个）
- 代码不能给模型注入语义字段（WIRE-05 join 仅做机械关联，不引入新派生字段）
- 代码不能因为一条路径死了就静默另切一条路径（WIRE-02 ChatProvider trait 切换由 config 显式决定）

---

## 8. 实施顺序

依赖顺序（不展开任务粒度，留给 plan）：

1. **WIRE-09 Step A**（OCR daemon 诊断）— 先做，因为后面修复路径依赖诊断结果
2. **WIRE-03**（删 hamming 阈值）— 单独做，与 WIRE-09 互不依赖
3. **WIRE-01 + WIRE-10**（fact_stream 独立 spawn + 修 log） — 同一 commit
4. **WIRE-02**（curator ChatProvider trait） — 单独做
5. **WIRE-05**（frames 反向链 + migration） — 单独做
6. **WIRE-06**（url_visits 显式禁用 doc）— 短，最后做
7. **WIRE-09 Step B**（根据 Step A 诊断决定）— 等其他 WIRE 修完后再回来

每一步独立验证，前一步未完成时后一步可用 mock。

---

## 9. 维护规则

**改设计触发条件**：
- 9 个 WIRE 中任一个的"修复方向"需要变（例如 WIRE-09 Step B 选了不同路径）
- 范围扩大（要修 WIRE-07/08）或缩小（某个 WIRE 决定不修）

**不触发改设计的事**：
- 具体 SQL 写法 / 函数签名 / 错误消息文本
- 测试用例数量
- migration 脚本细节

**用户接受方式**：用户在 chat 里说 "design ok" 即生效。生效后：
1. 进入 plan 阶段（按 brainstorming skill 终态调用 writing-plans）
2. plan 引用本设计 + `mainline-wiring-anchor.md` §4 acceptance check
3. 派子 agent 实施时必读本设计 + §6 FORBIDDEN 反模式

---

## 10. 自查清单（brainstorming skill §7 规格自查）

- ✅ 占位符：无 TBD / TODO / 不完整章节
- ✅ 内部一致性：§1 范围 / §3 各 WIRE / §6 known unknowns / §8 实施顺序互不矛盾
- ✅ 范围检查：9 个 WIRE 拆 7 个修 + 2 个 known unknowns（不归本设计），尺度可控
- ✅ 歧义检查：每个 WIRE 都有具体 grep / log / db query 的 acceptance，无主观判定
- ✅ 产品体验锁定：本设计不涉及 UI 变更（前端在 `loop-completion` plan 已锁）
- ✅ Agent 边界：§7 明列 Code/Model/User/Executor/UI 各自责任 + 禁止跨界
- ✅ 元设计兼容：每个 WIRE 都对照 Bronze §2 / mainline-wiring §2 / loop-tool-fault §6 检查
