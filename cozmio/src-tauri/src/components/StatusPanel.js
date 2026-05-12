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
            }
        } catch (err) {
            console.error(`Failed to run action ${action}:`, err);
        }
    });

    updateStatusPanel(panel, state || {});
    return panel;
}

function getCurrentPanelState(panel) {
    // Return current state including updatePendingVersion
    return {
        updatePendingVersion: panel.updatePendingVersion,
        // Include other necessary state fields
    };
}

export function updateStatusPanel(panel, state) {
    if (!panel) return;

    // Preserve updatePendingVersion if not provided in new state
    const updatePendingVersion = state.updatePendingVersion !== undefined
        ? state.updatePendingVersion
        : panel.updatePendingVersion;

    const mergedState = {
        agentState: 'Stopped',
        interval: 3,
        ollamaUrl: 'localhost:11434',
        modelName: 'qwen3-vl:4b',
        windowInfo: null,
        pendingConfirmation: null,
        currentTask: null,
        relayExecution: null,
        updatePendingVersion: updatePendingVersion,
        ...state
    };

    panel.updatePendingVersion = updatePendingVersion;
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
        updatePendingVersion: state.updatePendingVersion || '',
        inferenceSource: state.inferenceSource || '',
        runGuideGoal: state.runGuide?.current_goal?.body || '',
        runGuideTolerance: state.runGuide?.interruption_preference?.tolerance || ''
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
        ${renderUpdateBanner(state.updatePendingVersion)}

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
    const pc = lastJudgment.process_context;
    const sections = parseObservationSections(modelText, systemAction);

    return `
        <div class="monitor-stack model-observation-block">
            ${renderObservationSection('看到什么', sections.observation)}
            ${renderObservationSection('可能能帮什么', sections.candidateHelp)}
            ${renderObservationSection('为什么现在不行动', sections.abstainReason)}
            ${renderObservationSection('如果要行动，需要用户确认什么', sections.actionRequest)}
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
            ${pc ? `
            <div class="monitor-cell">
                <div class="monitor-label">停留时长</div>
                <div class="monitor-value">${escapeHtml(pc.stay_duration_seconds)}s</div>
            </div>
            <div class="monitor-cell">
                <div class="monitor-label">每分钟切换</div>
                <div class="monitor-value">${escapeHtml(pc.switches_in_last_minute)}</div>
            </div>
            <div class="monitor-cell">
                <div class="monitor-label">五秒内快速切换</div>
                <div class="monitor-value">${escapeHtml(pc.rapid_switch_intervals_under_5s ?? 0)}</div>
            </div>
            <div class="monitor-cell">
                <div class="monitor-label">五秒内变化</div>
                <div class="monitor-value">${pc.foreground_changed_within_5s ? '是' : '否'}</div>
            </div>
            ` : ''}
        </div>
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

function renderObservationSection(label, value) {
    return `
        <div class="monitor-cell">
            <div class="monitor-label">${escapeHtml(label)}</div>
            <div class="monitor-value monitor-break">${escapeHtml(value || '-')}</div>
        </div>
    `;
}

function parseObservationSections(text, systemAction) {
    const labels = [
        ['observation', '看到什么'],
        ['candidateHelp', '可能能帮什么'],
        ['abstainReason', '为什么现在不行动'],
        ['actionRequest', '如果要行动，需要用户确认什么']
    ];
    const sections = {
        observation: '',
        candidateHelp: '',
        abstainReason: '',
        actionRequest: ''
    };
    let currentKey = null;
    const fallbackLines = [];

    String(text || '').split(/\r?\n/).forEach((line) => {
        const trimmed = line.trim();
        const matched = labels.find(([, label]) => (
            trimmed.startsWith(`${label}：`) || trimmed.startsWith(`${label}:`)
        ));

        if (matched) {
            currentKey = matched[0];
            const label = matched[1];
            sections[currentKey] = trimmed
                .slice(label.length)
                .replace(/^[：:]\s*/, '')
                .trim();
            return;
        }

        if (currentKey) {
            sections[currentKey] = [sections[currentKey], trimmed]
                .filter(Boolean)
                .join('\n');
        } else if (trimmed) {
            fallbackLines.push(trimmed);
        }
    });

    if (!sections.observation) {
        sections.observation = fallbackLines.join('\n') || '暂无可显示观察';
    }
    if (!sections.candidateHelp) {
        sections.candidateHelp = '暂无明确可帮助动作';
    }
    if (!sections.abstainReason) {
        sections.abstainReason = systemAction === 'awaiting-confirmation'
            ? '已请求用户确认'
            : '观察已记录，未请求确认';
    }
    if (!sections.actionRequest) {
        sections.actionRequest = '暂无需要确认的动作';
    }

    return sections;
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
            monitorIndex: payload.current_window.monitor_index
        } : null,
        lastJudgment: payload.last_judgment || null,
        pendingConfirmation: payload.pending_confirmation || null,
        currentTask: payload.current_task || null,
        relayExecution: payload.relay_execution || null,
        inferenceSource: payload.inference_source || null
    };
}
