/**
 * StatusPanel - task monitor view for pending confirmations and relay execution.
 */

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

import {
    agentImageForVisualState,
    agentVisualState,
    buildExecutionPresence,
    compactAgeLabel,
    pickPrimaryTarget,
    presenceStatusLabel,
    presenceToneClass
} from './PresenceModel.js';

export function createStatusPanel(state) {
    const panel = document.createElement('div');
    panel.id = 'panel-status';
    panel.className = 'content-panel';

    // Track update banner visibility
    panel.updatePendingVersion = null;

    panel.addEventListener('click', async (event) => {
        const action = event.target.closest('[data-action]')?.dataset.action;
        if (!action) {
            return;
        }

        try {
            if (action === 'toggle-running') {
                const currentState = panel.dataset.state || 'Stopped';
                if (currentState === 'Stopped') {
                    await invoke('start_running');
                } else {
                    await invoke('stop_running');
                }
            } else if (action === 'interrupt-task') {
                await invoke('interrupt_current_task');
            } else if (action === 'restart-application') {
                await invoke('restart_application');
            } else if (action === 'dismiss-update-banner') {
                await invoke('dismiss_update_reminder');
                panel.updatePendingVersion = null;
                updateStatusPanel(panel, { ...getCurrentPanelState(panel) });
            } else if (action === 'record-runtime-signal' || action === 'ignore-runtime-signal') {
                const signalId = event.target.closest('[data-signal-id]')?.dataset.signalId;
                panel.__hiddenRuntimeSignalId = signalId || null;
                updateStatusPanel(panel, { ...getCurrentPanelState(panel) });
            } else if (action === 'check-screenpipe') {
                panel.__screenpipeIntegration = {
                    ...(panel.__screenpipeIntegration || {}),
                    checking: true,
                    error: null
                };
                updateStatusPanel(panel, { ...getCurrentPanelState(panel) });
                const health = await invoke('check_screenpipe_health', { baseUrl: null });
                panel.__screenpipeIntegration = {
                    ...(panel.__screenpipeIntegration || {}),
                    checking: false,
                    health,
                    error: null
                };
                updateStatusPanel(panel, { ...getCurrentPanelState(panel) });
            } else if (action === 'import-screenpipe') {
                panel.__screenpipeIntegration = {
                    ...(panel.__screenpipeIntegration || {}),
                    importing: true,
                    error: null
                };
                updateStatusPanel(panel, { ...getCurrentPanelState(panel) });
                const importResult = await invoke('import_screenpipe_search_to_memory', {
                    query: null,
                    limit: 20,
                    appName: null,
                    windowName: null,
                    startTime: null,
                    endTime: null,
                    contentType: null,
                    baseUrl: null
                });
                panel.__screenpipeIntegration = {
                    ...(panel.__screenpipeIntegration || {}),
                    importing: false,
                    importResult,
                    error: null
                };
                updateStatusPanel(panel, { ...getCurrentPanelState(panel) });
            } else if (action === 'accept-proposal') {
                const proposalId = event.target.closest('[data-proposal-id]')?.dataset.proposalId;
                const taskId = event.target.closest('[data-task-id]')?.dataset.taskId;
                if (proposalId && taskId) {
                    await invoke('accept_task_proposal', { taskId, proposalId, confirmedBy: 'user' });
                    const feedbacks = { ...(panel.__proposalFeedback || {}), [proposalId]: { type: 'success', message: '已加入当前任务' } };
                    panel.__proposalFeedback = feedbacks;
                    updateStatusPanel(panel, { ...getCurrentPanelState(panel), __proposalFeedback: feedbacks });
                    setTimeout(() => {
                        const st = getCurrentPanelState(panel);
                        delete panel.__proposalFeedback;
                        updateStatusPanel(panel, { ...st, taskProposals: (panel.__lastTaskProposals || []).filter(p => p.proposal_id !== proposalId) });
                    }, 1200);
                }
            } else if (action === 'edit-accept-proposal') {
                const proposalId = event.target.closest('[data-proposal-id]')?.dataset.proposalId;
                if (proposalId) {
                    panel.__proposalEditActive = proposalId;
                    updateStatusPanel(panel, { ...getCurrentPanelState(panel), __proposalEditActive: proposalId });
                }
            } else if (action === 'confirm-edit-accept') {
                const proposalId = event.target.closest('[data-proposal-id]')?.dataset.proposalId;
                const taskId = event.target.closest('[data-task-id]')?.dataset.taskId;
                const textarea = panel.querySelector('.proposal-edit-textarea');
                const userEdit = textarea ? textarea.value : '';
                if (proposalId && taskId) {
                    await invoke('edit_accept_task_proposal', { taskId, proposalId, userEdit, confirmedBy: 'user' });
                    panel.__proposalEditActive = null;
                    const feedbacks = { ...(panel.__proposalFeedback || {}), [proposalId]: { type: 'success', message: '已编辑并加入' } };
                    panel.__proposalFeedback = feedbacks;
                    updateStatusPanel(panel, { ...getCurrentPanelState(panel), __proposalEditActive: null, __proposalFeedback: feedbacks });
                    setTimeout(() => {
                        const st = getCurrentPanelState(panel);
                        delete panel.__proposalFeedback;
                        updateStatusPanel(panel, { ...st, taskProposals: (panel.__lastTaskProposals || []).filter(p => p.proposal_id !== proposalId) });
                    }, 1200);
                }
            } else if (action === 'cancel-edit-proposal') {
                panel.__proposalEditActive = null;
                updateStatusPanel(panel, { ...getCurrentPanelState(panel), __proposalEditActive: null });
            } else if (action === 'reject-proposal') {
                const proposalId = event.target.closest('[data-proposal-id]')?.dataset.proposalId;
                const taskId = event.target.closest('[data-task-id]')?.dataset.taskId;
                if (proposalId && taskId) {
                    await invoke('reject_task_proposal', { taskId, proposalId });
                    const feedbacks = { ...(panel.__proposalFeedback || {}), [proposalId]: { type: 'info', message: '已忽略' } };
                    panel.__proposalFeedback = feedbacks;
                    updateStatusPanel(panel, { ...getCurrentPanelState(panel), __proposalFeedback: feedbacks });
                    setTimeout(() => {
                        const st = getCurrentPanelState(panel);
                        delete panel.__proposalFeedback;
                        updateStatusPanel(panel, { ...st, taskProposals: (panel.__lastTaskProposals || []).filter(p => p.proposal_id !== proposalId) });
                    }, 1200);
                }
            } else if (action === 'defer-proposal') {
                const proposalId = event.target.closest('[data-proposal-id]')?.dataset.proposalId;
                const taskId = event.target.closest('[data-task-id]')?.dataset.taskId;
                if (proposalId && taskId) {
                    await invoke('defer_task_proposal', { taskId, proposalId });
                    const feedbacks = { ...(panel.__proposalFeedback || {}), [proposalId]: { type: 'info', message: '已保存为材料' } };
                    panel.__proposalFeedback = feedbacks;
                    updateStatusPanel(panel, { ...getCurrentPanelState(panel), __proposalFeedback: feedbacks });
                    setTimeout(() => {
                        const st = getCurrentPanelState(panel);
                        delete panel.__proposalFeedback;
                        updateStatusPanel(panel, { ...st, taskProposals: (panel.__lastTaskProposals || []).filter(p => p.proposal_id !== proposalId) });
                    }, 1200);
                }
            }
        } catch (err) {
            if (action === 'check-screenpipe' || action === 'import-screenpipe') {
                panel.__screenpipeIntegration = {
                    ...(panel.__screenpipeIntegration || {}),
                    checking: false,
                    importing: false,
                    error: err?.message || String(err)
                };
                updateStatusPanel(panel, { ...getCurrentPanelState(panel) });
            }
            console.error(`Failed to run action ${action}:`, err);
        }
    });

    updateStatusPanel(panel, state || {});
    return panel;
}

function getCurrentPanelState(panel) {
    return {
        updatePendingVersion: panel.updatePendingVersion,
        hiddenRuntimeSignalId: panel.__hiddenRuntimeSignalId || null,
        screenpipeIntegration: panel.__screenpipeIntegration || null,
        __proposalEditActive: panel.__proposalEditActive || null,
        __proposalFeedback: panel.__proposalFeedback || null,
    };
}

export function updateStatusPanel(panel, state) {
    if (!panel) return;

    // Preserve updatePendingVersion if not provided in new state
    const updatePendingVersion = state.updatePendingVersion !== undefined
        ? state.updatePendingVersion
        : panel.updatePendingVersion;
    const hiddenRuntimeSignalId = state.hiddenRuntimeSignalId !== undefined
        ? state.hiddenRuntimeSignalId
        : (panel.__hiddenRuntimeSignalId || null);

    const proposalEditActive = state.__proposalEditActive !== undefined
        ? state.__proposalEditActive
        : (panel.__proposalEditActive || null);
    const proposalFeedback = state.__proposalFeedback !== undefined
        ? state.__proposalFeedback
        : (panel.__proposalFeedback || null);

    const mergedState = {
        agentState: 'Stopped',
        interval: 3,
        ollamaUrl: 'localhost:11434',
        modelName: 'qwen3-vl:4b',
        windowInfo: null,
        runtimeSignal: null,
        pendingConfirmation: null,
        currentTask: null,
        relayExecution: null,
        hiddenRuntimeSignalId,
        screenpipeIntegration: panel.__screenpipeIntegration || state.screenpipeIntegration || null,
        updatePendingVersion: updatePendingVersion,
        __proposalEditActive: proposalEditActive,
        __proposalFeedback: proposalFeedback,
        ...state
    };

    panel.updatePendingVersion = updatePendingVersion;
    panel.__hiddenRuntimeSignalId = hiddenRuntimeSignalId;
    panel.__screenpipeIntegration = mergedState.screenpipeIntegration;
    panel.__proposalEditActive = proposalEditActive;
    panel.__proposalFeedback = proposalFeedback;
    panel.__lastTaskProposals = mergedState.taskProposals || [];
    panel.__pendingState = mergedState;

    if (panel.__renderQueued) {
        return;
    }

    panel.__renderQueued = true;
    requestAnimationFrame(() => {
        panel.__renderQueued = false;
        const nextState = panel.__pendingState || mergedState;
        const nextSignature = buildPanelSignature(nextState);
        if (panel.__lastRenderSignature === nextSignature) {
            return;
        }

        panel.__lastRenderSignature = nextSignature;
        panel.dataset.state = nextState.agentState || 'Stopped';
        panel.innerHTML = renderPanel(nextState);
    });
}

function buildPanelSignature(state) {
    const relay = state.relayExecution || {};
    const currentTask = state.currentTask || {};
    const pending = state.pendingConfirmation || {};
    const lastJudgment = state.lastJudgment || {};
    const windowInfo = state.windowInfo || {};
    const memoryHealth = state.memoryDebug?.memory_retrieval_health || {};
    const screenpipe = state.screenpipeIntegration || {};
    const screenpipeHealth = screenpipe.health || {};
    const screenpipeImport = screenpipe.importResult || {};

    return JSON.stringify({
        agentState: state.agentState || 'Stopped',
        trayState: state.tray_state || '',
        interval: state.interval || 0,
        modelName: state.modelName || '',
        windowTitle: windowInfo.title || '',
        windowProcess: windowInfo.processName || '',
        judgment: lastJudgment.judgment || '',
        statusLabel: lastJudgment.status_label || lastJudgment.statusLabel || '',
        modelText: lastJudgment.model_text || lastJudgment.modelText || '',
        systemAction: lastJudgment.system_action || lastJudgment.systemAction || '',
        pendingTraceId: pending.trace_id || pending.traceId || '',
        pendingTask: pending.task_text || pending.taskText || '',
        currentTaskTraceId: currentTask.trace_id || currentTask.traceId || '',
        currentTaskText: currentTask.task_text || currentTask.taskText || '',
        relayStatus: relay.relay_status || '',
        relaySessionId: relay.session_id || '',
        relayUpdatedAt: relay.updated_at || 0,
        relayProgressSize: Array.isArray(relay.progress) ? relay.progress.length : 0,
        relayResultSummary: relay.result_summary || '',
        relayResultOutput: relay.result_output || '',
        relayError: relay.error_message || '',
        runtimeSignalId: state.runtimeSignal?.signal_id || '',
        hiddenRuntimeSignalId: state.hiddenRuntimeSignalId || '',
        runtimeSignalFacts: Array.isArray(state.runtimeSignal?.facts)
            ? state.runtimeSignal.facts.join('|')
            : '',
        updatePendingVersion: state.updatePendingVersion || '',
        inferenceSource: state.inferenceSource || '',
        runGuideGoal: state.runGuide?.current_goal?.body || '',
        runGuideTolerance: state.runGuide?.interruption_preference?.tolerance || '',
        memoryHotContextLen: (state.memoryDebug?.hot_context || '').length,
        memoryCount: (state.memoryDebug?.recent_memories || []).length,
        proposalCount: (state.memoryDebug?.hot_context_proposals || []).length,
        memoryHealthProviderRequested: memoryHealth.provider_requested || '',
        memoryHealthProviderCompiled: memoryHealth.provider_compiled ?? '',
        memoryHealthProviderAvailable: memoryHealth.provider_available ?? '',
        memoryHealthProviderModel: memoryHealth.provider_model || '',
        memoryHealthProviderDimension: memoryHealth.provider_dimension ?? '',
        memoryHealthProviderError: memoryHealth.provider_error || '',
        memoryHealthCheckedAt: memoryHealth.checked_at || '',
        memoryHealthAgentMemoryTotal: memoryHealth.agent_memory_total ?? '',
        memoryHealthAgentMemoryEmbedded: memoryHealth.agent_memory_embedded ?? '',
        memoryHealthMemoryEventTotal: memoryHealth.memory_event_total ?? '',
        memoryHealthMemoryEventEmbedded: memoryHealth.memory_event_embedded ?? '',
        memoryHealthLastRecallMode: memoryHealth.last_recall_mode || '',
        memoryHealthLastRecallFallbackReason: memoryHealth.last_recall_fallback_reason || '',
        memoryHealthLastRecallResultCount: memoryHealth.last_recall_result_count ?? '',
        memoryHealthLastRecallTraceRef: memoryHealth.last_recall_trace_ref || '',
        screenpipeChecking: screenpipe.checking === true,
        screenpipeImporting: screenpipe.importing === true,
        screenpipeAvailable: screenpipeHealth.available ?? '',
        screenpipeStatusCode: screenpipeHealth.status_code ?? '',
        screenpipeError: screenpipe.error || screenpipeHealth.error || '',
        screenpipeImported: screenpipeImport.imported ?? '',
        screenpipeFetched: screenpipeImport.fetched ?? '',
        screenpipeSkipped: screenpipeImport.skipped ?? '',
        taskProposalCount: (state.taskProposals || []).length,
        taskProposalIds: (state.taskProposals || []).map(p => p.proposal_id).join('|')
    });
}

function renderPanel(state) {
    const presence = buildExecutionPresence({
        ...state,
        running_state: state.agentState,
        relay_execution: state.relayExecution,
        current_task: state.currentTask,
        pending_confirmation: state.pendingConfirmation,
        poll_interval_secs: state.interval
    });

    return `
        <div class="panel-title">工作台</div>

        ${renderWorkstationHero(state, presence)}
        ${renderExecutionPresence(presence)}
        ${renderCurrentHandoff(state, presence)}
        ${renderRuntimeSignal(state.runtimeSignal, state)}
        ${renderUpdateBanner(state.updatePendingVersion)}
        ${renderTaskProposalCard(state)}

        <div class="panel-title panel-title-secondary">详情</div>

        <div class="module-card">
            <div class="module-header">
                <span class="module-name">运行状态</span>
                <span class="module-tag">${escapeHtml(state.agentState)}</span>
            </div>
            <div class="monitor-meta">
                <div class="monitor-pill">
                    <span class="status-dot ${statusDotClass(state.agentState)}"></span>
                    <span>${escapeHtml((state.agentState || 'Stopped').toLowerCase())}</span>
                </div>
                <div class="monitor-pill">间隔 ${escapeHtml(String(state.interval || 3))} 秒</div>
                <div class="monitor-pill">${escapeHtml(state.ollamaUrl || '-')}</div>
                <div class="monitor-pill">${escapeHtml(state.modelName || '-')}</div>
                ${state.inferenceSource ? `<div class="monitor-pill inference-source">${escapeHtml(state.inferenceSource)}</div>` : ''}
            </div>
            <div class="btn-group monitor-actions">
                <button class="btn btn-primary" data-action="toggle-running">
                    ${state.agentState === 'Stopped' ? '启动' : '停止'}
                </button>
            </div>
        </div>

        ${renderRunGuide(state.runGuide)}

        <div class="module-card">
            <div class="module-header">
                <span class="module-name">最近模型输出</span>
                <span class="module-tag">${escapeHtml(modelOutputTag(state.lastJudgment))}</span>
            </div>
            ${renderLastJudgment(state.lastJudgment, state.windowInfo)}
        </div>

        <div class="module-card">
            <div class="module-header">
                <span class="module-name">当前任务</span>
                <span class="module-tag">${escapeHtml(currentTaskStateLabel(state.currentTask, state.relayExecution))}</span>
            </div>
            ${renderCurrentTask(state.currentTask, state.windowInfo)}
        </div>

        <div class="module-card">
            <div class="module-header">
                <span class="module-name">Relay 会话</span>
                <span class="module-tag">${escapeHtml(state.relayExecution?.relay_status || 'idle')}</span>
            </div>
            ${renderRelaySession(state.relayExecution)}
        </div>

        <div class="module-card">
            <div class="module-header">
                <span class="module-name">最近进展</span>
            </div>
            ${renderProgress(state.relayExecution)}
        </div>

        <div class="module-card">
            <div class="module-header">
                <span class="module-name">结果</span>
            </div>
            ${renderResult(state.relayExecution)}
        </div>

        ${renderMemoryDebug(state.memoryDebug, state.screenpipeIntegration)}
    `;
}

function renderWorkstationHero(state, presence) {
    const primary = pickPrimaryTarget(presence);
    const tone = presenceToneClass(presence.overall_status);
    const visualState = agentVisualState({
        ...state,
        running_state: state.agentState,
        relay_execution: state.relayExecution,
        current_task: state.currentTask,
        pending_confirmation: state.pendingConfirmation
    }, presence);
    const imageSrc = agentImageForVisualState(visualState);
    const activeCount = presence.targets.filter((target) => ['online', 'working'].includes(target.status)).length;
    const totalCount = presence.targets.length;

    return `
        <section class="workstation-hero ${tone}" data-visual-state="${escapeHtml(visualState)}">
            <div class="pixel-workstation" aria-hidden="true">
                <img class="workstation-agent-img" src="${escapeHtml(imageSrc)}" alt="">
            </div>
            <div class="workstation-copy">
                <div class="workstation-kicker">执行端状态</div>
                <div class="workstation-title">${escapeHtml(presenceStatusLabel(presence.overall_status))} · ${activeCount}/${totalCount} 在岗</div>
                <div class="workstation-summary">${escapeHtml(presence.summary)}</div>
                <div class="workstation-meta">
                    <span>${escapeHtml(primary?.label || '执行端')}</span>
                    <span>${escapeHtml(primary?.detail || '等待状态更新')}</span>
                    ${state.inferenceSource ? `<span>${escapeHtml(state.inferenceSource)}</span>` : ''}
                </div>
            </div>
        </section>
    `;
}

function renderExecutionPresence(presence) {
    return `
        <section class="presence-section">
            <div class="section-label">执行目标</div>
            <div class="presence-grid">
                ${presence.targets.map((target) => renderPresenceCard(target)).join('')}
            </div>
        </section>
    `;
}

function renderPresenceCard(target) {
    const tone = presenceToneClass(target.status);
    return `
        <article class="presence-card ${tone}">
            <div class="presence-card-top">
                <span class="presence-led"></span>
                <span class="presence-kind">${escapeHtml(target.kind)}</span>
            </div>
            <div class="presence-name">${escapeHtml(target.label)}</div>
            <div class="presence-status">${escapeHtml(presenceStatusLabel(target.status))}</div>
            <div class="presence-detail">${escapeHtml(target.detail)}</div>
            <div class="presence-foot">
                <span>${escapeHtml(compactAgeLabel(target.heartbeat_age_secs))}</span>
                ${target.session_id ? `<span class="presence-session">${escapeHtml(shortId(target.session_id))}</span>` : '<span>待机</span>'}
            </div>
            ${target.task ? `<div class="presence-task">${escapeHtml(target.task)}</div>` : ''}
        </article>
    `;
}

function renderCurrentHandoff(state, presence) {
    const pending = state.pendingConfirmation;
    const task = state.currentTask;
    const relay = state.relayExecution;
    const primary = pickPrimaryTarget(presence);

    let title = '没有活跃交接';
    let body = '执行端待机，当前没有需要确认或正在执行的任务。';

    if (pending) {
        title = '等待确认';
        body = pending.task_text || pending.taskText || '有任务需要确认。';
    } else if (task) {
        title = '当前任务';
        body = task.task_text || task.taskText || '任务正在执行链路中。';
    } else if (relay?.result_summary) {
        title = '最近结果';
        body = relay.result_summary;
    } else if (primary?.status === 'degraded') {
        title = '链路异常';
        body = primary.detail;
    }

    return `
        <section class="handoff-card ${presenceToneClass(presence.overall_status)}">
            <div>
            <div class="section-label">当前交接</div>
                <div class="handoff-title">${escapeHtml(title)}</div>
                <div class="handoff-body">${escapeHtml(body)}</div>
            </div>
            ${isInterruptible(relay) ? `
                <button class="btn btn-danger" data-action="interrupt-task">中断</button>
            ` : ''}
        </section>
    `;
}

function renderRuntimeSignal(runtimeSignal, state) {
    if (!runtimeSignal) return '';
    if (state.hiddenRuntimeSignalId && state.hiddenRuntimeSignalId === runtimeSignal.signal_id) {
        return '';
    }

    const facts = Array.isArray(runtimeSignal.facts) ? runtimeSignal.facts : [];
    const refs = Array.isArray(runtimeSignal.source_refs) ? runtimeSignal.source_refs : [];

    return `
        <section class="module-card" data-signal-id="${escapeHtml(runtimeSignal.signal_id || '')}">
            <div class="module-header">
                <span class="module-name">事实信号</span>
                <span class="module-tag">${escapeHtml(runtimeSignal.source || 'runtime')}</span>
            </div>
            <div class="monitor-stack">
                <div class="monitor-cell">
                    <div class="monitor-value">系统记录到以下事实。它们还不是任务结论。</div>
                </div>
                <div class="monitor-cell">
                    <div class="monitor-label">时间</div>
                    <div class="monitor-value">${escapeHtml(formatTimestamp(runtimeSignal.observed_at))}</div>
                </div>
                ${runtimeSignal.window_title ? `
                <div class="monitor-cell">
                    <div class="monitor-label">窗口</div>
                    <div class="monitor-value">${escapeHtml(runtimeSignal.window_title)}</div>
                </div>
                ` : ''}
                ${runtimeSignal.process_name ? `
                <div class="monitor-cell">
                    <div class="monitor-label">进程</div>
                    <div class="monitor-value">${escapeHtml(runtimeSignal.process_name)}</div>
                </div>
                ` : ''}
                <div class="monitor-cell">
                    <div class="monitor-label">事实</div>
                    <div class="monitor-value monitor-break" style="white-space:pre-wrap">${facts.length ? escapeHtml(facts.join('\n')) : '-'}</div>
                </div>
                ${refs.length ? `
                <div class="monitor-cell">
                    <div class="monitor-label">source_refs</div>
                    <div class="monitor-value monitor-break">${escapeHtml(refs.join(', '))}</div>
                </div>
                ` : ''}
                ${runtimeSignal.raw_excerpt ? `
                <div class="monitor-cell">
                    <div class="monitor-label">raw_excerpt</div>
                    <div class="monitor-value monitor-break" style="white-space:pre-wrap">${escapeHtml(runtimeSignal.raw_excerpt)}</div>
                </div>
                ` : ''}
            </div>
            <div class="btn-group monitor-actions">
                <button class="btn btn-primary" data-action="record-runtime-signal">记录</button>
                <button class="btn" data-action="ignore-runtime-signal">忽略</button>
            </div>
        </section>
    `;
}

function renderCurrentTask(currentTask, windowInfo) {
    if (!currentTask) {
        return `
            <div class="empty-state">暂无活跃任务</div>
            <div class="monitor-grid">
                <div class="monitor-cell">
                    <div class="monitor-label">前台窗口</div>
                    <div class="monitor-value">${escapeHtml(windowInfo?.title || '-')}</div>
                </div>
                <div class="monitor-cell">
                    <div class="monitor-label">进程</div>
                    <div class="monitor-value">${escapeHtml(windowInfo?.processName || windowInfo?.process || '-')}</div>
                </div>
            </div>
        `;
    }

    return `
        <div class="task-text-block">${escapeHtml(currentTask.taskText || currentTask.task_text || '-')}</div>
        <div class="monitor-grid">
            <div class="monitor-cell">
                <div class="monitor-label">来源窗口</div>
                <div class="monitor-value">${escapeHtml(currentTask.sourceWindow || currentTask.source_window || '-')}</div>
            </div>
            <div class="monitor-cell">
                <div class="monitor-label">来源进程</div>
                <div class="monitor-value">${escapeHtml(currentTask.sourceProcess || currentTask.source_process || '-')}</div>
            </div>
            <div class="monitor-cell">
                <div class="monitor-label">创建时间</div>
                <div class="monitor-value">${escapeHtml(formatTimestamp(currentTask.createdAt || currentTask.created_at))}</div>
            </div>
            <div class="monitor-cell">
                <div class="monitor-label">任务状态</div>
                <div class="monitor-value">${escapeHtml(currentTask.taskState || currentTask.task_state || '-')}</div>
            </div>
        </div>
    `;
}

function renderRelaySession(relayExecution) {
    if (!relayExecution) {
        return `<div class="empty-state">暂无 Relay 会话</div>`;
    }

    return `
        <div class="monitor-grid">
            <div class="monitor-cell">
                <div class="monitor-label">传输</div>
                <div class="monitor-value">${escapeHtml(relayExecution.transport || '-')}</div>
            </div>
            <div class="monitor-cell">
                <div class="monitor-label">session id</div>
                <div class="monitor-value monitor-break">${escapeHtml(relayExecution.session_id || '-')}</div>
            </div>
            <div class="monitor-cell">
                <div class="monitor-label">状态</div>
                <div class="monitor-value">${escapeHtml(relayExecution.relay_status || '-')}</div>
            </div>
            <div class="monitor-cell">
                <div class="monitor-label">更新时间</div>
                <div class="monitor-value">${escapeHtml(formatTimestamp(relayExecution.updated_at))}</div>
            </div>
        </div>
        ${isInterruptible(relayExecution) ? `
            <div class="btn-group monitor-actions">
                <button class="btn btn-danger" data-action="interrupt-task">中断</button>
            </div>
        ` : ''}
    `;
}

function renderProgress(relayExecution) {
    const progressItems = Array.isArray(relayExecution?.progress) ? relayExecution.progress.slice(-8) : [];
    if (progressItems.length === 0) {
        return `<div class="empty-state">暂无 Relay 进展</div>`;
    }

    return `
        <div class="progress-list">
            ${progressItems.map((item) => {
                const status = item.status_label || item.level || 'info';
                return `
                <div class="progress-item">
                    <div class="progress-meta">
                        <span class="progress-level level-${escapeHtml(status.toLowerCase())}">${escapeHtml(status.toUpperCase())}</span>
                        <span>${escapeHtml(formatTimestamp(item.timestamp))}</span>
                    </div>
                    <div class="progress-message">${escapeHtml(item.message || '-')}</div>
                </div>
            `}).join('')}
        </div>
    `;
}

function renderResult(relayExecution) {
    if (!relayExecution) {
        return `<div class="empty-state">暂无结果</div>`;
    }

    return `
        <div class="monitor-stack">
            <div class="monitor-cell">
                <div class="monitor-label">摘要</div>
                <div class="monitor-value">${escapeHtml(relayExecution.result_summary || '-')}</div>
            </div>
            <div class="monitor-cell">
                <div class="monitor-label">错误</div>
                <div class="monitor-value ${relayExecution.error_message ? 'monitor-error' : ''}">${escapeHtml(relayExecution.error_message || '-')}</div>
            </div>
            <div class="monitor-cell">
                <div class="monitor-label">输出</div>
                <pre class="result-output">${escapeHtml(relayExecution.result_output || '-')}</pre>
            </div>
        </div>
    `;
}

function renderLastJudgment(lastJudgment, windowInfo) {
    if (!lastJudgment) {
        return `
            <div class="empty-state">暂无模型输出</div>
            <div class="monitor-grid">
                <div class="monitor-cell">
                    <div class="monitor-label">前台窗口</div>
                    <div class="monitor-value">${escapeHtml(windowInfo?.title || '-')}</div>
                </div>
                <div class="monitor-cell">
                    <div class="monitor-label">进程</div>
                    <div class="monitor-value">${escapeHtml(windowInfo?.processName || windowInfo?.process || '-')}</div>
                </div>
            </div>
        `;
    }

    const modelText = lastJudgment.model_text || lastJudgment.next_step || '-';
    const statusLabel = lastJudgment.status_label || lastJudgment.statusLabel || '-';
    const systemAction = lastJudgment.system_action || lastJudgment.systemAction || '-';
    const recentWindowActivity = lastJudgment.recent_window_activity;
    const promptDebug = windowInfo?.promptDebug || null;
    const promptChannels = Array.isArray(promptDebug?.channels) ? promptDebug.channels : [];

    return `
        <div class="monitor-stack model-observation-block">
            <div class="monitor-cell">
                <div class="monitor-label">模型观察</div>
                <div class="monitor-value monitor-break" style="white-space:pre-wrap">${escapeHtml(modelText)}</div>
            </div>
        </div>
        <div class="monitor-grid">
            <div class="monitor-cell">
                <div class="monitor-label">当前状态</div>
                <div class="monitor-value">${escapeHtml(statusLabel)}</div>
            </div>
            <div class="monitor-cell">
                <div class="monitor-label">系统动作</div>
                <div class="monitor-value">${escapeHtml(systemAction)}</div>
            </div>
            ${recentWindowActivity ? `
            <div class="monitor-cell">
                <div class="monitor-label">最近窗口活动</div>
                <div class="monitor-value monitor-break" style="white-space:pre-wrap">${escapeHtml(recentWindowActivity)}</div>
            </div>
            ` : ''}
        </div>
        <details class="raw-detail">
            <summary>Prompt 调试</summary>
            <div class="monitor-grid">
                <div class="monitor-cell">
                    <div class="monitor-label">请求来源</div>
                    <div class="monitor-value">${escapeHtml(promptDebug?.request_source || '-')}</div>
                </div>
                <div class="monitor-cell">
                    <div class="monitor-label">实际模型</div>
                    <div class="monitor-value">${escapeHtml(promptDebug?.model_name || '-')}</div>
                </div>
                <div class="monitor-cell">
                    <div class="monitor-label">上下文原文</div>
                    <div class="monitor-value monitor-break" style="white-space:pre-wrap">${escapeHtml(promptDebug?.popup_context || '-')}</div>
                </div>
                <div class="monitor-cell">
                    <div class="monitor-label">最终 Prompt</div>
                    <div class="monitor-value monitor-break" style="white-space:pre-wrap">${escapeHtml(promptDebug?.prompt_text || '-')}</div>
                </div>
            </div>
        </details>
        <details class="raw-detail">
            <summary>Prompt 来源分块</summary>
            <div class="monitor-grid">
                ${promptChannels.length
                    ? promptChannels.map((item) => `
                        <div class="monitor-cell">
                            <div class="monitor-label">${escapeHtml(item.channel || '-')}</div>
                            <div class="monitor-value monitor-break" style="white-space:pre-wrap">${escapeHtml(item.content || '-')}</div>
                        </div>
                    `).join('')
                    : '<div class="monitor-cell"><div class="monitor-value">-</div></div>'}
            </div>
        </details>
        <details class="raw-detail">
            <summary>事实与调试标记</summary>
            <div class="monitor-grid">
                <div class="monitor-cell">
                    <div class="monitor-label">原始工具标记</div>
                    <div class="monitor-value">${escapeHtml(lastJudgment.judgment || '-')}</div>
                </div>
                <div class="monitor-cell">
                    <div class="monitor-label">原始模型输出</div>
                    <div class="monitor-value monitor-break">${escapeHtml(lastJudgment.grounds || '-')}</div>
                </div>
            </div>
        </details>
    `;
}

function modelOutputTag(lastJudgment) {
    if (!lastJudgment) return '-';
    return lastJudgment.status_label || lastJudgment.statusLabel || '已记录观察';
}

function renderRunGuide(runGuide) {
    if (!runGuide) return '';
    const goal = runGuide.current_goal;
    const pref = runGuide.interruption_preference;

    if (!goal && !pref) return '';

    const goalHtml = goal
        ? `<div class="monitor-cell">
                <div class="monitor-label">当前目标</div>
                <div class="monitor-value">${escapeHtml(goal.body)}</div>
            </div>
            <div class="monitor-cell">
                <div class="monitor-label">来源</div>
                <div class="monitor-value">${escapeHtml(goal.source)}</div>
            </div>`
        : '<div class="empty-state">未设定目标</div>';

    const prefHtml = pref
        ? `<div class="monitor-cell">
                <div class="monitor-label">中断容忍度</div>
                <div class="monitor-value">${escapeHtml(pref.tolerance)}</div>
            </div>`
        : '';

    return `
        <div class="module-card">
            <div class="module-header">
                <span class="module-name">运行指南</span>
                <span class="module-tag">Run Guide</span>
            </div>
            <div class="monitor-grid">
                ${goalHtml}
                ${prefHtml}
            </div>
        </div>
    `;
}

function currentTaskStateLabel(currentTask, relayExecution) {
    if (currentTask?.taskState || currentTask?.task_state) {
        return currentTask.taskState || currentTask.task_state;
    }
    return relayExecution?.relay_status || 'idle';
}

function statusDotClass(agentState) {
    if (agentState === 'Stopped') {
        return 'paused';
    }
    if (agentState === 'Processing') {
        return 'processing';
    }
    return '';
}

function isInterruptible(relayExecution) {
    return ['connecting', 'dispatching', 'running', 'waiting', 'interrupting'].includes(
        relayExecution?.relay_status || ''
    );
}

function escapeHtml(text) {
    if (typeof text !== 'string') return text;
    const div = document.createElement('div');
    div.textContent = text;
    return div.innerHTML;
}

function formatTimestamp(unixSeconds) {
    if (!unixSeconds) return '-';
    const date = new Date(unixSeconds * 1000);
    if (Number.isNaN(date.getTime())) return '-';
    return date.toLocaleString();
}

function formatStayDuration(seconds) {
    if (typeof seconds !== 'number' || seconds <= 0) return '-';
    if (seconds < 60) return `${seconds}秒`;
    if (seconds < 3600) return `${Math.floor(seconds / 60)}分钟`;
    if (seconds < 86400) return `${Math.floor(seconds / 3600)}小时${Math.floor((seconds % 3600) / 60)}分钟`;
    return `${Math.floor(seconds / 86400)}天${Math.floor((seconds % 86400) / 3600)}小时`;
}

function renderUpdateBanner(updatePendingVersion) {
    if (!updatePendingVersion) {
        return '';
    }
    return `
        <div class="update-pending-banner">
            <span>有可用更新：${escapeHtml(updatePendingVersion)}</span>
            <button class="btn-restart" data-action="restart-application">立即重启</button>
            <button class="btn-later" data-action="dismiss-update-banner">稍后</button>
        </div>
    `;
}

function shortId(value) {
    if (typeof value !== 'string') return '-';
    if (value.length <= 10) return value;
    return `${value.slice(0, 6)}...${value.slice(-4)}`;
}

function renderTaskProposalCard(state) {
    const proposals = state.taskProposals || [];
    if (!proposals.length) return '';

    return proposals.map((proposal, index) => {
        const sourceRefs = Array.isArray(proposal.source_refs) ? proposal.source_refs : [];
        const questions = Array.isArray(proposal.missing_questions) ? proposal.missing_questions : [];
        const proposalId = proposal.proposal_id || '';
        const taskId = proposal.task_id || '';
        const isEditing = state.__proposalEditActive === proposalId;
        const feedback = state.__proposalFeedback?.[proposalId] || null;

        return `
        <div class="proposal-card" data-proposal-id="${escapeHtml(proposalId)}">
            <div class="proposal-card-header">
                <span class="proposal-card-title">Task Proposal</span>
                ${sourceRefs.length
                    ? `<div class="proposal-source-refs">${sourceRefs.map(ref => `<span class="proposal-source-chip">${escapeHtml(ref)}</span>`).join('')}</div>`
                    : ''}
            </div>
            <div class="proposal-card-body">
                <div class="proposal-title">${escapeHtml(proposal.proposed_title || '(untitled)')}</div>
                <div class="proposal-next-step">${escapeHtml(proposal.proposed_next_step || '')}</div>
                ${questions.length
                    ? `<div class="proposal-questions">
                        <div class="proposal-questions-label">需确认:</div>
                        <ul class="proposal-questions-list">
                            ${questions.map(q => `<li>${escapeHtml(q)}</li>`).join('')}
                        </ul>
                       </div>`
                    : ''}
            </div>
            ${feedback
                ? `<div class="proposal-feedback proposal-feedback-${feedback.type}">${escapeHtml(feedback.message)}</div>`
                : ''}
            ${isEditing
                ? `<div class="proposal-edit-area">
                    <textarea class="proposal-edit-textarea" data-action="proposal-edit-text" placeholder="编辑提案内容...">${escapeHtml(proposal.proposed_next_step || '')}</textarea>
                    <div class="proposal-edit-actions">
                        <button class="btn btn-primary" data-action="confirm-edit-accept" data-proposal-id="${escapeHtml(proposalId)}" data-task-id="${escapeHtml(taskId)}">确认加入</button>
                        <button class="btn" data-action="cancel-edit-proposal">取消</button>
                    </div>
                   </div>`
                : `<div class="proposal-card-actions">
                    <button class="btn btn-primary" data-action="accept-proposal" data-proposal-id="${escapeHtml(proposalId)}" data-task-id="${escapeHtml(taskId)}">加入当前任务</button>
                    <button class="btn" data-action="edit-accept-proposal" data-proposal-id="${escapeHtml(proposalId)}">编辑后加入</button>
                    <button class="btn" data-action="reject-proposal" data-proposal-id="${escapeHtml(proposalId)}" data-task-id="${escapeHtml(taskId)}">忽略</button>
                    <button class="btn" data-action="defer-proposal" data-proposal-id="${escapeHtml(proposalId)}" data-task-id="${escapeHtml(taskId)}">稍后处理</button>
                   </div>`}
        </div>`;
    }).join('');
}

function renderMemoryDebug(memoryDebug, screenpipeIntegration) {
    if (!memoryDebug) return '';

    const hotContext = memoryDebug.hot_context || '';
    const memories = Array.isArray(memoryDebug.recent_memories) ? memoryDebug.recent_memories : [];
    const proposals = Array.isArray(memoryDebug.hot_context_proposals) ? memoryDebug.hot_context_proposals : [];
    const recallMemories = Array.isArray(memoryDebug.recall_memories) ? memoryDebug.recall_memories : [];
    const feedbackFacts = Array.isArray(memoryDebug.recall_feedback_facts) ? memoryDebug.recall_feedback_facts : [];
    const retrievalHealth = memoryDebug.memory_retrieval_health || null;

    return `
        <div class="module-card">
            <div class="module-header">
                <span class="module-name">长期记忆</span>
                <span class="module-tag">${memories.length} 稳定 / ${proposals.length} 提案</span>
            </div>
            ${renderScreenpipeIntegration(screenpipeIntegration)}
            ${renderMemoryRetrievalHealth(retrievalHealth)}
            <details class="raw-detail" ${hotContext ? 'open' : ''}>
                <summary>human_context.md 当前内容</summary>
                <div class="monitor-grid">
                    <div class="monitor-cell">
                        <div class="monitor-label">文件内容</div>
                        <div class="monitor-value monitor-break" style="white-space:pre-wrap">${hotContext ? escapeHtml(hotContext) : '(空)'}</div>
                    </div>
                </div>
            </details>
            <details class="raw-detail">
                <summary>稳定记忆 (${memories.length})</summary>
                ${memories.length
                    ? memories.map((item) => `
                        <div class="monitor-cell" style="margin-bottom:8px">
                            <div class="monitor-label">#${escapeHtml(item.id || '-')} · ${escapeHtml(item.layer || '-')} · ${formatTimestamp(item.updated_at)}</div>
                            <div class="monitor-value monitor-break" style="white-space:pre-wrap">${escapeHtml(item.body || '-')}</div>
                            ${Array.isArray(item.source_refs) && item.source_refs.length
                                ? `<div class="monitor-label" style="margin-top:2px">source_refs: ${item.source_refs.map(escapeHtml).join(', ')}</div>`
                                : ''}
                        </div>
                    `).join('')
                    : '<div class="monitor-cell"><div class="monitor-value">(无记忆)</div></div>'}
            </details>
            <details class="raw-detail">
                <summary>稳定指南提案 (${proposals.length})</summary>
                ${proposals.length
                    ? proposals.map((item) => `
                        <div class="monitor-cell" style="margin-bottom:8px">
                            <div class="monitor-label">#${escapeHtml(item.id || '-')} · ${escapeHtml(item.layer || '-')} · ${formatTimestamp(item.updated_at)}</div>
                            <div class="monitor-value monitor-break" style="white-space:pre-wrap">${escapeHtml(item.body || '-')}</div>
                            ${Array.isArray(item.source_refs) && item.source_refs.length
                                ? `<div class="monitor-label" style="margin-top:2px">source_refs: ${item.source_refs.map(escapeHtml).join(', ')}</div>`
                                : ''}
                        </div>
                    `).join('')
                    : '<div class="monitor-cell"><div class="monitor-value">(无提案)</div></div>'}
            </details>
            ${memoryDebug.recall_route ? `
            <details class="raw-detail">
                <summary>最近召回路由</summary>
                <div class="monitor-grid">
                    <div class="monitor-cell">
                        <div class="monitor-label">route</div>
                        <div class="monitor-value">${escapeHtml(memoryDebug.recall_route || '-')}</div>
                    </div>
                    <div class="monitor-cell">
                        <div class="monitor-label">surface</div>
                        <div class="monitor-value">${escapeHtml(memoryDebug.recall_surface || '-')}</div>
                    </div>
                    <div class="monitor-cell">
                        <div class="monitor-label">窗口</div>
                        <div class="monitor-value">${escapeHtml(memoryDebug.recall_window_title || '-')}</div>
                    </div>
                    <div class="monitor-cell">
                        <div class="monitor-label">进程</div>
                        <div class="monitor-value">${escapeHtml(memoryDebug.recall_process_name || '-')}</div>
                    </div>
                </div>
                ${memoryDebug.recall_hot_context_text ? `
                <div class="monitor-cell" style="margin-top:6px">
                    <div class="monitor-label">hot_context 召回信息</div>
                    <div class="monitor-value monitor-break" style="white-space:pre-wrap">${escapeHtml(memoryDebug.recall_hot_context_text)}</div>
                </div>
                ` : ''}
            </details>
            ` : ''}
            ${recallMemories.length ? `
            <details class="raw-detail">
                <summary>召回的记忆 (${recallMemories.length})</summary>
                ${recallMemories.map((item) => `
                    <div class="monitor-cell" style="margin-bottom:6px">
                        <div class="monitor-label">#${escapeHtml(item.memory_id || '-')} · ${escapeHtml(item.layer || '-')}</div>
                        <div class="monitor-value monitor-break" style="white-space:pre-wrap">${escapeHtml(item.body || '-')}</div>
                        <div class="monitor-label" style="margin-top:2px">mechanical_reason: ${escapeHtml(item.mechanical_reason || '-')}</div>
                    </div>
                `).join('')}
            </details>
            ` : ''}
            ${feedbackFacts.length ? `
            <details class="raw-detail">
                <summary>召回反馈事实 (${feedbackFacts.length})</summary>
                ${feedbackFacts.map((fact) => `
                    <div class="monitor-cell" style="margin-bottom:4px">
                        <div class="monitor-label">${escapeHtml(fact.event_kind || '-')} · ${escapeHtml(fact.source_ref || '-')}</div>
                        <div class="monitor-value monitor-break" style="white-space:pre-wrap">${escapeHtml(fact.factual_text || '-')}</div>
                        <div class="monitor-label" style="margin-top:2px">mechanical_reason: ${escapeHtml(fact.mechanical_reason || '-')}</div>
                    </div>
                `).join('')}
            </details>
            ` : ''}
        </div>
    `;
}

function renderScreenpipeIntegration(info) {
    const health = info?.health || null;
    const importResult = info?.importResult || null;
    const healthLabel = health
        ? (!health.enabled ? '已禁用' : (health.available ? '可用' : '不可用'))
        : '未检查';
    const healthDetail = health
        ? `${health.base_url || '-'}${health.status_code ? ` · HTTP ${health.status_code}` : ''}`
        : 'localhost:3030';
    const error = info?.error || health?.error || '';
    const importLine = importResult
        ? `fetched=${importResult.fetched ?? 0} imported=${importResult.imported ?? 0} skipped=${importResult.skipped ?? 0}`
        : '尚未导入';

    return `
        <details class="raw-detail" open>
            <summary>Screenpipe 事实源</summary>
            <div class="monitor-grid">
                <div class="monitor-cell">
                    <div class="monitor-label">health</div>
                    <div class="monitor-value">${escapeHtml(healthLabel)}</div>
                </div>
                <div class="monitor-cell">
                    <div class="monitor-label">endpoint</div>
                    <div class="monitor-value monitor-break">${escapeHtml(healthDetail)}</div>
                </div>
                <div class="monitor-cell">
                    <div class="monitor-label">import</div>
                    <div class="monitor-value">${escapeHtml(importLine)}</div>
                </div>
                ${error ? `
                <div class="monitor-cell monitor-cell-wide">
                    <div class="monitor-label">error</div>
                    <div class="monitor-value monitor-break">${escapeHtml(error)}</div>
                </div>
                ` : ''}
            </div>
            <div class="btn-group monitor-actions">
                <button class="btn" data-action="check-screenpipe" ${info?.checking ? 'disabled' : ''}>
                    ${info?.checking ? '检查中' : '检查'}
                </button>
                <button class="btn btn-primary" data-action="import-screenpipe" ${info?.importing ? 'disabled' : ''}>
                    ${info?.importing ? '导入中' : '导入最近事实'}
                </button>
            </div>
        </details>
    `;
}

function renderMemoryRetrievalHealth(health) {
    if (!health) return '';
    const issue = formatMemoryHealthIssue(health);

    return `
        <details class="raw-detail" open>
            <summary>记忆检索状态</summary>
            <div class="monitor-grid">
                <div class="monitor-cell monitor-cell-wide">
                    <div class="monitor-label">当前诊断</div>
                    <div class="monitor-value monitor-break">${escapeHtml(issue)}</div>
                </div>
                <div class="monitor-cell">
                    <div class="monitor-label">provider</div>
                    <div class="monitor-value">${escapeHtml(health.provider_requested || '-')} / compiled=${escapeHtml(formatBooleanFact(health.provider_compiled))} / available=${escapeHtml(formatBooleanFact(health.provider_available))}</div>
                </div>
                <div class="monitor-cell">
                    <div class="monitor-label">model / dimension</div>
                    <div class="monitor-value">${escapeHtml(health.provider_model || '-')} / ${escapeHtml(formatFactValue(health.provider_dimension))}</div>
                </div>
                <div class="monitor-cell">
                    <div class="monitor-label">provider error</div>
                    <div class="monitor-value monitor-break">${escapeHtml(health.provider_error || '-')}</div>
                </div>
                <div class="monitor-cell">
                    <div class="monitor-label">agent memory coverage</div>
                    <div class="monitor-value">${escapeHtml(formatCoverage(health.agent_memory_embedded, health.agent_memory_total))}</div>
                </div>
                <div class="monitor-cell">
                    <div class="monitor-label">memory event coverage</div>
                    <div class="monitor-value">${escapeHtml(formatCoverage(health.memory_event_embedded, health.memory_event_total))}</div>
                </div>
                <div class="monitor-cell">
                    <div class="monitor-label">last recall mode</div>
                    <div class="monitor-value">${escapeHtml(health.last_recall_mode || '-')}</div>
                </div>
                <div class="monitor-cell">
                    <div class="monitor-label">fallback reason</div>
                    <div class="monitor-value monitor-break">${escapeHtml(health.last_recall_fallback_reason || '-')}</div>
                </div>
                <div class="monitor-cell">
                    <div class="monitor-label">result count</div>
                    <div class="monitor-value">${escapeHtml(formatFactValue(health.last_recall_result_count))}</div>
                </div>
                <div class="monitor-cell">
                    <div class="monitor-label">trace ref</div>
                    <div class="monitor-value monitor-break">${escapeHtml(health.last_recall_trace_ref || '-')}</div>
                </div>
                <div class="monitor-cell">
                    <div class="monitor-label">checked at</div>
                    <div class="monitor-value">${escapeHtml(formatBackendTimestamp(health.checked_at))}</div>
                </div>
            </div>
        </details>
    `;
}

function formatMemoryHealthIssue(health) {
    const reason = health.last_recall_fallback_reason || '';
    const providerError = health.provider_error || '';
    const providerCompiled = health.provider_compiled === true;
    const providerAvailable = health.provider_available === true;
    const agentTotal = Number(health.agent_memory_total || 0);
    const agentEmbedded = Number(health.agent_memory_embedded || 0);
    const eventTotal = Number(health.memory_event_total || 0);
    const eventEmbedded = Number(health.memory_event_embedded || 0);
    const resultCount = Number(health.last_recall_result_count || 0);

    if (reason.includes('memory_db_unavailable')) {
        return '记忆库没有接上；当前召回只能用屏幕和临时事实。';
    }
    if (reason.includes('memory_events_search_error')) {
        return '事实事件检索报错；需要看 trace ref 对应的召回记录。';
    }
    if (!providerCompiled || reason.includes('fastembed_feature_not_compiled') || providerError.includes('fastembed_feature_not_compiled')) {
        return 'fastembed 没有编进当前桌面端；当前只能走关键词检索。';
    }
    if (!providerAvailable || reason.includes('fastembed_initialization_failed') || providerError.includes('fastembed_initialization_failed') || reason.includes('embedding_provider_unavailable')) {
        return 'fastembed 已编译但初始化失败或模型不可用；当前主要靠关键词检索。';
    }
    if (reason.includes('embedding_provider_not_configured')) {
        return '召回调用没有拿到 embedding provider；当前主要靠关键词检索。';
    }
    if ((agentTotal > 0 && agentEmbedded === 0) || (eventTotal > 0 && eventEmbedded === 0)) {
        return '已有记忆还没完成向量化；召回质量还不能评估。';
    }
    if (reason.includes('no_vector_memory_event_hits') || reason.includes('no_active_agent_memory_embeddings')) {
        return '向量通道已尝试，但这次没有命中可用向量。';
    }
    if (resultCount === 0) {
        return '本次没有召回到候选材料。';
    }
    return '召回链路已返回候选；是否有用仍需要标注样本验证。';
}

export async function initStateUpdateListener(panel) {
    const unlisten = await listen('state-update', (event) => {
        updateStatusPanel(panel, transformBackendState(event.payload));
    });

    const unlistenRunning = await listen('running-state-changed', (event) => {
        updateStatusPanel(panel, { agentState: event.payload || 'Stopped' });
    });

    const unlistenUpdateReady = await listen('update-ready', (event) => {
        const payload = event.payload;
        panel.updatePendingVersion = typeof payload === 'string'
            ? payload
            : (payload?.version || '新版本');
        updateStatusPanel(panel, { updatePendingVersion: panel.updatePendingVersion });
    });

    return () => {
        unlisten();
        unlistenRunning();
        unlistenUpdateReady();
    };
}

export async function fetchAndApplyRunningState(panel) {
    try {
        const uiState = await invoke('get_ui_state');
        updateStatusPanel(panel, transformBackendState(uiState));
    } catch (err) {
        console.error('Failed to fetch UI state:', err);
        try {
            const runningState = await invoke('get_running_state');
            updateStatusPanel(panel, { agentState: runningState });
        } catch (fallbackErr) {
            console.error('Failed to fetch running state:', fallbackErr);
        }
    }
    // Fetch run guide separately
    try {
        const runGuide = await invoke('get_run_guide');
        updateStatusPanel(panel, { runGuide });
    } catch (_) {
        // run_guide module may not be available
    }
}

function transformBackendState(payload) {
    const agentState = payload.tray_state === 'processing'
        ? 'Processing'
        : (payload.running_state || 'Stopped');
    const memoryDebug = payload.memory_debug || null;
    const memoryRetrievalHealth = payload.memory_retrieval_health
        || memoryDebug?.memory_retrieval_health
        || null;

    return {
        agentState,
        tray_state: payload.tray_state || '',
        interval: payload.poll_interval_secs,
        ollamaUrl: payload.ollama_url,
        modelName: payload.model_name,
        windowInfo: payload.current_window ? {
            title: payload.current_window.title || '-',
            processName: payload.current_window.process_name || '-',
            processId: payload.current_window.process_id,
            monitorIndex: payload.current_window.monitor_index,
            promptDebug: payload.prompt_debug || null
        } : { promptDebug: payload.prompt_debug || null },
        lastJudgment: payload.last_judgment || null,
        runtimeSignal: payload.runtime_signal || null,
        memoryDebug: memoryDebug || memoryRetrievalHealth
            ? { ...(memoryDebug || {}), memory_retrieval_health: memoryRetrievalHealth }
            : null,
        pendingConfirmation: payload.pending_confirmation || null,
        currentTask: payload.current_task || null,
        relayExecution: payload.relay_execution || null,
        inferenceSource: payload.inference_source || null,
        taskProposals: Array.isArray(payload.task_proposals) ? payload.task_proposals : [],
    };
}

function formatCoverage(embedded, total) {
    return `${formatFactValue(embedded)} / ${formatFactValue(total)}`;
}

function formatFactValue(value) {
    if (value === null || value === undefined || value === '') {
        return '-';
    }
    return String(value);
}

function formatBooleanFact(value) {
    if (value === true) return 'available';
    if (value === false) return 'unavailable';
    return '-';
}

function formatBackendTimestamp(value) {
    if (value === null || value === undefined || value === '') {
        return '-';
    }
    if (typeof value === 'number') {
        return formatTimestamp(value);
    }
    const asNumber = Number(value);
    if (Number.isFinite(asNumber) && String(value).trim() !== '') {
        return formatTimestamp(asNumber);
    }
    const parsed = new Date(value);
    if (!Number.isNaN(parsed.getTime())) {
        return parsed.toLocaleString();
    }
    return String(value);
}
