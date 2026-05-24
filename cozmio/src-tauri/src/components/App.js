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
import { createMemoryInspector, loadMemoryInspector } from './MemoryInspector.js';
import { createSessions, loadSessions } from './Sessions/index.js';
import { createChat } from './Chat.js';
import { buildExecutionPresence, presenceStatusLabel } from './PresenceModel.js';
import { brandMarkSvg } from './BrandMark.js';

function icon(name) {
    const icons = {
        workstation: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 6.5h16v10H4z"/><path d="M8 20h8"/><path d="M12 16.5V20"/></svg>',
        sessions: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 5h12v4H6z"/><path d="M6 15h12v4H6z"/><path d="M8 9v6"/><path d="M16 9v6"/></svg>',
        memory: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 5h10a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z"/><path d="M9 9h6"/><path d="M9 12h6"/><path d="M9 15h4"/></svg>',
        settings: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 8.5a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7z"/><path d="M19 12h2"/><path d="M3 12h2"/><path d="M12 3v2"/><path d="M12 19v2"/><path d="m17 7 1.4-1.4"/><path d="M5.6 18.4 7 17"/><path d="M17 17l1.4 1.4"/><path d="M5.6 5.6 7 7"/></svg>',
        chat: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/></svg>',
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
                </div>
                <ul class="sidebar-nav">
                    <li class="nav-item active" data-panel="status">
                        <span class="nav-icon">${icon('workstation')}</span>
                        <span class="nav-text">工作台</span>
                    </li>
                    <li class="nav-item" data-panel="history">
                        <span class="nav-icon">${icon('sessions')}</span>
                        <span class="nav-text">会话</span>
                    </li>
                    <li class="nav-item" data-panel="chat">
                        <span class="nav-icon">${icon('chat')}</span>
                        <span class="nav-text">聊天</span>
                    </li>
                    <li class="nav-item" data-panel="memory">
                        <span class="nav-icon">${icon('memory')}</span>
                        <span class="nav-text">记忆</span>
                    </li>
                    <li class="nav-item" data-panel="settings">
                        <span class="nav-icon">${icon('settings')}</span>
                        <span class="nav-text">设置</span>
                    </li>
                </ul>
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

    // 1. Create all panels
    const statusPanel = createStatusPanel({});
    const historyPanel = createSessions();
    const memoryPanel = createMemoryInspector();
    const settingsPanel = createSettings();
    const chatPanel = createChat();

    // 2. Add panels to container (status panel is first/active by default)
    panelContainer.appendChild(statusPanel);
    panelContainer.appendChild(historyPanel);
    panelContainer.appendChild(chatPanel);
    panelContainer.appendChild(memoryPanel);
    panelContainer.appendChild(settingsPanel);
    showPanel(panelContainer, 'status');

    // 3. Bind sidebar navigation events
    bindSidebarEvents(el, panelContainer);

    // 4. Window controls / header dot init removed along with the
    //    custom in-app title bar. The OS title bar provides
    //    minimize/maximize/close, and the floating MiniDot already
    //    surfaces presence/state. bindWindowControls() and
    //    initHeaderDotState() remain in this file but are unused.

    // 5. Set up state update listener
    await initStateUpdateListener(statusPanel);

    // 7. Load initial state
    await fetchAndApplyRunningState(statusPanel);

    // Load initial history
    await loadSessions(historyPanel);

    // Load initial memory snapshot
    await loadMemoryInspector(memoryPanel);

    // Load initial settings
    await loadSettings(settingsPanel);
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

/**
 * Show a specific panel by name
 * @param {HTMLElement} panelContainer - The panel container element
 * @param {string} panelName - The panel name (status, history, settings)
 */
function showPanel(panelContainer, panelName) {
    const panels = panelContainer.querySelectorAll('.content-panel');
    panels.forEach((panel) => {
        panel.classList.remove('active');
    });

    const targetPanel = panelContainer.querySelector(`#panel-${panelName}`);
    if (targetPanel) {
        targetPanel.classList.add('active');
        if (panelName === 'history') {
            loadSessions(targetPanel).catch((err) => {
                console.error('Failed to refresh sessions:', err);
            });
        } else if (panelName === 'memory') {
            loadMemoryInspector(targetPanel).catch((err) => {
                console.error('Failed to refresh memory inspector:', err);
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
