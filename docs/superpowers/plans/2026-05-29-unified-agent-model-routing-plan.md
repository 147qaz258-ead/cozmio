# Unified Agent Model Routing — Implementation Plan

Date: 2026-05-29
Spec: `docs/superpowers/specs/2026-05-29-unified-agent-model-routing-design.md`
Tier: 2 (多模块 + 配置 schema + provider 工厂 + 运行时日志 + 状态面板)

---

## Flywheel Bootstrap

- `claude-progress.txt`: 存在，当前焦点是 Memory Compression Flywheel + Phase 1/2 diagnostics
- `feature_list.json`: 存在，113+ features
- `verification/last_result.json`: 存在，最近是 phase2_ocr_worker_diagnostics

---

## 0. 当前代码真实状态（已读已验证）

### 配置结构（`config.rs`）
- 平铺字段：`provider_type`, `ollama_url`, `model_name`, `cloud_endpoint`, `cloud_api_key`, `cloud_model`, `model_timeout_secs`, `text_model_timeout_secs`, `consolidation_model_name`, `curator_model_name`
- `Config::load()` 从 `~/.cozmio/config.json` 读取
- 无 `providers` / `model_routes` / `agent_routes` / `defaults` 结构

### Provider 工厂（`recall_agent/provider.rs:349-390`）
- `create_provider(config)` → `create_provider_with_source(config, "recall_agent")`
- 按 `config.provider_type` 分发：`"ollama"` → `OllamaChatProvider`，`"openai_compatible"` → `OpenAICompatibleProvider`
- 所有 agent 共享同一个 Config，无 per-agent 路由

### 调用方分布
| 调用方 | 文件:行 | 路径 |
|---|---|---|
| recall_agent session | `session.rs:127` | `create_provider(config)` |
| memory_curator | `main.rs:733` | `create_provider_with_source(&cfg, "memory_curator")` |
| main_loop | `main_loop.rs:580-582` | `ModelClient::new(call_config)` — 走自己的 `/api/generate` 路径 |
| warmup | `session.rs:284` | `OllamaChatProvider::new(...)` 硬编码 |
| health_check_chat | `state_commands.rs:853` | `OllamaChatProvider::new(...)` 硬编码 |
| memory consolidation | `memory_consolidation/runner.rs` | 通过 ModelClient |
| chat_with_memory | `chat_commands.rs:69` | `create_provider(ProviderType::FastEmbed)` — embedding，不走 chat |

### 已存在的事实源分裂症状
- `main.rs:750-752` 日志 `starting trigger loop (model={}, ollama={})` 打印的是 `cfg.model_name` + `cfg.ollama_url`
- 但实际 provider 可能走 `openai_compatible` + `cloud_endpoint`
- `session.rs:133-138` trace 写 `model: &config.model_name` — 如果走 cloud，这也不对
- `session.rs:146-150` 有一段 ad-hoc 判断：`if provider_type == "openai_compatible" && !cloud_model.is_empty()` 用 `cloud_model`

### 不存在的模块
- `model_route_registry.rs` — 不存在
- `agent_model_router.rs` — 不存在
- `ResolvedRouteSnapshot` — 不存在
- `ValidatedRouteRegistry` — 不存在

---

## 1. Acceptance Evidence（Success Picture 翻译）

### 主路径 → 验收证据
- **画面**："用户打开配置文件注册 provider + 给 agent 指定 route → 启动 → 日志/面板显示一致的 route/provider/model/endpoint"
- **证据**：
  - 命令：`cargo check -p cozmio --lib && cargo check -p cozmio --bin cozmio` exit 0
  - 命令：`cargo test -p cozmio --lib --no-run` exit 0
  - 命令：`pwsh -NoProfile -ExecutionPolicy Bypass -File verification/scan_model_route_registry.ps1` exit 0（新增静态扫描）
  - 文件证据：`config.json` 可含 `providers` / `model_routes` / `agent_routes` / `defaults` 结构
  - 日志证据：cozmio.log 出现 `[model_route] agent=memory_curator route=default_fast provider=openai_compatible endpoint=http://127.0.0.1:8317/v1 model=gemini-3-flash-preview timeout=120 source=explicit_agent_route`
  - 日志证据：`[provider_request]` 行与 `[model_route]` 行的 provider/model/endpoint 完全一致
  - M1：master 有此次改动的 commit
  - M2：`main.rs` 真 spawn 了 model_route_registry 初始化
  - M3：cozmio.log 出现 `[model_route]` 行

### 边界场景 → 验收证据
- **画面**："某个 agent 没单独配置时，系统明确显示它继承了 default route"
- **证据**：
  - 日志：`[model_route] agent=main_loop route=default_fast ... source=default`
  - 单测：`agent_model_router::resolve` 对未配置 agent 返回 `source=default`

- **画面**："route 合法但 endpoint 不可用时，系统显示请求失败，而不是配置错误"
- **证据**：
  - 日志：`[provider_request] agent=recall_agent ... error=connection_refused`
  - 不出现 "配置错误" 日志

- **画面**："用户可以通过改 route 名称切换 agent 用模"
- **证据**：
  - 修改 `agent_routes.recall_agent = "default_fast"` 后重启
  - 日志：`[model_route] agent=recall_agent route=default_fast ...` 从 `local_vision` 变为 `default_fast`

### 失败场景 → 验收证据
- **画面**："route 引用了不存在的 provider → 启动即报配置错误"
- **证据**：
  - 日志：`[model_route_registry] ERROR: route "default_fast" references unknown provider "missing_provider"`
  - cozmio.exe 启动后该 agent 不发请求
  - 单测：`ModelRouteRegistry::validate` 返回 `Err(InvalidProviderReference)`

- **画面**："provider 需要 api key 但环境变量不存在 → 明确报凭据缺失"
- **证据**：
  - 日志：`[model_route_registry] ERROR: provider "cloud_openai_compat" requires api_key_env "COZMIO_CLOUD_API_KEY" but env var not set`
  - 单测：`validate` 对缺失 env var 返回 `Err(ApiKeyMissing)`

### 不属于这次的 → 不在验收范围
- 自动 fallback 策略（spec §11.3 明确说第一版不做）
- 按任务语义动态选模
- 让模型自己决定 provider
- 一次 agent run 中途切换 provider
- Settings UI 的 route 可视化面板（本 plan 只加日志，UI 面板单独 plan）

---

## 2. RP 列表

### RP-1：Config schema 扩展 — providers / model_routes / agent_routes / defaults

**Current Truth**
- `config.rs:7-66` Config 结构体有 25+ 平铺字段
- `config.rs:120-150` Default impl 硬编码所有默认值
- `config.rs` 无 `providers` / `model_routes` / `agent_routes` / `defaults` 字段
- `Settings.js:486-489` 只有全局 `provider_type` / `cloud_endpoint` / `cloud_api_key` / `cloud_model`

**Implementation Shape**
```rust
// config.rs — 新增类型

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderConfig {
    pub provider_type: String,  // "ollama" | "openai_compatible"
    pub endpoint: String,
    #[serde(default)]
    pub api_key_env: Option<String>,  // 环境变量名，不存 secret
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelRouteConfig {
    pub provider: String,       // 引用 providers registry 的 key
    pub model: String,
    #[serde(default = "default_route_timeout")]
    pub timeout_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentRoutesConfig {
    #[serde(default)]
    pub routes: HashMap<String, String>,  // agent_name → route_name
    #[serde(default)]
    pub default_route: Option<String>,
}

// Config 新增字段（全部 #[serde(default)]，旧配置不炸）
#[serde(default)]
pub providers: HashMap<String, ProviderConfig>,
#[serde(default)]
pub model_routes: HashMap<String, ModelRouteConfig>,
#[serde(default)]
pub agent_routes: AgentRoutesConfig,
```

**Key Path Tracing**
```
config.json
  → Config::load() serde 反序列化
  → Config.providers / Config.model_routes / Config.agent_routes
  → 传给 ModelRouteRegistry::new(config)
```

**Risk → Detection**
| 风险 | 怎么发现 |
|---|---|
| 旧 config.json 没有新字段，serde 报错 | `#[serde(default)]` 保证向后兼容；单测加载旧格式 config |
| 新字段拼写错误导致 silent default | 单测验证 serde round-trip |
| api_key_env 引用不存在的 env var | RP-2 校验逻辑捕获 |

**口子词扫描** — 无

**Acceptance Evidence**
- [ ] `cargo check -p cozmio --lib` exit 0
- [ ] 单测 `config_loads_old_format_without_new_fields` pass
- [ ] 单测 `config_round_trip_with_new_fields` pass
- [ ] 旧 config.json（无 providers/model_routes/agent_routes）加载不报错

---

### RP-2：ModelRouteRegistry — 结构校验 + 引用完整性

**Current Truth**
- 无 `model_route_registry.rs` 文件
- `recall_agent/provider.rs:349-390` 是唯一的 provider 工厂
- `main.rs:733` curator 走 `create_provider_with_source`
- `session.rs:127` recall 走 `create_provider`

**Implementation Shape**
```rust
// model_route_registry.rs — 新模块

pub struct ValidatedRouteRegistry {
    /// agent_name → ResolvedRouteSnapshot
    routes: HashMap<String, ResolvedRouteSnapshot>,
    /// default route snapshot
    default_route: Option<ResolvedRouteSnapshot>,
}

pub struct ResolvedRouteSnapshot {
    pub agent_name: String,
    pub route_name: String,
    pub provider_name: String,
    pub provider_type: String,
    pub endpoint: String,
    pub model: String,
    pub timeout_secs: u64,
    pub api_key: Option<String>,  // 从 env var 解析出来的实际值
    pub source: RouteSource,
}

#[derive(Debug, Clone)]
pub enum RouteSource {
    ExplicitAgentRoute,
    Default,
}

/// 从 Config 构建 ValidatedRouteRegistry。
/// 校验：
/// 1. 每个 model_route 引用的 provider 必须存在于 providers
/// 2. 每个 agent_routes.routes 引用的 route 必须存在于 model_routes
/// 3. agent_routes.default_route 引用的 route 必须存在于 model_routes
/// 4. 需要 api_key_env 的 provider，env var 必须存在且非空
/// 返回 Err 如果任何校验失败。
pub fn build_registry(config: &Config) -> Result<ValidatedRouteRegistry, Vec<RouteRegistryError>> {
    // 如果 providers 为空 → legacy 兼容路径（RP-5）
    // 否则 → 新路径校验
}
```

**Key Path Tracing**
```
Config (from RP-1)
  → build_registry(&config)
  → ValidatedRouteRegistry
  → resolve(agent_name) → ResolvedRouteSnapshot
  → 传给 ProviderFactory::build(snapshot) (RP-3)
```

**Risk → Detection**
| 风险 | 怎么发现 |
|---|---|
| route 引用不存在的 provider | `build_registry` 返回 `Err(InvalidProviderReference)` |
| agent_routes 引用不存在的 route | `build_registry` 返回 `Err(InvalidRouteReference)` |
| api_key_env 环境变量缺失 | `build_registry` 返回 `Err(ApiKeyMissing)` |
| default_route 引用不存在 | `build_registry` 返回 `Err(InvalidDefaultRoute)` |
| 空 providers 时不走 legacy 路径 | 单测 `empty_providers_falls_back_to_legacy` |

**口子词扫描** — 无

**Acceptance Evidence**
- [ ] `cargo check -p cozmio --lib` exit 0
- [ ] 单测 `build_registry_valid_config` pass
- [ ] 单测 `build_registry_invalid_provider_ref` pass — 返回 `InvalidProviderReference`
- [ ] 单测 `build_registry_invalid_route_ref` pass — 返回 `InvalidRouteReference`
- [ ] 单测 `build_registry_missing_api_key_env` pass — 返回 `ApiKeyMissing`
- [ ] 单测 `build_registry_empty_providers_legacy` pass
- [ ] 单测 `resolve_explicit_agent_route` pass — source = ExplicitAgentRoute
- [ ] 单测 `resolve_default_route` pass — source = Default

---

### RP-3：AgentModelRouter + ProviderFactory 改造

**Current Truth**
- `recall_agent/provider.rs:349-390` `create_provider_with_source` 按 `config.provider_type` 分发
- `session.rs:127` 调 `create_provider(config)` — 不区分 agent
- `main.rs:733` 调 `create_provider_with_source(&cfg, "memory_curator")` — 有 source 但无 per-agent route
- `main_loop.rs:580-582` 用 `ModelClient::new(call_config)` — 走自己的 `/api/generate`，不走 ChatProvider trait
- `state_commands.rs:853` 硬编码 `OllamaChatProvider::new(...)` — 不走工厂

**Implementation Shape**
```rust
// agent_model_router.rs — 新模块

use crate::config::Config;
use crate::model_route_registry::{ResolvedRouteRegistry, ResolvedRouteSnapshot};

pub struct AgentModelRouter {
    registry: ValidatedRouteRegistry,
}

impl AgentModelRouter {
    pub fn new(config: &Config) -> Result<Self, Vec<RouteRegistryError>> {
        let registry = build_registry(config)?;
        Ok(Self { registry })
    }

    /// 解析 agent_name → ResolvedRouteSnapshot
    /// 优先 agent_routes 显式映射，其次 default_route
    pub fn resolve(&self, agent_name: &str) -> Option<&ResolvedRouteSnapshot> {
        self.registry.resolve(agent_name)
    }
}

// provider.rs 改造 — 新增从 snapshot 构造 provider 的路径
pub fn create_provider_from_snapshot(
    snapshot: &ResolvedRouteSnapshot,
) -> Result<Box<dyn ChatProvider>, String> {
    match snapshot.provider_type.as_str() {
        "ollama" => Ok(Box::new(OllamaChatProvider::new_with_source(
            &snapshot.endpoint,
            &snapshot.model,
            snapshot.timeout_secs,
            &snapshot.agent_name,  // request_source = agent_name
        ))),
        "openai_compatible" => {
            let api_key = snapshot.api_key.as_deref()
                .ok_or("api_key missing for openai_compatible provider")?;
            Ok(Box::new(OpenAICompatibleProvider::new(
                &snapshot.endpoint,
                api_key,
                &snapshot.model,
            )))
        }
        other => Err(format!("unknown provider type: {}", other)),
    }
}
```

**Key Path Tracing**
```
Config
  → AgentModelRouter::new(&config)
  → router.resolve("memory_curator")
  → ResolvedRouteSnapshot
  → create_provider_from_snapshot(&snapshot)
  → Box<dyn ChatProvider>
  → 传给 curator / recall / main_loop
```

**Risk → Detection**
| 风险 | 怎么发现 |
|---|---|
| main_loop 不走新路由（仍用 ModelClient 直接构造） | 静态扫描 `main_loop.rs` 不再有 `ModelClient::new` 直接构造 |
| session.rs 不走新路由（仍用 create_provider） | 静态扫描 `session.rs` 调 `create_provider_from_snapshot` |
| curator 不走新路由 | 静态扫描 `main.rs` 调 `create_provider_from_snapshot` |
| OllamaChatProvider::new 硬编码残留 | 扫描非测试代码中的 `OllamaChatProvider::new` 调用 |

**口子词扫描** — 无

**Acceptance Evidence**
- [ ] `cargo check -p cozmio --lib && cargo check -p cozmio --bin cozmio` exit 0
- [ ] 单测 `create_provider_from_snapshot_ollama` pass
- [ ] 单测 `create_provider_from_snapshot_openai` pass
- [ ] 单测 `create_provider_from_snapshot_missing_api_key` pass — 返回 Err
- [ ] 静态扫描：非测试代码中 `OllamaChatProvider::new(` 只出现在 `create_provider_from_snapshot` 内部 + 测试

---

### RP-4：运行时日志 — [model_route] + [provider_request] 两行同源

**Current Truth**
- `main.rs:750-752` curator 日志：`starting trigger loop (model={}, ollama={})` — 打的是 config 原始值
- `session.rs:133-138` trace 写 `model: &config.model_name` — 如果走 cloud 也不对
- `provider.rs` 内部无 route announce 日志
- `model_client.rs` 有 6 个诊断 log（RP-W 2026-05-25）但不包含 route 信息

**Implementation Shape**
```rust
// 在 create_provider_from_snapshot 调用后、provider 真发请求前：
log::info!(
    "[model_route] agent={} route={} provider={} endpoint={} model={} timeout={} source={:?}",
    snapshot.agent_name,
    snapshot.route_name,
    snapshot.provider_name,
    snapshot.endpoint,
    snapshot.model,
    snapshot.timeout_secs,
    snapshot.source,
);

// 在 provider.chat() / provider.chat_with_chunks() 入口处：
log::info!(
    "[provider_request] agent={} route={} provider={} endpoint={} model={}",
    snapshot.agent_name,
    snapshot.route_name,
    snapshot.provider_name,
    snapshot.endpoint,
    snapshot.model,
);
```

**关键约束**：两行必须来自同一个 `ResolvedRouteSnapshot`。

**Key Path Tracing**
```
AgentModelRouter::resolve("memory_curator")
  → ResolvedRouteSnapshot
  → [model_route] 日志行（在 spawn 路径上）
  → create_provider_from_snapshot(&snapshot)
  → provider.chat() / provider.chat_with_chunks()
  → [provider_request] 日志行（在 provider 内部）
```

**Risk → Detection**
| 风险 | 怎么发现 |
|---|---|
| 两行日志来自不同数据源 | 扫描代码：[model_route] 和 [provider_request] 必须都从 snapshot 字段取值 |
| provider 内部不打 [provider_request] | 单测验证 provider mock 的日志输出 |
| curator spawn 路径不打 [model_route] | 启动后 cozmio.log 有该行 |

**口子词扫描** — 无

**Acceptance Evidence**
- [ ] `cargo check -p cozmio --lib && cargo check -p cozmio --bin cozmio` exit 0
- [ ] 单测 `model_route_log_format` pass — 验证日志格式包含所有字段
- [ ] 单测 `provider_request_log_matches_snapshot` pass — 两行值一致
- [ ] 静态扫描：`[model_route]` 和 `[provider_request]` 日志都从 `ResolvedRouteSnapshot` 字段取值

---

### RP-5：Legacy 兼容 — 旧配置自动映射为 synthetic registry

**Current Truth**
- `config.rs` 旧字段：`provider_type`, `ollama_url`, `model_name`, `cloud_endpoint`, `cloud_api_key`, `cloud_model`, `model_timeout_secs`, `text_model_timeout_secs`
- 现有用户的 config.json 没有 `providers` / `model_routes` / `agent_routes`
- 必须保证老用户不炸

**Implementation Shape**
```rust
// model_route_registry.rs 内部

/// 当 config.providers 为空时，从旧字段合成 registry。
fn build_legacy_registry(config: &Config) -> ValidatedRouteRegistry {
    // 1. 合成 provider: legacy_provider
    let (provider_type, endpoint, api_key) = match config.provider_type.as_str() {
        "ollama" => ("ollama", config.ollama_url.clone(), None),
        "openai_compatible" => (
            "openai_compatible",
            config.cloud_endpoint.clone(),
            std::env::var("COZMIO_CLOUD_API_KEY").ok(),
        ),
        _ => ("ollama", config.ollama_url.clone(), None),
    };

    // 2. 合成 route: legacy_route
    let model = if config.provider_type == "openai_compatible" && !config.cloud_model.is_empty() {
        config.cloud_model.clone()
    } else {
        config.model_name.clone()
    };
    let timeout = config.model_timeout_secs;

    // 3. 所有 agent → legacy_route
    // source = LegacySynthetic
    ValidatedRouteRegistry {
        routes: /* all known agents → legacy_route snapshot */,
        default_route: Some(legacy_route_snapshot),
    }
}
```

**Key Path Tracing**
```
旧 config.json（无 providers/model_routes）
  → Config::load() — 新字段全 serde(default) = 空
  → build_registry(&config) — 检测 providers 为空
  → build_legacy_registry(&config)
  → ValidatedRouteRegistry（synthetic）
  → 后续路径与新配置一致
```

**Risk → Detection**
| 风险 | 怎么发现 |
|---|---|
| 旧 config 加载报 serde 错误 | 单测加载旧格式 config.json |
| legacy registry 的 model 逻辑与旧 session.rs:146-150 不一致 | 单测对比旧逻辑和新逻辑的输出 |
| legacy registry 遗漏某个 agent | 单测 `legacy_registry_covers_all_known_agents` |

**口子词扫描** — 无

**Acceptance Evidence**
- [ ] 单测 `legacy_registry_from_ollama_config` pass — provider=ollama, model=model_name
- [ ] 单测 `legacy_registry_from_cloud_config` pass — provider=openai_compatible, model=cloud_model
- [ ] 单测 `legacy_registry_covers_recall_agent` pass
- [ ] 单测 `legacy_registry_covers_memory_curator` pass
- [ ] 单测 `legacy_registry_covers_main_loop` pass
- [ ] 旧 config.json（用户实际格式）加载 + 解析不报错

---

### RP-6：调用方迁移 — recall_agent / memory_curator / main_loop 统一走新路由

**Current Truth**
- `session.rs:127`：`let provider = create_provider(config)?;`
- `main.rs:733`：`create_provider_with_source(&cfg, "memory_curator")`
- `main_loop.rs:580-582`：`ModelClient::new(call_config)` — 走 `/api/generate`，不走 ChatProvider
- `session.rs:284`：`OllamaChatProvider::new(...)` 硬编码 warmup
- `state_commands.rs:853`：`OllamaChatProvider::new(...)` 硬编码 health_check

**Implementation Shape**

**session.rs 改造**：
```rust
// RecallSession::new 改为接收 ResolvedRouteSnapshot
pub async fn new(
    snapshot: &ResolvedRouteSnapshot,
    data_dir: &Path,
) -> Result<Self, String> {
    let provider = create_provider_from_snapshot(snapshot)?;
    // ...
    // trace 写 snapshot.model 而不是 config.model_name
}
```

**main.rs curator spawn 改造**：
```rust
// 在 spawn 闭包内
let router = AgentModelRouter::new(&cfg).unwrap_or_else(|e| {
    log::error!("[model_route_registry] validation failed: {:?}", e);
    // fallback to legacy
    AgentModelRouter::new_legacy(&cfg)
});
let snapshot = router.resolve("memory_curator")
    .expect("memory_curator must have a route");
log::info!("[model_route] agent={} route={} provider={} ...", ...);
let provider = create_provider_from_snapshot(snapshot)?;
```

**main_loop 改造**：
- main_loop 走 ModelClient（`/api/generate`），不走 ChatProvider trait
- 改造方式：ModelClient 从 ResolvedRouteSnapshot 取 endpoint/model/timeout
- 保留 ModelClient 的 API 调用逻辑，但数据源从 snapshot 取

**warmup / health_check 改造**：
- 从 `AgentModelRouter` resolve recall_agent 的 snapshot
- 用 snapshot 的 endpoint + model 构造 warmup provider

**Key Path Tracing**
```
Config → AgentModelRouter → resolve("recall_agent") → snapshot
  → session.rs 用 snapshot 构造 provider
  → [model_route] 日志
  → provider.chat() → [provider_request] 日志

Config → AgentModelRouter → resolve("memory_curator") → snapshot
  → main.rs spawn 用 snapshot 构造 provider
  → [model_route] 日志
  → provider.chat() → [provider_request] 日志

Config → AgentModelRouter → resolve("main_loop") → snapshot
  → ModelClient 从 snapshot 取 endpoint/model
  → [model_route] 日志
  → /api/generate 请求 → [provider_request] 日志
```

**Risk → Detection**
| 风险 | 怎么发现 |
|---|---|
| session.rs 改造后旧调用方编译失败 | `cargo check` 0 errors |
| main_loop 的 ModelClient 改造遗漏字段 | 对比 snapshot 字段与 ModelClient 实际使用 |
| warmup 仍硬编码 OllamaChatProvider | 扫描非测试代码中的硬编码调用 |
| health_check 仍硬编码 | 同上 |

**口子词扫描** — 无

**Acceptance Evidence**
- [ ] `cargo check -p cozmio --lib && cargo check -p cozmio --bin cozmio` exit 0
- [ ] `cargo test -p cozmio --lib --no-run` exit 0
- [ ] 静态扫描：非测试代码中无 `OllamaChatProvider::new(` 残留（只在 `create_provider_from_snapshot` 内部 + 测试）
- [ ] 静态扫描：`session.rs` 不再直接调 `create_provider(config)` 或 `create_provider_with_source`
- [ ] 静态扫描：`main.rs` curator spawn 不再调 `create_provider_with_source` 直接调用

---

### RP-7：静态扫描 + flywheel 同步

**Current Truth**
- 无 model_route_registry 相关扫描脚本
- `feature_list.json` 无 UNIFIED-MODEL-ROUTING 条目
- `verification/last_result.json` 最近是 phase2_ocr_worker_diagnostics

**Implementation Shape**
```
verification/scan_model_route_registry.ps1:
  1. config.rs 包含 providers / model_routes / agent_routes 字段
  2. model_route_registry.rs 存在
  3. agent_model_router.rs 存在
  4. provider.rs 包含 create_provider_from_snapshot
  5. 非测试代码中 [model_route] 和 [provider_request] 日志行都从 snapshot 取值
  6. 旧 create_provider / create_provider_with_source 在非测试非 legacy 代码中不再被直接调用
```

**Acceptance Evidence**
- [ ] `pwsh -NoProfile -ExecutionPolicy Bypass -File verification/scan_model_route_registry.ps1` exit 0
- [ ] `feature_list.json` 包含 `UNIFIED-MODEL-ROUTING-2026-05-29` 条目
- [ ] `claude-progress.txt` 更新

---

## 3. M1/M2/M3 接线证据

| 层 | 证据命令 |
|---|---|
| **M1** | `git log master --since=2026-05-29 -- cozmio/src-tauri/src/config.rs cozmio/src-tauri/src/model_route_registry.rs cozmio/src-tauri/src/agent_model_router.rs cozmio/src-tauri/src/recall_agent/provider.rs cozmio/src-tauri/src/recall_agent/session.rs cozmio/src-tauri/src/main.rs cozmio/src-tauri/src/main_loop.rs` 非空 |
| **M2** | `grep -n "model_route_registry\|agent_model_router" cozmio/src-tauri/src/main.rs` 命中（无 feature gate） |
| **M3** | 跑 cozmio.exe，cozmio.log 出现 `[model_route]` 行（10 分钟内时间戳） |

---

## 4. 六条反模式防御

| 反模式 | 防御 |
|---|---|
| 1. 关键路径放在默认 off 的 feature 块 | model_route_registry 初始化在 main.rs setup 中，无 feature gate |
| 2. schema 完整但找不到调用方 | RP-6 强制迁移所有调用方；静态扫描验证 |
| 3. 写入路径硬编码单一 provider | RP-3 `create_provider_from_snapshot` 按 snapshot.provider_type 分发 |
| 4. 语义阈值/类别被重新引入 | 无阈值/类别逻辑，纯配置解析 + 工厂 |
| 5. 工作树 dirty 含关键改动未 commit | 每个 RP 独立 commit |
| 6. log 印 "X is running" 但 X 没 spawn | M2 验证 main.rs 真 spawn 了 registry 初始化 |

---

## 5. 自我审查（A-F）

**A. Spec 输入完整？**
- [x] 已读 spec `docs/superpowers/specs/2026-05-29-unified-agent-model-routing-design.md`
- [x] Success Picture 的每一条（主路径/边界/失败/不属于这次的）都翻译成了 Acceptance Evidence
- [x] Reframing 讨论被尊重 — 选定 A（统一模型路由表），没回头实现 C（全自由配置）

**B. Current Truth 真实？**
- [x] 每个 RP 的 Current Truth 都从仓库代码读出
- [x] 引用的行号/文件名对得上当前 HEAD

**C. 数据流闭环？**
- [x] RP-1 → RP-2 → RP-3 → RP-4 → RP-5 → RP-6 完整链路
- [x] config.json → Config → ValidatedRouteRegistry → ResolvedRouteSnapshot → provider → 日志

**D. 风险都映射到了检测？**
- [x] 7 个 Risk → Detection 表覆盖了已知失败模式
- [x] 包含六条接线反模式防御

**E. 口子词清零？**
- [x] 全文 grep 无：通常/大概/看起来/视情况/应该/如有必要/if needed

**F. 验证可机械执行？**
- [x] Acceptance Evidence 全部是命令/退出码/文件/日志
- [x] M1/M2/M3 接线证据齐

---

## 6. 执行顺序

```
RP-1 (Config schema)  ← 无依赖
  ↓
RP-2 (Registry 校验)  ← 依赖 RP-1
  ↓
RP-3 (Router + Factory)  ← 依赖 RP-2
  ↓
RP-5 (Legacy 兼容)  ← 依赖 RP-2，可与 RP-3 并行
  ↓
RP-4 (运行时日志)  ← 依赖 RP-3
  ↓
RP-6 (调用方迁移)  ← 依赖 RP-3 + RP-4
  ↓
RP-7 (扫描 + flywheel)  ← 依赖 RP-6
```

RP-1 和 RP-2 串行。RP-3 和 RP-5 可并行。RP-4 串行。RP-6 串行。RP-7 收尾。

---

## 7. 不在本计划范围内

- Settings UI 的 route 可视化面板（spec §10 状态面板 — 单独 plan）
- 自动 fallback 策略（spec §11.3）
- 按任务语义动态选模
- 让模型自己决定 provider
- 一次 agent run 中途切换 provider
- api_key 的 UI 编辑（当前只读 env var）
