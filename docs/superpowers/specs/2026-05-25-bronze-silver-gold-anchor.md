# Bronze / Silver / Gold 锚点 spec

Date: 2026-05-25

Type: Architectural anchor (long-term)

Status: Drafted, awaiting user accept

Supersedes:

- `docs/superpowers/specs/2026-05-25-raw-world-and-derived-layer.md`

- `docs/superpowers/plans/2026-05-25-cozmio-eval-pipeline-plan.md`

---

## 0. 这份 spec 是什么

**项目的理论锚点。**

不是实施计划。不写具体清理规则、不写工具数量、不写提示词文本、不写表 schema。这些都留给后续 plan 在面对真实模型行为时决定。

这份 spec **故意短**。短的好处：不容易过度承诺、不容易隐藏假设、不容易在层级里走丢。

后续所有跟"屏幕、记忆、提示词、感官、整理"沾边的 plan 都必须引用本 spec 编号。任何违反本 spec 的设计提议必须先在本 spec 上修订才能落地代码。

---

## 1. 三层定义

```

┌─────────────────────────────────────────────────────────┐

│  Gold — 模型消费层                                       │

│  Agent 调用工具时返回的形状。                            │

│  这层的"形状"由模型需要决定，可以试错、可以重做。       │

├─────────────────────────────────────────────────────────┤

│  Silver — 机械派生层                                     │

│  从 Bronze 物化出来的视图 / 索引 / 关联。                │

│  可以删掉重建。删了不影响 Bronze 完整性。                │

│  这层不允许出现"语义判断"（见 §2）。                     │

├─────────────────────────────────────────────────────────┤

│  Bronze — 原始世界                                       │

│  屏幕 OCR、视频帧、焦点轨、trace JSONL。                 │

│  事件发生即不可变。                                      │

│  追加写入。不修改、不删除（除空间回收）。               │

│  任何下游层崩了都可以从 Bronze 重做。                    │

└─────────────────────────────────────────────────────────┘

```

**关键约束**：

| 操作 | Bronze | Silver | Gold |

|---|---|---|---|

| 追加写入 | ✅ | ✅（派生写） | n/a |

| 原地修改 | ❌ | ❌（删了重建） | n/a |

| 删除 | ❌（仅 GC） | ✅（可重建） | n/a |

| 必须有 provenance | n/a | 指回 Bronze row_id | 指回 Bronze / Silver |

| 允许语义判断 | ❌ | ❌（见 §2） | ✅（由模型在调用时合成） |

**Bronze 是"意图重建的安全网"。** 模型今天合成的答案错了，明天可以重读 Bronze 重新合成。Silver 删了可以重做。**Bronze 一旦动了，下游全部没救。**

---

## 2. 元设计禁律

> **代码不允许过滤事实。**

>

> 代码只允许做下面三件事：

>

> 1. **重排**已有事实（例：同一帧内的 OCR 行按 (y, x) 排序拼接）

> 2. **关联**已有事实之间的时间 / id 关系（例：frame 按 timestamp_ms 关联到当时的 window_event）

> 3. **搬运**事实到另一张表（保留原表，新表不丢字段）

>

> 任何引入"阈值 / 类别 / 通常情况下 / 这种东西没用 / 这种字符是装饰"的动作都算**语义判断**，**不允许在 Silver 层做**。

**为什么这条这么严**：

代码看到一行 OCR 是 `"×"`，代码不知道这个 `×` 是关闭按钮的装饰，还是用户在 Excel 里输入的一个数据。"通常 1-2 字符是装饰" —— 那个"通常"就是**隐含的语义假设**。我们不允许任何这种假设进 Silver。

**"事实是压根不能做到过滤的"** —— 这句话以后写进 AGENTS.md。

如果 Silver 层加任何字段（例如 `char_length` / `has_chinese`），它必须是**纯机械事实**（数字 / 布尔不依赖任何阈值的客观属性），且**不能被下游当成"装饰 vs 内容"的过滤阈值用**。Gold 层（模型）才允许用这些字段做语义判断。

**对应 AGENTS.md 已有铁律**：

- "代码不能承接语义"（已生效）

- "原始世界 append-only"（本 spec 升级为 Bronze 概念）

- FORBIDDEN_FIELDS CI 静态扫描（继续生效；本 spec 把"过滤事实"加入精神条款）

---

## 3. 模型提示词原则

> **存在式，不是角色扮演式。**

**不写**：

- "你是 XX agent" 这种角色 label

- "你必须 / 你禁止" 这种命令词

- 在 prose 里重复 tool list 菜单（tools 在 JSON spec 里给）

- 假装模型是人 / 大脑 / 助理 / 雇员

**写**：

- 第一人称的"你能看到 / 你记得 / 你刚被召回"

- 让模型知道**自己的感官范围**（屏幕过去发生过的事 / 长期记忆里你之前的判断）

- 让模型知道**自己看不到什么**（屏幕外的世界、用户没说的事、记忆里没写过的决定）

- **abstention 优先级最高**：屏幕上没出现过的就承认不知道，比编一个像样的答案更值钱

**风格定位**：

> 我们项目是 AI 进入真实世界。它不是 ChatGPT 的对话框，不是 Cursor 的 IDE 搭子。它是一个**在场的存在**，它的"身体"是屏幕、焦点轨、记忆 md。提示词应该告诉模型**它已经在那里了**，而不是把它召唤来扮演一个角色。

**具体提示词文本不在本 spec 写**，等下次 plan 落地。

---

## 4. 跨学科参照

| 领域 | 关键词 | 给 Cozmio 的启示 |

|---|---|---|

| 神经科学 — Complementary Learning Systems | 海马体 (episodic, raw) + 新皮层 (semantic, abstract) 双轨并存数年；睡眠期 hippocampus replay 给 cortex | 原始层和派生层**永远并存**，派生失败时回退原始；抽象由"系统自己"在事后选择性提取，不是工程预先压缩 |

| 数据工程 — Medallion 架构 | Bronze (raw, immutable) → Silver (cleansed) → Gold (consumption) | Bronze 是"safety net"，下游错了可 replay；Silver 可重建；本 spec 直接采用这个命名 |

| Agentic Memory — A-Mem (Zettelkasten) | 卡片 (raw) + 链接 (derived) 分层；链接可重建 | 派生不是文件夹结构，是网络；链接错了重建，原卡片不动 |

**我们的差异化**：

- 我们坚持 "代码不过滤事实"，比 Medallion Silver 层的"清洗"更严

- 我们承认 OCR 也是 raw，不允许任何"基于通常情况"的预处理

- 我们的提示词风格（存在式）跟 Generative Agents 的"角色扮演"路线明确分道

---

## 5. 本 spec **不写**的东西（明确说不做）

- 具体的 Silver 视图 schema

- 具体的工具数量（grep/read 的收口由 `2026-05-25-tools-grep-read-collapse-plan.md` 处理，那份 plan 跟本 spec 兼容）

- 具体的提示词文本

- 具体的评测维度 / 数据集 / judge 配置

- 焦点 vs OCR vs UIA 的优先级判断（这都是语义，留给模型）

- "按窗口分组" / "按时间分组" / "按文本分组" 的具体规则（任何"分组"都是隐含分类）

- 端侧模型 / 云端模型怎么选

- 是否引入 episode / reflection / sleep cycle —— v1 不实施，等 Bronze/Silver 真稳了再考虑

**留给后续 plan 决定，不在本 spec 锁死。**

---

## 6. 维护规则

**改 spec 触发条件**：

- Bronze / Silver / Gold 三层定义本身需要修订

- §2 元设计禁律需要松绑或加严

- §3 提示词风格定位需要变（不是改文本，是改风格）

- 新发现的跨学科证据要补进 §4

**不触发改 spec 的事**：

- 改具体清理规则 → 改对应 plan

- 改具体工具数量 → 改 tools 对应 plan

- 改具体提示词文本 → 改 system.md / prompts

- 评测维度调整 → 改 eval 对应 plan

**用户接受方式**：用户在 chat 里说 "spec ok" 或 "我接受锚点 spec" 即生效。生效后：

1. 加入 AGENTS.md 引用

2. 当前两份废稿（见 `Supersedes:` 头部）保留只读

3. 后续所有 plan 必须以 `## Anchor` 段引用本 spec 编号

---

## 7. 本 spec 没回答的问题（已知 known unknowns）

写出来防止后续 plan 假装答了：

1. **Silver 层到底要不要做** —— 现在不知道。要看 Gold 层工具（grep/read）直接读 Bronze 模型够不够用。如果模型读 Bronze 答得好，Silver 可以暂时不建。

2. **Silver 的"重排 / 关联 / 搬运"具体写哪些** —— 现在不知道。等真有 read_screen 跑过几个真实问题之后再看。

3. **abstention 怎么测** —— LongMemEval 有现成 abstention 维度，但要不要采纳本 spec 不锁。

4. **跨设备 / 跨用户** —— 完全不在本 spec 范围。

5. **"网页 tab 切换" / "多窗口叠加" 这种 OS 给不了的信号** —— 模型只能从 OCR 帧间 diff 推断。Silver 层不允许提前判断这种事。

---

## 8. 状态机

| 状态 | 触发 |

|---|---|

| Draft（当前） | 主 agent 起草，等用户首读 |

| Active | 用户接受全文，加入 AGENTS.md 引用 |

| Amended | 用户修订过的版本，旧版 archive 到 `docs/archive/` |

| Superseded | 由更高级别 spec 替代，旧版保留只读 |