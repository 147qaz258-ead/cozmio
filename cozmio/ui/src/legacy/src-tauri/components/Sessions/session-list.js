import { invoke, escapeHtml, formatTime, statusLabel } from './utils.js';
import { executorLabel } from './adapter-cards.js';

export function normalizeSession(rawSession, fallbackId = '') {
    const session = rawSession || {};
    return {
        cozmio_session_id: session.cozmio_session_id || session.session_id || fallbackId,
        executor_id: session.executor_id || 'relay',
        provider_session_id: session.provider_session_id || session.session_id || '',
        trace_id: session.trace_id || '',
        status: session.status || 'unknown',
        task_summary: session.task_summary || '',
        started_at: session.started_at || 0,
        updated_at: session.updated_at || session.ended_at || null
    };
}

export async function loadSessionList(panel, onSelectSession) {
    const list = panel.querySelector('#session-list');
    if (!list) return;

    try {
        const sessions = await invoke('list_executor_sessions', { limit: 50 });
        if (!sessions || sessions.length === 0) {
            list.innerHTML = '<div class="empty-state">还没有执行会话。当 Cozmio 派发执行端或观测到真实来源会话后，会话会出现在这里。</div>';
            return;
        }

        list.innerHTML = sessions.map((rawSession) => {
            const session = normalizeSession(rawSession);
            return `
                <button class="session-row" data-session-id="${escapeHtml(session.cozmio_session_id)}">
                    <span class="session-row-main">${escapeHtml(session.task_summary || '未命名会话')}</span>
                    <span class="session-row-meta">
                        <span class="level-tag level-${escapeHtml(session.status || 'unknown')}">${escapeHtml(statusLabel(session.status))}</span>
                        <span>${escapeHtml(executorLabel(panel, session.executor_id))}</span>
                        <span>${escapeHtml(formatTime(session.started_at))}</span>
                    </span>
                </button>
            `;
        }).join('');

        list.querySelectorAll('.session-row').forEach((row) => {
            row.addEventListener('click', async () => {
                list.querySelectorAll('.session-row').forEach((item) => item.classList.remove('active'));
                row.classList.add('active');
                if (onSelectSession) {
                    await onSelectSession(panel, row.dataset.sessionId);
                }
            });
        });
    } catch (err) {
        list.innerHTML = `<div class="empty-state">会话读取失败：${escapeHtml(String(err))}</div>`;
    }
}
