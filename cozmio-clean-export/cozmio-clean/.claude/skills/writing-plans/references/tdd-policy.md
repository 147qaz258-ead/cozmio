# TDD Policy

TDD（测试驱动开发）不是默认计划结构。本文档定义何时使用 TDD，何时使用 runtime evidence。

## TDD 启用条件

TDD 仅在以下条件**同时成立**时使用：

1. **行为确定性**：输入输出稳定，可直接断言，不依赖外部模型或人工判断
2. **测试可重复**：失败和通过状态都能稳定复现，无随机性
3. **验证直接**：测试能直接证明需求，不是为了迎合实现临时编造
4. **成本合理**：测试编写成本低于其他验证方式

## TDD 适用场景

| 场景 | 适用原因 |
|------|---------|
| 工具函数、纯计算 | 输入确定，输出稳定 |
| API 接口层 | 请求响应格式固定，可断言 |
| 数据转换 / 序列化 | 输入输出结构明确 |
| 配置解析 | 已知输入，已知预期输出 |
| 协议解析 | 消息格式固定，可二进制造假 |
| 基础组件（logger、config loader） | 不依赖外部状态 |

## TDD 不适用场景

以下场景**不以 TDD 为主**，改用 runtime evidence：

| 类型 | 场景 | 替代验证方式 |
|------|------|------------|
| `model_output_validated` | judgment / abstain / reasoning | 样本集 + rubric + 日志证据 |
| `desktop_ui_runtime` | 可见行为、状态同步 | 截图 + 录屏 + 人工可见路径 |
| `hardware_runtime` | 设备连通性、systemd | journalctl + 进程列表 + 网络 trace |
| `execution_trace` | 链路完整性 | trace 文件 + 日志链 |
| `model_call` 集成 | 模型调用 | 样本验证 + ERROR = FAIL 检查 |
| 多轮 agent 行为 | agent 对话 / 决策 | 执行 trace + 人工评审 |
| 投资人 demo | 真实可见效果 | 可见状态 + 真实数据流 |

## TDD 降级场景

即使在 `deterministic_software` 类型中，以下情况也不以 TDD 为主：

- **异步时序**：涉及 tokio 任务、channel、future 的代码，测试无法稳定覆盖时序
- **外部依赖**：依赖真实文件系统、网络、数据库的代码，用 mock 验证无意义
- **多进程交互**：涉及子进程、spawn、exec 的代码，单元测试无法覆盖

## 计划中的 TDD 结构（仅适用场景）

若确定使用 TDD，计划结构如下：

```markdown
- [ ] 步骤1：编写失败的测试用例

```rust
#[test]
fn test_feature() {
    assert_eq!(function(input), expected);
}
```

- [ ] 步骤2：运行测试确认失败

执行命令：`cargo test test_feature -- --nocapture`
预期结果：失败，提示 "assertion failed"

- [ ] 步骤3：编写最简实现代码

```rust
fn function(input) -> Output { expected }
```

- [ ] 步骤4：运行测试确认通过

执行命令：`cargo test test_feature -- --nocapture`
预期结果：通过

- [ ] 步骤5：提交代码

```bash
git add src/lib.rs tests/feature_test.rs
git commit -m "feat: 添加 feature"
```
```

## 计划中的 Runtime Evidence 结构（非 TDD 场景）

若使用 runtime evidence，计划结构如下：

```markdown
- [ ] 步骤1：确认硬件连通性

执行命令：`ssh pi@box 'journalctl -u cozmio-box-worker -n 50'`
预期证据：
- systemd service active
- worker log contains "worker_id=box-001"
- no "Connection refused" errors

- [ ] 步骤2：验证 inference task 路由

执行命令：`ssh pi@box 'curl http://127.0.0.1:8080/health'`
预期证据：
- HTTP 200
- response contains "model_name"

- [ ] 步骤3：记录 trace

确认 relay log 中包含完整链路：
context_bundle → inference task → worker receive → model call → payload_text
```

## 混合场景

一个计划可以同时包含 TDD 部分（确定性软件）和 runtime evidence 部分（硬件链路）。

```markdown
## Plan Structure

### Part A: deterministic_software（TDD 适用）
- Relay registry 模块
- Worker reconnect 逻辑

### Part B: hardware_runtime（runtime evidence）
- 树莓派 worker 在线
- 真实 llama.cpp 调用
```

## 自我审查清单

- [ ] 我是否确认当前场景满足 TDD 四个启用条件？
- [ ] 如果不满足 TDD，验证方式是否改成了 runtime evidence？
- [ ] 对于 `model_output_validated` 类型，是否有 ERROR = FAIL 的明确标注？
- [ ] 对于 `hardware_runtime` 类型，是否有 journalctl / systemd 证据要求？
- [ ] 对于 `desktop_ui_runtime` 类型，是否有截图 / 录屏证据要求？