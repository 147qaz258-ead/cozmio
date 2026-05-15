/**
 * StatusPanel - Kiosk version for Box Display.
 * Adapted from desktop StatusPanel.js — no Tauri dependencies.
 */

import {
    agentImageForVisualState,
    agentVisualState,
    buildExecutionPresence,
    compactAgeLabel,
    pickPrimaryTarget,
    presenceStatusLabel,
    presenceToneClass
} from './PresenceModel.js';

/**
 * Create a kiosk panel element (empty container).
 */
export function createKioskPanel() {
    const panel = document.createElement('div');
    panel.id = 'panel-status';
    panel.className = 'content-panel';
    return panel;
}

/**
 * Update the panel with new state. Uses requestAnimationFrame batching.
 */
export function updateStatusPanel(panel, state) {
    if (!panel) return;

    const mergedState = {
        agentState: 'Stopped',
        interval: 30,
        ollamaUrl: '-',
        modelName: '-',
        windowInfo: null,
        pendingConfirmation: null,
        currentTask: null,
        relayExecution: null,
        ...state
    };

    panel.__pendingState = mergedState;

    if (panel.__renderQueued) return;

    panel.__renderQueued = true;
    requestAnimationFrame(() => {
        panel.__renderQueued = false;
        const nextState = panel.__pendingState || mergedState;
        const nextSignature = buildPanelSignature(nextState);
        if (panel.__lastRenderSignature === nextSignature) return;

        panel.__lastRenderSignature = nextSignature;
        panel.dataset.state = nextState.agentState || 'Stopped';
        panel.innerHTML = renderPanel(nextState);
    });
}

function buildPanelSignature(state) {
    const relay = state.relayExecution || {};
    const currentTask = state.currentTask || {};
    const lastJudgment = state.lastJudgment || {};
    const windowInfo = state.windowInfo || {};

    return JSON.stringify({
        agentState: state.agentState || 'Stopped',
        trayState: state.tray_state || '',
        modelName: state.modelName || '',
        windowTitle: windowInfo.title || '',
        judgment: lastJudgment.judgment || '',
        statusLabel: lastJudgment.status_label || '',
        modelText: lastJudgment.model_text || '',
        systemAction: lastJudgment.system_action || '',
        currentTaskText: currentTask.task_text || currentTask.taskText || '',
        relayStatus: relay.relay_status || '',
        relayResultOutput: relay.result_output || '',
        inferenceSource: state.inferenceSource || '',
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
        ${renderWorkstationHero(state, presence)}
        ${renderExecutionPresence(presence)}
        ${renderCurrentHandoff(state, presence)}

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
                <div class="monitor-pill">${escapeHtml(state.modelName || '-')}</div>
                ${state.inferenceSource ? `<div class="monitor-pill inference-source">${escapeHtml(state.inferenceSource)}</div>` : ''}
            </div>
        </div>

        <div class="module-card">
            <div class="module-header">
                <span class="module-name">最近推理</span>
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
                <div class="workstation-kicker">Box Worker 状态</div>
                <div class="workstation-title">${escapeHtml(presenceStatusLabel(presence.overall_status))} · ${activeCount}/${totalCount} 在线</div>
                <div class="workstation-summary">${escapeHtml(presence.summary)}</div>
                <div class="workstation-meta">
                    <span>${escapeHtml(primary?.label || 'Box Worker')}</span>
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
            <div class="section-label">组件状态</div>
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

    let title = '没有活跃任务';
    let body = 'Box Worker 待机，当前没有正在执行的推理。';

    if (pending) {
        title = '等待确认';
        body = pending.task_text || pending.taskText || '有任务需要确认。';
    } else if (task) {
        title = '当前推理';
        body = task.task_text || task.taskText || '推理正在执行中。';
    } else if (relay?.result_summary) {
        title = '最近结果';
        body = relay.result_summary;
    } else if (primary?.status === 'degraded') {
        title = '组件异常';
        body = primary.detail;
    }

    return `
        <section class="handoff-card ${presenceToneClass(presence.overall_status)}">
            <div>
                <div class="section-label">当前任务</div>
                <div class="handoff-title">${escapeHtml(title)}</div>
                <div class="handoff-body">${escapeHtml(body)}</div>
            </div>
        </section>
    `;
}

function renderCurrentTask(currentTask, windowInfo) {
    if (!currentTask) {
        return `
            <div class="empty-state">暂无活跃推理</div>
        `;
    }

    return `
        <div class="task-text-block">${escapeHtml(currentTask.task_text || currentTask.taskText || '-')}</div>
        <div class="monitor-grid">
            <div class="monitor-cell">
                <div class="monitor-label">来源</div>
                <div class="monitor-value">${escapeHtml(currentTask.source_window || currentTask.sourceWindow || '-')}</div>
            </div>
            <div class="monitor-cell">
                <div class="monitor-label">状态</div>
                <div class="monitor-value">${escapeHtml(currentTask.task_state || currentTask.taskState || '-')}</div>
            </div>
        </div>
    `;
}

function renderLastJudgment(lastJudgment, windowInfo) {
    if (!lastJudgment) {
        return `<div class="empty-state">暂无推理输出</div>`;
    }

    const modelText = lastJudgment.model_text || lastJudgment.next_step || '-';
    const statusLabel = lastJudgment.status_label || lastJudgment.statusLabel || '-';
    const systemAction = lastJudgment.system_action || lastJudgment.systemAction || '-';

    return `
        <div class="monitor-stack model-observation-block">
            <div class="monitor-cell">
                <div class="monitor-label">模型输出</div>
                <div class="monitor-value monitor-break" style="white-space:pre-wrap">${escapeHtml(modelText)}</div>
            </div>
        </div>
        <div class="monitor-grid">
            <div class="monitor-cell">
                <div class="monitor-label">状态</div>
                <div class="monitor-value">${escapeHtml(statusLabel)}</div>
            </div>
            <div class="monitor-cell">
                <div class="monitor-label">动作</div>
                <div class="monitor-value">${escapeHtml(systemAction)}</div>
            </div>
        </div>
    `;
}

function modelOutputTag(lastJudgment) {
    if (!lastJudgment) return '-';
    return lastJudgment.status_label || lastJudgment.statusLabel || '已记录';
}

function currentTaskStateLabel(currentTask, relayExecution) {
    if (currentTask?.task_state || currentTask?.taskState) {
        return currentTask.task_state || currentTask.taskState;
    }
    return relayExecution?.relay_status || 'idle';
}

function statusDotClass(agentState) {
    if (agentState === 'Stopped') return 'paused';
    if (agentState === 'Processing') return 'processing';
    return '';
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

function escapeHtml(text) {
    if (typeof text !== 'string') return String(text ?? '');
    const div = document.createElement('div');
    div.textContent = text;
    return div.innerHTML;
}

function shortId(value) {
    if (typeof value !== 'string') return '-';
    if (value.length <= 10) return value;
    return `${value.slice(0, 6)}...${value.slice(-4)}`;
}
