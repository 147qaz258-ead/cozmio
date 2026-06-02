# Cozmio Stage 1 修正落地计划：通用工具、上下文压缩、子 Agent 隔离

日期：2026-05-31

输入 spec：
- `docs/superpowers/specs/2026-05-31-stage1-context-compression-and-world-agent-design.md`
- `docs/superpowers/specs/2026-05-31-agent-loop-methodology.md`
- 旧模块激活详见 `docs/superpowers/specs/2026-05-31-legacy-module-activation-design.md`
- 更细实施顺序详见 `docs/superpowers/plans/2026-05-31-stage1-detailed-activation-plan.md`

## Current Truth

- 早先 Stage 1 文档已删除，避免继续指导实现者做字段化复盘卡、页面锚点卡、专用业务工具。
- 当前 Cozmio 已有通用 `read / grep / glob` 方向。
- Recall chat loop 已修过一层：final assistant message 要进入 history，工具不是最终回答。
- `cozmio_stage1_targets.md` 里的目标可以作为产品愿景，但里面的状态词和输出格式不能直接变成代码 schema。
- 旧模块有大量可编译代码，但不能直接恢复旧主动系统。

## RP-0：删除字段化 Stage 1 设计影响

**Current Truth**
- 早先文档提出过 `page_anchor_card`、`recap_card`、`flow_candidate`、`skill_draft` 等字段化概念。

**Implementation Shape**
- 静态扫描 docs 和后续代码，禁止这些名字进入实现计划和代码。
- 保留“自然语言复盘 / Markdown skill”作为产品表达，不作为 schema。

**Key Path**

```text
docs/specs -> docs/plans -> implementation
  -> scan forbidden stage1 field protocols
```

**Acceptance Evidence**
- `verification/scan_stage1_no_field_protocols.ps1` exit 0。

## RP-1：World / Session 文件统一为 Agent 可读文本

**Implementation Shape**
- 保持 Bronze/Silver 机械事实。
- 增加或修复 `world/sessions/<id>.jsonl` 和对应 `world/sessions/<id>.md`。
- Markdown 只写事实流，不写语义判断。

**Key Path**

```text
fact_stream + screen_memory
  -> world projector
  -> current.md / days.md / sessions.md
  -> read/grep/glob
```

**Acceptance Evidence**
- 运行 20 分钟后有 fresh `world/sessions/*.md`。
- `grep` 可以命中窗口标题、OCR 词、文件名。
- semantic boundary scan pass。

## RP-2：通用上下文压缩

**Implementation Shape**
- 参考 Claude Code compact：旧消息、工具结果、世界事实压缩为普通 Markdown summary。
- 压缩文件只服务继续对话，不作为业务字段。
- 压缩边界写 transcript。

**Key Path**

```text
long conversation / large world context
  -> compact trigger by token budget
  -> model text-only summary
  -> memory/session/<id>.md
  -> next prompt includes summary
```

**Acceptance Evidence**
- 超预算会生成 `memory/session/<id>.md`。
- transcript 出现 compact boundary。
- 下一轮回答能引用 summary 内容。

## RP-3：子 Agent / background task 隔离

**Implementation Shape**
- 提供 `agent` 或 `task` 工具。
- 子 Agent 默认独立 transcript。
- 主会话收到最终文本 summary 或输出文件路径。
- UI 显示 subagent running/completed，可打开 transcript。

**Key Path**

```text
main agent decides broad search needed
  -> agent tool
  -> subagent transcript jsonl
  -> final result text/file path
  -> main agent final answer
```

**Acceptance Evidence**
- 子 Agent 大量工具调用不进入主 history。
- 主 UI 可见 subagent 状态。
- 子 Agent 完成后主 Agent 继续最终回答。

## RP-4：通用 Markdown Skill

**Implementation Shape**
- 用户可以让模型写 `skills/*.md`。
- Skill 文件是普通 Markdown。
- UI 只提供编辑整个 Markdown 文件，不拆字段。
- 后续 Recall 通过 `grep/read/glob` 读取 skill。

**Key Path**

```text
assistant suggests reusable markdown
  -> user confirms
  -> write skills/<name>.md
  -> later grep/read hits it
  -> assistant references it naturally
```

**Acceptance Evidence**
- 保存一个 `skills/*.md`。
- 下一轮用通用工具命中该文件。
- 回答不依赖 schema 字段。

## RP-5：旧模块审计，不直接激活

**Implementation Shape**
- 对旧模块逐个标记：可复用事实能力 / 必须废弃语义能力 / 需要重写。
- 优先审计 `memory_compaction.rs`、`daily_dream.rs`、`prompt_context/`。
- 不恢复 `decision_queue`、`task_context_protocol`、`shadow_mode` 的语义状态机。

**Acceptance Evidence**
- 生成 `docs/superpowers/audits/2026-05-31-legacy-agent-modules-audit.md`。
- 每个旧模块都有复用 / 禁用 / 重写结论。

## RP-6：UI 渲染 message stream

**Implementation Shape**
- UI 渲染通用消息类型：assistant text、tool use、tool result、subagent status、file link、error、compact boundary。
- 不渲染业务字段。
- 模型写 Markdown 就原样渲染。

**Acceptance Evidence**
- tool/subagent/file/error 都有可见 chrome。
- 没有任何 `recap_card` / `page_anchor` 字段解析。

## 执行顺序

1. RP-0 删除字段化影响。
2. RP-1 world/session 可读文件。
3. RP-2 通用上下文压缩。
4. RP-6 message stream UI。
5. RP-3 子 Agent 隔离。
6. RP-4 Markdown Skill。
7. RP-5 旧模块审计并择优复用。

详细执行以 `2026-05-31-stage1-detailed-activation-plan.md` 为准：其中把 context bundle builder 单独前置到 RP-2，再接 context compactor。

## 完成标准

- `verification/last_result.json` 记录每个 RP 的命令和产物。
- `feature_list.json` 反映实际状态。
- `claude-progress.txt` 写下一轮交接。
- 代码里不出现 Stage 1 字段化协议。
- M1 / M2 / M3 齐全后才算接入主线。
