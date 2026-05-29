import { invoke, escapeHtml } from './utils.js';

export async function loadDecisions(panel) {
    const target = panel.querySelector('#decision-queue-panel');
    if (!target) return;
    try {
        const decisions = await invoke('list_decisions', { status: 'pending' });
        if (!decisions || decisions.length === 0) {
            target.innerHTML = `
                <div class="module-header">
                    <span class="module-name">决策队列</span>
                    <span class="module-tag">Decisions</span>
                </div>
                <div class="empty-state">没有待处理的决策。</div>
            `;
            return;
        }
        target.innerHTML = `
            <div class="module-header">
                <span class="module-name">决策队列</span>
                <span class="module-tag">${decisions.length} pending</span>
            </div>
            ${decisions.map(renderDecisionCard).join('')}
        `;
    } catch (err) {
        const msg = String(err);
        // Command was archived behind legacy_popup_loop feature flag.
        // Show a quiet placeholder instead of spamming console errors.
        if (msg.includes('not found')) {
            target.innerHTML = `
                <div class="module-header">
                    <span class="module-name">决策队列</span>
                    <span class="module-tag">已退役</span>
                </div>
                <div class="empty-state">决策队列模块已退役。</div>
            `;
        } else {
            console.error('Failed to load decisions:', err);
            target.innerHTML = `
                <div class="module-header">
                    <span class="module-name">决策队列</span>
                    <span class="module-tag">Error</span>
                </div>
                <div class="empty-state">读取决策失败：${escapeHtml(msg)}</div>
            `;
        }
    }
}

function renderDecisionCard(d) {
    return `
        <div class="decision-card" data-decision-id="${d.id}">
            <div class="decision-header">
                <span class="decision-source">${escapeHtml(d.source_kind)}</span>
                <span class="decision-risk risk-${d.risk_level}">${escapeHtml(d.risk_level)}</span>
            </div>
            <div class="decision-title">${escapeHtml(d.title)}</div>
            <div class="decision-reason">${escapeHtml(d.reason)}</div>
            <div class="decision-action">建议：${escapeHtml(d.recommended_action)}</div>
            <div class="decision-actions">
                <button class="btn btn-primary btn-sm" data-action="resolve-decision">解决</button>
                <button class="btn btn-secondary btn-sm" data-action="dismiss-decision">忽略</button>
            </div>
        </div>
    `;
}

export async function resolveDecision(panel, id, resolution) {
    try {
        await invoke('resolve_decision', { id, resolution });
        await loadDecisions(panel);
    } catch (err) {
        alert('解决决策失败：' + err);
    }
}

export async function dismissDecision(panel, id) {
    try {
        await invoke('dismiss_decision', { id });
        await loadDecisions(panel);
    } catch (err) {
        alert('忽略决策失败：' + err);
    }
}
