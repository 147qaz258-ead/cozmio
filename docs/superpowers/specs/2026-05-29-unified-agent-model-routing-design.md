# Unified Agent Model Routing Design

Date: 2026-05-29
Status: Draft
Type: Agent 系统型（代码侧统一模型路由工作流，不让模型自治选 provider）
Scope: 桌面端 `cozmio/src-tauri/` 的配置结构、provider 工厂、agent 路由解析、运行时日志与状态展示

Anchors:
- `docs/superpowers/specs/2026-05-27-world-anchor.md`
- `docs/superpowers/specs/2026-05-25-bronze-silver-gold-anchor.md`
- `docs/superpowers/specs/2026-05-27-no-code-synthesized-language-fix-design.md`
- `docs/superpowers/specs/2026-05-26-mainline-wiring-anchor.md`

---

## 0. 这份 design 是什么

这份 design 不是“再加几个配置字段”，而是把 Cozmio 里**所有 agent 的模型调用入口**统一成一个代码工作流：

```text
agent_name
  → route resolver
  → resolved route snapshot
  → provider factory
  → actual request
  → runtime log / state surface
```

目标不是提升“可配置性”本身，而是消灭当前已经暴露出来的**单一事实源断裂**：

- 启动日志显示 `qwen3-vl:4b + ollama=http://localhost:11434`
- 实际请求却发到 `gemini-3-flash-preview + http://127.0.0.1:8317/v1/chat/completions`

这说明当前系统至少把“模型调用事实”拆散在了多个地方。只增加配置项不会修复这种分裂，反而会把分裂扩大成配置漂移。

---

## 1. 产品类型识别

**产品类型：Agent 系统型**

理由：
- 改动对象不是单一 UI，也不是单个 provider client
- 涉及多个 agent（`recall_agent` / `memory_curator` / `main_loop` / 后续 agent）
- 涉及配置解析 → provider 工厂 → 运行时行为 → 日志 / 状态面板的一致性链路
- 这是一条 Agent 主线基础设施，而不是一个 isolated feature

因此必须先锁架构，再讨论实施计划。

---

## 2. Reframing 讨论记录

### 当前 framing（用户原方案）
- “将项目中全部的 agent 模型调用方交由设置控制”
- “我可以在配置文件中注册，全部内容可以配置，agent 也可以配置”

### 隐含假设
- 问题的核心是“还不够可配置”
- 每个 agent 都需要直接配置 provider / model / endpoint / api key / timeout
- 只要把字段暴露出来，不一致问题就会自然消失

### 盲区
- 如果每个 agent 全自由配置，新的主问题会变成**配置漂移**
- 当前 bug 的根因不是“不能配”，而是**显示值 / 解析值 / 实际请求值没有单一事实源**
- 直接暴露更多字段，只会让这种分裂从代码层扩散到配置层

### 替代 framing A：统一模型路由表（选定）
- 核心：不是让每个 agent 各自配一套 provider 细节，而是维护**统一 route registry**，每个 agent 只引用 route 名称
- 优势：单一事实源最强；避免配置漂移；最适合修当前的 provider 不一致
- 代价：比“直接每 agent 配字段”多一层抽象

### 替代 framing B：全局默认 + 少量 override
- 核心：大多数 agent 走全局默认，仅少数 agent 允许 override
- 优势：最简单，维护成本最低
- 代价：灵活性较弱；不适合未来 agent 增长

### 替代 framing C：每个 agent 全自由配置
- 核心：每个 agent 直接写 provider / model / endpoint / timeout
- 优势：最灵活
- 代价：最容易配置漂移；最不利于修复“日志值 ≠ 实际请求值”

### 决策
选定 **A：统一模型路由表**。

原因：当前的核心问题不是自由度不足，而是事实源分裂。route registry 能把“配置值 / 解析值 / 实际请求值 / 日志值”压回同一个对象。

---

## 3. 形状选择

**形状：B（工作流）**

不是 C 带工具 agent，也不是 D 多 agent。

原因：
- 这里不让模型自己选择 provider
- 不需要多步自治判断
- 路径是稳定的 deterministic 代码流：

```text
agent request source
  → route registry lookup
  → resolved snapshot
  → provider factory
  → actual request
  → runtime log / state emit
```

这是工作流，不是让模型参与路由决策的 agent loop。

---

## 4. Primary User Object

这次设计服务的主对象不是某个单独 agent，也不是设置页某个 tab，而是：

> **Model Route**

一个 Model Route 表示一次模型调用所需的完整事实组合：
- provider 类型
- endpoint
- model
- api key 引用
- timeout
- 可选 provider-specific 选项

agent 不直接持有这些字段，只绑定 route 名称。

---

## 5. 顶层架构

```text
config.json / settings
  → providers registry
  → model_routes registry
  → agent_routes mapping
        ↓
AgentModelRouter::resolve(agent_name)
        ↓
ResolvedRouteSnapshot
        ↓
ProviderFactory::build(snapshot)
        ↓
actual request
        ↓
runtime log / state surface / debug UI
```

### 关键原则
1. **provider registry** 只描述“怎么连”
2. **route registry** 只描述“用哪个 provider + 哪个模型 + 什么 timeout”
3. **agent_routes** 只描述“哪个 agent 用哪条 route”
4. **resolved snapshot** 是唯一的运行时事实源

一旦 snapshot 生成，后续：
- 显示值
- 请求值
- 状态面板值
- debug log 值

都必须来自它。

---

## 6. 配置结构设计

## 6.1 providers：连接能力注册表

```json
{
  "providers": {
    "local_ollama": {
      "type": "ollama",
      "endpoint": "http://localhost:11434"
    },
    "cloud_openai_compat": {
      "type": "openai_compatible",
      "endpoint": "http://127.0.0.1:8317/v1",
      "api_key_env": "COZMIO_CLOUD_API_KEY"
    }
  }
}
```

### 职责
- 只定义“连接方式”
- 避免 route 和 agent 层重复写 endpoint / api key source

---

## 6.2 model_routes：调用模板注册表

```json
{
  "model_routes": {
    "default_fast": {
      "provider": "cloud_openai_compat",
      "model": "gemini-3-flash-preview",
      "timeout_secs": 120
    },
    "local_vision": {
      "provider": "local_ollama",
      "model": "qwen3-vl:4b",
      "timeout_secs": 600
    },
    "local_text": {
      "provider": "local_ollama",
      "model": "qwen3:4b",
      "timeout_secs": 300
    }
  }
}
```

### 职责
- 把 provider + model + timeout 组合成可复用路由
- 多个 agent 可以共享同一路由

---

## 6.3 agent_routes：agent 到 route 的映射

```json
{
  "agent_routes": {
    "recall_agent": "local_vision",
    "memory_curator": "default_fast",
    "main_loop": "default_fast",
    "chat_with_memory": "default_fast"
  }
}
```

### 职责
- agent 只知道 route 名称
- 不直接配置 provider 细节

---

## 6.4 defaults：回退配置

```json
{
  "defaults": {
    "route": "default_fast"
  }
}
```

### 职责
- 未单独配置的 agent 使用默认 route
- 避免 silent weird route

---

## 7. 运行时解析器设计

建议新增两个核心模块：

- `model_route_registry.rs`
- `agent_model_router.rs`

## 7.1 ModelRouteRegistry

### 负责
- 从 config 读取 providers / routes / agent_routes / defaults
- 做结构校验
- 做引用完整性校验

### 不负责
- 不发请求
- 不构造 provider client
- 不做 fallback 推理

### 输出
- `ValidatedRouteRegistry`

---

## 7.2 AgentModelRouter

### 输入
- `agent_name`
- `ValidatedRouteRegistry`

### 输出
- `ResolvedRouteSnapshot`

示意：

```rust
ResolvedRouteSnapshot {
    agent_name: "memory_curator",
    route_name: "default_fast",
    provider_name: "cloud_openai_compat",
    provider_type: "openai_compatible",
    endpoint: "http://127.0.0.1:8317/v1",
    model: "gemini-3-flash-preview",
    timeout_secs: 120,
    source: "explicit_agent_route"
}
```

### 关键约束
这份 snapshot 必须成为：
- provider factory 输入
- 启动日志显示值
- 请求日志显示值
- debug 面板显示值

否则仍然会回到“显示一个、实际请求另一个”的旧问题。

---

## 8. ProviderFactory 改造

当前系统已经暴露出 provider 路由分裂问题，说明多个调用方可能仍在各自拼配置。

### 改造原则
所有 agent 统一走：

```text
build_provider_for_agent(agent_name)
  → resolve(agent_name)
  → ResolvedRouteSnapshot
  → ProviderFactory::build(snapshot)
```

### 禁止
- `recall_agent` 自己读取旧字段后单独构造 provider
- `memory_curator` 自己持有一套 model/provider 选择逻辑
- `main_loop` 使用另一套默认值

这类“局部正确、整体分裂”的代码路径是这次设计的主要打击对象。

---

## 9. 运行时日志设计

每次 agent 发起模型调用前，必须固定输出：

```text
[model_route] agent=memory_curator route=default_fast provider=openai_compatible endpoint=http://127.0.0.1:8317/v1 model=gemini-3-flash-preview timeout=120 source=explicit_agent_route
```

provider 真发请求时，再输出：

```text
[provider_request] agent=memory_curator route=default_fast provider=openai_compatible endpoint=http://127.0.0.1:8317/v1 model=gemini-3-flash-preview
```

### 硬规则
两行必须来自**同一个 resolved snapshot**。

这样才不会再次出现：
- 启动日志写 qwen/ollama
- 实际请求发 gemini/openai-compatible

---

## 10. 状态面板 / Debug Surface

建议增加一个只读状态块：

## 当前模型路由

| Agent | Route | Provider | Model | Endpoint |
|---|---|---|---|---|
| recall_agent | local_vision | ollama | qwen3-vl:4b | localhost:11434 |
| memory_curator | default_fast | openai_compatible | gemini-3-flash-preview | 127.0.0.1:8317/v1 |

### Required UI States
1. **正常态**：显示每个 agent 当前 route snapshot
2. **默认继承态**：明确显示 `source=default`
3. **配置缺失态**：提示 route 不存在 / provider 不存在
4. **连接失败态**：提示 provider request failed（不是 config invalid）

---

## 11. 错误处理

## 11.1 启动时配置错误

如果：
- route 引用不存在 provider
- agent_routes 引用不存在 route
- default route 不存在

### 行为
- 启动即报错
- 明确日志
- 不允许 silent fallback

---

## 11.2 调用时 provider 失败

如果：
- endpoint 不可用
- api key 缺失 / 错误
- timeout
- 5xx

### 行为
- 记为 runtime provider failure
- 错误日志里带 resolved snapshot
- 不允许伪装成“自动换模型成功”

---

## 11.3 Fallback 策略

**第一版不做自动 fallback。**

原因：
- fallback 会重新引入“显示值与实际值分裂”
- 当前首要任务是恢复单一事实源

如果未来要做 fallback，必须显式配置并显式记录：

```json
"fallback_route": "local_vision"
```

并且 runtime 必须打印：

```text
[model_route_fallback] from=default_fast to=local_vision reason=timeout
```

---

## 12. API Key 设计

### 不建议
把 secret 直接写进 route：

```json
"api_key": "sk-xxxx"
```

### 建议
provider 层只引用 secret 来源：

```json
"api_key_env": "COZMIO_CLOUD_API_KEY"
```

### 原则
- secret 不进 repo
- route 不重复承载凭据
- 多 route 可复用一个 provider secret source

---

## 13. 兼容旧配置

当前项目里已有旧字段：
- `provider_type`
- `cloud_endpoint`
- `cloud_model`
- `model_name`
- `model_timeout_secs`

这次不能直接硬砍。

### 兼容策略
如果新 registry 结构不存在，则启动时自动映射成一套 synthetic registry：

```text
legacy config
  → synthetic provider: legacy_default_provider
  → synthetic route: legacy_default_route
  → all agents → legacy_default_route
```

### 目标
- 老用户不炸
- 新用户能逐步迁移
- 单一事实源仍然成立

---

## 14. 模块边界

### 模块 A：Config schema
负责定义：
- providers
- model_routes
- agent_routes
- defaults

### 模块 B：Registry validator
负责：
- 结构合法性
- 引用完整性
- 明确错误消息

### 模块 C：AgentModelRouter
负责：
- `agent_name -> ResolvedRouteSnapshot`

### 模块 D：ProviderFactory
负责：
- 根据 snapshot 构造真实 provider client

### 模块 E：Observability
负责：
- route announce log
- request log
- 状态面板只读显示

### 模块 F：Legacy compatibility
负责：
- 旧配置 → synthetic registry

---

## 15. 代码 vs 模型职责切分

| 代码负责 | 模型负责 |
|---|---|
| provider 注册表 | 不负责 provider 选择 |
| route 注册表 | 正常完成原任务 |
| agent → route 解析 | |
| snapshot 生成 | |
| provider 构造 | |
| endpoint / key / timeout 组装 | |
| 运行时日志与状态面板 | |

这次设计里，**模型完全不参与路由决策**。

---

## 16. 验证场景

### 场景 1：memory_curator 单独走云端
**输入**
- `memory_curator -> default_fast`
- `default_fast -> openai_compatible/gemini/http://127.0.0.1:8317/v1`

**期望输出**
- 启动日志：`agent=memory_curator route=default_fast provider=openai_compatible model=gemini-3-flash-preview`
- 请求日志完全一致

**判断标准**
- 同一轮 run 的 route log 与 provider request log 完全一致

### 场景 2：recall_agent 走本地 ollama
**输入**
- `recall_agent -> local_vision`
- `local_vision -> ollama/qwen3-vl:4b/http://localhost:11434`

**期望输出**
- route log 与 request log 都显示同一值

**判断标准**
- 不再出现“日志说本地，实际请求走云端”

### 场景 3：agent 未单独配置
**输入**
- `agent_routes` 缺少 `main_loop`

**期望输出**
- route log 明确显示 `source=default`

**判断标准**
- 默认继承是显式可见的，不是 silent fallback

### 场景 4：坏 route 引用
**输入**
- `model_routes.default_fast.provider = "missing_provider"`

**期望输出**
- 启动时报配置错误
- 不发请求

**判断标准**
- 有明确错误日志，且运行路径不进入 provider request

---

## 17. Success Picture

### 主路径
1. 用户打开配置文件或设置页，注册两个 provider：本地 ollama、云端 openai-compatible
2. 用户给 `recall_agent`、`memory_curator`、`main_loop` 分别指定 route 名称
3. 用户启动 Cozmio
4. 系统在日志或状态面板中显示每个 agent 当前真实使用的 route / provider / model / endpoint
5. `memory_curator` 触发时，显示与实际请求一致的云端 route
6. `recall_agent` 调用时，显示与实际请求一致的本地 route
7. 用户能明确看到：**显示值与真实请求值一致了**

### 边界场景
- 某个 agent 没单独配置时，系统明确显示它继承了 default route
- route 合法但 endpoint 不可用时，系统显示请求失败，而不是配置错误
- 用户可以通过改 route 名称切换 agent 用模，而不需要改代码

### 失败场景
- route 引用了不存在的 provider → 启动即报配置错误
- provider 需要 api key 但环境变量不存在 → 明确报凭据缺失
- 不允许：
  - 日志显示值与实际请求值分裂
  - silent fallback
  - agent 悄悄改走另一条模型路径

### 不属于这次的
- 自动 fallback 策略
- 按任务语义动态选模
- 让模型自己决定 provider
- 一次 agent run 中途切换 provider

---

## 18. 建议结论

这次不应该做成“每个 agent 全自由写 provider 字段”的配置拼贴系统。

应该做成：

> **统一 route registry + agent_routes + resolved snapshot 单一事实源**

这是当前最适合一刀切掉“显示值 / 解析值 / 实际请求值分裂”的设计。