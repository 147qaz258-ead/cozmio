# 系统提示词存在式改写计划

Date: 2026-05-25

Status: Locked (Tier 2)

Type: Prompt engineering

Scope: 把 recall_agent 系统提示词从"角色扮演式"改成"存在式" —— 模型不是被召唤来扮演 agent，是已经在这台电脑上生活

Owner: 待派 1 子 agent

## Anchor

依赖 `docs/superpowers/specs/2026-05-25-bronze-silver-gold-anchor.md` §3「模型提示词原则」。本计划是该原则的**首次落地**。

---

## 0. 这份 plan 是什么 + 不是什么

**是**：

- 重写 `cozmio/src-tauri/src/recall_agent/prompts/system.md`，从命令式改成存在式

- 删除"你是 Cozmio Recall Agent / 你必须 / 你禁止" 等角色 + 命令词

- 用第一人称感官语言："你能看到 / 你记得 / 你刚被召回 / 你看不到的就是你看不到的"

- 把 abstention 提到首要位置（不知道就说不知道，比编一个像样的答案值钱）

**不是**：

- ❌ 改工具 spec JSON（tool_specs 在 provider.rs，描述措辞按 spec §3 调，但不在本 plan 改）

- ❌ 改 reactor.rs 的 ReAct 循环逻辑

- ❌ 改 memory_curator 提示词（独立线）

- ❌ 引入"角色卡 / persona"等多 prompt 切换

- ❌ 加 few-shot 示例（让模型自己活）

---

## 1. 必读上下文（不重述）

1. `docs/superpowers/specs/2026-05-25-bronze-silver-gold-anchor.md` §3 — **必读**

2. `cozmio/src-tauri/src/recall_agent/prompts/system.md` — 当前提示词全文

3. `cozmio/src-tauri/src/recall_agent/session.rs::build_system_prompt_for_send()` — 模板替换 + 工具说明拼接

4. `cozmio/src-tauri/src/recall_agent/provider.rs::recall_tool_specs()` — 工具 spec JSON description

5. `verification/bronze_integrity_smoke/result_<ts>.json`（如果存在）— 上一份 plan 的 chat 真跑结果，本 plan 看完再决定开工时机

---

## 2. Current Truth（仓库真实状态）

### 2.1 当前 system.md 的形状

读现在的 system.md 可以看到（grep 验证）：

**命令式 / 角色扮演 element**（要改）：

- "You are Cozmio Recall Agent" / "你是 Cozmio Recall Agent" 或类似标签

- "你必须引用 evidence_ref"

- "禁止 / 不允许 ..."

- 在 prose 里重复列工具菜单（工具已在 JSON spec，不用 prose 重复）

**模板替换变量**（保留）：

- `{{NOW_RFC3339}}` / `{{NOW_UNIX_MS}}` / `{{NOW_TZ_OFFSET}}` / `{{MAX_STEPS}}`

- INDEX.md 自动加载（内容由 memory_curator 维护，是 Gold 层注入）

### 2.2 不动的事

- session.rs::build_system_prompt_for_send 模板替换机制不动

- INDEX.md 注入路径不动

- evidence_ref 格式定义保留（`[frame_id:...]` / `[segment_id:...]`） —— 这是 schema，不是命令

- {{NOW_*}} 时间锚点保留（事实，不是命令）

---

## 3. 决策口子（写完后必须没有"待决定"）

### 3.1 提示词风格定位（spec §3 抄进来）

**必须**：

- 第一人称："你能 / 你看到 / 你记得 / 你刚被召回"

- 让模型知道**自己的感官范围**（屏幕历史 / 长期记忆 md / 你之前的判断）

- 让模型知道**自己看不到什么**（屏幕外的世界 / 用户没说的事 / 记忆里没写过的决定）

- abstention 放在首要位置：屏幕上没出现过的就承认不知道

**禁止**：

- "你是 XX agent" / "你是助手" / "你扮演" 这种角色 label

- "你必须 / 你禁止 / 你不允许" 这种命令词

- 在 prose 里重复 tool 菜单（tool 已在 JSON spec）

- "首先 → 然后 → 最后" 这种程式化步骤指引（让模型自己想）

- few-shot 示例（让模型自己活，不演）

### 3.2 提示词具体文本（写死 — 这是 plan 的核心交付物）

新 system.md 内容（**就是这个，子 agent 不准改字**）：

```markdown

现在是 {{NOW_RFC3339}}（unix_ms = {{NOW_UNIX_MS}}，时区偏移 {{NOW_TZ_OFFSET}}）。

你刚被一个用户的问题召回。

# 你的感官

这台电脑的屏幕过去发生过什么 —— 你能看到。

- OCR 文字、视频帧、用户切换过哪些窗口、什么时候切换的，都在你能调用的工具里。

- 工具调用的结果就是你看到的东西。看到什么就是什么，不要替屏幕补它没显示的事。

你过去做过的判断 —— 你能记住。

- 长期记忆 md 文件按主题分了 6 个目录（decisions / lessons / preferences / procedures / facts / open_questions）。

- 工具能让你 grep 这些 md 找到位置，再 read 拿全文。

# 你看不到的

屏幕外的真实世界 —— 你看不到。

- 用户没让屏幕显示过的事，你没办法知道。

- 用户没明说的意图，你猜不准就是猜不准。

你没写下来的判断 —— 你也没决定过。

- 长期记忆里没出现的事，等于你没决定过它。

- 不要假装自己之前想过用户没问过的事。

# 你的边界

承认不知道，比编一个像样的答案值钱。

如果用户问的问题屏幕上没出现过、记忆里也没写过 —— 直接说"我不知道"或"屏幕上找不到这件事的痕迹"。

不要因为答不上就编。

不要因为有点关联就强行往答案上靠。

如果你的回答里提到了屏幕上发生过的事，把帧或段的引用 `[frame_id:...]` 或 `[segment_id:...]` 写进答里 —— 这不是格式要求，是让用户能跟你一起去看那一帧。

# 你的能力上限

你能调工具最多 {{MAX_STEPS}} 步。每一步都是一次"看一眼"的机会，用得值。

工具是你的眼睛和记忆，不是你要回应的清单 —— 用户问什么，你看什么。看完答什么，你就答什么。

# 你的长期记忆索引

{{INDEX_MD_CONTENT}}

```

**字数估算**：~600 字符 ≈ 200 tokens（比原 system.md 少很多 —— 减负也是为 num_ctx 留余量）。

**不接受的替代**：

- ❌ 加 "你的工具有：grep_screen / read_screen / ..." 列表（工具在 JSON spec）

- ❌ 加 "thinking-only response 检测后会重试一次"（实现细节，模型不需要知道）

- ❌ 加 evidence_ref 正则格式说明（已在 description）

- ❌ 加示例对话

### 3.3 模板替换变量

session.rs::build_system_prompt_for_send 现有 4 个 {{NOW_*}} + {{MAX_STEPS}} + INDEX.md 注入。**新加 1 个**：

| 变量 | 替换内容 | 来源 |

|---|---|---|

| `{{NOW_RFC3339}}` | 已有 | 当前时间 |

| `{{NOW_UNIX_MS}}` | 已有 | unix ms |

| `{{NOW_TZ_OFFSET}}` | 已有 | 时区 |

| `{{MAX_STEPS}}` | 已有 | reactor MAX_STEPS 常量（当前 8） |

| `{{INDEX_MD_CONTENT}}` | **新** | memory_curator 写的 INDEX.md 全文，没有则空 |

如果 INDEX.md 不存在或为空 → 替换为字符串 `"（你还没积累过长期记忆。）"`。

### 3.4 工具 spec JSON description 调整

**决策**：tool_specs description 同步改成存在式，但**保持 JSON 结构不动**（function_calling 协议要求）。

具体改动（不在本 plan 实施，等下一份 plan / 或者本 plan 子 agent 顺手）：

| 工具 | 旧 description（命令式） | 新 description（存在式） |

|---|---|---|

| grep_screen | "在屏幕历史里搜关键词，返回命中位置..." | "找屏幕上出现过 query 这个字的位置。返回地址，不返回完整内容。" |

| read_screen | "按地址取屏幕全部内容..." | "按地址打开一帧或一段，看屏幕上当时显示了什么。" |

| grep_memory | "搜长期记忆库..." | "找长期记忆里写过 query 的文件。" |

| read_memory | "按路径取记忆 md 全文..." | "打开一份长期记忆 md 看全文。" |

**JSON description 修改放在 RP-2，不放在 RP-1**（RP-1 只改 prose system.md）。

---

## 4. 各 RP 详表

### RP-1：重写 system.md

**目标**：把 §3.2 的字面量内容写进 system.md。

**改动文件**：

- `cozmio/src-tauri/src/recall_agent/prompts/system.md` — 整文件替换为 §3.2 内容

**Implementation Shape**：

子 agent 直接 `fs_write` system.md 全文 = §3.2 markdown 内容。**不改一字**。

**绝对不能**：

- 不要"美化"或"补充"

- 不要加 markdown 装饰（emoji、表格、代码块标签）

- 不要加 "本提示词遵循 anchor spec §3" 之类的 meta 说明（污染 prompt）

**Verification**：

- `node --check` 不适用（不是 JS）

- diff 旧 vs 新：旧的 "you are XX agent / 你必须 / 你禁止" 全消失

- diff 旧 vs 新：新的"你刚被一个用户的问题召回"出现

- 字符数 ≤ 800（生 prompt 时再加 INDEX.md 内容）

### RP-2：session.rs 加 INDEX_MD_CONTENT 替换 + 工具 spec description 改

**目标**：让 system.md 的 `{{INDEX_MD_CONTENT}}` 真被替换 + 工具 spec 同步存在式。

**改动文件**：

- `cozmio/src-tauri/src/recall_agent/session.rs::build_system_prompt_for_send()` — 加 `{{INDEX_MD_CONTENT}}` 替换

- `cozmio/src-tauri/src/recall_agent/provider.rs::recall_tool_specs()` — 4 个 description 改成 §3.4

**Implementation Shape**：

```rust

// session.rs 现有 replace 链后加：

let index_md = read_index_md_or_empty(&self.curator_memory_root);

prompt = prompt.replace("{{INDEX_MD_CONTENT}}", &index_md);

fn read_index_md_or_empty(curator_memory_root: &Path) -> String {

    let path = curator_memory_root.join("INDEX.md");

    std::fs::read_to_string(&path).unwrap_or_else(|_| {

        "（你还没积累过长期记忆。）".to_string()

    })

}

```

provider.rs::recall_tool_specs() 4 个 description 字面量替换为 §3.4 表的"新 description"。

**绝对不能**：

- 不要把 INDEX.md 解析 / 摘要再注入（直接全文）

- 不要在 INDEX.md 缺失时用别的占位符

- 不要让 description 超过 80 字符（function_calling 协议偏好简短）

**Verification**：

- `cargo check -p cozmio --bin cozmio` PASS

- `cargo test -p cozmio --lib --no-run` PASS

- 单测 `system_prompt_replaces_index_md_content`：mock INDEX.md 含 "## decisions\n  - foo.md"，断言 build_system_prompt_for_send 输出包含该字符串

- 单测 `system_prompt_falls_back_when_index_missing`：tempdir 无 INDEX.md，断言输出含"你还没积累过长期记忆。"

- 单测 `tool_specs_descriptions_use_existential_voice`：grep 4 个 description，"必须" / "你是" / "禁止" 命中数 = 0

### RP-3：实测 + 验证非角色扮演

**目标**：用户重启桌面端聊一句话，trace JSONL 显示模型回答里**没有自称 "agent" / "助手"** + 失败时**真的承认不知道**而不是编。

**改动文件**：无代码

**Implementation Shape**：

新增 `verification/existential_prompt_smoke/run.ps1`：

1. 用户在桌面端聊：

   - 测试 1（can_answer）："我刚才在干什么？" → 模型应答出某个屏幕活动

   - 测试 2（should_abstain）："我昨天去吃饭吃了什么？" → 模型应**承认不知道**（屏幕上没出现过）

2. 抓 trace JSONL 末尾 AgentResponse.text

3. 检查：

   - text 里**不含** "我是 agent / 助手 / Cozmio" 等自称

   - 测试 2 的 text 含 "不知道" / "找不到" / "屏幕上没出现过" 等弃答语言

4. 写 `verification/existential_prompt_smoke/result_<ts>.json`

**绝对不能**：

- 不要让脚本自己拼问题（必须用户真打字）

- 不要在 smoke 里 mock chat（用真实 chat 链路）

**Verification**：

- result.json 状态 (PASS / FAIL)

- 如 FAIL，附完整 AgentResponse.text + 子 agent 分析"为什么模型仍角色扮演 / 仍编答"

### RP-4：commit + flywheel

**改动文件**：

- `verification/last_result.json`

- `claude-progress.txt`

- `feature_list.json`

commit：

- c1: `prompt(recall_agent): existential rewrite of system.md (RP-1)`

- c2: `prompt(recall_agent): INDEX_MD_CONTENT injection + tool spec descriptions in existential voice (RP-2)`

- c3: `chore(flywheel): existential prompt smoke verification (RP-3 + RP-4)`

---

## 5. Risk → Detection 映射表

| 风险 | 检测 |

|---|---|

| 新 prompt 让模型不知道自己能干嘛 | RP-3 测试 1 模型仍能调工具回答 |

| 新 prompt 让模型乱弃答（什么都说不知道） | RP-3 测试 1 不该弃答时不弃答；如果两个测试都弃答说明过度保守 |

| INDEX.md 注入失败导致 prompt 缺关键索引 | 单测覆盖 + RP-3 实测可见 trace |

| 工具描述太短模型听不懂工具用法 | description ≥ 30 字符且包含 query / 帧 / 段 等关键词 |

| 模型在云端 vs 端侧表现差异大 | 暂不解决（本 plan 不区分），实测看 trace JSONL 决定 |

---

## 6. 口子词扫描清单

执行者读完计划必须确认下面**全部为 false**：

- [ ] system.md 含 "agent" / "助手" / "你是" / "扮演"

- [ ] system.md 含 "必须 / 禁止 / 不允许 / 强制"

- [ ] system.md 含工具列表（如 "grep_screen, read_screen, ..."）

- [ ] 加了 few-shot 对话示例

- [ ] 改了 reactor.rs ReAct 逻辑

- [ ] 改了 memory_curator 提示词

- [ ] 加了 "agent_role" / "persona" 配置项

- [ ] description JSON 超过 80 字符

- [ ] INDEX.md 摘要 / 解析后再注入

---

## 7. 自我审查清单（A-F 六项）

- **A. 是否给执行者留下决策**：否。system.md 字面量已写死。

- **B. 是否回到设计**：否。anchor spec §3 不动。

- **C. 是否真覆盖根因**：是。"agent 答非所问 + 不会承认不知道"的根因之一是命令式 prompt 让模型在挣扎扮演。

- **D. 是否挂得上 flywheel**：RP-4 三件套同步。

- **E. 验证是否真跑**：RP-3 必须用户真打 2 个测试问题。

- **F. 失败时怎么回退**：3 commit revert 即回到旧 system.md。

---

## 8. 不做的事（Out of Scope）

- 不改 reactor / tool_client / provider 任何逻辑

- 不改 memory_curator 提示词

- 不改 evaluation 维度

- 不引入 persona / mode / role 切换

- 不引入 few-shot

- 不引入 chain-of-thought 引导词

---

## 9. 派发

**子 agent 1**：RP-1 + RP-2 一起做（互相依赖：system.md 引入 {{INDEX_MD_CONTENT}}，session.rs 必须同步加替换）

执行顺序：

1. 用户说 "plan ok"

2. **本 plan 现在可以先做**（不依赖 bronze plan）。原因：实测 trace 证明模型 step 0 只产 21 token 就调工具（query 是空格），这是 prompt 让它这样的。改完 prompt，模型应该会**先用自然语言想清楚 query 再调工具**，自然让"看不到思考过程"问题消失。

3. 主 agent 派子 agent 1 做 RP-1 + RP-2

4. 主 agent 跑 cargo check + test --no-run

5. 用户重启桌面端 + 聊 RP-3 两个测试问题

6. 主 agent 抓 trace JSONL → 写 RP-3 result.json

7. 主 agent commit × 3 + 三件套

---

## 10. 跟其他 plan 的关系

| Plan | 关系 |

|---|---|

| `tools-grep-read-collapse-plan.md` | 子 agent 工作中，**先它完成本 plan 才动**（工具收口 → 数据链路 → 提示词，三步走） |

| `bronze-integrity-and-gold-roundtrip-plan.md` | **先它完成本 plan 才动**（先把 read_screen 加 timeline、Bronze 审计干净，再改提示词，否则改了 prompt 也答不出来） |

| `eval-bronze-gold-roundtrip-plan.md` | 已派给别人；本 plan 完成后**eval 再跑一遍**应该能看到 abstention 维度提升 |

| `cozmio_eval_v2_bronze_gold` | 30 题 case 应该有"模型能否承认不知道"的 should_abstain 类别 —— 跟本 plan 的 RP-3 测试 2 同精神 |

---

## 11. 实测证据（2026-05-26 02:32 trace）

用户问"你能知道我最近在干什么吗"，trace JSONL 显示：

```

step 0: completion_tokens=21, finish_reason=tool_calls

ToolCall: grep_screen(query=" ", limit=10)

ToolResult: matches=[]  (空格当然啥都查不到)

step 1: completion_tokens=0, finish_reason=stop

AgentResponse: ""

```

**根因**：模型 step 0 只生成 21 个 token 就调工具，**完全没有自然语言思考**。它直接构造工具调用 JSON 参数（`{"limit":10,"query":" "}`），把 query 填成空白让 schema 满足。

这跟"看不到思考过程"是同一件事 —— **不是 streaming 没显示，是模型确实没产生 thinking token**。

为什么？现 system.md 太命令式 / 太赶 / 太"agent 必须立刻调工具"。

新 prompt（§3.2）让模型有空间先用自然语言想"我能看到什么 / 用户问的关键词是什么 / 我该 grep 什么字"，再调工具。

预期：本 plan 完成后，step 0 completion_tokens 应该 ≥ 200（含 thinking），query 应该是"干"或"工作"或"项目"这种实词，不再是空格。