# 云端模型引入 — 实施计划

**日期**: 2026-05-26
**规格**: `docs/superpowers/specs/2026-05-26-cloud-model-integration-design.md`
**类型**: Tier 2（桌面 UI 可见行为 + 协议改动 + 请求链路）

## Flywheel Bootstrap

- `claude-progress.txt`: 已读，当前焦点 Recall Agent Loop/Tool/Fault Anchor
- `feature_list.json`: 已读，无已有 cloud-model-integration 条目
- `verification/last_result.json`: 已读，上一轮 pass

## Current Truth

| 文件 | 行号 | 真相 |
|------|------|------|
| `config.rs:48-61` | `provider_type`/`cloud_endpoint`/`cloud_api_key`/`cloud_model` 字段已存在，默认 `"ollama"` / `""` |
| `model_client.rs:327-428` | `send_request_timed_from` 硬编码 `{ollama_url}/api/generate`，用 `OllamaRequest` 序列化 |
| `model_client.rs:439-514` | `send_text_request_timed_from` 同上，硬编码 Ollama |
| `model_call_coordinator.rs:116-175` | `acquire` 用 Condvar 队列，单 slot，云端不需要排队 |
| `commands/mod.rs:1065-1092` | `list_models` 只查 Ollama `/api/tags` |
| `main.rs:274` | invoke_handler 已注册 `list_models` |
| `Settings.js:64-80` | 模型 Tab 只有 ollama_url + model_name，无云端入口 |
| `Settings.js:321-351` | `discoverModels` 只调 `invoke('list_models')` |
| `Settings.js:442-469` | `saveSettings` 不读写 `provider_type`/`cloud_*` 字段（靠 `...currentConfig` 透传） |
| `Settings.js:358-436` | `loadSettings` 不回填 `provider_type`/`cloud_*` |

## RP-1: model_client.rs 增加 OpenAI-compatible 请求路径

**目标**: `send_request_timed_from` 和 `send_text_request_timed_from` 在 `provider_type == "openai_compatible"` 时走 OpenAI Chat Completions 格式。

**新增结构体**（在 `model_client.rs` 内，与 `OllamaRequest`/`OllamaResponse` 同级）:

```rust
#[derive(Serialize)]
#[serde(untagged)]
enum ChatContent {
    Text { r#type: String, text: String },
    ImageUrl { r#type: String, image_url: ImageUrlContent },
}

#[derive(Serialize)]
struct ImageUrlContent { url: String }

#[derive(Serialize)]
struct OpenAIChatMessage {
    role: String,
    content: serde_json::Value, // String 或 Vec<ChatContent>
}

#[derive(Serialize)]
struct OpenAIChatRequest {
    model: String,
    messages: Vec<OpenAIChatMessage>,
    max_tokens: u64,
    stream: bool,
}

#[derive(Deserialize)]
struct OpenAIChatResponse {
    choices: Vec<OpenAIChoice>,
}

#[derive(Deserialize)]
struct OpenAIChoice {
    message: OpenAIChoiceMessage,
}

#[derive(Deserialize)]
struct OpenAIChoiceMessage {
    content: Option<String>,
}
```

**修改 `send_request_timed_from`**:

在 `let _permit = ...` 之后、`let url = ...` 之前，加 provider_type 分发：

```
if self.config.provider_type == "openai_compatible" {
    return self.send_openai_request(prompt, Some(image_base64), request_source);
}
// 原有 Ollama 逻辑不动
```

**新增方法 `send_openai_request`**:

- URL: `{cloud_endpoint}/v1/chat/completions`
- Header: `Authorization: Bearer {cloud_api_key}`
- 带图片时 content 为 `[{type:"text",text:prompt}, {type:"image_url",image_url:{url:"data:image/png;base64,..."}}]`
- 不带图片时 content 为纯字符串
- model 取 `cloud_model`（非空时）否则 `model_name`
- timeout: `model_timeout_secs`（图片）/ `text_model_timeout_secs`（纯文本）
- 重试逻辑: 3 次，指数退避，但 401/402/429 不重试直接返回错误
- 响应解析: `choices[0].message.content`，None 时返回空字符串
- 保持 `log_model_call_diagnostics` 调用
- 返回 `(response_text, model_name, call_duration_ms)`

**修改 `send_text_request_timed_from`**:

同样加 provider_type 分发，调用 `send_openai_request(prompt, None, request_source)`。

**Key Path Tracing**:

```
main_loop tick
  → ModelClient::call_raw_with_context_from
    → send_request_timed_from(prompt, image, source)
      → config.provider_type == "openai_compatible"?
        → YES: send_openai_request(prompt, Some(image), source)
          → POST {cloud_endpoint}/v1/chat/completions
          → Authorization: Bearer {cloud_api_key}
          → 返回 ModelRawOutput
        → NO: 原有 Ollama 路径
```

## RP-2: model_call_coordinator 云端跳过 GPU 排队

**目标**: 云端请求不进入 Condvar 队列，直接返回 no-op permit。

**修改 `ModelCallPermit`**:

```rust
pub struct ModelCallPermit {
    coordinator: Option<&'static ModelCallCoordinator>,
    ticket_id: u64,
}
```

**修改 `Drop for ModelCallPermit`**:

```rust
impl Drop for ModelCallPermit {
    fn drop(&mut self) {
        if let Some(coord) = self.coordinator {
            coord.release(self.ticket_id);
        }
    }
}
```

**新增工厂方法**:

```rust
impl ModelCallPermit {
    fn noop() -> Self {
        Self { coordinator: None, ticket_id: 0 }
    }
}
```

**修改 `model_client.rs` 的 permit 获取**:

在 `send_request_timed_from` 和 `send_text_request_timed_from` 中，permit 获取改为：

```rust
let _permit = if self.config.provider_type == "openai_compatible" {
    model_call_coordinator().noop_permit()
} else {
    model_call_coordinator().acquire(classify_request_source(request_source, has_image))?
};
```

**在 coordinator 上暴露**:

```rust
impl ModelCallCoordinator {
    pub fn noop_permit(&'static self) -> ModelCallPermit {
        ModelCallPermit::noop()
    }
}
```

**注意**: `noop_permit` 不需要 `&'static self`，但保持签名一致可以简化调用方。或者改为独立函数 `fn noop_permit() -> ModelCallPermit`。选择独立函数更干净。

**最终选择**: `ModelCallPermit::noop()` 作为关联函数，`model_client.rs` 直接用 `ModelCallPermit::noop()`。不需要经过 coordinator。

## RP-3: 新增 list_cloud_models Tauri 命令

**文件**: `commands/mod.rs`

**新增函数**:

```rust
#[tauri::command]
pub fn list_cloud_models() -> Result<Vec<String>, String> {
    let config = Config::load().map_err(|e| e.to_string())?;
    if config.provider_type != "openai_compatible" {
        return Err("当前模型来源不是云端 API".to_string());
    }
    let endpoint = config.cloud_endpoint.trim().to_string();
    let api_key = config.cloud_api_key.trim().to_string();
    if endpoint.is_empty() || api_key.is_empty() {
        return Err("云端 API 地址或密钥为空".to_string());
    }
    let url = format!("{}/v1/models", endpoint.trim_end_matches('/'));
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;

    let response = client
        .get(&url)
        .header("Authorization", format!("Bearer {}", api_key))
        .send()
        .map_err(|e| format!("连接 {} 失败: {}", url, e))?;

    if !response.status().is_success() {
        return Err(format!("API 返回错误: {}", response.status()));
    }

    #[derive(serde::Deserialize)]
    struct ModelsResponse { data: Vec<ModelItem> }
    #[derive(serde::Deserialize)]
    struct ModelItem { id: String }

    let models: ModelsResponse = response
        .json()
        .map_err(|e| format!("解析响应失败: {}", e))?;

    Ok(models.data.into_iter().map(|m| m.id).collect())
}
```

**注册**: 在 `main.rs` invoke_handler 中加 `list_cloud_models`，并在 `main.rs` 顶部的 use 语句中导入。

## RP-4: Settings.js 模型 Tab 重构

**目标**: 模型 Tab 新增 provider_type 选择器，根据选择显隐 Ollama / 云端配置区块。

### HTML 修改

替换当前模型 Tab（`data-settings-section="model"`）内容为：

```html
<div class="section-title">模型</div>
<div class="form-group">
    <label class="form-label" for="provider-type">模型来源</label>
    <select id="provider-type" class="form-input">
        <option value="ollama">本地 Ollama</option>
        <option value="openai_compatible">云端 API</option>
    </select>
</div>
<div id="ollama-config-block">
    <div class="form-group">
        <label class="form-label" for="ollama-url">Ollama 地址</label>
        <input type="text" id="ollama-url" class="form-input" placeholder="http://localhost:11434">
    </div>
    <div class="form-group">
        <label class="form-label" for="model-name">模型名称</label>
        <div class="input-with-suffix" style="display: flex; gap: 8px;">
            <select id="model-name" class="form-input" style="flex: 1;">
                <option value="">选择模型</option>
            </select>
            <button class="btn btn-secondary" id="discover-models-btn" type="button">刷新</button>
        </div>
        <div id="discover-status" style="font-size: 12px; color: #888; margin-top: 4px;"></div>
    </div>
    <div class="form-group">
        <label class="form-label" for="model-timeout-secs">超时（秒）</label>
        <input type="number" id="model-timeout-secs" class="form-input" min="10" max="1800" value="600">
    </div>
</div>
<div id="cloud-config-block" style="display:none;">
    <div class="form-group">
        <label class="form-label" for="cloud-endpoint">API 地址</label>
        <input type="text" id="cloud-endpoint" class="form-input" placeholder="https://api.openai.com">
    </div>
    <div class="form-group">
        <label class="form-label" for="cloud-api-key">API Key</label>
        <div class="input-with-suffix" style="display: flex; gap: 8px;">
            <input type="password" id="cloud-api-key" class="form-input" style="flex: 1;" placeholder="sk-...">
            <button class="btn btn-secondary" id="toggle-api-key-btn" type="button">显示</button>
        </div>
    </div>
    <div class="form-group">
        <label class="form-label" for="cloud-model">模型名称</label>
        <input type="text" id="cloud-model" class="form-input" placeholder="gpt-4o">
    </div>
    <div class="form-group">
        <label class="form-label" for="cloud-timeout-secs">超时（秒）</label>
        <input type="number" id="cloud-timeout-secs" class="form-input" min="10" max="600" value="60">
    </div>
</div>
```

### JS 逻辑修改

**新增 `toggleProviderBlock` 函数**:

```javascript
function toggleProviderBlock(panel) {
    const providerType = panel.querySelector('#provider-type')?.value || 'ollama';
    const ollamaBlock = panel.querySelector('#ollama-config-block');
    const cloudBlock = panel.querySelector('#cloud-config-block');
    if (ollamaBlock) ollamaBlock.style.display = providerType === 'ollama' ? '' : 'none';
    if (cloudBlock) cloudBlock.style.display = providerType === 'openai_compatible' ? '' : 'none';
}
```

**新增事件绑定**（在 `createSettings()` 内）:

```javascript
const providerTypeSelect = panel.querySelector('#provider-type');
if (providerTypeSelect) {
    providerTypeSelect.addEventListener('change', () => toggleProviderBlock(panel));
}

const toggleApiKeyBtn = panel.querySelector('#toggle-api-key-btn');
if (toggleApiKeyBtn) {
    toggleApiKeyBtn.addEventListener('click', () => {
        const input = panel.querySelector('#cloud-api-key');
        if (input) {
            input.type = input.type === 'password' ? 'text' : 'password';
            toggleApiKeyBtn.textContent = input.type === 'password' ? '显示' : '隐藏';
        }
    });
}
```

**修改 `loadSettings()`**:

在回填表单部分新增：

```javascript
const providerTypeSelect = panel.querySelector('#provider-type');
if (providerTypeSelect) providerTypeSelect.value = config.provider_type || 'ollama';

const cloudEndpointInput = panel.querySelector('#cloud-endpoint');
if (cloudEndpointInput) cloudEndpointInput.value = config.cloud_endpoint || '';

const cloudApiKeyInput = panel.querySelector('#cloud-api-key');
if (cloudApiKeyInput) cloudApiKeyInput.value = config.cloud_api_key || '';

const cloudModelInput = panel.querySelector('#cloud-model');
if (cloudModelInput) cloudModelInput.value = config.cloud_model || '';

const modelTimeoutInput = panel.querySelector('#model-timeout-secs');
if (modelTimeoutInput) modelTimeoutInput.value = config.model_timeout_secs || 600;

const cloudTimeoutInput = panel.querySelector('#cloud-timeout-secs');
if (cloudTimeoutInput) cloudTimeoutInput.value = config.text_model_timeout_secs || 60;

toggleProviderBlock(panel);
```

**修改 `saveSettings()`**:

在 config 对象构建中新增：

```javascript
provider_type: panel.querySelector('#provider-type')?.value || 'ollama',
cloud_endpoint: panel.querySelector('#cloud-endpoint')?.value || '',
cloud_api_key: panel.querySelector('#cloud-api-key')?.value || '',
cloud_model: panel.querySelector('#cloud-model')?.value || '',
model_timeout_secs: parseInt(panel.querySelector('#model-timeout-secs')?.value, 10) || 600,
text_model_timeout_secs: parseInt(panel.querySelector('#cloud-timeout-secs')?.value, 10) || 60,
```

**验证逻辑**（在 saveSettings invoke 之前）:

```javascript
const pt = panel.querySelector('#provider-type')?.value;
if (pt === 'openai_compatible') {
    const ep = panel.querySelector('#cloud-endpoint')?.value?.trim();
    const ak = panel.querySelector('#cloud-api-key')?.value?.trim();
    if (!ep) { alert('云端 API 地址不能为空'); return; }
    if (!ak) { alert('API Key 不能为空'); return; }
}
```

**修改 `discoverModels()`**:

```javascript
async function discoverModels(panel) {
    const statusDiv = panel.querySelector('#discover-status');
    const providerType = panel.querySelector('#provider-type')?.value || 'ollama';

    if (providerType === 'ollama') {
        // 原有 Ollama 刷新逻辑不变
        const select = panel.querySelector('#model-name');
        const ollamaUrl = panel.querySelector('#ollama-url')?.value || 'http://localhost:11434';
        statusDiv.textContent = '正在刷新模型列表...';
        select.innerHTML = '<option value="">正在刷新</option>';
        try {
            const models = await invoke('list_models');
            select.innerHTML = '<option value="">选择模型</option>';
            if (models && models.length > 0) {
                models.forEach(model => { /* 同原逻辑 */ });
                statusDiv.textContent = `找到 ${models.length} 个模型`;
                select.value = models[0];
            } else {
                statusDiv.textContent = '未找到模型';
            }
        } catch (err) {
            select.innerHTML = '<option value="">刷新失败</option>';
            statusDiv.textContent = '刷新失败：' + err;
        }
    } else {
        // 云端模式
        statusDiv.textContent = '正在获取云端模型列表...';
        try {
            const models = await invoke('list_cloud_models');
            const input = panel.querySelector('#cloud-model');
            if (models && models.length > 0) {
                statusDiv.textContent = `找到 ${models.length} 个模型`;
            } else {
                statusDiv.textContent = '未找到模型';
            }
        } catch (err) {
            statusDiv.textContent = '获取失败：' + err;
        }
    }
}
```

注意：云端模式下 cloud-model 是 text input 不是 select，因为 `/v1/models` 不一定所有 provider 都支持。成功时只更新状态文本。

## RP-5: Flywheel 同步

1. `feature_list.json` 新增 `CLOUD-MODEL-INTEGRATION` 条目
2. `claude-progress.txt` 更新当前焦点
3. `verification/last_result.json` 记录验证结果

## Risk → Detection 映射

| 风险 | 检测方法 |
|------|---------|
| `send_openai_request` 解析失败 | 401/402/429 直接返回错误不重试；其他 HTTP 错误和 JSON 解析失败走重试 |
| 云端 API Key 泄露 | Settings 用 `type="password"` + 显示/隐藏 toggle |
| coordinator no-op permit 误用 | `ModelCallPermit::noop()` 的 `coordinator: None` 保证 `Drop` 时 `release` 不执行 |
| Settings 切换 provider 后配置丢失 | `saveSettings` 读写所有 `cloud_*` 字段；`loadSettings` 回填所有字段 |
| `list_cloud_models` 超时 | 10s timeout，catch 错误显示在 UI |
| 云端 timeout 不合理 | 默认 60s（vs Ollama 600s），用户可在 Settings 调整 |

## 口子词扫描清单

- [ ] 无 `user_intent` / `task_stage` / `stuck` / `is_oscillating` 等语义字段注入
- [ ] 无代码解析模型输出再路由行为（`send_openai_request` 只传文本/图片，不解析语义）
- [ ] 无自动 fallback（用户选哪个 provider 就用哪个，不自动降级）
- [ ] API Key 不 log（`log_model_call_diagnostics` 不传 `cloud_api_key`）

## 自我审查（A-F）

- **A. 占位符**: 无 TBD/TODO
- **B. 内部一致性**: RP-1 的结构体和 RP-4 的字段名一致（`provider_type`/`cloud_endpoint`/`cloud_api_key`/`cloud_model`/`model_timeout_secs`/`text_model_timeout_secs`）
- **C. 范围**: 5 个 RP 覆盖设计规格全部改动点，无蔓延
- **D. 歧义**: 请求格式、URL、Header、响应解析全部写明
- **E. 执行顺序**: RP-1 → RP-2 → RP-3 → RP-4 → RP-5（RP-1/2/3 可并行，RP-4 依赖 RP-3，RP-5 依赖全部）
- **F. 验证**: `cargo build` + `cargo test` + `node --check Settings.js` + 启动应用手动验证
