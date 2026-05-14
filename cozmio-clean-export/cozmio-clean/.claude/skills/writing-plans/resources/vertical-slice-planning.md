# Vertical Slice Planning

计划必须按用户可见闭环切，不按技术模块切。

## 错误拆法

按技术模块拆分会导致每个 slice 不知道用户最终看到什么：

- registry
- IPC
- CSS
- parser
- storage

## 正确拆法

按用户可见闭环拆分，每个 slice 必须包含：

### Slice 结构

- **用户可见结果**：用户在哪个页面看到什么
- **涉及文件**：具体的文件路径
- **数据来源**：数据从哪来（不是技术实现，是数据来源）
- **验证方式**：如何验证这个 slice 完成了
- **不做什么**：明确这个 slice 不包含什么

### 示例

**Slice 1: 空状态让用户理解这是任务会话中心**
- 用户可见：打开页面，显示空状态引导
- 涉及文件：`PracticeDashboard.js`
- 数据来源：`get_pending_outputs` IPC
- 验证：空状态显示正确文字，无假数据
- 不做：不包含实际 execution panel

**Slice 2: 确认任务后生成 session**
- 用户可见：点确认按钮，状态变为 running
- 涉及文件：`relay_bridge.rs`, `confirmation_flow.rs`
- 数据来源：`PendingConfirmationInfo` → `RelayDispatchRequest`
- 验证：relay log 显示 session created
- 不做：不包含 result 回传

**Slice 3: session detail 展示 timeline**
- 用户可见：展开 session，看到 timeline
- 涉及文件：`executor_session_registry.rs`
- 数据来源：`RelayExecutionInfo` → frontend state
- 验证：timeline 显示真实 events
- 不做：不包含 session 关闭逻辑

---

## 切片原则

1. **每个 slice 有独立的用户可见结果**
2. **每个 slice 可单独验证**
3. **slice 之间通过数据来源连接，不是通过技术模块**
4. **不做什么要明确**，避免 scope creep
