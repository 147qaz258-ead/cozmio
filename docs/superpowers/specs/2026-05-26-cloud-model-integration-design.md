# 云端模型引入设计规格

**日期**: 2026-05-26
**状态**: Draft
**类型**: 传统软件实现型（代码正确性为主）

## 背景

后端 `provider.rs` 已有 `ChatProvider` trait + `OpenAICompatibleProvider` 实现，`config.rs` 已有 `provider_type`/`cloud_endpoint`/`cloud_api_key`/`cloud_model` 字段。但：

1. Settings UI 只有 Ollama 配置，无云端入口
2. `model_client.rs`（主观察循环）硬编码 Ollama `/api/generate`，不走 `ChatProvider`
3. `list_models` 命令只查 Ollama `/api/tags`
4. `model_call_coordinator` 为单 GPU Ollama 设计，云端请求不需要 GPU 排队

## 目标

用户可在 Settings 中切换"本地 Ollama"和"云端 API"，配置完即生效，不需要手动编辑 config.json。

## 改动范围

### 1. Settings UI — 模型 Tab 重构

**文件**: `cozmio/src-tauri/src/components/Settings.js`

**HTML 结构**：模型 Tab 内新增 provider_type 选择器，根据选择显隐 Ollama / 云端配置区块。

```
模型 Tab：
├ provider_type 选择器 [本地 Ollama ▾ / 云端 API]
├─ Ollama 区块（provider_type == "ollama" 时可见）
│  ├ ollama_url     text input
│  ├ model_name     select + 刷新按钮（调 list_models）
│  └ model_timeout_secs  number input
└─ 云端区块（provider_type == "openai_compatible" 时可见）
   ├ cloud_endpoint text input（placeholder: https://api.openai.com）
   ├ cloud_api_key  password input + 显示/隐藏 toggle
   ├ cloud_model    text input（或 select + 刷新，调 list_cloud_models）
   └ model_timeout_secs  number input（云端默认 60）
```

**loadSettings() 新增**：
- 回填 `provider_type` 选择器
- 回填 `cloud_endpoint`、`cloud_api_key`、`cloud_model`
- 回填 `model_timeout_secs`、`text_model_timeout_secs`
- 根据 `provider_type` 显隐区块

**saveSettings() 新增**：
- 读取 `provider_type`、`cloud_endpoint`、`cloud_api_key`、`cloud_model`
- 读取 `model_timeout_secs`、`text_model_timeout_secs`
- 验证：`provider_type == "openai_compatible"` 时 `cloud_endpoint` 和 `cloud_api_key` 非空

**discoverModels() 修改**：
- 根据 `provider_type` 决定调用 `list_models`（Ollama）还是 `list_cloud_models`（云端）

### 2. model_client.rs — 增加 OpenAI-compatible 请求路径

**文件**: `cozmio/src-tauri/src/model_client.rs`

**策略**：当 `config.provider_type == "openai_compatible"` 时，`send_request_timed_from` 和 `send_text_request_timed_from` 改走 OpenAI Chat Completions 格式。

**请求格式**：
```json
POST {cloud_endpoint}/v1/chat/completions
Authorization: Bearer {cloud_api_key}
Content-Type: application/json

{
  "model": "{cloud_model}",
  "messages": [{"role": "user", "content": "..."}],
  "max_tokens": 2048,
  "stream": false
}
```

**带图片请求**：
```json
{
  "model": "{cloud_model}",
  "messages": [{
    "role": "user",
    "content": [
      {"type": "text", "text": "..."},
      {"type": "image_url", "image_url": {"url": "data:image/png;base64,..."}}
    ]
  }],
  "max_tokens": 2048,
  "stream": false
}
```

**响应解析**：
```json
{"choices": [{"message": {"content": "..."}}]}
```

**新增结构体**：
- `OpenAIChatRequest` — 序列化请求体
- `OpenAIChatResponse` — 反序列化响应体
- `OpenAIChatMessage` / `OpenAIChatContent` — 消息格式（支持 text + image_url）

**方法修改**：
- `send_request_timed_from()` — 开头加 provider_type 分发，Ollama 走原逻辑，openai_compatible 走新逻辑
- `send_text_request_timed_from()` — 同上
- 保持 `ModelRawOutput` 返回类型不变
- 保持重试逻辑（3 次，指数退避）
- 保持 `ModelCallPermit` 获取

### 3. commands/mod.rs — 新增 list_cloud_models Tauri 命令

**文件**: `cozmio/src-tauri/src/commands/mod.rs`

**命令**: `list_cloud_models`

```rust
#[tauri::command]
async fn list_cloud_models() -> Result<Vec<String>, String> {
    let config = crate::config::Config::load()?;
    // 验证 cloud_endpoint 和 cloud_api_key 非空
    // GET {cloud_endpoint}/v1/models
    // Authorization: Bearer {cloud_api_key}
    // 解析 data[].id 返回
}
```

注册到 `main.rs` 的 invoke handler。

### 4. model_call_coordinator.rs — 云端请求跳过 GPU 排队

**文件**: `cozmio/src-tauri/src/model_call_coordinator.rs`

**策略**：`acquire_permit()` 检查 `provider_type`，若是 `openai_compatible`，返回一个 no-op permit（不进入 Condvar 队列）。

**实现**：
- `ModelCallPermit` 新增一个 `is_noop` 标志
- `acquire_permit()` 在获取锁之前先检查 config，若是云端则直接返回 no-op permit
- no-op permit 的 `Drop` 也是空操作

### 5. 不改的部分

- `recall_agent/provider.rs` — 已完整支持，不动
- `config.rs` — 字段已存在，不动
- `cozmio_model` crate — 独立库，不在主路径

## 错误处理

| 场景 | 处理 |
|------|------|
| 云端 API 返回 401 | 返回错误 "API Key 无效"，不重试 |
| 云端 API 返回 402/429 | 返回错误 "配额不足/速率限制"，不重试 |
| 云端 API 返回 502/503 | 重试 3 次（与 Ollama 一致） |
| cloud_endpoint 格式错误 | Settings 保存时验证 URL 格式 |
| cloud_api_key 为空 | Settings 保存时验证，provider_type 为 openai_compatible 时必填 |
| 云端模型列表获取失败 | 前端显示错误信息，不阻塞保存 |

## 验证

1. `cargo build` 通过
2. `cargo test` 通过
3. 启动应用 → Settings → 模型 Tab → 切换 provider_type → 两个区块正确显隐
4. 填入云端配置 → 保存 → 重新加载 → 配置正确回填
5. 选择云端 provider → recall_agent chat 请求走 OpenAI 格式
6. 选择云端 provider → main_loop 观察请求走 OpenAI 格式
7. 切回 Ollama → 请求恢复走 Ollama 格式

## 风险

- `model_client.rs` 是同步 blocking client（`reqwest::blocking`），云端请求可能比本地慢很多，需确保 timeout 设置合理（云端默认 60s vs Ollama 默认 600s）
- 云端 API Key 存储在本地 config.json 中，无加密。这是 MVP 阶段可接受的，后续可考虑 OS keychain
- `model_client.rs` 和 `provider.rs` 存在两套请求逻辑（blocking vs async），未来可统一，但不在此任务范围
