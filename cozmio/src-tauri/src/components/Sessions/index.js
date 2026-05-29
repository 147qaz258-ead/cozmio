import { escapeHtml } from './utils.js';

export function createSessions() {
    const panel = document.createElement('div');
    panel.id = 'panel-history';
    panel.className = 'content-panel sessions-panel';
    panel.innerHTML = `
        <div class="panel-title">会话</div>
        <div class="empty-state" style="padding: 40px 20px; text-align: center; color: var(--text-secondary);">
            会话模块已退役。旧的执行端会话、影子提案、决策队列功能已移除。
        </div>
    `;
    return panel;
}

export async function loadSessions(_panel) {
    // No-op — all sub-modules retired with legacy_popup_loop archive.
}
