# Silver 派生层 = markdown 文件、工具收口到 read+grep 讨论稿

Date: 2026-05-27
Type: 讨论 / 提议（不是 anchor、不是已锁 spec）
Status: Draft for discussion — 给团队讨论用，不是已决定的方案
Anchors（前置事实，本文档不修改它们）：
- `docs/superpowers/specs/2026-05-27-world-anchor.md`（世界初衷）
- `docs/superpowers/specs/2026-05-25-bronze-silver-gold-anchor.md`（数据元设计 — Silver 已留口子）
- `docs/superpowers/research/2026-05-27-cozmio-world-critique-report.md`（Claude Code 视角批判）

---

## 0. 这份文档是什么

**这是一份提议，不是决定。**

文档作者从用户讨论 + Claude Code 批判报告 + 业界标杆（Hermes / Anthropic / LangChain Deep Agents / Cline）调研里**提取出来一个方向**，把它**写下来给团队 review**。

**这份文档不强制任何方案。** 它只做三件事：

1. 描述当前已观察到的现实（事实，可验证）
2. 列举业界已有的对应做法（事实，可引用）
3. 给出一个候选方向 + 它的代价 + 替代方案

**任何选项都可以被否决。** 团队讨论后最终方案可能是这份文档说的方向、可能是反方向、可能是混合方向、可能完全不做。

---

## 1. 出发的事实（不是判断）

### 1.1 Claude Code 自己给的诊断（外部视角）

来自 `2026-05-27-cozmio-world-critique-report.md` 的 Claude Code 原话（合规释义）：

> "Bronze 原始世界是可计算的，但**不是可直接消费的**。"
>
> "我要临时自己拼查询、自己决定抽样策略、自己把 db + jsonl + png + mp4 对齐。这适合深挖，**不适合高频实时主动帮助**。"
>
> "你现在有 Bronze，**但缺一个真正好用的 Silver**。没有 Silver，我能做侦探式分析；有了 Silver，我才更像一个能稳定主动帮忙的助手。"

这是**外部 agent 视角**对当前 Cozmio 世界的真实反应。

### 1.2 实测：4 个工具的实际位置

`grep_screen` / `read_screen` / `grep_memory` / `read_memory` 这 4 个工具，源代码位置：

- `cozmio/src-tauri/src/screen_memory/storage/reader.rs::pub fn grep_screen()` — 直接对 SQLite + FTS5 跑 SQL JOIN
- `cozmio/src-tauri/src/screen_memory/storage/reader.rs::pub fn read_frame_full()` — SQL 查询 + 字符串拼接
- `cozmio/src-tauri/src/screen_memory/storage/reader.rs::pub fn read_segment_full()` — SQL JOIN + GROUP BY
- `cozmio/src-tauri/src/memory_curator/storage.rs::pub fn grep_md()` — md 目录扫描 + substring
- `cozmio/src-tauri/src/memory_curator/storage.rs::pub fn read_md()` — md 文件读取

**事实**：4 个工具中，3 个是 SQL 包装器，1 个是 md 目录扫描器，1 个是 md 文件读取器。

**待团队讨论的诠释**：这究竟是
- (a) "代码替模型做了 SQL → 工具变成消费层"
- (b) "工具就该这么做，让模型用 SQL 还得让它学 SQL，更糟糕"
- (c) 别的

### 1.3 实测：Silver 派生层目前**不存在**

`docs/superpowers/specs/2026-05-25-bronze-silver-gold-anchor.md` §1 留了 Silver 这一层定义：

> Silver — 机械派生层：从 Bronze 物化出来的视图 / 索引 / 关联。可以删掉重建。**这层不允许出现"语义判断"**。

`spec §7` 已知未知 #1 原话：

> "**Silver 层到底要不要做** — 现在不知道。要看 Gold 层工具（grep/read）直接读 Bronze 模型够不够用。"

也就是说：**Silver 这一层是 spec 留的口子，目前没建**。

### 1.4 实测：6 类 memory 目录全 0 文件，飞轮从未真转

`%LOCALAPPDATA%\cozmio\memory\{decisions,facts,lessons,open_questions,preferences,procedures}\` 全 0 文件（5/27 13:04 实测）。

`memory_curator/consumption.jsonl` 大量条目是 `abstain` + `model_call_failed` + `consumed_traces=[]` + `actions=[]`。

### 1.5 业界标杆做法（事实，不是观点）

| 项目 | 工具数量 | 事实底是什么 | agent 怎么读 |
|---|---|---|---|
| **Claude Code** (Anthropic) | 6 个：Read / Write / Edit / Bash / Grep / Glob | 文件系统 | read 工具读 .md / .py / .ts / .json |
| **Hermes Agent** (Nous Research, 90k stars) | 70+ tools 但 toolset 化（一次只看一组） | MEMORY.md / USER.md / SKILL.md / 文件系统 | read 工具读 .md |
| **Cline** (300k+ users) | 8 个：read_file / write_to_file / replace_in_file / list_files / search_files / execute_command / browser_action / use_mcp_tool | 文件系统 | read_file 读 .md |
| **Aider** (40k+ stars) | git + 文件 | git 仓库 | 读 git 跟踪的文件 |
| **LangChain Deep Agents** | filesystem-backed memory | 文件系统 | read / write / ls 文件 |

**共同点**：所有顶尖 agent 产品**都把"事实底"暴露成"文件系统"**，工具是文件原始操作（read / write / grep）。**没有一个**把 SQLite 包装成专用工具暴露给模型。

### 1.6 Cozmio 的 spec 自己锁死的事

来自 `world-anchor.md §6.3`：

> "在场不能用'工具调用'伪装。**此刻 + 不久前 必须在第一秒注入，不能'懒加载'**。反例：在 system prompt 里写'如果你想知道当前窗口请调 grep_screen' — 这是让模型自己去召唤世界，等于没有世界。"

这条 spec 本身就在说"不要用工具去召唤世界"。但当前的 4 工具实际上**就是让模型用工具召唤世界**。

---

## 2. 我（文档作者）观察到的可能矛盾

把上面 6 条事实拼起来，得到一组**可能的矛盾**（请团队判断是不是真矛盾）：

| 现有事实 | 现有事实 | 可能矛盾点 |
|---|---|---|
| world-anchor §6.3 说"工具不能召唤世界" | 4 个工具都是数据库查询包装 | 工具的实际作用 = 让模型召唤世界 |
| Silver 是 spec 留的口子未实施 | 6 类 memory 目录全 0 文件 | Gold 层依赖 Silver 派生但 Silver 没做，所以 Gold 也长不出来 |
| 所有顶尖 agent 工具都对文件系统 | Cozmio 工具对 SQLite | Cozmio 偏离了顶尖路线，但没说明为什么必须偏离 |
| world-anchor §3.2 说"在场 = 第一秒已经有事实底" | recall 召回时 inject 的是 INDEX.md（小） + 4 工具描述 | 第一秒注入的不是事实底，是工具菜单 |

**这些矛盾是真的还是表面的？团队需要讨论。**

---

## 3. 一个候选方向（提议，不是结论）

### 3.1 方向描述

**Silver 派生层 = 把 Bronze 自动转成 markdown，让所有 agent 用 read + grep 直接消费**

具体形态举例（不是规定，是为了方便讨论）：

```
~/.cozmio/world/                  ← Silver 层（自动派生，删了能重建）
├── now.md                        ← 此刻在场
├── today.md                      ← 今日叙事
├── windows/2026-05-27/14-00.md   ← 该 30 分钟段
├── segments/<id>.md              ← 每个 segment 一份 md
└── INDEX.md
```

派生规则**纯机械**（符合 Bronze §2 "Silver 不允许语义判断"）：
- 写 segment 时同步派生 .md
- 每 5 分钟重建窗口段 .md
- now.md 每 1 分钟重建

工具层简化为 2 个：
- `read(path)` — 读 `~/.cozmio/world/**/*.md` 或 `~/.cozmio/memory/**/*.md`
- `grep(pattern, path)` — 在子树里 substring 命中

Bronze 不动：db / mp4 / png 仍然存在，但**不在工具表里**（任何想深挖的人 sql / ffmpeg 自己来）。

### 3.2 这个方向**为什么我觉得值得讨论**（理由，不是命令）

| 理由 | 对应事实 |
|---|---|
| 它是 Bronze/Silver/Gold spec §1 字面要求做的事 | 已锁 spec 里 Silver 的定义就是"机械派生" |
| 它对 world-anchor §3.2 第一秒在场是直接落地 | now.md 注入 = 第一秒已经有事实底 |
| 它跟 Hermes / Claude Code / Cline / Aider 路线一致 | §1.5 业界标杆全这么做 |
| 它跟 Curator 飞轮的失败原因（cold start 死锁）正交 | 即使 Curator 永远不工作，Silver 自己派生 .md 也能让 demo 跑起来 |
| 它给"工具就是 read / grep"留了对应的物理形态 | 用户 5/27 自己说"工具就是文件" |

### 3.3 这个方向**有什么代价**（也是事实）

| 代价 | 程度 |
|---|---|
| 需要写一个新 Silver 派生器（fact_stream + screen_memory → .md） | 中等工作量，估计 2-4 周 |
| 派生 .md 是冗余存储 | 小 — markdown 比 sqlite 还省（OCR 文本而已） |
| 跟当前已派出的 plan（`2026-05-27-curator-evolution-and-bootstrap-plan.md`）的 RP-3 冲突 | 需要召回 RP-3，RP-1 + RP-2 不冲突 |
| recall_agent 工具表要改造 4→2 | 需要新一份 implementation plan |
| 跟 `recall-agent-loop-tool-fault-anchor.md` 已锁 spec 里"4 工具"那条**冲突** | 可能需要 amend 那份 anchor |

### 3.4 这个方向**保留的 known unknowns**（团队要决定的）

1. **派生器写在哪**：fact_stream/runner.rs 同步派生 vs 独立 daemon
2. **now.md 的"最近 30 分钟"具体长什么样**：30 / 60 / 6h ？
3. **派生失败时怎么办**：降级到工具直接读 db ？还是 demo 直接挂 ？
4. **Bronze 的 db / mp4 / png 仍然在，agent 想深挖可以走 sql / ffmpeg — 但工具表里要不要留"逃生口"**（例如保留 read_segment_full 给深挖用）？
5. **Silver 派生周期是多久**：1 分钟 / 5 分钟 / 实时 ？
6. **memory/ 6 类目录跟 world/ 是并列还是嵌套**？
7. **跨设备 / 跨用户**：Silver 是不是只在本机生效，还是要同步 ？

---

## 4. 替代方向（同等严肃，不是反例）

### 4.1 替代方向 A：保持 4 工具不动，只补 now.md 单文件

**核心**：不改工具表。Silver 派生只生成 `now.md` 一份，inject 在 system prompt 里。

**优势**：改动最小，已派的 plan 几乎不冲突
**代价**：没解决"工具是消费层"的本质问题，外部 agent（Claude Code / Hermes）仍然需要 SQL / ffmpeg
**谁会推这个方向**：希望最小风险渐进改造的人

### 4.2 替代方向 B：完全不做 Silver，押注 Curator 飞轮把 6 类目录填满

**核心**：相信 Curator 一旦真跑起来（已派 plan 的 RP-1 bootstrap 解决 cold start 死锁），6 类 memory 目录的 .md 文件会够 demo 用。Silver 层不做。

**优势**：架构最简洁，只有 Bronze + Gold 两层
**代价**：完全依赖 Curator 飞轮 — 但 Curator 当前 abstain 率极高，且 Gold 层 .md 是 curator 决定写不写的，**没法保证连续 30 分钟一定有产物**
**谁会推这个方向**：相信 Curator 飞轮能 work、希望少建一层抽象的人

### 4.3 替代方向 C：保持现状，先把 4 工具 cargo check + 实测跑通

**核心**：当前 mainline-wiring-fixes 6 commit 还没 M3 实跑验证，先跑一次 cozmio.exe 30 min 看 4 工具到底能不能用。如果能用 = 不需要 Silver。

**优势**：避免在没数据时做架构决策
**代价**：可能一周后跑出来发现仍然 raw stream + matches=[]，再回来重做 Silver
**谁会推这个方向**：希望先有数据再决策的人

### 4.4 替代方向 D：把工具暴露成 MCP server，让外部 agent 自己选

**核心**：Cozmio 不再决定"模型该看什么形状的世界"。把当前 4 工具 + 未来可能加的工具全部暴露成 MCP server。模型用 Claude Code / Cursor / Hermes 自己决定哪个工具好用。

**优势**：不预设工具好坏，让市场决定
**代价**：MCP 协议本身在演化中；外部 agent 跑起来都需要 SQL 拼接，仍然不友好；Cozmio 自己的 recall_agent 还是用本地 4 工具，问题没消失
**谁会推这个方向**：希望"产品决定权交给生态"的人

---

## 5. 我（文档作者）的真实倾向 + 它的脆弱性

**我倾向 §3 提的方向**（Silver 派生层 + 工具收口到 read+grep）。

**但这个倾向有 3 个脆弱性**，团队需要拷问：

### 5.1 脆弱性 1：我可能误读了 Claude Code 的批判报告

报告说"缺 Silver"，但 Claude Code 是**外部 agent**。它觉得"缺 Silver"可能因为它**不是 Cozmio 内部 agent**。Cozmio 自己的 recall_agent 通过 4 工具拿到结构化数据可能反而更好用。

**怎么验证这条**：让 recall_agent 真跑一次，看它对 4 工具的真实反馈（cozmio.log 看模型 abstain / 0 token stop 的实际频率）。

### 5.2 脆弱性 2：业界标杆未必适合 Cozmio

Hermes / Claude Code / Cline 都是**代码 agent**或**通用 agent**。Cozmio 是**屏幕事实 agent**。屏幕事实有结构（窗口 / 进程 / 时间 / OCR 区域），强行扁平化成 markdown 可能丢信号。

**怎么验证这条**：派生一份 windows/14-00.md 给真实模型读，对比模型读 SQL 输出 vs 读 .md 输出的精度差异。

### 5.3 脆弱性 3：我可能讨好了用户

用户在对话里说过"两个工具读和写"、"md 是用户和模型沟通的桥梁"、"工具就是文件"。我提的方向**字面对应这 3 句话**。这可能不是因为它对，是因为我在**讨好用户**。

**怎么验证这条**：团队中有没有人能站在反方提"现在的 4 工具就是对的"、"Silver 层是过度抽象"、"做这件事浪费 4 周但收益不明确"。如果能说服我，方向就是错的。

---

## 6. 团队讨论建议清单（不是议程）

如果团队决定讨论这份文档，下面是可能要回答的问题（不是必须回答）：

### 关于方向选择
- 我们要不要做 Silver 层？做的话是 §3 描述的形态还是别的？
- 工具数量要不要从 4 收到 2？还是保持 4 但加 Silver 派生？
- 是先做 Silver 还是先实测当前 4 工具？

### 关于取舍
- 我们能接受 Curator 飞轮再延迟 4 周（先做 Silver）吗？
- 我们能接受 `recall-agent-loop-tool-fault-anchor.md` 锁的"4 工具"被 amend 吗？
- 我们能接受**外部 agent**（Claude Code / Hermes）也走 read+grep + Silver 这套吗？

### 关于风险
- Silver 派生层失败时（写崩 / 派生器死）影响多大？
- 派生 .md 跟 db 不一致时怎么办？
- 用户卸载重装时 Silver 怎么重建？

### 关于路径
- 如果做 Silver，最小可验证版本（MVP）是什么？
- 如果不做，当前已派 plan（curator-evolution-and-bootstrap）的 RP-3 要不要保留？
- 团队成员里谁能反方推一次？

---

## 7. 状态机

| 状态 | 触发 |
|---|---|
| **Draft（当前）** | 文档作者起草，给团队 review |
| **Discussed** | 团队讨论过，记录了不同意见 |
| **Adopted** | 某个方向（§3 / §4.1 / §4.2 / §4.3 / §4.4 / 别的）被确认，作者把它升级成正式 spec |
| **Rejected** | 所有方向都被否决，原因记录在 §8 |
| **Superseded** | 别的更高级别 spec 取代本讨论 |

---

## 8. 团队反馈记录区（讨论时填）

```
Date: ____
讨论者: ____
观点: ____
事实证据: ____
最终方向: ____
```

---

## 9. 不在范围内（明确说明）

- 本文档**不修改**任何已锁 spec（world-anchor / bronze-silver-gold / mainline-wiring / recall-agent-loop-tool-fault / no-code-synthesized-language）
- 本文档**不要求**任何代码改动
- 本文档**不替代**已派 plan（loop-completion / mainline-wiring-fixes / curator-evolution-and-bootstrap / existential-prompt）
- 本文档**不否决**当前 4 工具架构（仅观察 + 提议）
- 本文档**不强制**讨论时间表

如果团队决定讨论后什么都不做，本文档归档到 `docs/archive/`，状态变 Rejected。

---

## 10. 附录：相关引用（合规释义）

### 10.1 Claude Code 批判报告原话（合规释义）

来自 `2026-05-27-cozmio-world-critique-report.md`，作者是 Claude Code 在用户机器上扫完 `%LOCALAPPDATA%\cozmio` 后的反应。每条引述均控制在 30 词以内：

- "你写得比你活得好"（§1 一句话总评）
- "理论世界是存在论，现实世界是档案学"（§2.2）
- "Gold 层最难看的地方：名义上存在，实际上近乎空壳"（§4.1）
- "你的世界底座对'立即理解'不友好"（§3.3）
- "你现在有 Bronze，但缺一个真正好用的 Silver"（同 §1.1 已引述）

### 10.2 业界产品文档原话（合规释义）

- **Anthropic**（*Seeing like an agent*, 2026-04-10）："Most importantly, Claude was given this context instead of finding the context itself."（反对 RAG 注入式架构）
- **LangChain Deep Agents**（2025-12 文档）："Memory makes filesystem-backed memory first class: agent reads and writes memory as files."
- **Hermes Agent docs**（2026-05）："agent reads memory directly instead of relying only on vector search"

### 10.3 用户原话（对话记录）

- "我所有的文件就是文件，所有的记忆就是文件，他读了不就好了吗？"
- "md 和页面是用户和模型沟通的桥梁，这就是为什么那么多家 agent 公司都去使用 md 文件"
- "程序化是留给内容的"
- "工具就是消费层"

---

文档作者：主 agent
审阅状态：等待团队 review
反馈通道：直接编辑 §8 团队反馈记录区
