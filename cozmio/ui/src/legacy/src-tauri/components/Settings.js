/**
 * Settings - Configuration panel for model, monitor, and execution settings
 */

const { invoke } = window.__TAURI__.core;
const tauriEvent = window.__TAURI__ && window.__TAURI__.event;
const listen = tauriEvent && tauriEvent.listen ? tauriEvent.listen : async () => () => {};

import { brandMarkSvg } from './BrandMark.js';

const SETTINGS_HONESTY = {
    'provider-type': ['editable_config', 'models.default_route', 'runtime_config + model_route_registry', 'route snapshot after save'],
    'ollama-url': ['editable_config', 'models.providers.local_ollama.endpoint', 'model_route_registry provider resolver', 'get_agent_route_snapshot'],
    'model-name': ['editable_config', 'models.routes.local_vision.model', 'model_route_registry route resolver', 'Recall changes only when agents.routes.recall_agent points here'],
    'model-timeout-secs': ['editable_config', 'models.routes.local_vision.timeout_secs', 'model_route_registry route resolver', 'timeout appears in route snapshot'],
    'cloud-endpoint': ['editable_config', 'models.providers.cloud.endpoint', 'model_route_registry provider resolver', 'endpoint is sanitized in route snapshot'],
    'cloud-api-key-status': ['read_only_config', 'models.providers.*.api_key_env', 'provider env ref only', 'raw token is not displayed or saved'],
    'cloud-model': ['editable_config', 'models.routes.cloud_default.model', 'model_route_registry route resolver', 'route snapshot after save'],
    'cloud-timeout-secs': ['editable_config', 'models.routes.cloud_default.timeout_secs', 'model_route_registry route resolver', 'timeout appears in route snapshot'],
    'route-snapshot-recall-status': ['runtime_diagnostic', 'agents.routes.recall_agent', 'get_agent_route_snapshot', 'red when no route binding resolves'],
    'route-snapshot-curator-status': ['runtime_diagnostic', 'agents.routes.memory_curator', 'get_agent_route_snapshot', 'uses runtime route resolver'],
    'poll-interval': ['editable_config', 'screen.poll_interval_secs', 'runtime_config effective config', 'saved in cozmio.json'],
    'screenpipe-enabled': ['editable_config', 'screen.enabled', 'screen source consumers', 'visible as Screenpipe status'],
    'screenpipe-base-url': ['editable_config', 'screen.screenpipe_base_url', 'screen source consumers', 'saved in cozmio.json'],
    'screenpipe-content-type': ['editable_config', 'screen.screenpipe_content_type', 'screen source consumers', 'saved in cozmio.json'],
    'screenpipe-import-limit': ['editable_config', 'screen.import_limit', 'screen source consumers', 'saved in cozmio.json'],
    'update-channel': ['runtime_diagnostic', 'updates.channel', 'missing root-config consumer', 'shown read-only until wired'],
    'thinking-display-mode': ['read_only_config', 'localStorage.cozmio_thinking_display_mode', 'Chat.js renderer', 'local display preference only'],
    'chat-display-mode': ['read_only_config', 'localStorage.cozmio_chat_display_mode', 'Chat.js renderer', 'local display preference only']
};

/**
 * Create the settings panel element
 * @returns {HTMLElement} The panel element
 */
export function createSettings() {
    const panel = document.createElement('div');
    panel.id = 'panel-settings';
    panel.className = 'content-panel';

    panel.innerHTML = `
        <div class="panel-title">设置</div>
        <div class="settings-shell">
            <div class="settings-category-nav" role="tablist" aria-label="设置分类">
                <button class="settings-category-tab active" type="button" role="tab" aria-selected="true" data-settings-tab="general">通用</button>
                <button class="settings-category-tab" type="button" role="tab" aria-selected="false" data-settings-tab="model">模型</button>
                <button class="settings-category-tab" type="button" role="tab" aria-selected="false" data-settings-tab="memory">记忆</button>
                <button class="settings-category-tab" type="button" role="tab" aria-selected="false" data-settings-tab="display">显示</button>
            </div>

            <div class="settings-category-content">
                <div class="config-section settings-section active" data-settings-section="general" role="tabpanel">
                    <div class="section-title">通用</div>
                    <div class="settings-hero">
                        <div class="settings-brand-mark settings-brand-mark-large">
                            ${brandMarkSvg(88)}
                        </div>
                        <div class="settings-hero-copy">
                            <div class="section-label">桌面应用标识</div>
                            <div class="settings-hero-title">Cozmio</div>
                            <div class="settings-hero-subtitle">主动智能体桌面端 · 观察 / 记忆 / 执行 / 分发</div>
                            <div class="settings-hero-meta">
                                <span>图标预览</span>
                                <span>设置页品牌区</span>
                                <span id="app-version-chip">v-</span>
                            </div>
                        </div>
                    </div>
                    <div class="settings-summary-grid">
                        <div class="settings-summary-card">
                            <div class="section-title">更新状态</div>
                            <div class="settings-summary-value" id="settings-update-state">正在读取...</div>
                            <div class="section-subtitle" id="settings-update-state-detail">等待更新状态同步。</div>
                        </div>
                        <div class="settings-summary-card">
                            <div class="section-title">更新通道</div>
                            <div class="settings-summary-value" id="settings-update-channel-summary">stable</div>
                            <div class="section-subtitle">未接入 root config，当前只读。</div>
                        </div>
                        <div class="settings-summary-card">
                            <div class="section-title">当前版本</div>
                            <div class="settings-summary-value" id="app-version-value">v-</div>
                            <div class="section-subtitle">来自应用内置版本号。</div>
                        </div>
                        <div class="settings-summary-card">
                            <div class="section-title">最近检查</div>
                            <div class="settings-summary-value" id="update-last-check">未检查</div>
                            <div class="section-subtitle">记录在本地配置里。</div>
                        </div>
                    </div>
                    <div class="update-status-banner" id="update-status-banner">
                        <div class="update-status-title">更新状态</div>
                        <div class="update-status-text" id="update-status-text">正在读取更新状态...</div>
                        <div class="section-subtitle" id="update-status-detail">-</div>
                    </div>
                    <div class="btn-group settings-inline-actions">
                        <button class="btn btn-primary" id="check-update-btn" type="button">检查更新</button>
                        <button class="btn btn-secondary" id="restart-update-btn" type="button">重启安装</button>
                        <button class="btn btn-secondary" id="dismiss-update-btn" type="button">稍后</button>
                    </div>
                    <div class="form-group">
                        <label class="form-label" for="poll-interval">观察间隔</label>
                        <div class="input-with-suffix">
                            <input type="number" id="poll-interval" class="form-input" min="1" max="60" value="3">
                            <span class="input-suffix">秒</span>
                        </div>
                    </div>
                </div>

                <div class="config-section settings-section" data-settings-section="model" role="tabpanel" hidden>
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
                            <div class="settings-status-row" id="cloud-api-key-status">
                                <span>env</span>
                                <strong>COZMIO_CLOUD_API_KEY</strong>
                            </div>
                            <div class="section-subtitle">设置页不保存密钥，只读取 provider 的 env 引用。</div>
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
                    <div class=”settings-summary-grid”>
                        <div class=”settings-summary-card”>
                            <div class=”section-title”>Recall Route</div>
                            <div class=”settings-summary-value” id=”route-snapshot-recall-status”>pending</div>
                            <div class=”section-subtitle” id=”route-snapshot-recall-detail”>正在读取 route snapshot。</div>
                        </div>
                        <div class=”settings-summary-card”>
                            <div class=”section-title”>Memory Curator Route</div>
                            <div class=”settings-summary-value” id=”route-snapshot-curator-status”>pending</div>
                            <div class=”section-subtitle” id=”route-snapshot-curator-detail”>正在读取 route snapshot。</div>
                        </div>
                    </div>
                </div>

                <div class=”config-section settings-section” data-settings-section=”memory” role=”tabpanel” hidden>
                    <div class=”section-title”>记忆</div>
                    <div class=”settings-section-copy”>
                        <div class=”settings-section-heading”>记忆飞轮摘要</div>
                        <div class=”section-subtitle”>这里展示记忆相关的当前开关，详细管理仍在记忆页。</div>
                    </div>
                    <div class=”settings-summary-grid”>
                        <div class=”settings-summary-card”>
                            <div class=”section-title”>飞轮状态</div>
                            <div class=”settings-summary-value” id=”memory-flywheel-status”>-</div>
                            <div class=”section-subtitle”>长期记忆整理是否启用。</div>
                        </div>
                        <div class=”settings-summary-card”>
                            <div class=”section-title”>维护模式</div>
                            <div class=”settings-summary-value” id=”memory-maintenance-mode”>-</div>
                            <div class=”section-subtitle”>本地 / 云端 / 执行器。</div>
                        </div>
                        <div class=”settings-summary-card”>
                            <div class=”section-title”>Screenpipe</div>
                            <div class=”settings-summary-value” id=”screenpipe-status”>-</div>
                            <div class=”section-subtitle”>可选事实源接入状态。</div>
                        </div>
                    </div>
                    <div class=”form-group”>
                        <label class=”form-checkbox”>
                            <input type=”checkbox” id=”screenpipe-enabled”>
                            <span>启用 Screenpipe 事实源</span>
                        </label>
                    </div>
                    <div class=”form-group”>
                        <label class=”form-label” for=”screenpipe-base-url”>Screenpipe 地址</label>
                        <input type=”text” id=”screenpipe-base-url” class=”form-input” placeholder=”http://localhost:3030”>
                    </div>
                    <div class=”form-group”>
                        <label class=”form-label” for=”screenpipe-content-type”>内容类型</label>
                        <select id=”screenpipe-content-type” class=”form-input”>
                            <option value=”all”>all</option>
                            <option value=”ocr”>ocr</option>
                            <option value=”audio”>audio</option>
                        </select>
                    </div>
                    <div class=”form-group”>
                        <label class=”form-label” for=”screenpipe-import-limit”>导入上限</label>
                        <input type=”number” id=”screenpipe-import-limit” class=”form-input” min=”1” max=”200” value=”20”>
                    </div>
                </div>

                <div class=”config-section settings-section” data-settings-section=”display” role=”tabpanel” hidden>
                    <div class=”section-title”>显示</div>
                    <div class=”form-group”>
                        <label class=”form-label” for=”thinking-display-mode”>思考显示模式</label>
                        <select id=”thinking-display-mode” class=”form-input”>
                            <option value=”dim”>视觉弱化（推荐）</option>
                            <option value=”fold”>折叠</option>
                            <option value=”hide”>隐藏</option>
                            <option value=”normal”>正常显示</option>
                        </select>
                    </div>
                    <div class=”form-group”>
                        <label class=”form-label” for=”chat-display-mode”>聊天显示模式</label>
                        <select id=”chat-display-mode” class=”form-input”>
                            <option value=”quiet”>简洁（推荐）</option>
                            <option value=”verbose”>详细</option>
                            <option value=”debug”>调试</option>
                        </select>
                    </div>
                    <div class=”settings-section-copy” style=”margin-top: 20px;”>
                        <div class=”settings-section-heading”>外观预览</div>
                        <div class=”section-subtitle”>桌面端视觉风格。</div>
                    </div>
                    <div class=”appearance-preview”>
                        <div class=”appearance-icon-frame”>
                            ${brandMarkSvg(72)}
                        </div>
                        <div class=”appearance-copy”>
                            <div class=”settings-summary-value”>克制、干净、偏系统感</div>
                            <div class=”section-subtitle”>适合任务栏、设置页和安装包图标。</div>
                        </div>
                    </div>
                </div>
            </div>
        </div>

        <div class="btn-group settings-actions" style="margin-top: 20px; justify-content: flex-end;">
            <button class="btn btn-secondary" id="reset-btn">重置</button>
            <button class="btn btn-primary" id="save-btn">保存</button>
        </div>
    `;

    annotateSettingsHonesty(panel);

    // Bind reset button
    const resetBtn = panel.querySelector('#reset-btn');
    resetBtn.addEventListener('click', () => {
        loadSettings(panel, true);
    });

    // Bind save button
    const saveBtn = panel.querySelector('#save-btn');
    saveBtn.addEventListener('click', () => {
        saveSettings(panel);
    });

    // Bind discover models button
    const discoverBtn = panel.querySelector('#discover-models-btn');
    discoverBtn.addEventListener('click', () => {
        discoverModels(panel);
    });

    // Bind provider type selector
    const providerTypeSelect = panel.querySelector('#provider-type');
    if (providerTypeSelect) {
        providerTypeSelect.addEventListener('change', () => toggleProviderBlock(panel));
    }

    // Bind API key visibility toggle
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

    const checkUpdateBtn = panel.querySelector('#check-update-btn');
    if (checkUpdateBtn) {
        checkUpdateBtn.addEventListener('click', async () => {
            checkUpdateBtn.disabled = true;
            const statusText = panel.querySelector('#update-status-text');
            const statusDetail = panel.querySelector('#update-status-detail');
            if (statusText) statusText.textContent = '正在检查更新...';
            if (statusDetail) statusDetail.textContent = '正在联系分发服务。';
            try {
                const hasUpdate = await invoke('check_for_updates');
                if (hasUpdate) {
                    if (statusText) statusText.textContent = '已触发更新安装流程';
                    if (statusDetail) statusDetail.textContent = '安装完成后会进入待重启状态。';
                } else {
                    if (statusText) statusText.textContent = '当前已是最新版本';
                    if (statusDetail) statusDetail.textContent = '未发现可安装更新。';
                }
                await loadSettings(panel);
            } catch (err) {
                if (statusText) statusText.textContent = '更新检查失败';
                if (statusDetail) statusDetail.textContent = String(err);
            } finally {
                checkUpdateBtn.disabled = false;
            }
        });
    }

    const restartUpdateBtn = panel.querySelector('#restart-update-btn');
    if (restartUpdateBtn) {
        restartUpdateBtn.addEventListener('click', async () => {
            try {
                await invoke('restart_application');
            } catch (err) {
                alert('重启失败：' + err);
            }
        });
    }

    const dismissUpdateBtn = panel.querySelector('#dismiss-update-btn');
    if (dismissUpdateBtn) {
        dismissUpdateBtn.addEventListener('click', async () => {
            try {
                await invoke('dismiss_update_reminder');
                await loadSettings(panel);
            } catch (err) {
                alert('关闭提醒失败：' + err);
            }
        });
    }

    const openWorldbenchBtn = panel.querySelector('#open-worldbench-btn');
    if (openWorldbenchBtn) {
        openWorldbenchBtn.addEventListener('click', async () => {
            try {
                await invoke('open_worldbench_lab');
                await refreshWorldbenchStatus(panel);
            } catch (err) {
                alert('Worldbench 打开失败：' + err);
            }
        });
    }

    const refreshWorldbenchBtn = panel.querySelector('#refresh-worldbench-btn');
    if (refreshWorldbenchBtn) {
        refreshWorldbenchBtn.addEventListener('click', () => {
            refreshWorldbenchStatus(panel).catch((err) => {
                console.error('Failed to refresh Worldbench status:', err);
            });
        });
    }

    panel.querySelectorAll('[data-settings-tab]').forEach(tab => {
        tab.addEventListener('click', () => {
            switchSettingsSection(panel, tab.dataset.settingsTab);
        });
    });

    listen('update-ready', () => {
        loadSettings(panel).catch((err) => {
            console.error('Failed to refresh settings after update-ready:', err);
        });
    });

    return panel;
}

function annotateSettingsHonesty(panel) {
    Object.entries(SETTINGS_HONESTY).forEach(([id, [category, configPath, consumer, evidence]]) => {
        const control = panel.querySelector(`#${id}`);
        if (!control) return;
        const target = control.closest('.form-group') || control.closest('.settings-summary-card');
        if (!target || target.querySelector('.settings-honesty-meta')) return;
        target.dataset.honestyCategory = category;
        target.dataset.configPath = configPath;
        target.dataset.runtimeConsumer = consumer;
        target.dataset.evidence = evidence;
        const meta = document.createElement('div');
        meta.className = `settings-honesty-meta settings-honesty-${category}`;
        meta.innerHTML = `
            <span>${escapeHtml(category)}</span>
            <code>${escapeHtml(configPath)}</code>
            <small>${escapeHtml(consumer)} · ${escapeHtml(evidence)}</small>
        `;
        target.appendChild(meta);
    });
}

function escapeHtml(value) {
    return String(value)
        .replace(/&/g, '&amp;')
        .replace(/</g, '&lt;')
        .replace(/>/g, '&gt;')
        .replace(/"/g, '&quot;')
        .replace(/'/g, '&#39;');
}

function switchSettingsSection(panel, sectionName) {
    panel.querySelectorAll('[data-settings-tab]').forEach(tab => {
        const isActive = tab.dataset.settingsTab === sectionName;
        tab.classList.toggle('active', isActive);
        tab.setAttribute('aria-selected', String(isActive));
    });

    panel.querySelectorAll('[data-settings-section]').forEach(section => {
        const isActive = section.dataset.settingsSection === sectionName;
        section.classList.toggle('active', isActive);
        section.hidden = !isActive;
    });
}

async function refreshWorldbenchStatus(panel) {
    const artifactStatus = panel.querySelector('#worldbench-artifact-status');
    const serverUrl = panel.querySelector('#worldbench-server-url');
    if (artifactStatus) artifactStatus.textContent = '正在读取 artifact 状态。';
    const status = await invoke('worldbench_status');
    if (serverUrl) serverUrl.textContent = status.server_url || 'http://127.0.0.1:8765/';
    if (artifactStatus) {
        const manifest = status.manifest_exists ? 'manifest exists' : 'manifest missing';
        const run = status.latest_run_id || 'no run id';
        artifactStatus.textContent = `${manifest} / ${run} / ${status.latest_artifact_root}`;
    }
}

/**
 * Toggle visibility of Ollama/Cloud config blocks based on provider type
 */
function toggleProviderBlock(panel) {
    const providerType = panel.querySelector('#provider-type')?.value || 'ollama';
    const ollamaBlock = panel.querySelector('#ollama-config-block');
    const cloudBlock = panel.querySelector('#cloud-config-block');
    if (ollamaBlock) ollamaBlock.style.display = providerType === 'ollama' ? '' : 'none';
    if (cloudBlock) cloudBlock.style.display = providerType === 'openai_compatible' ? '' : 'none';
}

function defaultRuntimeConfig() {
    return {
        schema_version: 1,
        roots: {
            data_root: 'cozmio',
            screen: 'perception/screen',
            memory: 'memory',
            world: 'state/world',
            sessions: 'state/self/sessions',
            archive: 'output/audit/archive'
        },
        models: {
            providers: {
                local_ollama: {
                    provider_type: 'ollama',
                    endpoint: 'http://127.0.0.1:11434',
                    api_key_env: null
                }
            },
            routes: {
                local_vision: {
                    provider: 'local_ollama',
                    model: 'qwen3-vl:4b',
                    timeout_secs: 600
                },
                local_text: {
                    provider: 'local_ollama',
                    model: 'qwen3-vl:4b',
                    timeout_secs: 600
                }
            },
            default_route: 'local_vision'
        },
        agents: { routes: {}, default_route: null },
        screen: {
            enabled: true,
            screenpipe_base_url: 'http://localhost:3030',
            screenpipe_content_type: 'all',
            import_limit: 20,
            poll_interval_secs: 3,
            same_window_recheck_secs: 15
        },
        ocr: {
            backend_id: 'paddle_gpu',
            device: 'auto',
            det_limit_side_len: 1280,
            confidence_floor_for_world: 0.5
        },
        world: { root: 'state/world', current_file: 'current.md' },
        memory: {
            root: 'memory',
            flywheel_enabled: true,
            maintenance_mode: 'local',
            consolidation_model: null,
            curator_model: null,
            curator_nightly_hour: null
        },
        sessions: { root: 'state/self/sessions' },
        retention: { fact_stream_days: 7, temp_files_days: 3, logs_days: 30 },
        logging: { level: 'info', file_enabled: true, file: 'output/logs/cozmio.jsonl' },
        tools: {
            agent_query_endpoint: 'http://127.0.0.1:8317',
            agent_query_token_ref: 'env:COZMIO_API_TOKEN'
        }
    };
}

function cloneJson(value) {
    return JSON.parse(JSON.stringify(value));
}

function objectValue(value) {
    return value && typeof value === 'object' && !Array.isArray(value) ? value : {};
}

function numberValue(value, fallback, min, max) {
    const parsed = parseInt(value, 10);
    if (!Number.isFinite(parsed)) return fallback;
    return Math.min(max, Math.max(min, parsed));
}

function firstProviderEntry(rootConfig, providerType) {
    const providers = objectValue(rootConfig?.models?.providers);
    return Object.entries(providers).find(([, provider]) => provider?.provider_type === providerType) || null;
}

function firstRouteEntryForProviderType(rootConfig, providerType) {
    const providers = objectValue(rootConfig?.models?.providers);
    const routes = objectValue(rootConfig?.models?.routes);
    return Object.entries(routes).find(([, route]) => {
        const provider = providers[route?.provider];
        return provider?.provider_type === providerType;
    }) || null;
}

function defaultRouteEntry(rootConfig) {
    const routes = objectValue(rootConfig?.models?.routes);
    const defaultRoute = rootConfig?.models?.default_route;
    if (defaultRoute && routes[defaultRoute]) {
        return [defaultRoute, routes[defaultRoute]];
    }
    return Object.entries(routes)[0] || null;
}

export function settingsFromRuntimeConfig(rootConfig) {
    const config = rootConfig || defaultRuntimeConfig();
    const defaultRoute = defaultRouteEntry(config);
    const defaultProvider = defaultRoute
        ? objectValue(config.models?.providers)[defaultRoute[1]?.provider]
        : null;
    const activeProviderType = defaultProvider?.provider_type || 'ollama';
    const localProvider = firstProviderEntry(config, 'ollama');
    const cloudProvider = firstProviderEntry(config, 'openai_compatible');
    const localRoute = firstRouteEntryForProviderType(config, 'ollama') || defaultRoute;
    const cloudRoute = firstRouteEntryForProviderType(config, 'openai_compatible');

    return {
        provider_type: activeProviderType,
        ollama_url: localProvider?.[1]?.endpoint || 'http://127.0.0.1:11434',
        model_name: localRoute?.[1]?.model || defaultRoute?.[1]?.model || 'qwen3-vl:4b',
        model_timeout_secs: localRoute?.[1]?.timeout_secs || defaultRoute?.[1]?.timeout_secs || 600,
        cloud_endpoint: cloudProvider?.[1]?.endpoint || '',
        cloud_api_key_env: cloudProvider?.[1]?.api_key_env || 'COZMIO_CLOUD_API_KEY',
        cloud_model: cloudRoute?.[1]?.model || '',
        text_model_timeout_secs: cloudRoute?.[1]?.timeout_secs || config.models?.routes?.local_text?.timeout_secs || 600,
        poll_interval_secs: config.screen?.poll_interval_secs || 3,
        window_change_detection: true,
        execute_auto: false,
        execute_delay_secs: 1,
        shadow_mode_enabled: false,
        autonomy_mode: 'confirm_dispatch',
        memory_flywheel_enabled: config.memory?.flywheel_enabled !== false,
        memory_maintenance_mode: config.memory?.maintenance_mode || 'local',
        consolidation_model_name: config.memory?.consolidation_model || null,
        screenpipe_enabled: config.screen?.enabled !== false,
        screenpipe_base_url: config.screen?.screenpipe_base_url || 'http://localhost:3030',
        screenpipe_content_type: config.screen?.screenpipe_content_type || 'all',
        screenpipe_import_limit: config.screen?.import_limit || 20,
        last_check_at: null,
        update_channel: 'stable',
        thinking_display_mode: localStorage.getItem('cozmio_thinking_display_mode') || 'dim',
        chat_display_mode: localStorage.getItem('cozmio_chat_display_mode') || 'quiet'
    };
}

export function applySettingsToRuntimeConfig(rootConfig, settings) {
    const config = cloneJson(rootConfig || defaultRuntimeConfig());
    config.schema_version = config.schema_version || 1;
    config.roots = { ...defaultRuntimeConfig().roots, ...objectValue(config.roots) };
    const existingModels = objectValue(config.models);
    config.models = {
        ...existingModels,
        providers: { ...objectValue(existingModels.providers) },
        routes: { ...objectValue(existingModels.routes) },
        default_route: existingModels.default_route || 'local_vision'
    };
    config.screen = { ...defaultRuntimeConfig().screen, ...objectValue(config.screen) };
    config.memory = { ...defaultRuntimeConfig().memory, ...objectValue(config.memory) };
    const existingAgents = objectValue(config.agents);
    config.agents = {
        ...existingAgents,
        routes: { ...objectValue(existingAgents.routes) },
        default_route: existingAgents.default_route || null
    };

    config.screen.poll_interval_secs = numberValue(settings.poll_interval_secs, 3, 1, 60);
    config.screen.enabled = settings.screenpipe_enabled !== false;
    config.screen.screenpipe_base_url = settings.screenpipe_base_url || 'http://localhost:3030';
    config.screen.screenpipe_content_type = settings.screenpipe_content_type || 'all';
    config.screen.import_limit = numberValue(settings.screenpipe_import_limit, 20, 1, 200);
    config.memory.flywheel_enabled = settings.memory_flywheel_enabled !== false;
    config.memory.maintenance_mode = settings.memory_maintenance_mode || config.memory.maintenance_mode || 'local';
    config.memory.consolidation_model = settings.consolidation_model_name || config.memory.consolidation_model || null;

    const localProviderName = firstProviderEntry(config, 'ollama')?.[0] || 'local_ollama';
    config.models.providers[localProviderName] = {
        ...(config.models.providers[localProviderName] || {}),
        provider_type: 'ollama',
        endpoint: settings.ollama_url || 'http://127.0.0.1:11434',
        api_key_env: null
    };
    config.models.routes.local_vision = {
        ...(config.models.routes.local_vision || {}),
        provider: localProviderName,
        model: settings.model_name || 'qwen3-vl:4b',
        timeout_secs: numberValue(settings.model_timeout_secs, 600, 10, 1800)
    };
    config.models.routes.local_text = {
        ...(config.models.routes.local_text || {}),
        provider: localProviderName,
        model: settings.model_name || 'qwen3-vl:4b',
        timeout_secs: numberValue(settings.model_timeout_secs, 600, 10, 1800)
    };

    if (settings.provider_type === 'openai_compatible') {
        const cloudProviderName = firstProviderEntry(config, 'openai_compatible')?.[0] || 'cloud';
        config.models.providers[cloudProviderName] = {
            ...(config.models.providers[cloudProviderName] || {}),
            provider_type: 'openai_compatible',
            endpoint: settings.cloud_endpoint || '',
            api_key_env: config.models.providers[cloudProviderName]?.api_key_env || 'COZMIO_CLOUD_API_KEY'
        };
        config.models.routes.cloud_default = {
            ...(config.models.routes.cloud_default || {}),
            provider: cloudProviderName,
            model: settings.cloud_model || settings.model_name || 'gpt-4o',
            timeout_secs: numberValue(settings.text_model_timeout_secs, 600, 10, 1800)
        };
        config.models.default_route = 'cloud_default';
    } else {
        config.models.default_route = 'local_vision';
    }
    config.agents.routes.recall_agent = config.models.default_route;
    config.agents.routes.memory_curator = config.models.default_route;
    config.agents.routes.main_loop = config.models.default_route;
    config.agents.routes.chat_with_memory = config.models.default_route;
    config.agents.default_route = config.models.default_route;

    return config;
}

function setConfigStatus(panel, { rootConfig = null, configPath = null, loadStatus = null, saveStatus = null } = {}) {
    const schema = panel.querySelector('#settings-config-schema');
    const path = panel.querySelector('#settings-config-path');
    const dataRoot = panel.querySelector('#settings-data-root');
    const status = panel.querySelector('#settings-config-status');
    if (schema && rootConfig) schema.textContent = `schema ${rootConfig.schema_version || '-'}`;
    if (path && configPath) path.textContent = configPath;
    if (dataRoot && rootConfig) dataRoot.textContent = rootConfig.roots?.data_root || 'cozmio';
    if (status) {
        const load = loadStatus || panel.__configLoadStatus || 'pending';
        const save = saveStatus || panel.__configSaveStatus || 'pending';
        status.textContent = `load: ${load} / save: ${save}`;
    }
    if (loadStatus) panel.__configLoadStatus = loadStatus;
    if (saveStatus) panel.__configSaveStatus = saveStatus;
}

/**
 * Discover available models from Ollama or Cloud API
 */
async function discoverModels(panel) {
    const statusDiv = panel.querySelector('#discover-status');
    const providerType = panel.querySelector('#provider-type')?.value || 'ollama';

    if (providerType === 'openai_compatible') {
        // Cloud mode: fetch models from cloud API
        statusDiv.textContent = '正在获取云端模型列表...';
        try {
            const models = await invoke('list_cloud_models');
            if (models && models.length > 0) {
                statusDiv.textContent = `找到 ${models.length} 个模型`;
            } else {
                statusDiv.textContent = '未找到模型';
            }
        } catch (err) {
            console.error('Failed to list cloud models:', err);
            statusDiv.textContent = '获取失败：' + err;
        }
        return;
    }

    // Ollama mode: original logic
    const select = panel.querySelector('#model-name');
    const ollamaUrl = panel.querySelector('#ollama-url')?.value || 'http://localhost:11434';

    statusDiv.textContent = '正在刷新模型列表...';
    select.innerHTML = '<option value="">正在刷新</option>';

    try {
        const models = await invoke('list_models');

        select.innerHTML = '<option value="">选择模型</option>';
        if (models && models.length > 0) {
            models.forEach(model => {
                const option = document.createElement('option');
                option.value = model;
                option.textContent = model;
                select.appendChild(option);
            });
            statusDiv.textContent = `找到 ${models.length} 个模型`;
            // Auto-select the first model
            select.value = models[0];
        } else {
            statusDiv.textContent = '未找到模型';
        }
    } catch (err) {
        console.error('Failed to discover models:', err);
        select.innerHTML = '<option value="">刷新失败</option>';
        statusDiv.textContent = '刷新失败：' + err;
    }
}

/**
 * Load settings into the panel
 * @param {HTMLElement} panel - The panel element
 * @param {boolean} reset - If true, load default values instead of from config
 */
export async function loadSettings(panel, reset = false) {
    try {
        let rootConfig;
        let configPath = panel.__runtimeConfigPath || null;
        let updateState = null;
        let appVersion = null;

        if (reset) {
            if (panel.__runtimeConfig) {
                rootConfig = panel.__runtimeConfig;
            } else {
                [rootConfig, configPath] = await Promise.all([
                    invoke('get_runtime_config'),
                    invoke('get_runtime_config_path')
                ]);
            }
        } else {
            [rootConfig, configPath] = await Promise.all([
                invoke('get_runtime_config'),
                invoke('get_runtime_config_path')
            ]);
        }
        const config = settingsFromRuntimeConfig(reset ? defaultRuntimeConfig() : rootConfig);
        panel.__runtimeConfig = rootConfig;
        panel.__runtimeConfigPath = configPath;
        setConfigStatus(panel, {
            rootConfig,
            configPath,
            loadStatus: 'loaded',
            saveStatus: reset ? 'unsaved reset' : panel.__configSaveStatus || 'pending'
        });

        try {
            [updateState, appVersion] = await Promise.all([
                invoke('get_update_state'),
                invoke('get_app_version')
            ]);
        } catch (err) {
            console.warn('Failed to load update metadata:', err);
        }

        // Populate form fields
        const ollamaUrlInput = panel.querySelector('#ollama-url');
        const modelNameInput = panel.querySelector('#model-name');
        const pollIntervalInput = panel.querySelector('#poll-interval');
        const windowChangeCheckbox = panel.querySelector('#window-change-detection');
        const executeAutoCheckbox = panel.querySelector('#execute-auto');
        const shadowModeCheckbox = panel.querySelector('#shadow-mode-enabled');
        const executeDelayInput = panel.querySelector('#execute-delay');

        if (ollamaUrlInput) ollamaUrlInput.value = config.ollama_url || '';
        // For select elements, ensure the saved model exists as an option first
        if (modelNameInput) {
            const savedModel = config.model_name || '';
            // Check if the saved model already exists in options
            const existingOption = Array.from(modelNameInput.options).find(opt => opt.value === savedModel);
            if (!existingOption && savedModel) {
                // Add the saved model as an option if it doesn't exist
                const option = document.createElement('option');
                option.value = savedModel;
                option.textContent = savedModel + '（已保存）';
                modelNameInput.appendChild(option);
            }
            modelNameInput.value = savedModel;
        }

        // Populate provider type and cloud config fields
        const providerTypeSelect = panel.querySelector('#provider-type');
        if (providerTypeSelect) providerTypeSelect.value = config.provider_type || 'ollama';

        const cloudEndpointInput = panel.querySelector('#cloud-endpoint');
        if (cloudEndpointInput) cloudEndpointInput.value = config.cloud_endpoint || '';

        const cloudApiKeyInput = panel.querySelector('#cloud-api-key');
        if (cloudApiKeyInput) cloudApiKeyInput.value = '';
        const cloudApiKeyEnv = panel.querySelector('#cloud-api-key-status strong');
        if (cloudApiKeyEnv) cloudApiKeyEnv.textContent = config.cloud_api_key_env || 'COZMIO_CLOUD_API_KEY';

        const cloudModelInput = panel.querySelector('#cloud-model');
        if (cloudModelInput) cloudModelInput.value = config.cloud_model || '';

        const modelTimeoutInput = panel.querySelector('#model-timeout-secs');
        if (modelTimeoutInput) modelTimeoutInput.value = config.model_timeout_secs || 600;

        const cloudTimeoutInput = panel.querySelector('#cloud-timeout-secs');
        if (cloudTimeoutInput) cloudTimeoutInput.value = config.text_model_timeout_secs || 60;

        // Toggle visibility of Ollama/Cloud blocks
        toggleProviderBlock(panel);

        if (pollIntervalInput) pollIntervalInput.value = config.poll_interval_secs || 3;
        if (windowChangeCheckbox) windowChangeCheckbox.checked = config.window_change_detection !== false;
        if (executeAutoCheckbox) executeAutoCheckbox.checked = config.execute_auto === true;
        if (shadowModeCheckbox) shadowModeCheckbox.checked = config.shadow_mode_enabled === true;
        const autonomyModeSelect = panel.querySelector('#autonomy-mode');
        if (autonomyModeSelect) autonomyModeSelect.value = config.autonomy_mode || 'confirm_dispatch';
        if (executeDelayInput) executeDelayInput.value = config.execute_delay_secs || 1;
        const updateChannelSelect = panel.querySelector('#update-channel');
        if (updateChannelSelect) updateChannelSelect.textContent = config.update_channel || 'stable';
        const screenpipeEnabledCheckbox = panel.querySelector('#screenpipe-enabled');
        if (screenpipeEnabledCheckbox) screenpipeEnabledCheckbox.checked = config.screenpipe_enabled !== false;
        const screenpipeBaseUrlInput = panel.querySelector('#screenpipe-base-url');
        if (screenpipeBaseUrlInput) screenpipeBaseUrlInput.value = config.screenpipe_base_url || 'http://localhost:3030';
        const screenpipeContentTypeSelect = panel.querySelector('#screenpipe-content-type');
        if (screenpipeContentTypeSelect) screenpipeContentTypeSelect.value = config.screenpipe_content_type || 'all';
        const screenpipeImportLimitInput = panel.querySelector('#screenpipe-import-limit');
        if (screenpipeImportLimitInput) screenpipeImportLimitInput.value = config.screenpipe_import_limit || 20;

        const thinkingDisplayModeSelect = panel.querySelector('#thinking-display-mode');
        const chatDisplayModeSelect = panel.querySelector('#chat-display-mode');
        if (thinkingDisplayModeSelect) thinkingDisplayModeSelect.value = config.thinking_display_mode || 'dim';
        if (chatDisplayModeSelect) chatDisplayModeSelect.value = config.chat_display_mode || 'quiet';

        refreshSettingsSummary(panel, config, updateState, appVersion, { rootConfig, configPath });
        if (reset) {
            const routeNote = panel.querySelector('#route-snapshot-save-note');
            if (routeNote) {
                routeNote.textContent = '表单字段已重置为默认值；保存时只合并可编辑字段，不替换完整 cozmio.json。';
            }
            await refreshAgentRouteSnapshots(panel);
        } else {
            const routeNote = panel.querySelector('#route-snapshot-save-note');
            if (routeNote) {
                routeNote.textContent = 'Recall agent route binding 在配置文件中独立管理，不会随默认模型自动改写。';
            }
            await refreshAgentRouteSnapshots(panel);
        }

    } catch (err) {
        console.error('Failed to load settings:', err);
        setConfigStatus(panel, {
            loadStatus: 'error',
            saveStatus: panel.__configSaveStatus || 'pending'
        });
        alert('设置读取失败：' + err);
    }
}

/**
 * Save settings from the panel to config file
 * @param {HTMLElement} panel - The panel element
 */
async function saveSettings(panel) {
    const saveBtn = panel.querySelector('#save-btn');
    try {
        const providerType = panel.querySelector('#provider-type')?.value || 'ollama';

        // Validate cloud config if provider is openai_compatible
        if (providerType === 'openai_compatible') {
            const endpoint = panel.querySelector('#cloud-endpoint')?.value?.trim();
            if (!endpoint) {
                alert('云端 API 地址不能为空');
                return;
            }
        }

        if (saveBtn) saveBtn.disabled = true;
        setConfigStatus(panel, {
            rootConfig: panel.__runtimeConfig,
            configPath: panel.__runtimeConfigPath,
            loadStatus: panel.__configLoadStatus || 'loaded',
            saveStatus: 'saving'
        });

        const config = {
            ollama_url: panel.querySelector('#ollama-url')?.value || 'http://localhost:11434',
            model_name: panel.querySelector('#model-name')?.value || 'qwen3-vl:4b',
            poll_interval_secs: parseInt(panel.querySelector('#poll-interval')?.value, 10) || 3,
            memory_flywheel_enabled: panel.__runtimeConfig?.memory?.flywheel_enabled !== false,
            memory_maintenance_mode: panel.__runtimeConfig?.memory?.maintenance_mode || 'local',
            consolidation_model_name: panel.__runtimeConfig?.memory?.consolidation_model || null,
            provider_type: providerType,
            cloud_endpoint: panel.querySelector('#cloud-endpoint')?.value || '',
            cloud_model: panel.querySelector('#cloud-model')?.value || '',
            model_timeout_secs: parseInt(panel.querySelector('#model-timeout-secs')?.value, 10) || 600,
            text_model_timeout_secs: parseInt(panel.querySelector('#cloud-timeout-secs')?.value, 10) || 600,
            screenpipe_enabled: panel.querySelector('#screenpipe-enabled')?.checked !== false,
            screenpipe_base_url: panel.querySelector('#screenpipe-base-url')?.value || 'http://localhost:3030',
            screenpipe_content_type: panel.querySelector('#screenpipe-content-type')?.value || 'all',
            screenpipe_import_limit: parseInt(panel.querySelector('#screenpipe-import-limit')?.value, 10) || 20,
            thinking_display_mode: panel.querySelector('#thinking-display-mode')?.value || 'dim',
            chat_display_mode: panel.querySelector('#chat-display-mode')?.value || 'quiet'
        };
        const currentRootConfig = panel.__runtimeConfig || await invoke('get_runtime_config');
        const runtimeConfig = applySettingsToRuntimeConfig(currentRootConfig, config);

        await invoke('save_runtime_config', { config: runtimeConfig });
        panel.__runtimeConfig = runtimeConfig;
        localStorage.setItem('cozmio_thinking_display_mode', config.thinking_display_mode);
        localStorage.setItem('cozmio_chat_display_mode', config.chat_display_mode);
        setConfigStatus(panel, {
            rootConfig: runtimeConfig,
            configPath: panel.__runtimeConfigPath,
            loadStatus: 'loaded',
            saveStatus: 'saved'
        });
        refreshSettingsSummary(panel, settingsFromRuntimeConfig(runtimeConfig), null, null, {
            rootConfig: runtimeConfig,
            configPath: panel.__runtimeConfigPath
        });
        await refreshAgentRouteSnapshots(panel);
        alert('设置已保存；Agent route binding 未自动改写。');
    } catch (err) {
        console.error('Failed to save settings:', err);
        setConfigStatus(panel, {
            rootConfig: panel.__runtimeConfig,
            configPath: panel.__runtimeConfigPath,
            loadStatus: panel.__configLoadStatus || 'loaded',
            saveStatus: 'error'
        });
        alert('设置保存失败：' + err);
    } finally {
        if (saveBtn) saveBtn.disabled = false;
    }
}

async function refreshAgentRouteSnapshots(panel) {
    try {
        const [recall, curator] = await Promise.all([
            invoke('get_agent_route_snapshot', { agentKey: 'recall_agent' }),
            invoke('get_agent_route_snapshot', { agentKey: 'memory_curator' })
        ]);
        renderAgentRouteSnapshot(panel, 'recall', recall);
        renderAgentRouteSnapshot(panel, 'curator', curator);
    } catch (err) {
        const diagnostic = {
            status: 'red',
            source: 'command_error',
            diagnostics: [{ level: 'red', code: 'command_error', message: String(err) }]
        };
        renderAgentRouteSnapshot(panel, 'recall', { ...diagnostic, agent_key: 'recall_agent' });
        renderAgentRouteSnapshot(panel, 'curator', { ...diagnostic, agent_key: 'memory_curator' });
    }
}

function renderAgentRouteSnapshot(panel, key, snapshot) {
    const statusEl = panel.querySelector(`#route-snapshot-${key}-status`);
    const detailEl = panel.querySelector(`#route-snapshot-${key}-detail`);
    if (!statusEl || !detailEl) return;

    const status = snapshot?.status || 'red';
    const route = snapshot?.route_key || '-';
    statusEl.textContent = `${status}: ${route}`;
    statusEl.dataset.status = status;

    if (status === 'green' || status === 'amber') {
        const provider = snapshot.provider_key || '-';
        const providerType = snapshot.provider_type || '-';
        const endpoint = snapshot.endpoint || '-';
        const model = snapshot.model || '-';
        const timeout = snapshot.timeout_secs || '-';
        const source = snapshot.source || '-';
        const configSource = snapshot.config_source || '-';
        const fallbackSource = snapshot.fallback_source || 'none';
        const diag = (snapshot.diagnostics || []).map(item => item.message).join(' / ');
        detailEl.textContent = `${provider} / ${providerType} / ${endpoint} / ${model} / ${timeout}s / ${source} / config: ${configSource} / fallback: ${fallbackSource}${diag ? ` / ${diag}` : ''}`;
        return;
    }

    const firstDiagnostic = (snapshot?.diagnostics || [])[0];
    const configSource = snapshot?.config_source || '-';
    detailEl.textContent = `${firstDiagnostic?.message || '缺少 route snapshot。'} / config: ${configSource}`;
}

function refreshSettingsSummary(panel, config, updateState, appVersion, runtimeInfo = {}) {
    const versionText = appVersion ? `v${appVersion}` : 'v-';
    const appVersionChip = panel.querySelector('#app-version-chip');
    const appVersionValue = panel.querySelector('#app-version-value');
    const updateStateText = panel.querySelector('#settings-update-state');
    const updateStateDetail = panel.querySelector('#settings-update-state-detail');
    const updateChannelSummary = panel.querySelector('#settings-update-channel-summary');
    const updateStatusText = panel.querySelector('#update-status-text');
    const updateStatusDetail = panel.querySelector('#update-status-detail');
    const updateLastCheck = panel.querySelector('#update-last-check');
    const memoryFlywheelStatus = panel.querySelector('#memory-flywheel-status');
    const memoryMaintenanceMode = panel.querySelector('#memory-maintenance-mode');
    const screenpipeStatus = panel.querySelector('#screenpipe-status');

    setConfigStatus(panel, {
        rootConfig: runtimeInfo.rootConfig || panel.__runtimeConfig,
        configPath: runtimeInfo.configPath || panel.__runtimeConfigPath,
        loadStatus: panel.__configLoadStatus || 'loaded',
        saveStatus: panel.__configSaveStatus || 'pending'
    });
    if (appVersionChip) appVersionChip.textContent = versionText;
    if (appVersionValue && appVersion) appVersionValue.textContent = versionText;
    if (updateChannelSummary) updateChannelSummary.textContent = config.update_channel || 'stable';
    if (updateLastCheck) updateLastCheck.textContent = config.last_check_at || '未检查';

    if (updateState !== null) {
        const updateInfo = describeUpdateState(updateState);
        if (updateStateText) updateStateText.textContent = updateInfo.title;
        if (updateStateDetail) updateStateDetail.textContent = updateInfo.detail;
        if (updateStatusText) updateStatusText.textContent = updateInfo.title;
        if (updateStatusDetail) updateStatusDetail.textContent = updateInfo.detail;
    }

    if (memoryFlywheelStatus) {
        memoryFlywheelStatus.textContent = config.memory_flywheel_enabled === false ? '已关闭' : '已开启';
    }
    if (memoryMaintenanceMode) {
        memoryMaintenanceMode.textContent = config.memory_maintenance_mode || 'local';
    }
    if (screenpipeStatus) {
        screenpipeStatus.textContent = config.screenpipe_enabled === false ? '已关闭' : '已开启';
    }
}

function describeUpdateState(updateState) {
    if (!updateState || updateState === 'None') {
        return {
            title: '当前没有待处理更新',
            detail: '可以手动检查是否有新版本。'
        };
    }

    if (typeof updateState === 'string') {
        if (updateState === 'ReadyToRestart') {
            return {
                title: '已准备重启',
                detail: '更新包已就绪，重启即可完成。'
            };
        }
        return {
            title: '更新状态未知',
            detail: updateState
        };
    }

    if (updateState.Pending) {
        return {
            title: `已安装 ${updateState.Pending.version}`,
            detail: '等待重启后完成切换。'
        };
    }

    if (updateState.ReadyToRestart) {
        return {
            title: '已准备重启',
            detail: '更新包已就绪，重启即可完成。'
        };
    }

    return {
        title: '更新状态未知',
        detail: '读取到了未识别的更新状态。'
    };
}
