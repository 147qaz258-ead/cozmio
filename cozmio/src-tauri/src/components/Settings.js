/**
 * Settings - Configuration panel for model, monitor, and execution settings
 */

const { invoke } = window.__TAURI__.core;
const tauriEvent = window.__TAURI__ && window.__TAURI__.event;
const listen = tauriEvent && tauriEvent.listen ? tauriEvent.listen : async () => () => {};

import { brandMarkSvg } from './BrandMark.js';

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
                <button class="settings-category-tab active" type="button" role="tab" aria-selected="true" data-settings-tab="general">常规</button>
                <button class="settings-category-tab" type="button" role="tab" aria-selected="false" data-settings-tab="model">模型</button>
                <button class="settings-category-tab" type="button" role="tab" aria-selected="false" data-settings-tab="observe">观察</button>
                <button class="settings-category-tab" type="button" role="tab" aria-selected="false" data-settings-tab="execute">执行</button>
                <button class="settings-category-tab" type="button" role="tab" aria-selected="false" data-settings-tab="memory">记忆</button>
                <button class="settings-category-tab" type="button" role="tab" aria-selected="false" data-settings-tab="update">更新</button>
                <button class="settings-category-tab" type="button" role="tab" aria-selected="false" data-settings-tab="chat">聊天</button>
                <button class="settings-category-tab" type="button" role="tab" aria-selected="false" data-settings-tab="appearance">外观</button>
            </div>

            <div class="settings-category-content">
                <div class="config-section settings-section active" data-settings-section="general" role="tabpanel">
                    <div class="section-title">常规</div>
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
                            <div class="section-subtitle">分发与检查会使用这个通道。</div>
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
                </div>

                <div class="config-section settings-section" data-settings-section="observe" role="tabpanel" hidden>
                    <div class="section-title">观察</div>
                    <div class="form-group">
                        <label class="form-label" for="poll-interval">观察间隔</label>
                        <div class="input-with-suffix">
                            <input type="number" id="poll-interval" class="form-input" min="1" max="60" value="3">
                            <span class="input-suffix">秒</span>
                        </div>
                    </div>
                    <div class="form-group">
                        <label class="form-checkbox">
                            <input type="checkbox" id="window-change-detection">
                            <span>只在前台窗口变化时分析</span>
                        </label>
                    </div>
                </div>

                <div class="config-section settings-section" data-settings-section="execute" role="tabpanel" hidden>
                    <div class="section-title">执行</div>
                    <div class="form-group">
                        <label class="form-checkbox">
                            <input type="checkbox" id="execute-auto">
                            <span>允许自动执行已确认的高置信任务</span>
                        </label>
                    </div>
                    <div class="form-group">
                        <div class="empty-state">确认请求统一走系统通知，不再使用居中的原生确认对话框。</div>
                    </div>
                    <div class="form-group">
                        <label class="form-checkbox">
                            <input type="checkbox" id="shadow-mode-enabled">
                            <span>Shadow Mode：只记录本来会做什么，不自动派发</span>
                        </label>
                    </div>
                    <div class="form-group">
                        <label class="form-label" for="autonomy-mode">自治模式</label>
                        <select id="autonomy-mode" class="form-input">
                            <option value="observe_only">仅观察 — 不自动派发</option>
                            <option value="confirm_dispatch" selected>确认派发 — 需用户确认</option>
                            <option value="auto_dispatch_low_risk">低风险自动派发</option>
                        </select>
                    </div>
                    <div class="form-group">
                        <label class="form-label" for="execute-delay">执行延迟</label>
                        <div class="input-with-suffix">
                            <input type="number" id="execute-delay" class="form-input" min="0" max="30" value="1">
                            <span class="input-suffix">秒</span>
                        </div>
                    </div>
                </div>

                <div class="config-section settings-section" data-settings-section="memory" role="tabpanel" hidden>
                    <div class="section-title">记忆</div>
                    <div class="settings-section-copy">
                        <div class="settings-section-heading">记忆飞轮摘要</div>
                        <div class="section-subtitle">这里展示记忆相关的当前开关，详细管理仍在记忆页。</div>
                    </div>
                    <div class="settings-summary-grid">
                        <div class="settings-summary-card">
                            <div class="section-title">飞轮状态</div>
                            <div class="settings-summary-value" id="memory-flywheel-status">-</div>
                            <div class="section-subtitle">长期记忆整理是否启用。</div>
                        </div>
                        <div class="settings-summary-card">
                            <div class="section-title">维护模式</div>
                            <div class="settings-summary-value" id="memory-maintenance-mode">-</div>
                            <div class="section-subtitle">本地 / 云端 / 执行器。</div>
                        </div>
                        <div class="settings-summary-card">
                            <div class="section-title">Screenpipe</div>
                            <div class="settings-summary-value" id="screenpipe-status">-</div>
                            <div class="section-subtitle">可选事实源接入状态。</div>
                        </div>
                    </div>
                </div>

                <div class="config-section settings-section" data-settings-section="update" role="tabpanel" hidden>
                    <div class="section-title">更新</div>
                    <div class="settings-section-copy">
                        <div class="settings-section-heading">分发与升级</div>
                        <div class="section-subtitle">检查更新会联系分发服务，安装后进入待重启状态。</div>
                    </div>
                    <div class="settings-summary-grid">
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
                    <div class="form-group">
                        <label class="form-label" for="update-channel">更新通道</label>
                        <select id="update-channel" class="form-input">
                            <option value="stable">稳定版</option>
                            <option value="beta">测试版</option>
                        </select>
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
                </div>

                <div class="config-section settings-section" data-settings-section="chat" role="tabpanel" hidden>
                    <div class="section-title">聊天显示</div>
                    <div class="form-group">
                        <label class="form-label" for="thinking-display-mode">Thinking 显示模式</label>
                        <select id="thinking-display-mode" class="form-input">
                            <option value="dim">视觉弱化（推荐）</option>
                            <option value="fold">折叠</option>
                            <option value="hide">隐藏</option>
                            <option value="normal">正常显示</option>
                        </select>
                    </div>
                    <div class="form-group">
                        <label class="form-label" for="chat-display-mode">聊天显示模式</label>
                        <select id="chat-display-mode" class="form-input">
                            <option value="quiet">简洁（推荐）</option>
                            <option value="verbose">详细</option>
                            <option value="debug">调试</option>
                        </select>
                    </div>
                </div>

                <div class="config-section settings-section" data-settings-section="appearance" role="tabpanel" hidden>
                    <div class="section-title">外观</div>
                    <div class="settings-section-copy">
                        <div class="settings-section-heading">外观预览</div>
                        <div class="section-subtitle">这里把 logo、标题栏和桌面感统一起来，避免“像小孩子画的”。</div>
                    </div>
                    <div class="appearance-preview">
                        <div class="appearance-icon-frame">
                            ${brandMarkSvg(72)}
                        </div>
                        <div class="appearance-copy">
                            <div class="settings-summary-value">克制、干净、偏系统感</div>
                            <div class="section-subtitle">适合任务栏、设置页和安装包图标。</div>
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
        let config;
        let updateState = null;
        let appVersion = null;

        if (reset) {
            // Load default configuration
            config = {
                ollama_url: 'http://localhost:11434',
                model_name: 'qwen3-vl:4b',
                poll_interval_secs: 3,
                window_change_detection: true,
                execute_auto: true,
                request_use_native_dialog: false,
                execute_delay_secs: 1,
                shadow_mode_enabled: false,
                autonomy_mode: 'confirm_dispatch',
                memory_flywheel_enabled: true,
                memory_maintenance_mode: 'local',
                consolidation_model_name: null,
                last_check_at: null,
                update_channel: 'stable',
                provider_type: 'ollama',
                cloud_endpoint: '',
                cloud_api_key: '',
                cloud_model: '',
                model_timeout_secs: 600,
                text_model_timeout_secs: 60
            };
        } else {
            // Load from config file
            config = await invoke('get_config');
        }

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
        if (cloudApiKeyInput) cloudApiKeyInput.value = config.cloud_api_key || '';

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
        if (updateChannelSelect) updateChannelSelect.value = config.update_channel || 'stable';

        const thinkingDisplayModeSelect = panel.querySelector('#thinking-display-mode');
        const chatDisplayModeSelect = panel.querySelector('#chat-display-mode');
        if (thinkingDisplayModeSelect) thinkingDisplayModeSelect.value = config.thinking_display_mode || 'dim';
        if (chatDisplayModeSelect) chatDisplayModeSelect.value = config.chat_display_mode || 'quiet';

        refreshSettingsSummary(panel, config, updateState, appVersion);

    } catch (err) {
        console.error('Failed to load settings:', err);
        alert('设置读取失败：' + err);
    }
}

/**
 * Save settings from the panel to config file
 * @param {HTMLElement} panel - The panel element
 */
async function saveSettings(panel) {
    try {
        const providerType = panel.querySelector('#provider-type')?.value || 'ollama';

        // Validate cloud config if provider is openai_compatible
        if (providerType === 'openai_compatible') {
            const endpoint = panel.querySelector('#cloud-endpoint')?.value?.trim();
            const apiKey = panel.querySelector('#cloud-api-key')?.value?.trim();
            if (!endpoint) {
                alert('云端 API 地址不能为空');
                return;
            }
            if (!apiKey) {
                alert('API Key 不能为空');
                return;
            }
        }

        const currentConfig = await invoke('get_config');
        const config = {
            ...currentConfig,
            ollama_url: panel.querySelector('#ollama-url')?.value || 'http://localhost:11434',
            model_name: panel.querySelector('#model-name')?.value || 'qwen3-vl:4b',
            poll_interval_secs: parseInt(panel.querySelector('#poll-interval')?.value, 10) || 3,
            window_change_detection: panel.querySelector('#window-change-detection')?.checked || false,
            execute_auto: panel.querySelector('#execute-auto')?.checked || false,
            request_use_native_dialog: false,
            shadow_mode_enabled: panel.querySelector('#shadow-mode-enabled')?.checked || false,
            autonomy_mode: panel.querySelector('#autonomy-mode')?.value || 'confirm_dispatch',
            execute_delay_secs: parseInt(panel.querySelector('#execute-delay')?.value, 10) || 1,
            memory_flywheel_enabled: currentConfig.memory_flywheel_enabled !== false,
            memory_maintenance_mode: currentConfig.memory_maintenance_mode || 'local',
            consolidation_model_name: currentConfig.consolidation_model_name || null,
            last_check_at: currentConfig.last_check_at || null,
            update_channel: panel.querySelector('#update-channel')?.value || currentConfig.update_channel || 'stable',
            provider_type: providerType,
            cloud_endpoint: panel.querySelector('#cloud-endpoint')?.value || '',
            cloud_api_key: panel.querySelector('#cloud-api-key')?.value || '',
            cloud_model: panel.querySelector('#cloud-model')?.value || '',
            model_timeout_secs: parseInt(panel.querySelector('#model-timeout-secs')?.value, 10) || 600,
            text_model_timeout_secs: parseInt(panel.querySelector('#cloud-timeout-secs')?.value, 10) || 60,
            thinking_display_mode: panel.querySelector('#thinking-display-mode')?.value || 'dim',
            chat_display_mode: panel.querySelector('#chat-display-mode')?.value || 'quiet'
        };

        await invoke('save_config', { config });
        localStorage.setItem('cozmio_thinking_display_mode', config.thinking_display_mode);
        localStorage.setItem('cozmio_chat_display_mode', config.chat_display_mode);
        alert('设置已保存');
    } catch (err) {
        console.error('Failed to save settings:', err);
        alert('设置保存失败：' + err);
    }
}

function refreshSettingsSummary(panel, config, updateState, appVersion) {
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

    if (appVersionChip) appVersionChip.textContent = versionText;
    if (appVersionValue) appVersionValue.textContent = versionText;
    if (updateChannelSummary) updateChannelSummary.textContent = config.update_channel || 'stable';
    if (updateLastCheck) updateLastCheck.textContent = config.last_check_at || '未检查';

    const updateInfo = describeUpdateState(updateState);
    if (updateStateText) updateStateText.textContent = updateInfo.title;
    if (updateStateDetail) updateStateDetail.textContent = updateInfo.detail;
    if (updateStatusText) updateStatusText.textContent = updateInfo.title;
    if (updateStatusDetail) updateStatusDetail.textContent = updateInfo.detail;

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
