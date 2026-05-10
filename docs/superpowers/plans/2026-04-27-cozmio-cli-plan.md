# cozmio-cli 统一 CLI 工具实施方案

> **智能执行体须知**：本方案以运行效果、验证资产和飞轮写回为中心。默认不含代码示例。

## 1. Flywheel Context

- active task: COZMIO-CLI（新建统一 CLI，覆盖所有子系统）
- current phase: Plan
- latest verification: `verification/last_result.json` — 短时上下文模块 H2 完成
- blocker: 无
- next expected step: 方案批准后执行 H1（创建 cozmio-cli crate）

## 2. Goal

新建 `cozmio-cli` crate，提供单一 CLI 入口覆盖 window / model / relay / memory / config / run / status 全部子系统，供开发调试和运维使用。

## 3. Product Type

- type: `deterministic_software`
- core risk: 代码正确性、跨 crate 接口兼容性、cargo build 通过
- verification style: `cargo build` + 实际命令执行输出校验

## 4. Global Roadmap

| Phase | 目标 | 依赖 | 验收意图 |
|-------|------|------|---------|
| H1 | 创建 cozmio-cli crate + window/model 子命令 | — | `cargo build -p cozmio-cli` 通过 |
| H2 | relay / memory / config 子命令 | H1 通过 | relay dispatch 可达、memory search 有输出 |
| H3 | run / status 子命令 | H2 通过 | `run --once` 输出 judgment，`status` 显示主应用状态 |

## 5. Scope

### In（本次包含）

- 新建 `cozmio-cli` crate，加入 workspace members
- `window capture` — 调用 `cozmio_core::capture_all()`，输出 JSON
- `window list` — 枚举所有顶层窗口，输出表格
- `model