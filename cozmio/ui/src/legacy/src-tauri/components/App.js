/**
 * App - Main application component integrating all UI panels
 */

const tauriCore = window.__TAURI__ && window.__TAURI__.core;
const tauriEvent = window.__TAURI__ && window.__TAURI__.event;
const tauriWindow = window.__TAURI__ && window.__TAURI__.window;
const invoke = tauriCore && tauriCore.invoke ? tauriCore.invoke : async () => null;
const listen = tauriEvent && tauriEvent.listen ? tauriEvent.listen : async () => () => {};
const getCurrentWindow = tauriWindow && tauriWindow.getCurrentWindow
    ? tauriWindow.getCurrentWindow
    : () => ({
        minimize: async () => {},
        isMaximized: async () => false,
        unmaximize: async () => {},
        maximize: async () => {},
        hide: async () => {}
    });

import { createStatusPanel, updateStatusPanel, initStateUpdateListener, fetchAndApplyRunningState } from './StatusPanel.js';
import { createSettings, loadSettings } from './Settings.js';
import { createRecallWorkbench, loadRecallWorkbench } from './RecallWorkbench.js';
import { createAgentOffice, loadAgentOffice } from './AgentOffice.js';
import { createDevicePanel, loadDevicePanel } from './DevicePanel.js';
import { createMarketView } from './MarketView.js';
import { buildExecutionPresence, presenceStatusLabel } from './PresenceModel.js';
import { brandMarkSvg } from './BrandMark.js';

function icon(name) {
    const icons = {
        home: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 9l9-7 9 7v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/><polyline points="9 22 9 12 15 12 15 22"/></svg>',
        office: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 20V8l8-4 8 4v12"/><path d="M8 20v-7h8v7"/><path d="M9 10h.01"/><path d="M15 10h.01"/></svg>',
        chat: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/></svg>',
        market: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 10h16l-1 10H5z"/><path d="M7 10V7a5 5 0 0 1 10 0v3"/><path d="M9 14h6"/></svg>',
        device: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M8 4h8a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2z"/><path d="M10 8h4"/><path d="M12 16h.01"/><path d="M18 9h2"/><path d="M18 15h2"/></svg>',
        settings: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 8.5a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7z"/><path d="M19 12h2"/><path d="M3 12h2"/><path d="M12 3v2"/><path d="M12 19v2"/><path d="m17 7 1.4-1.4"/><path d="M5.6 18.4 7 17"/><path d="M17 17l1.4 1.4"/><path d="M5.6 5.6 7 7"/></svg>',
        plus: '<svg viewBox="0 0 24 24" aria-hidden="true"><line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/></svg>',
        search: '<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="11" cy="11" r="8"/><line x1="21" y1="21" x2="16.65" y2="16.65"/></svg>',
        chevronDown: '<svg viewBox="0 0 24 24" aria-hidden="true"><polyline points="6 9 12 15 18 9"/></svg>',
        minimize: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12h14"/></svg>',
        maximize: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 7h10v10H7z"/></svg>',
        close: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="m7 7 10 10"/><path d="m17 7-10 10"/></svg>'
    };
    return icons[name] || '';
}

/**
 * Mount the application to a DOM element
 * @param {HTMLElement} el - The container element
 */
export function mount(el) {
    // Build the main app HTML structure
    el.innerHTML = `
        <!-- Title Bar removed: OS native decorations already supply
             the title + minimize/maximize/close. The previous custom
             .title-bar duplicated the OS bar and showed a stray gray
             strip below the OS title. Status dot/label moved to the
             floating MiniDot + sidebar StatusPanel which still exist. -->

        <!-- Main Container -->
        <div class="main-container">
            <!-- Sidebar -->
            <nav class="sidebar" id="sidebar">
                <div class="sidebar-brand">
                    <span class="sidebar-brand-mark">${brandMarkSvg(28)}</span>
                    <span class="sidebar-brand-text">Cozmio</span>
                    <span class="sidebar-brand-version">v0.8.2</span>
                </div>
                <div class="sidebar-new-task">
                    <button class="new-task-btn" id="new-task-btn">
                        <span class="nav-icon">${icon('plus')}</span>
                        <span>新建任务</span>
                    </button>
                </div>
                <ul class="sidebar-nav">
                    <li class="nav-item active" data-panel="home">
                        <span class="nav-icon">${icon('home')}</span>
                        <span class="nav-text">主页</span>
                    </li>
                    <li class="nav-item" data-panel="recall">
                        <span class="nav-icon">${icon('chat')}</span>
                        <div class="nav-text-group">
                            <span class="nav-text">助理</span>
                            <span class="nav-sub-text">Claw</span>
                        </div>
                    </li>
                    <li class="nav-item" data-panel="office">
                        <span class="nav-icon">${icon('office')}</span>
                        <div class="nav-text-group">
                            <span class="nav-text">办公室</span>
                            <span class="nav-sub-text">团队协作</span>
                        </div>
                    </li>
                    <li class="nav-item" data-panel="market">
                        <span class="nav-icon">${icon('market')}</span>
                        <div class="nav-text-group">
                            <span class="nav-text">专家</span>
                            <span class="nav-sub-text">技能/连接器</span>
                        </div>
                    </li>
                    <li class="nav-item" data-panel="device">
                        <span class="nav-icon">${icon('device')}</span>
                        <div class="nav-text-group">
                            <span class="nav-text">硬件</span>
                            <span class="nav-sub-text">设备资源</span>
                        </div>
                    </li>
                </ul>
                <div class="sidebar-history" id="sidebar-history">
                    <div class="sidebar-history-label" id="history-toggle">
                        <span class="nav-icon">${icon('chevronDown')}</span>
                        <span>任务 (4)</span>
                    </div>
                    <div class="sidebar-history-list" id="history-list">
                        <div class="history-item" data-panel="recall"><span class="history-dot history-dot-active"></span><span class="history-title">前端 UI 重构讨论</span></div>
                        <div class="history-item" data-panel="recall"><span class="history-dot"></span><span class="history-title">记忆系统设计方案</span></div>
                        <div class="history-item" data-panel="recall"><span class="history-dot"></span><span class="history-title">API 端点设计方案</span></div>
                        <div class="history-item" data-panel="recall"><span class="history-dot"></span><span class="history-title">Dashboard 布局优化</span></div>
                    </div>
                    <div class="sidebar-history-label" id="spaces-toggle">
                        <span class="nav-icon">${icon('chevronDown')}</span>
                        <span>空间 (3)</span>
                    </div>
                    <div class="sidebar-history-list" id="spaces-list">
                        <div class="history-item"><span class="history-dot" style="background:#C96442;"></span><span class="history-title">项目文档</span></div>
                        <div class="history-item"><span class="history-dot" style="background:#2D8A4E;"></span><span class="history-title">设计资源</span></div>
                        <div class="history-item"><span class="history-dot" style="background:#D4A843;"></span><span class="history-title">会议记录</span></div>
                    </div>
                </div>
                <div class="sidebar-footer">
                    <div class="sidebar-footer-item" data-panel="settings">
                        <span class="nav-icon">${icon('settings')}</span>
                        <span>设置</span>
                    </div>
                </div>
            </nav>

            <!-- Panel Container -->
            <div class="panel-container" id="panel-container">
                <!-- Panels will be dynamically inserted here -->
            </div>
        </div>
    `;

    // Initialize the app
    initApp(el);
}

/**
 * Initialize the application
 * @param {HTMLElement} el - The container element
 */
async function initApp(el) {
    const panelContainer = el.querySelector('#panel-container');

    // 1. Create panels (only active pages)
    const statusPanel = createStatusPanel({}); // used as HomeView
    const recallPanel = createRecallWorkbench();
    const officePanel = createAgentOffice();
    const settingsPanel = createSettings();
    const devicePanel = createDevicePanel();

    // Market page
    const marketPanel = createMarketView();

    // 2. Add panels to container (Home is first/active by default)
    panelContainer.appendChild(statusPanel);
    panelContainer.appendChild(recallPanel);
    panelContainer.appendChild(officePanel);
    panelContainer.appendChild(marketPanel);
    panelContainer.appendChild(devicePanel);
    panelContainer.appendChild(settingsPanel);
    showPanel(panelContainer, 'home');

    // 3. Bind sidebar navigation events
    bindSidebarEvents(el, panelContainer);
    bindPanelSwitchEvents(el, panelContainer);

    // Bind new task button
    const newTaskBtn = el.querySelector('#new-task-btn');
    if (newTaskBtn) {
        newTaskBtn.addEventListener('click', () => {
            showPanel(panelContainer, 'recall');
            syncNavActive(el, 'recall');
        });
    }

    // Bind history items
    const historyItems = el.querySelectorAll('.history-item');
    historyItems.forEach((item) => {
        item.addEventListener('click', () => {
            const panelName = item.dataset.panel || 'recall';
            showPanel(panelContainer, panelName);
            syncNavActive(el, panelName);
        });
    });

    // Bind footer settings
    const settingsItem = el.querySelector('.sidebar-footer-item');
    if (settingsItem) {
        settingsItem.addEventListener('click', () => {
            const panelName = settingsItem.dataset.panel;
            if (panelName) {
                showPanel(panelContainer, panelName);
                syncNavActive(el, panelName);
            }
        });
    }

    // Bind global scroll listener for dynamic scrollbars
    const scrollTimeouts = new WeakMap();
    window.addEventListener('scroll', (e) => {
        const target = e.target;
        if (target && target.classList) {
            target.classList.add('is-scrolling');
            if (scrollTimeouts.has(target)) {
                clearTimeout(scrollTimeouts.get(target));
            }
            scrollTimeouts.set(target, setTimeout(() => {
                target.classList.remove('is-scrolling');
                scrollTimeouts.delete(target);
            }, 300));
        }
    }, true);

    // 5. Set up state update listener
    await initStateUpdateListener(statusPanel);

    // 7. Load initial state
    await fetchAndApplyRunningState(statusPanel);

    // Load office adapter facts without delaying the default workbench.
    loadAgentOffice(officePanel).catch((err) => {
        console.error('Failed to load agent office:', err);
    });

    // Load initial settings
    await loadSettings(settingsPanel);

    // Load initial device panel state without delaying the default workbench.
    loadDevicePanel(devicePanel).catch((err) => {
        console.error('Failed to load device panel:', err);
    });
}

/**
 * Bind sidebar navigation click events
 * @param {HTMLElement} el - The container element
 * @param {HTMLElement} panelContainer - The panel container element
 */
function bindSidebarEvents(el, panelContainer) {
    const navItems = el.querySelectorAll('.nav-item');

    navItems.forEach((item) => {
        item.addEventListener('click', () => {
            const panelName = item.dataset.panel;

            // Update active nav item
            navItems.forEach((nav) => nav.classList.remove('active'));
            item.classList.add('active');

            // Show corresponding panel
            showPanel(panelContainer, panelName);
        });
    });
}

function bindPanelSwitchEvents(el, panelContainer) {
    el.addEventListener('cozmio:switch-panel', (event) => {
        const panelName = event.detail && event.detail.panel;
        if (!panelName) return;
        syncNavActive(el, panelName);
        showPanel(panelContainer, panelName);
    });
}

/**
 * Sync sidebar nav active state with panel name
 * @param {HTMLElement} el - The container element
 * @param {string} panelName - The panel name to activate
 */
function syncNavActive(el, panelName) {
    const navItems = el.querySelectorAll('.nav-item');
    navItems.forEach((nav) => {
        nav.classList.toggle('active', nav.dataset.panel === panelName);
    });
}

/**
 * Show a specific panel by name
 * @param {HTMLElement} panelContainer - The panel container element
 * @param {string} panelName - The panel name
 */
function showPanel(panelContainer, panelName) {
    const panels = panelContainer.querySelectorAll('.content-panel');
    panels.forEach((panel) => {
        panel.classList.remove('active');
    });

    const targetPanel = panelContainer.querySelector(`#panel-${panelName}`);
    if (targetPanel) {
        targetPanel.classList.add('active');
        if (panelName === 'office') {
            loadAgentOffice(targetPanel).catch((err) => {
                console.error('Failed to refresh agent office:', err);
            });
        } else if (panelName === 'recall') {
            loadRecallWorkbench(targetPanel).catch((err) => {
                console.error('Failed to refresh recall workbench:', err);
            });
        } else if (panelName === 'device') {
            loadDevicePanel(targetPanel).catch((err) => {
                console.error('Failed to refresh device panel:', err);
            });
        } else if (panelName === 'settings') {
            loadSettings(targetPanel).catch((err) => {
                console.error('Failed to refresh settings:', err);
            });
        }
    }
}

/**
 * Bind window control button events
 * @param {HTMLElement} el - The container element
 */
function bindWindowControls(el) {
    const minimizeBtn = el.querySelector('#minimize-btn');
    const maximizeBtn = el.querySelector('#maximize-btn');
    const closeBtn = el.querySelector('#close-btn');

    if (minimizeBtn) {
        minimizeBtn.addEventListener('click', async () => {
            try {
                const window = getCurrentWindow();
                await window.minimize();
            } catch (err) {
                console.error('Failed to minimize:', err);
            }
        });
    }

    if (maximizeBtn) {
        maximizeBtn.addEventListener('click', async () => {
            try {
                const window = getCurrentWindow();
                const isMaximized = await window.isMaximized();
                if (isMaximized) {
                    await window.unmaximize();
                } else {
                    await window.maximize();
                }
            } catch (err) {
                console.error('Failed to toggle maximize:', err);
            }
        });
    }

    if (closeBtn) {
        closeBtn.addEventListener('click', async () => {
            try {
                const window = getCurrentWindow();
                await window.hide();
            } catch (err) {
                console.error('Failed to hide window:', err);
            }
        });
    }
}

/**
 * Sync the header dot with backend state via state-update events.
 * Mirrors MiniDot's computeMiniState logic so the header dot matches
 * the floating dot's color at all times.
 */
async function initHeaderDotState() {
    let pendingStatus = null;
    let renderQueued = false;
    let lastAppliedStatus = null;

    function applyDot(overallStatus) {
        if (lastAppliedStatus === overallStatus) return;
        lastAppliedStatus = overallStatus;
        const dot = document.getElementById('header-state-dot');
        const label = document.getElementById('header-state-label');
        if (!dot) return;
        dot.className = 'header-state-dot';
        if (overallStatus) dot.classList.add(overallStatus);
        if (label) label.textContent = presenceStatusLabel(overallStatus);
    }

    function queueApply(overallStatus) {
        pendingStatus = overallStatus;
        if (renderQueued) return;
        renderQueued = true;
        requestAnimationFrame(() => {
            renderQueued = false;
            applyDot(pendingStatus);
        });
    }

    // Listen for state updates and update dot
    await listen('state-update', (event) => {
        const presence = buildExecutionPresence(event.payload || {});
        queueApply(presence.overall_status);
    });

    // Fetch initial state
    try {
        const initialState = await invoke('get_ui_state');
        const presence = buildExecutionPresence(initialState || {});
        queueApply(presence.overall_status);
    } catch (err) {
        console.error('[App] Failed to sync header dot state:', err);
    }
}
