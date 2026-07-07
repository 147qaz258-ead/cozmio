import { invoke, DEFAULT_ADAPTERS, escapeHtml, formatTime, statusTone, kindLabel, connectionLabel, capability, renderCapabilities } from './utils.js';

export function renderAdapterCards(adapters) {
    return adapters.map((adapter) => {
        const status = adapter.connection_status?.status || 'unknown';
        return `
            <div class="executor-status-card tone-${escapeHtml(statusTone(status))}">
                <div class="executor-status-head">
                    <span class="presence-led"></span>
                    <span class="executor-kind">${escapeHtml(kindLabel(adapter.kind))}</span>
                </div>
                <div class="executor-name">${escapeHtml(adapter.display_name || adapter.id || '未知执行端')}</div>
                <div class="executor-state">${escapeHtml(connectionLabel(status))}</div>
                <div class="executor-detail">${escapeHtml(adapter.connection_status?.detail || (adapter.unavailable ? '未知/不可用' : '无补充状态'))}</div>
                <div class="executor-meta">
                    <span>${escapeHtml(adapter.active_provider_session_id || '无活动原生会话')}</span>
                    <span>${escapeHtml(formatTime(adapter.last_event_at))}</span>
                </div>
                <div class="capability-list">${renderCapabilities(adapter.capabilities)}</div>
            </div>
        `;
    }).join('');
}

export async function loadExecutorAdapters(panel) {
    const target = panel.querySelector('#executor-status-grid');
    if (!target) return;

    try {
        const adapters = await invoke('list_executor_adapters');
        const normalized = normalizeAdapters(adapters);
        panel.__executorAdapters = normalized;
        target.innerHTML = renderAdapterCards(normalized);
    } catch (adapterErr) {
        const adapters = await fallbackProviderStatus(adapterErr);
        panel.__executorAdapters = adapters;
        target.innerHTML = renderAdapterCards(adapters);
    }
}

export function normalizeAdapters(adapters) {
    if (!Array.isArray(adapters) || adapters.length === 0) {
        return DEFAULT_ADAPTERS;
    }
    const byId = new Map(DEFAULT_ADAPTERS.map((adapter) => [adapter.id, { ...adapter }]));
    adapters.forEach((adapter) => {
        byId.set(adapter.id, {
            ...adapter,
            capabilities: Array.isArray(adapter.capabilities) ? adapter.capabilities : [],
            connection_status: normalizeConnectionStatus(adapter.connection_status)
        });
    });
    return Array.from(byId.values());
}

function normalizeConnectionStatus(status) {
    if (!status) return { status: 'unknown', detail: null };
    if (typeof status === 'string') return { status, detail: null };
    return {
        status: status.status || 'unknown',
        detail: status.detail || null
    };
}

export function getAdapter(panel, executorId) {
    const adapters = Array.isArray(panel.__executorAdapters) ? panel.__executorAdapters : DEFAULT_ADAPTERS;
    return adapters.find((adapter) => adapter.id === executorId)
        || adapters.find((adapter) => adapter.id === 'relay')
        || null;
}

export function executorLabel(panel, executorId) {
    return getAdapter(panel, executorId)?.display_name || executorId || '未知执行端';
}

async function fallbackProviderStatus(adapterErr) {
    const adapters = DEFAULT_ADAPTERS.map((adapter) => ({
        ...adapter,
        connection_status: {
            status: 'unknown',
            detail: `执行端列表接口不可用：${String(adapterErr)}`
        },
        unavailable: true
    }));

    try {
        const status = await invoke('get_claude_code_observer_status');
        const claude = adapters.find((adapter) => adapter.id === 'claude-code');
        if (claude) {
            claude.unavailable = false;
            claude.connection_status = {
                status: status?.connected ? 'connected' : 'not_connected',
                detail: status?.last_event?.hook_event_name || status?.error || null
            };
            claude.active_provider_session_id = status?.last_event?.session_id || null;
            claude.last_event_at = status?.last_event?.received_at || null;
            claude.capabilities = [
                capability('hook_events', Boolean(status?.connected), 'Claude Code 钩子事件'),
                capability('transcript_path', Boolean(status?.last_event?.transcript_path), '钩子提供的转录路径'),
                capability('interrupt', false, '尚未接入'),
                capability('report_result', Boolean(status?.last_event), '结束钩子事实')
            ];
        }
    } catch (observerErr) {
        const claude = adapters.find((adapter) => adapter.id === 'claude-code');
        if (claude) {
            claude.connection_status = {
                status: 'unknown',
                detail: `Claude Code 状态不可用：${String(observerErr)}`
            };
        }
    }

    return adapters;
}
