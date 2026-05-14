# RP Implementation Plan Template

本文件定义 Tier 2 锁定计划的完整文档格式。

## RP-X 格式（修复项 / 实现项）

每个可交付单元写成 RP（Repair Item）：

```markdown
### RP-1: {标题}

**文件**: `path/to/file.rs:line`
**当前真相**: {当前实现是什么，引用实际代码行号}
**修改为**: {可直接照抄的代码骨架}
**验证**: {具体测试函数 + 关键断言}
**事实依据**: {哪几个文件/行号证明这个改法是对的}
**状态**: 已锁定 ✓
```

## Current Truth 必须包含

```markdown
## Current Truth

- files inspected:
  - `path/to/file.rs:line` — 当前实现
  - `path/to/file2.rs:line` — 当前实现
- existing entry points:
  - `fn function_name()` at line ~X — 签名和位置
- existing runtime path:
  - 数据流：谁调用谁 → 谁调用谁 → ...
- **已知不一致**（如有）:
  - `compute_vector_score` 有两个版本（完整版 at commit A，stub 版 at commit B）
```

## Implementation Shape

**不写高层步骤描述，写代码骨架：**

```markdown
## Implementation Shape

### RP-1: {标题}

**文件**: `src-tauri/src/competition.rs:line`
**当前真相**:
```rust
// 当前代码 at line ~220
fn compute_vector_score_for_candidate(candidate: &MemoryCandidate, db: &Database) -> f32 {
    1.0  // STUB: 从未调用 embed_provider
}
```

**修改为**:
```rust
fn compute_vector_score(
    query_embedding: &[f32],
    candidate: &MemoryCandidate,
    db: &Database,
    embed_provider: &dyn EmbeddingProvider,
) -> Option<f32> {
    // 1. 从 candidate.embedding_ref 加载向量
    // 2. 计算 cosine similarity
    // 3. 返回 Some(score)
}
```

**验证**: `cargo test -p cozmio_memory -- compute_vector_score`
**事实依据**: `embed_provider.rs:15` trait 定义；`competition.rs:220` stub 位置
**状态**: 已锁定 ✓
```

## 关键路径追踪

对于有调用链路的任务，必须追踪数据流：

```markdown
## Key Path Tracing

调用链：compete_candidates(note, candidates, token_budget)
  → note.content_text + note.window_title
    → embed_provider.embed()  ← 谁调用？计划必须写明
    → query_embedding: Vec<f32>
  → compute_vector_score(query_embedding, candidate, db, embed_provider)
  → cosine_similarity → f32

**缺失链路**：query_embedding 从哪来？当前计划没有写。
→ 这是计划缺口，不是 implementer 的问题。
```

## Risk → Detection 映射

```markdown
## Risk → Verification Mapping

| Risk | 验证命令 | 预期结果 |
|------|---------|---------|
| 向量模型未就绪导致竞争退化 | `cargo test -p cozmio_memory -- compute_vector_score` | vector_score 非 1.0 |
| token budget 约束失效 | `cargo test -p cozmio_memory -- token_budget` | 截取后总 token ≤ budget |
```

## 口子词扫描

扫描以下信号词，一旦出现说明计划还没锁住：

- `需确认`、`待定/TBD`、`复用或重定义`、`参考 xxx 模式`
- `大概是`、`应该在`、`大概在`
- `探索`、`研究`、`确认`、`检查`（在实现步骤中）
- `...`（示例中的省略号）

发现口子词 → 必须关掉或明确化，不能留白。

## 自我审查清单

### A. 执行者是否还需要判断？

- [ ] 执行者不需要再决定 helper 放哪
- [ ] 执行者不需要再决定测哪一层
- [ ] 执行者不需要自己推导等待顺序
- [ ] 执行者不需要自己探索数据流从哪里来

### B. 真相检查

- [ ] 文件、函数、字段、类型都在仓库里确认过（有行号）
- [ ] 示例代码没有凭空编造字段名
- [ ] import 来源已锁死

### C. 关键路径检查

- [ ] 调用链路的每个节点都写了"谁调用谁、数据从哪来"
- [ ] 缺失的链路已标记为"计划缺口"（不是 implementer 问题）

### D. 验证检查

- [ ] 验收标准是可执行测试，不是自然语言愿景
- [ ] 测试入口与计划承诺层级一致
- [ ] 每个 risk 都有对应的验证命令

### E. 口子词扫描

- [ ] 没有 `需确认/TBD/复用或重定义/大概/...`
- [ ] 所有模糊表述都已明确化

### F. 冻结检查

- [ ] 所有 RP 状态都是"已锁定 ✓"
- [ ] 没有"探索"、"研究"等探索性动词在实现步骤中
