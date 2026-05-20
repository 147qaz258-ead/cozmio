import { invoke, escapeHtml, formatTime, statusLabel, eventKindLabel, connectionLabel, renderCapabilities } from './utils.js';
import { getAdapter, loadExecutorAdapters } from './adapter-cards.js';
import { normalizeSession, loadSessionList } from './session-list.js';
import { loadShadowProposals } from './shadow-proposals.js';

export async function showSessionDetail(panel, sessionId) {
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

export async function recordSessionFeedback(panel, button) {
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

export async function recordEpisodeFeedback(panel, button) {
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

export async function convertSessionToEval(panel, element) {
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

export async function acceptMemorySuggestion(panel, element) {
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

export async function acceptMemorySuggestionCorrected(panel, element) {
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

export async function ignoreMemorySuggestion(panel, element) {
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

export function renderTimeline(events, eventResult) {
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

export function renderProviderDetail(adapter, events) {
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

export async function createSelfIterationProposal(panel) {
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

export async function dispatchSelfIteration(panel) {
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
