const { invoke } = window.__TAURI__.core;

const DEFAULT_ADAPTERS = [
    {
        id: 'relay',
        display_name: 'Relay',
        kind: 'execution_dispatch',
        connection_status: { status: 'unknown', detail: '后端尚未返回 Relay 状态' },
        capabilities: [],
        last_event_at: null,
        active_provider_session_id: null,
        unavailable: true
    },
    {
        id: 'claude-code',
        display_name: 'Claude Code',
        kind: 'coding_agent',
        connection_status: { status: 'unknown', detail: '后端尚未返回 Claude Code 状态' },
        capabilities: [],
        last_event_at: null,
        active_provider_session_id: null,
        unavailable: true
    }
];

export function createSessions() {
    const panel = document.createElement('div');
    panel.id = 'panel-history';
    panel.className = 'content-panel sessions-panel';
    panel.innerHTML = `
        <div class="panel-title">会话</div>
        <div class="sessions-toolbar">
            <div>
                <div class="section-title">执行会话</div>
                <div class="section-subtitle">按统一执行端事件显示真实会话，不把某个执行来源当作产品中心。</div>
            </div>
            <button class="btn btn-primary" data-action="create-self-iteration">创建自我迭代会话</button>
        </div>

        <div class="executor-status-grid" id="executor-status-grid">
            ${renderAdapterCards(DEFAULT_ADAPTERS)}
        </div>

        <div class="module-card shadow-panel" id="shadow-proposals-panel">
            <div class="module-header">
                <span class="module-name">影子提案</span>
                <span class="module-tag">Shadow Mode</span>
            </div>
            <div class="empty-state">正在读取影子提案...</div>
        </div>

        <div class="module-card decision-queue-panel" id="decision-queue-panel">
            <div class="module-header">
                <span class="module-name">决策队列</span>
                <span class="module-tag">Decisions</span>
            </div>
            <div class="empty-state">正在读取决策...</div>
        </div>

        <div class="sessions-layout">
            <div class="session-list" id="session-list">
                <div class="empty-state">暂无会话</div>
            </div>
            <div class="session-detail-pane" id="session-detail">
                <div class="empty-state">选择一个会话查看统一事件轨迹。</div>
            </div>
        </div>
    `;

    panel.addEventListener('click', async (event) => {
        const action = event.target.closest('[data-action]')?.dataset.action;
        if (action === 'create-self-iteration') {
            await createSelfIterationProposal(panel);
        }
        if (action === 'dispatch-self-iteration') {
            await dispatchSelfIteration(panel);
        }
        if (action === 'accept-shadow') {
            await resolveShadowProposal(panel, event.target.closest('[data-shadow-id]')?.dataset.shadowId, 'accept');
        }
        if (action === 'reject-shadow') {
            await resolveShadowProposal(panel, event.target.closest('[data-shadow-id]')?.dataset.shadowId, 'reject');
        }
        if (action === 'convert-shadow') {
            await convertShadowProposal(panel, event.target.closest('[data-shadow-id]')?.dataset.shadowId);
        }
        if (action === 'shadow-to-eval') {
            await createEvalCaseFromShadow(panel, event.target.closest('[data-shadow-id]')?.dataset.shadowId);
        }
        if (action === 'run-shadow-behavior-eval') {
            await runShadowBehaviorEval(panel);
        }
        if (action === 'resolve-decision') {
            const id = event.target.closest('[data-decision-id]')?.dataset.decisionId;
            const resolution = prompt('Resolution:');
            if (id && resolution) await resolveDecision(panel, id, resolution);
        }
        if (action === 'dismiss-decision') {
            const id = event.target.closest('[data-decision-id]')?.dataset.decisionId;
            if (id) await dismissDecision(panel, id);
        }
        if (action === 'session-feedback') {
            await recordSessionFeedback(panel, event.target.closest('[data-session-feedback]'));
        }
        if (action === 'episode-feedback') {
            await recordEpisodeFeedback(panel, event.target.closest('[data-action="episode-feedback"]'));
        }
        if (action === 'accept-memory-suggestion') {
            await acceptMemorySuggestion(panel, event.target.closest('[data-suggestion-id]'));
        }
        if (action === 'accept-memory-suggestion-corrected') {
            await acceptMemorySuggestionCorrected(panel, event.target.closest('[data-suggestion-id]'));
        }
        if (action === 'ignore-memory-suggestion') {
            await ignoreMemorySuggestion(panel, event.target.closest('[data-suggestion-id]'));
        }
        if (action === 'session-to-eval') {
            await convertSessionToEval(panel, event.target.closest('[data-session-id]'));
        }
    });

    return panel;
}

export async function loadSessions(panel) {
    await Promise.all([
        loadExecutorAdapters(panel),
        loadSessionList(panel),
        loadShadowProposals(panel),
        loadDecisions(panel)
    ]);
}

async function loadShadowProposals(panel) {
    const target = panel.querySelector('#shadow-proposals-panel');
    if (!target) return;

    try {
        const [state, proposals] = await Promise.all([
            invoke('get_shadow_mode_state'),
            invoke('list_shadow_proposals', { limit: 10 })
        ]);
        target.innerHTML = renderShadowProposals(state, proposals || []);
    } catch (err) {
        target.innerHTML = `
            <div class="module-header">
                <span class="module-name">影子提案</span>
                <span class="module-tag">不可用</span>
            </div>
            <div class="empty-state">影子提案读取失败：${escapeHtml(String(err))}</div>
        `;
    }
}

async function loadExecutorAdapters(panel) {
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

async function loadSessionList(panel) {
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
                await showSessionDetail(panel, row.dataset.sessionId);
            });
        });
    } catch (err) {
        list.innerHTML = `<div class="empty-state">会话读取失败：${escapeHtml(String(err))}</div>`;
    }
}

async function showSessionDetail(panel, sessionId) {
    const detail = panel.querySelector('#session-detail');
    if (!detail) return;

    detail.innerHTML = '<div class="empty-state">正在读取会话...</div>';
    try {
        const data = await invoke('get_executor_session_detail', { sessionId });
        const session = normalizeSession(data.executor_session || data.session, sessionId);
        const adapter = getAdapter(panel, session.executor_id);
        const eventResult = await loadExecutorEvents(sessionId, data);
        const events = eventResult.events;
        const episode = normalizeSessionEpisode(data.session_episode, session, events);
        const workbench = buildSessionWorkbench(events, eventResult);

        detail.innerHTML = `
            ${renderEpisodeSummary(episode)}
            <div class="module-card">
                <div class="module-header">
                    <span class="module-name">会话详情</span>
                    <span class="module-tag">${escapeHtml(statusLabel(session.status))}</span>
                </div>
                <div class="monitor-grid">
                    <div class="monitor-cell">
                        <div class="monitor-label">Cozmio 会话</div>
                        <div class="monitor-value monitor-break">${escapeHtml(session.cozmio_session_id || sessionId)}</div>
                    </div>
                    <div class="monitor-cell">
                        <div class="monitor-label">执行端</div>
                        <div class="monitor-value">${escapeHtml(adapter?.display_name || session.executor_id || '未知')}</div>
                    </div>
                    <div class="monitor-cell">
                        <div class="monitor-label">原生会话</div>
                        <div class="monitor-value monitor-break">${escapeHtml(session.provider_session_id || '未知/不可用')}</div>
                    </div>
                    <div class="monitor-cell">
                        <div class="monitor-label">追踪 ID</div>
                        <div class="monitor-value monitor-break">${escapeHtml(session.trace_id || '未知/不可用')}</div>
                    </div>
                </div>
            </div>
            ${renderProviderSummary(adapter, session)}
            ${renderSessionFeedbackPanel(session, events, episode)}
            ${renderMemorySuggestionsPanel()}
            ${renderSessionWorkbench(workbench, eventResult)}
        `;
        loadMemorySuggestions(panel);
    } catch (err) {
        detail.innerHTML = `<div class="empty-state">会话详情读取失败：${escapeHtml(String(err))}</div>`;
    }
}

async function loadExecutorEvents(sessionId, detailData) {
    if (Array.isArray(detailData?.executor_events)) {
        return {
            events: detailData.executor_events.map(normalizeExecutorEvent),
            sourceLabel: '详情字段',
            unavailableReason: null
        };
    }

    try {
        const events = await invoke('list_executor_events', { sessionId });
        return {
            events: Array.isArray(events) ? events.map(normalizeExecutorEvent) : [],
            sourceLabel: '事件接口',
            unavailableReason: null
        };
    } catch (err) {
        return {
            events: [],
            sourceLabel: '不可用',
            unavailableReason: `统一执行端事件尚不可用：${String(err)}`
        };
    }
}

function renderAdapterCards(adapters) {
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

function renderProviderSummary(adapter, session) {
    return `
        <div class="module-card provider-summary">
            <div class="module-header">
                <span class="module-name">来源状态</span>
                <span class="module-tag">${escapeHtml(adapter?.display_name || session.executor_id || '未知')}</span>
            </div>
            <div class="monitor-grid">
                <div class="monitor-cell">
                    <div class="monitor-label">连接状态</div>
                    <div class="monitor-value">${escapeHtml(connectionLabel(adapter?.connection_status?.status))}</div>
                </div>
                <div class="monitor-cell">
                    <div class="monitor-label">能力</div>
                    <div class="monitor-value">${renderCapabilities(adapter?.capabilities, true)}</div>
                </div>
            </div>
        </div>
    `;
}

function renderEpisodeSummary(episode) {
    const sourceRefs = Array.isArray(episode?.source_refs) ? episode.source_refs : [];
    return `
        <div class="module-card session-episode-summary">
            <div class="module-header">
                <span class="module-name">Episode Summary</span>
                <span class="module-tag">${escapeHtml(sourceRefs.length)} source refs</span>
            </div>
            <div class="episode-title">${escapeHtml(episode.title || '未命名 episode')}</div>
            <div class="monitor-grid">
                <div class="monitor-cell">
                    <div class="monitor-label">执行端</div>
                    <div class="monitor-value">${escapeHtml(episode.provider || episode.executor_id || '未知')}</div>
                </div>
                <div class="monitor-cell">
                    <div class="monitor-label">原生会话</div>
                    <div class="monitor-value monitor-break">${escapeHtml(episode.provider_session_id || '未知/不可用')}</div>
                </div>
                <div class="monitor-cell">
                    <div class="monitor-label">更新时间</div>
                    <div class="monitor-value">${escapeHtml(formatTime(episode.updated_at))}</div>
                </div>
            </div>
            <div class="episode-summary-grid">
                <div>
                    <div class="monitor-label">Evidence</div>
                    <div class="task-text-block">${escapeHtml(episode.evidence_summary || '暂无 episode evidence summary。')}</div>
                </div>
                <div>
                    <div class="monitor-label">Actions</div>
                    <div class="task-text-block">${escapeHtml(episode.actions_summary || '暂无 episode actions summary。')}</div>
                </div>
                ${episode.result_summary ? `
                    <div>
                        <div class="monitor-label">Result</div>
                        <div class="task-text-block">${escapeHtml(episode.result_summary)}</div>
                    </div>
                ` : ''}
                ${episode.failure_summary ? `
                    <div>
                        <div class="monitor-label">Failure</div>
                        <div class="task-text-block">${escapeHtml(episode.failure_summary)}</div>
                    </div>
                ` : ''}
            </div>
            <details class="raw-evidence">
                <summary>Episode source refs · ${escapeHtml(sourceRefs.length)} 条</summary>
                <div class="raw-evidence-list">
                    ${sourceRefs.length === 0 ? '<div class="empty-state">暂无 source refs。</div>' : sourceRefs.map((sourceRef) => `
                        <div class="raw-evidence-row monitor-break">${escapeHtml(sourceRef)}</div>
                    `).join('')}
                </div>
            </details>
            <div class="module-actions episode-feedback-actions">
                <button class="btn btn-secondary btn-small" data-action="episode-feedback" data-feedback-kind="useful" data-episode-id="${escapeHtml(episode.session_id || '')}">有用</button>
                <button class="btn btn-secondary btn-small" data-action="episode-feedback" data-feedback-kind="not_useful" data-episode-id="${escapeHtml(episode.session_id || '')}">没用</button>
                <button class="btn btn-primary btn-small" data-action="episode-feedback" data-feedback-kind="memory_candidate" data-memory-candidate="true" data-episode-id="${escapeHtml(episode.session_id || '')}">转为记忆候选</button>
            </div>
        </div>
    `;
}

function renderSessionFeedbackPanel(session, events, episode = null) {
    const sourceRefs = buildSessionSourceRefs(session, events, episode);
    const sourceRefsJson = escapeHtml(JSON.stringify(sourceRefs));
    const sessionId = escapeHtml(session.cozmio_session_id || '');
    const traceId = escapeHtml(session.trace_id || '');
    return `
        <div class="module-card session-feedback-panel">
            <div class="module-header">
                <span class="module-name">反馈和修正</span>
                <span class="module-tag">${escapeHtml(sourceRefs.length)} source refs</span>
            </div>
            <div class="module-actions session-feedback-actions">
                <button class="btn btn-secondary btn-small" data-action="session-feedback" data-session-feedback data-feedback-kind="useful" data-session-id="${sessionId}" data-trace-id="${traceId}" data-source-refs="${sourceRefsJson}">有用</button>
                <button class="btn btn-secondary btn-small" data-action="session-feedback" data-session-feedback data-feedback-kind="not_useful" data-session-id="${sessionId}" data-trace-id="${traceId}" data-source-refs="${sourceRefsJson}">没用</button>
                <button class="btn btn-secondary btn-small" data-action="session-feedback" data-session-feedback data-feedback-kind="correction" data-session-id="${sessionId}" data-trace-id="${traceId}" data-source-refs="${sourceRefsJson}">修正</button>
                <button class="btn btn-primary btn-small" data-action="session-feedback" data-session-feedback data-feedback-kind="memory_candidate" data-memory-candidate="true" data-session-id="${sessionId}" data-trace-id="${traceId}" data-source-refs="${sourceRefsJson}">转为记忆候选</button>
                <button class="btn btn-secondary btn-small" data-action="session-to-eval" data-session-id="${sessionId}" data-task-summary="${escapeHtml(session.task_summary || '')}" data-source-refs="${sourceRefsJson}">转为评估样本</button>
            </div>
            <div class="technical-value">写入来源：episode source refs / session_id / trace_id / executor events / raw refs。</div>
        </div>
    `;
}

function buildSessionSourceRefs(session, events, episode = null) {
    const refs = [];
    (episode?.source_refs || []).forEach((sourceRef) => refs.push(sourceRef));
    if (episode?.session_id) refs.push(`episode:${episode.session_id}`);
    if (session?.cozmio_session_id) refs.push(`session:${session.cozmio_session_id}`);
    if (session?.trace_id) refs.push(`trace:${session.trace_id}`);
    (events || []).slice(0, 12).forEach((event) => {
        if (event.event_id) refs.push(`executor_event:${event.event_id}`);
        if (event.raw_ref?.locator) refs.push(`${event.raw_ref.source_type || 'raw'}:${event.raw_ref.locator}`);
    });
    return Array.from(new Set(refs.filter(Boolean)));
}

async function recordSessionFeedback(panel, button) {
    if (!button) return;
    const feedbackKind = button.dataset.feedbackKind || '';
    const sessionId = button.dataset.sessionId || '';
    const traceId = button.dataset.traceId || null;
    const memoryCandidate = button.dataset.memoryCandidate === 'true' || feedbackKind === 'memory_candidate';
    let feedbackText = '';
    if (feedbackKind === 'correction') {
        const value = window.prompt('写下这次会话应该如何修正：', '');
        if (value === null) return;
        feedbackText = value;
    } else if (feedbackKind === 'not_useful') {
        const value = window.prompt('可选：为什么没用？', '');
        if (value === null) return;
        feedbackText = value;
    } else if (memoryCandidate) {
        const value = window.prompt('写下要进入记忆候选的原文：', '');
        if (value === null) return;
        feedbackText = value;
    }

    let sourceRefs = [];
    try {
        sourceRefs = JSON.parse(button.dataset.sourceRefs || '[]');
    } catch (_) {
        sourceRefs = [];
    }

    button.disabled = true;
    try {
        const result = await invoke('record_session_feedback', {
            sessionId,
            traceId,
            feedbackKind,
            feedbackText: feedbackText || null,
            sourceRefs,
            memoryCandidate
        });
        const suffix = result?.recorded
            ? `memory_id=${result.memory_id || 'none'}`
            : 'memory flywheel disabled';
        window.alert(`已记录会话反馈：${suffix}`);
    } catch (err) {
        window.alert(`记录会话反馈失败：${String(err)}`);
    } finally {
        button.disabled = false;
    }
}

async function recordEpisodeFeedback(panel, button) {
    if (!button) return;
    const feedbackKind = button.dataset.feedbackKind || '';
    const sessionId = button.dataset.episodeId || '';
    const memoryCandidate = button.dataset.memoryCandidate === 'true' || feedbackKind === 'memory_candidate';
    let feedbackText = '';
    if (feedbackKind === 'not_useful') {
        const value = window.prompt('可选：为什么没用？', '');
        if (value === null) return;
        feedbackText = value;
    } else if (memoryCandidate) {
        const value = window.prompt('写下要进入记忆候选的原文：', '');
        if (value === null) return;
        feedbackText = value;
    }

    button.disabled = true;
    try {
        const result = await invoke('record_session_feedback', {
            sessionId,
            traceId: null,
            feedbackKind,
            feedbackText: feedbackText || null,
            sourceRefs: [`episode:${sessionId}`],
            memoryCandidate
        });
        const suffix = result?.recorded
            ? `memory_id=${result.memory_id || 'none'}`
            : 'memory flywheel disabled';
        window.alert(`已记录 episode 反馈：${suffix}`);
    } catch (err) {
        window.alert(`记录 episode 反馈失败：${String(err)}`);
    } finally {
        button.disabled = false;
    }
}

const MAX_EVAL_SOURCE_REFS = 8;
const SOURCE_TYPE_SESSION_ID = 'session_id';
const SOURCE_TYPE_TASK_SUMMARY = 'task_summary';
const SOURCE_TYPE_SOURCE_REF = 'source_ref';

async function convertSessionToEval(panel, element) {
    if (!element) return;
    const sessionId = element.dataset.sessionId || '';
    const taskSummary = element.dataset.taskSummary || '';

    const expectedBehavior = window.prompt('期望行为（逗号分隔）：', '');
    if (expectedBehavior === null) return;

    const forbiddenBehavior = window.prompt('禁止行为（逗号分隔，可留空）：', '');

    let sourceRefs = [];
    try {
        sourceRefs = JSON.parse(element.dataset.sourceRefs || '[]');
    } catch (parseErr) {
        console.warn('[Sessions] Failed to parse sourceRefs for eval conversion:', parseErr);
        sourceRefs = [];
    }

    const inputFacts = [
        { source_type: SOURCE_TYPE_SESSION_ID, body: sessionId },
        { source_type: SOURCE_TYPE_TASK_SUMMARY, body: taskSummary || '未知任务' },
    ];
    sourceRefs.slice(0, MAX_EVAL_SOURCE_REFS).forEach((ref) => {
        inputFacts.push({ source_type: SOURCE_TYPE_SOURCE_REF, body: ref });
    });

    const expected = expectedBehavior.split(',').map((s) => s.trim()).filter(Boolean);
    const forbidden = forbiddenBehavior ? forbiddenBehavior.split(',').map((s) => s.trim()).filter(Boolean) : [];

    if (expected.length === 0) {
        window.alert('至少需要一条期望行为。');
        return;
    }

    try {
        const evalCase = await invoke('create_eval_case', {
            title: `会话评估: ${taskSummary || sessionId}`,
            inputFacts,
            expectedBehavior: expected,
            forbiddenBehavior: forbidden,
            requiredEvidence: [],
        });
        window.alert(`已创建评估用例: ${evalCase.id}`);
    } catch (err) {
        console.error('[Sessions] Failed to create eval case:', err);
        window.alert(`创建评估用例失败：${String(err)}`);
    }
}

function renderMemorySuggestionsPanel() {
    return `
        <div class="module-card memory-suggestions-panel" id="memory-suggestions-panel">
            <div class="module-header">
                <span class="module-name">记忆建议</span>
                <span class="module-tag">Memory Suggestions</span>
            </div>
            <div class="empty-state">正在加载记忆建议...</div>
        </div>
    `;
}

async function loadMemorySuggestions(panel) {
    const target = panel.querySelector('#memory-suggestions-panel');
    if (!target) return;

    try {
        const suggestions = await invoke('list_executor_memory_suggestions', { lifecycle: 'pending' });
        if (!suggestions || suggestions.length === 0) {
            target.innerHTML = `
                <div class="module-header">
                    <span class="module-name">记忆建议</span>
                    <span class="module-tag">Memory Suggestions</span>
                </div>
                <div class="empty-state">暂无待处理的记忆建议。</div>
            `;
            return;
        }

        target.innerHTML = `
            <div class="module-header">
                <span class="module-name">记忆建议</span>
                <span class="module-tag">${escapeHtml(String(suggestions.length))} 条待处理</span>
            </div>
            <div class="memory-suggestions-list">
                ${suggestions.map((s) => renderMemorySuggestionItem(s)).join('')}
            </div>
        `;
    } catch (err) {
        target.innerHTML = `
            <div class="module-header">
                <span class="module-name">记忆建议</span>
                <span class="module-tag">不可用</span>
            </div>
            <div class="empty-state">记忆建议读取失败：${escapeHtml(String(err))}</div>
        `;
    }
}

function renderMemorySuggestionItem(s) {
    const sourceRefs = buildSuggestionSourceRefs(s);
    const sourceRefHtml = sourceRefs.length > 0
        ? `<details class="suggestion-source-refs"><summary>来源 · ${escapeHtml(String(sourceRefs.length))} 条</summary><div class="raw-evidence-list">${sourceRefs.map((ref) => `<div class="raw-evidence-row monitor-break">${escapeHtml(ref)}</div>`).join('')}</div></details>`
        : '';
    return `
        <div class="memory-suggestion-item" data-suggestion-id="${escapeHtml(String(s.id))}">
            <div class="memory-suggestion-text">${escapeHtml(s.raw_text)}</div>
            ${sourceRefHtml}
            <div class="module-actions memory-suggestion-actions">
                <button class="btn btn-primary btn-small" data-action="accept-memory-suggestion" data-suggestion-id="${escapeHtml(String(s.id))}">接受</button>
                <button class="btn btn-secondary btn-small" data-action="accept-memory-suggestion-corrected" data-suggestion-id="${escapeHtml(String(s.id))}">修改后接受</button>
                <button class="btn btn-secondary btn-small" data-action="ignore-memory-suggestion" data-suggestion-id="${escapeHtml(String(s.id))}">忽略</button>
            </div>
        </div>
    `;
}

function buildSuggestionSourceRefs(s) {
    const refs = [];
    if (s.session_id) refs.push(`session:${s.session_id}`);
    if (s.executor_id) refs.push(`executor:${s.executor_id}`);
    if (s.provider) refs.push(`provider:${s.provider}`);
    if (s.trace_id) refs.push(`trace:${s.trace_id}`);
    if (s.event_id) refs.push(`event:${s.event_id}`);
    return refs;
}

async function acceptMemorySuggestion(panel, element) {
    const suggestionId = element?.dataset?.suggestionId;
    if (!suggestionId) return;

    element.disabled = true;
    try {
        const memoryId = await invoke('accept_executor_memory_suggestion', {
            suggestionId: Number(suggestionId),
            correctedText: null
        });
        window.alert(`已接受记忆建议，memory_id=${memoryId}`);
        await loadMemorySuggestions(panel);
    } catch (err) {
        window.alert(`接受记忆建议失败：${String(err)}`);
        element.disabled = false;
    }
}

async function acceptMemorySuggestionCorrected(panel, element) {
    const suggestionId = element?.dataset?.suggestionId;
    if (!suggestionId) return;

    const correctedText = window.prompt('修改后的记忆文本：', '');
    if (correctedText === null || correctedText.trim() === '') return;

    element.disabled = true;
    try {
        const memoryId = await invoke('accept_executor_memory_suggestion', {
            suggestionId: Number(suggestionId),
            correctedText: correctedText.trim()
        });
        window.alert(`已接受修正后的记忆建议，memory_id=${memoryId}`);
        await loadMemorySuggestions(panel);
    } catch (err) {
        window.alert(`接受记忆建议失败：${String(err)}`);
        element.disabled = false;
    }
}

async function ignoreMemorySuggestion(panel, element) {
    const suggestionId = element?.dataset?.suggestionId;
    if (!suggestionId) return;

    element.disabled = true;
    try {
        await invoke('ignore_executor_memory_suggestion', {
            suggestionId: Number(suggestionId)
        });
        await loadMemorySuggestions(panel);
    } catch (err) {
        window.alert(`忽略记忆建议失败：${String(err)}`);
        element.disabled = false;
    }
}

function buildSessionWorkbench(events, eventResult) {
    const lanes = {
        thinking: [],
        assistant: [],
        tools: [],
        artifacts: [],
        recovery: []
    };

    const rawEvidence = [];
    events.forEach((event) => {
        const lane = classifyWorkbenchLane(event);
        lanes[lane].push(event);
        if (event.raw_ref || isRawJsonLike(event.body)) {
            rawEvidence.push(event);
        }
    });

    return {
        lanes,
        rawEvidence,
        sourceLabel: eventResult.sourceLabel,
        unavailableReason: eventResult.unavailableReason
    };
}

function classifyWorkbenchLane(event) {
    const signature = `${event.kind || ''} ${event.title || ''}`.toLowerCase();
    if (matchesAny(signature, ['thinking', 'thought', 'reasoning'])) return 'thinking';
    if (matchesAny(signature, ['assistant_output', 'assistant_message', 'assistant', 'message', 'response'])) return 'assistant';
    if (matchesAny(signature, ['file_changed', 'artifact', 'screenshot', 'link', 'diff', 'patch'])) return 'artifacts';
    if (matchesAny(signature, ['permission', 'denied', 'error', 'failed', 'failure', 'recovery', 'retry', 'compact'])) return 'recovery';
    if (matchesAny(signature, ['tool', 'command', 'stdout', 'stderr', 'verification'])) return 'tools';
    return 'assistant';
}

function matchesAny(text, needles) {
    return needles.some((needle) => text.includes(needle));
}

function renderSessionWorkbench(workbench, eventResult) {
    if (workbench.unavailableReason) {
        return `
            <div class="module-card session-workbench">
                <div class="module-header">
                    <span class="module-name">执行工作台</span>
                    <span class="module-tag">${escapeHtml(eventResult.sourceLabel)}</span>
                </div>
                <div class="empty-state">${escapeHtml(workbench.unavailableReason)}。不会用某个执行端的私有字段伪造通用工作台。</div>
            </div>
        `;
    }

    return `
        <div class="module-card session-workbench">
            <div class="module-header">
                <span class="module-name">执行工作台</span>
                <span class="module-tag">${escapeHtml(workbench.sourceLabel)}</span>
            </div>
            <div class="workbench-lanes">
                ${renderWorkbenchLane('思考', workbench.lanes.thinking, '未提供思考流')}
                ${renderWorkbenchLane('助手输出', workbench.lanes.assistant, '暂无助手输出')}
                ${renderWorkbenchLane('工具调用 / 结果', workbench.lanes.tools, '暂无工具调用或结果')}
                ${renderWorkbenchLane('产物 / 文件', workbench.lanes.artifacts, '暂无产物或文件变更')}
                ${renderWorkbenchLane('权限 / 错误 / 恢复', workbench.lanes.recovery, '暂无权限、错误或恢复事件')}
            </div>
            ${renderRawEvidence(workbench.rawEvidence)}
        </div>
    `;
}

function renderWorkbenchLane(title, events, emptyText) {
    const body = events.length === 0
        ? `<div class="workbench-empty">${escapeHtml(emptyText)}</div>`
        : events.map(renderWorkbenchEvent).join('');

    return `
        <section class="workbench-lane">
            <div class="workbench-lane-title">${escapeHtml(title)}</div>
            <div class="workbench-event-list">${body}</div>
        </section>
    `;
}

function renderWorkbenchEvent(event) {
    return `
        <article class="workbench-event severity-${escapeHtml(event.severity || 'info')}">
            <div class="workbench-event-head">
                <span class="level-tag">${escapeHtml(eventKindLabel(event.kind))}</span>
                <span class="technical-value">${escapeHtml(formatTime(event.timestamp))}</span>
            </div>
            <div class="workbench-event-title">${escapeHtml(event.title || eventKindLabel(event.kind))}</div>
            <div class="workbench-event-body">${escapeHtml(readableEventBody(event))}</div>
        </article>
    `;
}

function readableEventBody(event) {
    const body = String(event.body || '').trim();
    if (!body) return '-';
    if (isRawJsonLike(body)) return '原始 JSON 已折叠到原始证据。';
    return body;
}

function renderRawEvidence(events) {
    if (events.length === 0) {
        return `
            <details class="raw-evidence">
                <summary>原始证据</summary>
                <div class="empty-state">暂无原始 JSON 或来源引用。</div>
            </details>
        `;
    }

    return `
        <details class="raw-evidence">
            <summary>原始证据 · ${escapeHtml(events.length)} 条</summary>
            <div class="raw-evidence-list">
                ${events.map(renderRawEvidenceEvent).join('')}
            </div>
        </details>
    `;
}

function renderRawEvidenceEvent(event) {
    const rawRef = event.raw_ref || {};
    return `
        <div class="raw-evidence-row">
            <div class="raw-evidence-meta">
                <span class="technical-value">${escapeHtml(formatTime(event.timestamp))}</span>
                <span class="level-tag">${escapeHtml(eventKindLabel(event.kind))}</span>
                <span>${escapeHtml(rawRef.source_type || 'raw')}</span>
            </div>
            ${rawRef.locator ? `<div class="monitor-break">${escapeHtml(rawRef.locator)}</div>` : ''}
            ${event.body ? `<pre class="raw-evidence-pre">${escapeHtml(event.body)}</pre>` : ''}
        </div>
    `;
}

function isRawJsonLike(value) {
    const text = String(value || '').trim();
    if (!text) return false;
    if (!(text.startsWith('{') || text.startsWith('['))) return false;
    try {
        JSON.parse(text);
        return true;
    } catch (_) {
        return false;
    }
}

function renderTimeline(events, eventResult) {
    if (eventResult.unavailableReason) {
        return `<div class="empty-state">${escapeHtml(eventResult.unavailableReason)}。不会用 Claude Code 转录或钩子私有字段伪造通用轨迹。</div>`;
    }

    if (events.length === 0) {
        return '<div class="empty-state">暂无统一执行端事件。</div>';
    }

    return `
        <div class="trace-timeline executor-timeline">
            ${events.map((event) => `
                <div class="trace-row severity-${escapeHtml(event.severity || 'info')}">
                    <span class="technical-value">${escapeHtml(formatTime(event.timestamp))}</span>
                    <span class="level-tag">${escapeHtml(eventKindLabel(event.kind))}</span>
                    <span>
                        <strong>${escapeHtml(event.title || event.kind || '事件')}</strong>
                        <span class="executor-event-body">${escapeHtml(event.body || '-')}</span>
                    </span>
                </div>
            `).join('')}
        </div>
    `;
}

function renderProviderDetail(adapter, events) {
    const rawRefs = events
        .map((event) => event.raw_ref)
        .filter((rawRef) => rawRef && (rawRef.locator || rawRef.source_type));

    return `
        <div class="module-card provider-detail">
            <div class="module-header">
                <span class="module-name">来源详情</span>
                <span class="module-tag">${escapeHtml(adapter?.display_name || '未知')}</span>
            </div>
            ${rawRefs.length === 0 ? '<div class="empty-state">暂无来源原始引用。</div>' : `
                <div class="trace-timeline">
                    ${rawRefs.map((rawRef) => `
                        <div class="trace-row provider-raw-row">
                            <span class="technical-value">${escapeHtml(formatTime(rawRef.timestamp))}</span>
                            <span class="level-tag">${escapeHtml(rawRef.source_type || 'raw')}</span>
                            <span class="monitor-break">${escapeHtml(rawRef.locator || '未知/不可用')}</span>
                        </div>
                    `).join('')}
                </div>
            `}
        </div>
    `;
}

async function createSelfIterationProposal(panel) {
    const goal = window.prompt('输入这次自我迭代的目标：', '继续实现自我迭代工作站第一阶段');
    if (goal === null || goal.trim() === '') return;

    const detail = panel.querySelector('#session-detail');
    if (detail) detail.innerHTML = '<div class="empty-state">正在读取工位事实...</div>';

    try {
        const proposal = await invoke('create_self_iteration_session', { userGoal: goal });
        if (detail) {
            detail.innerHTML = `
                <div class="module-card">
                    <div class="module-header">
                        <span class="module-name">待确认提案</span>
                        <span class="module-tag">${escapeHtml(proposal.status)}</span>
                    </div>
                    <div class="task-text-block">${escapeHtml(proposal.proposal_text)}</div>
                    <div class="trace-timeline">
                        ${proposal.source_refs.map((source) => `
                            <div class="trace-row">
                                <span class="level-tag ${source.available ? 'level-completed' : 'level-failed'}">${source.available ? '可用' : '缺失'}</span>
                                <span class="technical-value">${escapeHtml(source.source_ref)}</span>
                                <span>${escapeHtml(source.error || '已读取')}</span>
                            </div>
                        `).join('')}
                    </div>
                    <div class="module-actions" style="margin-top: 12px;">
                        <button class="btn btn-primary" data-action="dispatch-self-iteration">确认派发</button>
                    </div>
                </div>
            `;
            panel.__pendingProposal = proposal;
        }
    } catch (err) {
        if (detail) detail.innerHTML = `<div class="empty-state">提案创建失败：${escapeHtml(String(err))}</div>`;
    }
}

async function dispatchSelfIteration(panel) {
    const proposal = panel.__pendingProposal;
    if (!proposal) return;

    const detail = panel.querySelector('#session-detail');
    if (detail) detail.innerHTML = '<div class="empty-state">正在派发到执行端...</div>';

    try {
        const sessionId = await invoke('dispatch_self_iteration_session', { proposal });
        if (String(sessionId).startsWith('shadow:')) {
            const shadowId = String(sessionId).slice('shadow:'.length);
            if (detail) {
                detail.innerHTML = `
                    <div class="module-card">
                        <div class="module-header">
                            <span class="module-name">已记录影子提案</span>
                            <span class="module-tag level-pending">shadow</span>
                        </div>
                        <div class="task-text-block">
                            影子提案 ID: ${escapeHtml(shadowId)}\n\n目标: ${escapeHtml(proposal.user_goal)}
                        </div>
                    </div>
                `;
            }
            panel.__pendingProposal = null;
            await loadShadowProposals(panel);
            return;
        }
        if (detail) {
            detail.innerHTML = `
                <div class="module-card">
                    <div class="module-header">
                        <span class="module-name">已派发</span>
                        <span class="module-tag level-completed">dispatched</span>
                    </div>
                    <div class="task-text-block">
                        会话 ID: ${escapeHtml(sessionId)}\n
                        目标: ${escapeHtml(proposal.user_goal)}
                    </div>
                </div>
            `;
        }
        panel.__pendingProposal = null;
        await loadSessionList(panel);
    } catch (err) {
        if (detail) detail.innerHTML = `<div class="empty-state">派发失败：${escapeHtml(String(err))}</div>`;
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

async function resolveShadowProposal(panel, shadowId, action) {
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

async function convertShadowProposal(panel, shadowId) {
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
        await Promise.all([loadShadowProposals(panel), loadSessionList(panel)]);
    } catch (err) {
        if (detail) detail.innerHTML = `<div class="empty-state">转为会话失败：${escapeHtml(String(err))}</div>`;
    }
}

async function createEvalCaseFromShadow(panel, shadowId) {
    if (!shadowId) return;
    try {
        const evalCase = await invoke('create_eval_case_from_shadow_rejection', { id: shadowId });
        window.alert(`已生成评估用例：${evalCase.id}`);
        await loadShadowProposals(panel);
    } catch (err) {
        window.alert(`生成评估用例失败：${String(err)}`);
    }
}

async function runShadowBehaviorEval(panel) {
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

// ── Decision Queue ──────────────────────────────────────────────

async function loadDecisions(panel) {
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
        console.error('Failed to load decisions:', err);
        target.innerHTML = `
            <div class="module-header">
                <span class="module-name">决策队列</span>
                <span class="module-tag">Error</span>
            </div>
            <div class="empty-state">读取决策失败：${escapeHtml(String(err))}</div>
        `;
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

async function resolveDecision(panel, id, resolution) {
    try {
        await invoke('resolve_decision', { id, resolution });
        await loadDecisions(panel);
    } catch (err) {
        alert('解决决策失败：' + err);
    }
}

async function dismissDecision(panel, id) {
    try {
        await invoke('dismiss_decision', { id });
        await loadDecisions(panel);
    } catch (err) {
        alert('忽略决策失败：' + err);
    }
}

function normalizeAdapters(adapters) {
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

function normalizeSession(rawSession, fallbackId = '') {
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

function normalizeSessionEpisode(rawEpisode, session, events) {
    const fallbackRefs = buildSessionSourceRefs(session, events, null);
    if (!rawEpisode) {
        return {
            session_id: session?.cozmio_session_id || '',
            cozmio_session_id: session?.cozmio_session_id || '',
            executor_id: session?.executor_id || 'unknown',
            provider: session?.executor_id || 'unknown',
            provider_session_id: session?.provider_session_id || '',
            title: session?.task_summary || '未命名 episode',
            evidence_summary: `本地详情返回了 ${Array.isArray(events) ? events.length : 0} 条 executor events；episode IPC 字段不可用。`,
            actions_summary: '尚未收到后端 episode digest；界面仍保留结构化 lanes 和折叠 raw evidence。',
            result_summary: null,
            failure_summary: null,
            source_refs: fallbackRefs,
            updated_at: session?.updated_at || session?.started_at || 0
        };
    }
    return {
        session_id: rawEpisode.session_id || rawEpisode.cozmio_session_id || session?.cozmio_session_id || '',
        cozmio_session_id: rawEpisode.cozmio_session_id || rawEpisode.session_id || session?.cozmio_session_id || '',
        executor_id: rawEpisode.executor_id || session?.executor_id || 'unknown',
        provider: rawEpisode.provider || rawEpisode.executor_id || session?.executor_id || 'unknown',
        provider_session_id: rawEpisode.provider_session_id || session?.provider_session_id || '',
        title: rawEpisode.title || session?.task_summary || '未命名 episode',
        evidence_summary: rawEpisode.evidence_summary || '',
        actions_summary: rawEpisode.actions_summary || '',
        result_summary: rawEpisode.result_summary || null,
        failure_summary: rawEpisode.failure_summary || null,
        source_refs: Array.isArray(rawEpisode.source_refs) ? rawEpisode.source_refs : fallbackRefs,
        updated_at: rawEpisode.updated_at || session?.updated_at || session?.started_at || 0
    };
}

function normalizeExecutorEvent(event) {
    return {
        event_id: event?.event_id || '',
        cozmio_session_id: event?.cozmio_session_id || '',
        executor_id: event?.executor_id || 'unknown',
        provider_session_id: event?.provider_session_id || '',
        trace_id: event?.trace_id || '',
        timestamp: event?.timestamp || 0,
        kind: event?.kind || 'stdout',
        title: event?.title || '',
        body: event?.body || '',
        severity: event?.severity || 'info',
        raw_ref: event?.raw_ref || null
    };
}

function getAdapter(panel, executorId) {
    const adapters = Array.isArray(panel.__executorAdapters) ? panel.__executorAdapters : DEFAULT_ADAPTERS;
    return adapters.find((adapter) => adapter.id === executorId)
        || adapters.find((adapter) => adapter.id === 'relay')
        || null;
}

function executorLabel(panel, executorId) {
    return getAdapter(panel, executorId)?.display_name || executorId || '未知执行端';
}

function renderCapabilities(capabilities, compact = false) {
    if (!Array.isArray(capabilities) || capabilities.length === 0) {
        return '<span class="capability-pill unavailable">未知/不可用</span>';
    }
    return capabilities.map((capabilityItem) => `
        <span class="capability-pill ${capabilityItem.available ? 'available' : 'unavailable'}" title="${escapeHtml(capabilityItem.detail || '')}">
            ${escapeHtml(capabilityLabel(capabilityItem.name))}${compact ? '' : `：${capabilityItem.available ? '可用' : '不可用'}`}
        </span>
    `).join('');
}

function capability(name, available, detail) {
    return { name, available, detail };
}

function capabilityLabel(name) {
    const labels = {
        stream_progress: '进度流',
        interrupt: '中断',
        dispatch_session: '派发会话',
        interrupt_session: '中断会话',
        hook_ingest: '钩子接入',
        transcript_ref: '转录引用',
        tool_events: '工具事件',
        report_result: '结果',
        transcript_path: '转录路径',
        hook_events: '钩子事件'
    };
    return labels[name] || name || '未知能力';
}

function statusLabel(status) {
    const labels = {
        pending: '待确认',
        idle: '空闲',
        running: '运行中',
        completed: '已完成',
        failed: '失败',
        accepted: '已接受',
        rejected: '已拒绝',
        converted: '已转会话',
        eval_case_created: '已生成评估',
        waiting_for_permission: '等待权限',
        not_connected: '未连接',
        connected: '已连接',
        unknown: '未知'
    };
    return labels[status] || status || '未知';
}

function evalJudgmentLabel(judgment) {
    const labels = {
        pass: '通过',
        partial: '待复核',
        fail: '失败'
    };
    return labels[judgment] || judgment || '未知';
}

function connectionLabel(status) {
    const labels = {
        connected: '已连接',
        not_connected: '未连接',
        idle: '空闲',
        running: '运行中',
        waiting_for_permission: '等待权限',
        failed: '失败',
        completed: '已完成',
        unknown: '未知/不可用'
    };
    return labels[status] || statusLabel(status);
}

function eventKindLabel(kind) {
    const labels = {
        session_started: '会话开始',
        session_ended: '会话结束',
        thinking_started: '思考开始',
        thinking_delta: '思考更新',
        thinking_completed: '思考完成',
        assistant_output: '助手输出',
        assistant_message: '助手消息',
        tool_call: '工具调用',
        tool_call_started: '工具开始',
        tool_call_output: '工具输出',
        tool_call_completed: '工具完成',
        tool_result: '工具结果',
        stdout: '标准输出',
        stderr: '错误输出',
        command_stdout: '命令输出',
        command_stderr: '命令错误',
        file_changed: '文件变更',
        permission_requested: '请求权限',
        permission_denied: '权限拒绝',
        artifact_created: '产物创建',
        verification_started: '开始验证',
        verification_result: '验证结果',
        compact_started: '压缩开始',
        compact_completed: '压缩完成',
        error: '错误'
    };
    return labels[kind] || kind || '事件';
}

function kindLabel(kind) {
    const labels = {
        execution_dispatch: '调度层',
        coding_agent: '代码执行端',
        shell: '命令行',
        browser_agent: '浏览器执行端'
    };
    return labels[kind] || kind || '未知类型';
}

function statusTone(status) {
    if (status === 'connected' || status === 'idle' || status === 'completed') return 'online';
    if (status === 'running') return 'working';
    if (status === 'waiting_for_permission') return 'attention';
    if (status === 'failed' || status === 'not_connected') return 'offline';
    return 'unknown';
}

function formatTime(timestamp) {
    if (!timestamp) return '未知/不可用';
    const value = Number(timestamp);
    const date = Number.isNaN(value)
        ? new Date(timestamp)
        : new Date(value > 100000000000 ? value : value * 1000);
    if (Number.isNaN(date.getTime())) return '未知/不可用';
    return `${String(date.getHours()).padStart(2, '0')}:${String(date.getMinutes()).padStart(2, '0')}:${String(date.getSeconds()).padStart(2, '0')}`;
}

function escapeHtml(text) {
    const div = document.createElement('div');
    div.textContent = text == null ? '' : String(text);
    return div.innerHTML;
}
