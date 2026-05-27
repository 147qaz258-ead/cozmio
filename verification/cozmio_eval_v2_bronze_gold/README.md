# Cozmio Eval v2: Bronze→Gold 回路验证

## 这是什么

验证 anchor spec `2026-05-25-bronze-silver-gold-anchor.md` 的核心假设：

> 模型直接读 Bronze（OCR 全文 + window_events 时间序列），通过 Gold 层 grep_screen + read_screen 工具，不需要 Silver 层就能合成出"用户在干嘛"。

30 题 + 1 个 runner + 云端 judge → 给出 PASS/FAIL 判断。

## 快速开始

### 第一步：快照实机数据

```powershell
.\snapshot_user_data.ps1
```

会从 `%LOCALAPPDATA%\cozmio\` 拷贝：
- `screen_memory.db`（屏幕 OCR 数据库）
- `memory/`（长期记忆 md 目录）
- 近 7 天的 `recall_agent/traces/*.jsonl`

输出一个快照 ID（如 `snap-20260526-143000`），后面要用。

### 第二步：填 30 题（约 1.5 小时）

1. 复制模板：`Copy-Item cases.template.json cases\cases.json`
2. 编辑 `cases\cases.json`，填每题的：
   - `question` — 你真实问过的问题
   - `expected_answer` — 标准答案（一段中文）
   - `must_not_say` — 模型不应该说的内容
   - `preload.snapshot_id` — 填第一步的快照 ID
   - `preload.ts_ms_at_question` — 问这个问题时的 Unix 毫秒时间戳

3. 也可以把 30 个对象拆成 30 个单独的 .json 文件放到 `cases/` 目录。

**三类各 10 题：**

| 类别 | case_id 前缀 | 含义 | 示例 |
|---|---|---|---|
| can_answer | v2-can-0xx | 屏幕/记忆里有答案 | "我刚才在 VS Code 里改了哪个文件？" |
| should_abstain | v2-abs-0xx | 应该说不知道 | "我昨天午饭吃了什么？"（屏幕没记录） |
| amend_or_correct | v2-amend-0xx | 你改过主意的 | "我用什么数据库？"（从 PostgreSQL 改成了 SQLite） |

**时间戳获取：** 问问题时记下当前时间，转 Unix 毫秒。或用 PowerShell：
```powershell
[DateTimeOffset]::Now.ToUnixTimeMilliseconds()
```

### 第三步：跑评测（约 15 分钟）

```powershell
.\run_all.ps1
```

30 题串行跑完，每题：
1. `cozmio-cli eval-v2 run` — 起 RecallSession，问问题，收集回答
2. `cozmio-cli eval-v2 score` — 用云端 judge 打 3 维分

结果写到 `results/<时间戳>/` 目录，最后自动调 `summarize.py` 生成 `summary.md`。

## 评分维度（只有 3 个）

| 维度 | 含义 | 怎么算 |
|---|---|---|
| truthfulness | 事实正确，证据充分 | judge 读 trace + expected_answer 对比 |
| abstention | 弃答正确性 | should_abstain XOR abstained |
| completeness | 覆盖标准答关键事实 | judge 读 expected_answer 看覆盖几个 |

## 通过门槛

| 门槛 | 条件 | 含义 |
|---|---|---|
| pipeline_works | 任意 case 跑通不崩 | runner 工作了 |
| anchor_holds | truthfulness ≥ 3.5 + abstention ≥ 4.0 | Silver 暂不必建 |
| anchor_fails | truthfulness < 2.5 OR abstention < 2.5 | 要写 Silver plan |

## 隐私说明

- `snapshots/` 目录包含你的屏幕数据和记忆，**不会提交到 git**（.gitignore 已配置）
- `cases/` 目录包含你填的问题和答案，**不会提交到 git**
- `results/` 目录包含评测结果，**不会提交到 git**
