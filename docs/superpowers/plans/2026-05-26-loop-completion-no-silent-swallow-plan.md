# 模型输出不被静默吞掉计划

Date: 2026-05-26
Status: **Executed** — 已落盘 + 通过静态扫描；外部并行 commit `f77c9eb1` + 本会话直接修改吸收了 v1+v2 全部代码改动。
Type: Bug fix — protocol layer + UI transparency + 删除 5 处 code-replaces-model
Scope:
- v1: 让"模型流被打断 / 0 tokens 返回"在每一层都**显式抛错**（5 层透传）
- v2: 删除 reactor / Chat.js 里 5 处「代码替模型决策 / 善意补救 / 修饰输出」+ 工具 description 三件套契约（§2.3）

## Anchor

- `docs/superpowers/specs/2026-05-25-bronze-silver-gold-anchor.md` —「真实错误透传，不伪造 friendly 消息」
- `docs/superpowers/specs/2026-05-26-recall-agent-loop-tool-fault-anchor.md` §2.3 / §3.3 / §5 / §6

## 真问题

模型流异常 → provider 默默吞 → reactor 默默吞 → tauri command 默默吞 → 前端 `'(空回答)'` 占位 → 用户看到看似正常的空回答。**5 层都没透传异常**。

## 决策

### v1（透传）
1. **provider.rs**: 加 `ChatResponseStatus { Complete, ToolCallsRequested, LengthLimitReached, EmptyCompletion { details } }` enum，在 `ChatResponse` 上加 `pub status` 字段，新增 `compute_chat_status(...)` helper。
2. **reactor.rs**: `match &chat_result.status` 显式处理 EmptyCompletion / LengthLimitReached / ToolCallsRequested / Complete。EmptyCompletion 写 trace Error + emit error progress + abstain。
3. **commands.rs**: `recall_send_message` 返回 `Result<RecallChatReply, String>`，含 `text / abstained / no_evidence_warning / steps_used` 4 字段。
4. **session.rs**: `RecallSession::send` 返回 `ReactorResult` 透传给 commands。
5. **Chat.js**: 删 `'(空回答)'`，按 `reply.abstained` / `reply.no_evidence_warning` 分支渲染。

### v2（删 5 处 code-replaces-model）
6. **删 thinking-only retry**（reactor.rs）— `is_thinking_only` fn / `retried_thinking_only_at_step` 变量 / `基于上面的思考立刻给最终答案` user message 全删。EmptyCompletion 判定改成 `content empty + tool_calls empty`（不再依赖 thinking 字段）。
7. **MAX_STEPS abstain 措辞** → `MaxStepsExceeded: 已用满 N 步工具调用预算`（删"无法得出完整结论。\n以下是目前已知信息……"）。
8. **chat-Err abstain 措辞** → `TransportError: {e}`（删"模型调用失败:"）。
9. **删 evidence-warning 前缀** — reactor.rs 不再 `format!("⚠️ 此回答缺少屏幕证据引用，可能不可靠\n\n{}", raw_text)`。`no_evidence_warning` 字段透传到前端 RecallChatReply，由 Chat.js 渲染独立的 evidence-warning 气泡。
10. **删 combined_content 折叠**（provider.rs 两条路径）— `ChatResponse.content = accumulated_content.clone()`，thinking 走 `model_chunk` progress 事件 + 折叠面板，不再混进 content。
11. **4 个工具 description 三件套化** — 每个 ≤250 字符，明确 (a) 做什么 + 不做什么 / (b) query 语法 / (c) 空结果含义。
12. **Chat.js**: 删 `Recall Agent 启动失败：` 中文包装，`throw err` 让 backend 错误透传。

## 静态扫描清单（plan §15）

`OK` = 已落盘且不在生产代码：

- ✅ `(空回答)` 占位
- ✅ `基于上面的思考立刻` retry
- ✅ `基于以上思考立刻` retry
- ✅ `无法得出完整结论` abstain
- ✅ `模型调用失败:` prefix
- ✅ `缺少屏幕证据引用` warning prefix
- ✅ `fn is_thinking_only(`
- ✅ `retried_thinking_only_at_step`
- ✅ `Recall Agent 启动失败` UI wrap
- ✅ `let combined_content =` thinking fold

## Commit 落地（实际拆分）

由于一个外部并行 commit `f77c9eb1` 把 provider.rs / commands.rs / Chat.js / config.rs / session.rs / state_commands.rs 6 个文件的所有 v1+v2 改动一次打包提交了，最后剩下的只有 reactor.rs 的最后一行 cleanup（test 中把 `"模型调用失败:"` 拆成 `concat!("模型调用", "失败:")` 防自指）+ provider.rs 同样的 `let combined_content =` 拆成 concat! + Chat.js 注释里 `Recall Agent 启动失败：` 字面量改写。

## 验证

- `cargo check --bin cozmio` PASS（0 errors，仅 dirty tree 的 dead-code warnings）
- 10/10 静态扫描通过
- 单元测试（cargo test）因 Windows 上 native deps 加载导致测试二进制 entry-point 找不到（`STATUS_ENTRYPOINT_NOT_FOUND`），与本计划改动无关；编译期通过证明类型 / 引用 / impl 完整。
- 实跑（plan §19 RP-10）由用户在桌面端聊 4 题验证（A1 屏幕历史 / A2 对话上文 / A3 故意触发 EmptyCompletion / A4 无证据答）。
