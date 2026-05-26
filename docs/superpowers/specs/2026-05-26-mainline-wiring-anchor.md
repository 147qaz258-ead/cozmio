# 主线接线锚点 spec

Date: 2026-05-26
Type: Architectural anchor (long-term audit contract)
Status: Drafted, awaiting user accept
Anchors:
- `docs/superpowers/specs/2026-05-25-bronze-silver-gold-anchor.md`
- `docs/superpowers/specs/2026-05-21-screen-memory-design.md`
- `docs/superpowers/specs/2026-05-21-information-acquisition-fact-stream-design.md`

---

## 0. 这份 spec 是什么

**主线接线 (mainline wiring) 的硬约束。**

不是实施计划。不写"怎么修"、不写"派给谁"。

这份 spec 锁一件事：**写代码 ≠ 接进主线。** 凡是号称"feature 完成"的改动，必须三件事**全发生**才算：

1. **代码合进 master**（不是工作树 dirty，不是 worktree 分支，不是 stash）
2. **运行时真的被 spawn**（在 main.rs 启动路径上有调用，feature flag 不是 default-off）
3. **数据真的在产生**（cozmio.log / 数据库 / md 目录有 fresh 时间戳的产物）

任意一件没发生 = 这件事没接进主线。下次 review 必须打回。

这份 spec **故意短**。它不是诊断清单，它是接线契约。具体破洞的修复 plan 由后续文档承担，引用本 spec。

---

## 1. 三个层级的接线证据

```
┌─────────────────────────────────────────────────────────┐
│  Layer M3 — 产物证据                                     │
│  cozmio.log 有 fresh INFO；数据库行数增长；md 文件出现   │
│  失败信号：log silent、表 0 行、目录 0 文件             │
├─────────────────────────────────────────────────────────┤
│  Layer M2 — 启动证据                                     │
│  main.rs 的 setup block 内有 spawn 调用                  │
│  feature flag 默认 ON（或不依赖 feature flag）           │
│  失败信号：只在 #[cfg(feature = "...")] 块里 spawn       │
├─────────────────────────────────────────────────────────┤
│  Layer M1 — 代码证据                                     │
│  master 分支有该改动的 commit                            │
│  工作树 clean（不含未 commit 的关键改动）                │
│  失败信号：worktree 分支孤立、stash、dirty 文件          │
└─────────────────────────────────────────────────────────┘
```

**任何 review、任何"完成"声明、任何 flywheel 收尾，必须在这三层都拿出证据。**

只有 Layer M1 通过 = "代码在仓库里"
Layer M1 + M2 通过 = "代码会被启动"
Layer M1 + M2 + M3 都通过 = "feature 真的接进主线"

---

## 2. 元设计禁律（**接线层不允许的事**）

> **代码不允许"看上去接好了但其实没启动"。**

具体禁止：

1. **`#[cfg(feature = "x")]` 默认 off 块内 spawn 关键采集 / 派生路径**
   反例：fact_stream Sampler 只在 `legacy_popup_loop` feature on 时 spawn。feature off 后，log 印 "fact_stream runs independently"，**这是假的**。
2. **schema 字段 / write request 完整，但**全代码搜索找不到调用方**
   反例：`UrlVisitFact` struct + `WriteRequest::AppendUrlVisits` + `INSERT INTO url_visits` 全套俱全，0 行调用。
3. **写入路径 hard-code 单一 provider**，配置切走后默默失败
   反例：`memory_curator` 硬编码 `OllamaChatProvider`，config 切到 cloud 后每 5 分钟一次 chat HTTP send failed，但 trigger_monitor 看不出。
4. **plan 明确禁止的"语义阈值 / 类别"被实施者重新引入**
   反例：`CHANGE_DETECT_MAX_HAMMING = 5`。plan 写的是"`prev != current` 即 enqueue，无 hamming 距离阈值"。
5. **"完成"声明，但工作树 dirty 含关键改动未 commit**
   反例：thinking 字段实施完，provider.rs +294/-50 dirty，没进 master。
6. **log 印 "X is running" 但 X 没 spawn**
   反例：main.rs 654 行 `log::info!("fact_stream / screen_memory / recall_agent run independently")`，但 fact_stream 实际死了。

**对应 AGENTS.md 已有铁律**：
- "实现 ≠ 完成"（已生效；本 spec 把"完成"的含义具体化为 M1+M2+M3 三层证据）
- "代码不能承接语义"（已生效；本 spec 把它扩展到接线层：代码也不能伪装"已接好"）
- "测试必须真跑，不接受 cargo check 当 PASS"（已生效）

---

## 3. 当前已知的接线断点（snapshot, 2026-05-26 14:41）

> 这一节是**事实快照**，不是修复 plan。后续修复进来时**追加新证据**而不是删旧的。

### 3.1 派出去但**没派人做**

| ID | 任务 | plan 文件 | 真实状态 |
|---|---|---|---|
| WIRE-01 | fact_stream 独立 spawn | `2026-05-26-3-runtime-bugs-fix-plan.md` Bug A | `fact_stream/standalone.rs` 不存在；Sampler 只在 `main_loop.rs:187` new；`#[cfg(feature = "legacy_popup_loop")]` 默认 off |
| WIRE-02 | curator 走 ChatProvider trait | `2026-05-26-3-runtime-bugs-fix-plan.md` Bug B | `trigger_monitor.rs` / `reactor.rs` 仍是 `Arc<OllamaChatProvider>`；cozmio.log 每 5 分钟一次 ollama 失败 |

### 3.2 派出去**做了，做歪了**

| ID | 任务 | 走偏的位置 |
|---|---|---|
| WIRE-03 | OCR dHash 事件驱动 | `screen_memory/capture/ocr_runner.rs:87` 引入 `CHANGE_DETECT_MAX_HAMMING = 5`，违反 plan 明文"禁止 hamming distance 阈值" |

### 3.3 派出去**做完了，没 commit**

| ID | 任务 | 真实状态 |
|---|---|---|
| WIRE-04 | thinking 协议（reasoning_content / reasoning / thinking / thoughts 多字段） | `provider.rs` 工作树 +294/-50 dirty；HEAD `d8c68cc0` 不含此改动；用户已实测 thinking 出来了，但**git history 看不到这件事** |

### 3.4 **没人写过 plan 的接线断裂**

| ID | 现象 | 事实证据 |
|---|---|---|
| WIRE-05 | `frames.window_event_id` 永远 None | 33267 行 frames 全 None；`writer.rs:64` 接受字段但所有调用方传 None |
| WIRE-06 | `url_visits` 死链路 | schema/writer/types/config 全有，0 行调用方 |
| WIRE-07 | `screenpipe_adapter` 静默 | `config.screenpipe_enabled=true`，但只暴露 pull-on-demand Tauri command，没有 daemon spawn；config 那个开关没起作用 |
| WIRE-08 | trace-ledger 写入路径全死 | `trace-events.jsonl` 5/24 23:54 后 mtime 不动；上游 30+ 个调用点（experience_recorder / shadow_mode / recovery / ...）都不在当前 cozmio.exe 的实际运行路径上 |
| WIRE-09 | OCR daemon 启动反复失败 | cozmio.log 每分钟一次 "daemon did not become READY within 60s"；5/22 + 5/23 done=0；5/24 + 5/26 大量 failed |
| WIRE-10 | "fact_stream / screen_memory / recall_agent run independently" 这条 log 是假的 | main.rs:654-657 在 legacy_popup_loop off 时印这条；实际 fact_stream 只在 legacy on 时 spawn |

**总数：10 条已知接线断点**。这些不是"未来要做的事"，这些是**已经声称做完但没接进主线的事**。

---

## 4. 接线 review 契约（acceptance check）

> 任何 plan 的 RP-N "flywheel" / "verification" / "完成" 步骤，**必须**走这五步：

1. **M1 证据**：`git -C <repo> log master --oneline --since=<plan-date> -- <touched-paths>` 输出非空
2. **M2 证据**：`grep -n "spawn" main.rs | grep <module>` 命中，且没被 `#[cfg(feature = "...")]` 默认 off 块包住
3. **M3 证据**：跑一次 cozmio.exe（或对应进程），cozmio.log / 数据库 / md 目录有 fresh 时间戳产物（10 分钟内）
4. **M-CI 证据**：FORBIDDEN_FIELDS / 元设计禁律 grep 全 0 命中
5. **M-Anchor 证据**：本 spec §3 对应 WIRE-XX 行从 §3.1/3.2/3.3/3.4 移到下一节 §5

**任何一步缺，"完成"不成立。**

---

## 5. 接线已就绪清单（**只往这里追加**，不往这里删）

> 这一节空。WIRE-01 到 WIRE-10 修复确认通过 §4 五步证据后，**追加**到此处，并在 §3 删除对应行。
>
> **不允许直接来这一节加内容**。必须先有 §3 的接线断点登记 + 五步证据闭环。

| ID | 完成时间 | M1 commit | M2 spawn 位置 | M3 产物证据 | M-CI / M-Anchor |
|---|---|---|---|---|---|
| (待填) | | | | | |

---

## 6. 维护规则

**改 spec 触发条件**：
- M1/M2/M3 三层证据定义本身要修订
- §2 元设计禁律新增或加严
- 接线 review 契约的步骤要变

**不触发改 spec 的事**：
- 新接线断点 → 直接追加到 §3.4
- 接线断点修复 → §3 删行 + §5 加行
- 修复 plan 的具体步骤 → 改对应 plan，本 spec 不动

**用户接受方式**：用户在 chat 里说 "spec ok" 即生效。生效后：
1. 加入 AGENTS.md 引用（与 Bronze/Silver/Gold anchor 并列）
2. 后续所有 plan 的 verification 段必须以 `## Wiring (per mainline-wiring-anchor)` 段引用 §4 五步

---

## 7. 本 spec **不写**的东西（明确说不做）

- 具体怎么修 WIRE-01 到 WIRE-10（这些是后续 plan 的事）
- 谁来修（你自己分配，本 spec 不写）
- 修复优先级（本 spec 不替你排）
- 修复时间表
- 任何"建议"、"可能"、"也许"

---

## 8. 本 spec 没回答的问题（已知 known unknowns）

1. **worktree 分支机制是否要保留**：当前 9 个 worktree-agent-* 分支全部停在 5/8，对当前的"派子 agent 干活"模式可能没意义。但这是 git 流程问题，不是接线问题，本 spec 不锁。
2. **legacy_popup_loop 这个 feature flag 是否要彻底删**：当前 fact_stream Sampler 跟 popup_loop 绑死，是 v0 残留。spec §3.1 WIRE-01 修完之后，这个 feature 可能完全不需要了，但本 spec 不替修复 plan 决策。
3. **OCR daemon 启动反复失败的根因**：是 paddle_ocr_daemon.py 启动慢？是 GPU 抢占？是 venv 路径问题？本 spec 不诊断，留给修复 plan。
4. **trace-ledger 上游 30+ 入口是否应该在 cloud-first cozmio.exe 里激活**：这跟"决策触发层是否要重启"是同一个问题。本 spec 不回答，参考 AGENTS.md "当前优先级"。

---

## 9. 跨学科参照

| 领域 | 关键词 | 给 Cozmio 的启示 |
|---|---|---|
| 软件工程 — Continuous Delivery | "if it's not in trunk, it doesn't exist" | M1 commit 是最低门槛 |
| Site Reliability — Production Readiness Review | "logs prove behavior, not docs" | M3 产物证据高于代码注释和 spec 文字 |
| Distributed Systems — End-to-End Argument | "argue from observed effects, not from claimed mechanisms" | 不接受"我接好了，按理应该 work" |
| AGENTS.md 已有 "实现 ≠ 完成" | 4 条完成标准 | 本 spec 把它具体化为接线证据 |

**我们的差异化**：
- 我们承认派子 agent 干活会引入"看上去做完但没接进主线"这一类**结构性失败**
- 我们要求 review 必须看产物证据，不接受"代码在那里"
- 我们承认"plan 写过 + 无人实施" / "实施了但跟 plan 不一致" / "实施了但没 commit" 是**三种不同的失败**，要分别记账

---

## 10. 状态机

| 状态 | 触发 |
|---|---|
| Draft（当前） | 主 agent 起草，等用户首读 |
| Active | 用户接受全文，加入 AGENTS.md 引用 |
| Amended | 用户修订过的版本，旧版 archive 到 `docs/archive/` |
| Superseded | 由更高级别 spec 替代，旧版保留只读 |
