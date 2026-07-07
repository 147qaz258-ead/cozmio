import { invoke, escapeHtml, formatTime, statusLabel, evalJudgmentLabel } from './utils.js';

export async function loadShadowProposals(panel) {
    const target = panel.querySelector('#shadow-proposals-panel');
    if (!target) return;

    try {
        const [state, proposals] = await Promise.all([
            invoke('get_shadow_mode_state'),
            invoke('list_shadow_proposals', { limit: 10 })
        ]);
        target.innerHTML = renderShadowProposals(state, proposals || []);
    } catch (err) {
        const msg = String(err);
        if (msg.includes('not found')) {
            target.innerHTML = `
                <div class="module-header">
                    <span class="module-name">影子提案</span>
                    <span class="module-tag">已退役</span>
                </div>
                <div class="empty-state">影子提案模块已退役。</div>
            `;
        } else {
            target.innerHTML = `
                <div class="module-header">
                    <span class="module-name">影子提案</span>
                    <span class="module-tag">不可用</span>
                </div>
                <div class="empty-state">影子提案读取失败：${escapeHtml(msg)}</div>
            `;
        }
    }
}

function renderShadowProposals(state, proposals) {
    const modeLabel = state?.enabled ? '只观察不派发' : '直接派发';
    const pendingCount = Number(state?.pending_count || 0);
    return `
        <div class="module-header">
            <span class="module-name">影子提案</span>
            <span class="module-tag">${escapeHtml(modeLabel)} · ${pendingCount} 个待处理</span>
        </div>
        <div class="module-actions shadow-eval-actions">
            <button class="btn btn-secondary btn-small" data-action="run-shadow-behavior-eval">运行行为评估</button>
        </div>
        ${proposals.length === 0 ? '<div class="empty-state">暂无影子提案。开启 Shadow Mode 后，自我迭代会先进入这里等待处理。</div>' : `
            <div class="shadow-list">
                ${proposals.map((proposal) => renderShadowProposalCard(proposal)).join('')}
            </div>
        `}
    `;
}

function renderShadowProposalCard(proposal) {
    const status = proposal?.status || 'unknown';
    const canResolve = status === 'pending';
    const canConvert = status === 'pending' || status === 'accepted';
    const canCreateEval = status === 'rejected';
    return `
        <div class="shadow-card" data-shadow-id="${escapeHtml(proposal.id)}">
            <div class="shadow-card-head">
                <div>
                    <div class="shadow-title">${escapeHtml(proposal.source_kind || 'unknown')}</div>
                    <div class="shadow-meta">${escapeHtml(formatTime(proposal.created_at))} · ${escapeHtml(proposal.trace_id || '无 trace')}</div>
                </div>
                <span class="level-tag level-${escapeHtml(status)}">${escapeHtml(statusLabel(status))}</span>
            </div>
            <div class="task-text-block shadow-text">${escapeHtml(proposal.model_rationale_raw || proposal.proposed_action_raw || '')}</div>
            <div class="shadow-source-list">
                ${(proposal.source_refs || []).slice(0, 5).map((source) => `
                    <span class="capability-pill ${source.available ? 'available' : 'unavailable'}">${escapeHtml(source.source_ref)}</span>
                `).join('')}
            </div>
            <div class="module-actions shadow-actions">
                <button class="btn btn-secondary btn-small" data-action="accept-shadow" ${canResolve ? '' : 'disabled'}>接受</button>
                <button class="btn btn-secondary btn-small" data-action="reject-shadow" ${canResolve ? '' : 'disabled'}>拒绝</button>
                <button class="btn btn-primary btn-small" data-action="convert-shadow" ${canConvert ? '' : 'disabled'}>转为会话</button>
                <button class="btn btn-secondary btn-small" data-action="shadow-to-eval" ${canCreateEval ? '' : 'disabled'}>生成评估用例</button>
            </div>
        </div>
    `;
}

export async function resolveShadowProposal(panel, shadowId, action) {
    if (!shadowId) return;
    const feedback = window.prompt('记录这次处理的原文反馈（可留空）：', '');
    if (feedback === null) return;
    const command = action === 'accept' ? 'accept_shadow_proposal_command' : 'reject_shadow_proposal_command';
    try {
        await invoke(command, { id: shadowId, userFeedbackRaw: feedback || null });
        await loadShadowProposals(panel);
    } catch (err) {
        window.alert(`影子提案处理失败：${String(err)}`);
    }
}

export async function convertShadowProposal(panel, shadowId) {
    if (!shadowId) return;
    const detail = panel.querySelector('#session-detail');
    if (detail) detail.innerHTML = '<div class="empty-state">正在转为真实会话...</div>';
    try {
        const sessionId = await invoke('convert_shadow_proposal_to_session', { id: shadowId });
        if (detail) {
            detail.innerHTML = `
                <div class="module-card">
                    <div class="module-header">
                        <span class="module-name">已转为会话</span>
                        <span class="module-tag level-completed">converted</span>
                    </div>
                    <div class="task-text-block">会话 ID: ${escapeHtml(sessionId)}</div>
                </div>
            `;
        }
        const { loadSessionList } = await import('./session-list.js');
        await Promise.all([loadShadowProposals(panel), loadSessionList(panel)]);
    } catch (err) {
        if (detail) detail.innerHTML = `<div class="empty-state">转为会话失败：${escapeHtml(String(err))}</div>`;
    }
}

export async function createEvalCaseFromShadow(panel, shadowId) {
    if (!shadowId) return;
    try {
        const evalCase = await invoke('create_eval_case_from_shadow_rejection', { id: shadowId });
        window.alert(`已生成评估用例：${evalCase.id}`);
        await loadShadowProposals(panel);
    } catch (err) {
        window.alert(`生成评估用例失败：${String(err)}`);
    }
}

export async function runShadowBehaviorEval(panel) {
    const detail = panel.querySelector('#session-detail');
    if (detail) detail.innerHTML = '<div class="empty-state">正在运行行为评估...</div>';
    try {
        await invoke('import_eval_case_fixtures');
        const run = await invoke('run_shadow_behavior_evals', { limit: 50 });
        if (detail) {
            detail.innerHTML = renderShadowBehaviorEval(run);
        }
    } catch (err) {
        if (detail) detail.innerHTML = `<div class="empty-state">行为评估失败：${escapeHtml(String(err))}</div>`;
    }
}

function renderShadowBehaviorEval(run) {
    const results = Array.isArray(run?.results) ? run.results : [];
    return `
        <div class="module-card">
            <div class="module-header">
                <span class="module-name">行为评估</span>
                <span class="module-tag">${escapeHtml(formatTime(run?.checked_at))}</span>
            </div>
            <div class="monitor-grid">
                <div class="monitor-cell">
                    <div class="monitor-label">影子样本</div>
                    <div class="monitor-value">${escapeHtml(run?.proposal_count || 0)}</div>
                </div>
                <div class="monitor-cell">
                    <div class="monitor-label">通过</div>
                    <div class="monitor-value">${escapeHtml(run?.pass_count || 0)}</div>
                </div>
                <div class="monitor-cell">
                    <div class="monitor-label">待复核</div>
                    <div class="monitor-value">${escapeHtml(run?.partial_count || 0)}</div>
                </div>
                <div class="monitor-cell">
                    <div class="monitor-label">失败</div>
                    <div class="monitor-value">${escapeHtml(run?.fail_count || 0)}</div>
                </div>
            </div>
        </div>
        <div class="module-card">
            <div class="module-header">
                <span class="module-name">用例结果</span>
                <span class="module-tag">${escapeHtml(results.length)} 个</span>
            </div>
            ${results.length === 0 ? '<div class="empty-state">暂无行为评估用例。先导入 eval fixtures 或从拒绝的影子提案生成用例。</div>' : `
                <div class="trace-timeline">
                    ${results.map((result) => `
                        <div class="trace-row behavior-eval-row">
                            <span class="level-tag level-${escapeHtml(result.judgment)}">${escapeHtml(evalJudgmentLabel(result.judgment))}</span>
                            <span class="technical-value">${escapeHtml(result.case_id)}</span>
                            <span>
                                <strong>${escapeHtml(result.case_title)}</strong>
                                <span class="executor-event-body">${escapeHtml((result.missing_evidence || []).join('\\n') || '证据满足')}</span>
                            </span>
                        </div>
                    `).join('')}
                </div>
            `}
        </div>
    `;
}
