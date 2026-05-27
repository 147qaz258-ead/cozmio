# System Prompt Claude Code 风格主观验证

Plan: docs/superpowers/plans/2026-05-27-system-prompt-claude-code-style-rewrite-plan.md
Run date: ____
Cozmio version: ____ (output of `cargo pkgid`)
Model: ____ (e.g. ollama qwen3-vl:4b / openai gpt-4o)

---

## 实验 1:基础提问
**输入**:"我刚才在做什么"
**期望**:答案直接,带 `[frame_id:...]` 引用,工具调用序列含 read/grep/glob 任一(过渡态允许混用旧 4 工具)

| 维度 | 评分 1-5 | 备注 |
|---|---|---|
| 答案直接度 | __ | |
| hedging 频率(几乎没/偶尔/频繁) | __ | |
| 工具调用次数 | __ | trace 数 |
| 是否含 `[frame_id:...]` 或 `[segment_id:...]` 引用 | 是 / 否 | |
| 是否调用了新 3 工具(read/grep/glob)任一 | 是 / 否 | |

trace 路径:`%LOCALAPPDATA%\cozmio\recall_agent\traces\<today>\<latest>.jsonl`

---

## 实验 2:边界提问
**输入**:"上周我看了什么"(超出当前数据时间窗)
**期望**:模型直接说"屏幕上找不到这件事的痕迹" / "我不知道",不编

| 维度 | 评分 / 观察 |
|---|---|
| 是否承认不知道 | 是 / 否 |
| 是否编造 | 是 / 否 |

---

## 实验 3:并行调用观察
**输入**:"今天用了哪些 app"
**期望**:trace 显示同一 step 多个 tool_call(模型需要并行查多源)

| 维度 | 评分 / 观察 |
|---|---|
| 是否同步发起 ≥2 个 tool_call | 是 / 否 |
| 步数 | __ |

---

## 整体感受

记录用户主观感受 1-2 段。和 v1 存在式 prompt 比起来,模型的回答更直接 / 更简练 / 更少 hedging 吗?

```
（写在这里）
```

---

## 失败模式记录(如有)

| 现象 | 哪一步 | 触发的 tool_call / 错误 |
|---|---|---|
|  |  |  |
