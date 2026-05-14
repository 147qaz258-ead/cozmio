# 产品类型矩阵

产品类型不是二元判断，而是矩阵。同一个计划的不同 Phase 可以属于不同类型。

## 类型定义

| 类型 | 核心风险 | 典型验证方式 |
|------|---------|-------------|
| `deterministic_software` | 代码正确性、Bug、集成 | cargo build、单元测试、集成测试 |
| `model_output_validated` | 模型幻觉、abstain、grounding | 样本集、rubric、日志证据 |
| `desktop_ui_runtime` | UI 可见行为、状态同步 | 截图、录屏、人工可见路径 |
| `hardware_runtime` | 硬件连通性、设备状态、systemd | journalctl、进程列表、网络 trace |
| `execution_trace` | 链路完整性、数据流经过各节点 | trace 文件、日志链、payload 验证 |
| `documentation_only` | 文档完整性、一致性 | 人工审查 |

## 识别方法

### 关键词判断

| 关键词倾向 | 类型 |
|-----------|------|
| "功能"、"模块"、"接口"、"API" | `deterministic_software` |
| " judgment"、"abstain"、"模型判断"、"输出质量" | `model_output_validated` |
| "截图"、"视觉"、"窗口"、"界面" | `desktop_ui_runtime` |
| "设备"、"串口"、"GPIO"、"systemd"、"journalctl" | `hardware_runtime` |
| "链路"、"trace"、"context_bundle"、"payload" | `execution_trace` |
| "文档"、"README"、"注释" | `documentation_only` |

**注意**：一个计划可能包含多个类型。例如"H1 硬件接入 + 模型调用 + Relay trace"同时包含 `hardware_runtime`、`model_output_validated`、`execution_trace`。

### 无法判断时

按主要风险选择最接近的类型，并在计划中注明。

## 验证方式差异

| 类型 | 验证重点 | 不适用的验证方式 |
|------|---------|----------------|
| `deterministic_software` | 构建通过、测试通过 | 不能只靠截图/录屏 |
| `model_output_validated` | 输出内容有效（非 ERROR） | 不能只靠 cargo build |
| `desktop_ui_runtime` | 可见状态正确 | 不能只靠日志 |
| `hardware_runtime` | 设备在线、服务运行 | 不能只靠模拟请求 |
| `execution_trace` | 数据流经过各节点 | 不能只靠单节点验证 |
| `documentation_only` | 内容完整性 | 不需要构建或运行 |

## ERROR = FAIL

对于 `model_output_validated` 类型：
- 输出包含 `[ERROR]` 前缀 → 任务失败，立即停止
- 不得将 ERROR 输出当作 PASS

## 类型标注示例

```markdown
## Product Type

- type: hardware_runtime + execution_trace
- core risk: 设备 relay 链路完整性
- verification style: journalctl + ss trace
```

## 自我审查清单

- [ ] 类型是否正确反映了核心风险？
- [ ] 验证方式是否与类型匹配？
- [ ] 一个计划内不同 Phase 是否使用了合适的类型标注？