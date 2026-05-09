/**
 * Settings - Configuration panel for model, monitor, and execution settings
 */

const { invoke } = window.__TAURI__.core;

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
                <button class="settings-category-tab" type="button" role="tab" aria-selected="false" data-settings-tab="appearance">外观</button>
            </div>

            <div class="settings-category-content">
                <div class="config-section settings-section active" data-settings-section="general" role="tabpanel">
                    <div class="section-title">常规</div>
                    <div class="settings-section-copy">
                        <div class="settings-section-heading">桌面产品壳</div>
                        <div class="section-subtitle">配置 Cozmio 的模型、观察、执行、记忆、更新与外观入口。更改后点击保存生效。</div>
                    </div>
                </div>

                <div class="config-section settings-section" data-settings-section="model" role="tabpanel" hidden>
                    <div class="section-title">模型</div>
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
                        <label class="form-checkbox">
                            <input type="checkbox" id="request-native-dialog">
                            <span>优先使用系统确认对话框</span>
                        </label>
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
                    <div class="empty-state">记忆飞轮设置沿用当前配置，详细管理在记忆页进行。</div>
                </div>

                <div class="config-section settings-section" data-settings-section="update" role="tabpanel" hidden>
                    <div class="section-title">更新</div>
                    <div class="empty-state">更新通道由配置文件保存，检查与重启在工作台处理。</div>
                </div>

                <div class="config-section settings-section" data-settings-section="appearance" role="tabpanel" hidden>
                    <div class="section-title">外观</div>
                    <div class="empty-state">当前使用系统字体与工作站视觉语言。</div>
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

    panel.querySelectorAll('[data-settings-tab]').forEach(tab => {
        tab.addEventListener('click', () => {
            switchSettingsSection(panel, tab.dataset.settingsTab);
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
 * Discover available models from Ollama
 */
async function discoverModels(panel) {
    const statusDiv = panel.querySelector('#discover-status');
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

        if (reset) {
            // Load default configuration
            config = {
                ollama_url: 'http://localhost:11434',
                model_name: 'qwen3-vl:4b',
                poll_interval_secs: 3,
                window_change_detection: true,
                execute_auto: true,
                request_use_native_dialog: true,
                execute_delay_secs: 1,
                shadow_mode_enabled: false,
                autonomy_mode: 'confirm_dispatch',
                memory_flywheel_enabled: true,
                memory_maintenance_mode: 'local',
                consolidation_model_name: null,
                last_check_at: null,
                update_channel: 'stable'
            };
        } else {
            // Load from config file
            config = await invoke('get_config');
        }

        // Populate form fields
        const ollamaUrlInput = panel.querySelector('#ollama-url');
        const modelNameInput = panel.querySelector('#model-name');
        const pollIntervalInput = panel.querySelector('#poll-interval');
        const windowChangeCheckbox = panel.querySelector('#window-change-detection');
        const executeAutoCheckbox = panel.querySelector('#execute-auto');
        const requestNativeDialogCheckbox = panel.querySelector('#request-native-dialog');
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
        if (pollIntervalInput) pollIntervalInput.value = config.poll_interval_secs || 3;
        if (windowChangeCheckbox) windowChangeCheckbox.checked = config.window_change_detection !== false;
        if (executeAutoCheckbox) executeAutoCheckbox.checked = config.execute_auto === true;
        if (requestNativeDialogCheckbox) requestNativeDialogCheckbox.checked = config.request_use_native_dialog !== false;
        if (shadowModeCheckbox) shadowModeCheckbox.checked = config.shadow_mode_enabled === true;
        const autonomyModeSelect = panel.querySelector('#autonomy-mode');
        if (autonomyModeSelect) autonomyModeSelect.value = config.autonomy_mode || 'confirm_dispatch';
        if (executeDelayInput) executeDelayInput.value = config.execute_delay_secs || 1;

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
        const currentConfig = await invoke('get_config');
        const config = {
            ...currentConfig,
            ollama_url: panel.querySelector('#ollama-url')?.value || 'http://localhost:11434',
            model_name: panel.querySelector('#model-name')?.value || 'qwen3-vl:4b',
            poll_interval_secs: parseInt(panel.querySelector('#poll-interval')?.value, 10) || 3,
            window_change_detection: panel.querySelector('#window-change-detection')?.checked || false,
            execute_auto: panel.querySelector('#execute-auto')?.checked || false,
            request_use_native_dialog: panel.querySelector('#request-native-dialog')?.checked || false,
            shadow_mode_enabled: panel.querySelector('#shadow-mode-enabled')?.checked || false,
            autonomy_mode: panel.querySelector('#autonomy-mode')?.value || 'confirm_dispatch',
            execute_delay_secs: parseInt(panel.querySelector('#execute-delay')?.value, 10) || 1,
            memory_flywheel_enabled: currentConfig.memory_flywheel_enabled !== false,
            memory_maintenance_mode: currentConfig.memory_maintenance_mode || 'local',
            consolidation_model_name: currentConfig.consolidation_model_name || null,
            last_check_at: currentConfig.last_check_at || null,
            update_channel: currentConfig.update_channel || 'stable'
        };

        await invoke('save_config', { config });
        alert('设置已保存');
    } catch (err) {
        console.error('Failed to save settings:', err);
        alert('设置保存失败：' + err);
    }
}
