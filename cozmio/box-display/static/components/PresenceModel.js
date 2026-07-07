const ACTIVE_RELAY_STATUSES = new Set(['connecting', 'dispatching', 'running', 'waiting', 'interrupting']);
const ATTENTION_RELAY_STATUSES = new Set(['relay_unavailable', 'subscription_error', 'interrupt_error']);
const FAILED_RELAY_STATUSES = new Set(['failed', 'error', 'dispatch_error']);
const DONE_RELAY_STATUSES = new Set(['completed', 'done', 'interrupted']);

export const PRESENCE_LABELS = {
    online: '在线',
    working: '工作中',
    attention: '待处理',
    degraded: '异常',
    offline: '离线',
    unknown: '待机'
};

export const PRESENCE_COLORS = {
    online: '#34c759',
    working: '#0a84ff',
    attention: '#ff9f0a',
    degraded: '#ff3b30',
    offline: '#cc6a6a',
    unknown: '#8e8e93'
};

const STATUS_PRIORITY = {
    degraded: 5,
    offline: 4,
    attention: 3,
    working: 2,
    online: 1,
    unknown: 0
};

export function buildExecutionPresence(state = {}) {
    const now = Math.floor(Date.now() / 1000);
    const runningState = state.running_state || state.agentState || 'Stopped';
    const trayState = state.tray_state || '';
    const relayExecution = state.relay_execution || state.relayExecution || null;
    const currentTask = state.current_task || state.currentTask || null;
    const pendingConfirmation = state.pending_confirmation || state.pendingConfirmation || null;
    const relayStatus = relayExecution?.relay_status || '';
    const relayUpdatedAt = relayExecution?.updated_at || null;
    const sessionId = relayExecution?.session_id || null;
    const taskText = taskTextFrom(currentTask, pendingConfirmation);

    const targets = [
        {
            id: 'box-worker',
            label: 'Box Worker',
            kind: 'host',
            status: runningState === 'Running' ? 'online' : 'offline',
            detail: runningState === 'Running' ? '推理服务运行中' : '推理服务已停止',
            heartbeat_age_secs: 0,
            session_id: null,
            task: null
        },
        {
            id: 'model-runtime',
            label: '模型运行时',
            kind: 'model',
            status: trayState === 'processing' ? 'working' : runningState === 'Running' ? 'online' : 'offline',
            detail: trayState === 'processing'
                ? '正在执行推理'
                : runningState === 'Running'
                    ? '模型就绪'
                    : '模型未加载',
            heartbeat_age_secs: null,
            session_id: null,
            task: null
        },
        buildRelayTarget(relayExecution, relayStatus, relayUpdatedAt, now),
    ];

    const overallStatus = computeOverallStatus(targets, pendingConfirmation);
    return {
        overall_status: overallStatus,
        summary: summaryFor(overallStatus, targets, pendingConfirmation, relayExecution),
        targets,
        updated_at: now
    };
}

export function agentVisualState(state = {}, presence = null) {
    if (state.visual_state_override) return state.visual_state_override;
    const computedPresence = presence || buildExecutionPresence(state);
    const relayExecution = state.relay_execution || state.relayExecution || null;
    const relayStatus = relayExecution?.relay_status || '';
    const runningState = state.running_state || state.agentState || 'Stopped';
    const trayState = state.tray_state || '';

    if (state.pending_confirmation || state.pendingConfirmation) return 'confirm';
    if (FAILED_RELAY_STATUSES.has(relayStatus) || ATTENTION_RELAY_STATUSES.has(relayStatus)) return 'error';
    if (DONE_RELAY_STATUSES.has(relayStatus) && relayStatus !== 'interrupted') return 'done';
    if (ACTIVE_RELAY_STATUSES.has(relayStatus)) return 'executing';
    if (trayState === 'processing') return 'analyzing';
    if (runningState === 'Running') return 'monitoring';
    if (computedPresence.overall_status === 'offline') return 'offline';
    return 'idle';
}

export function agentImageForVisualState(visualState) {
    const normalized = visualState || 'idle';
    return `/assets/agent-states/agent-${normalized}.png`;
}

function buildRelayTarget(relayExecution, relayStatus, updatedAt, now) {
    if (!relayExecution) {
        return {
            id: 'relay-engine',
            label: '推理结果',
            kind: 'relay',
            status: 'unknown',
            detail: '尚无推理记录',
            heartbeat_age_secs: null,
            session_id: null,
            task: null
        };
    }

    let status = 'unknown';
    if (ACTIVE_RELAY_STATUSES.has(relayStatus)) status = 'working';
    else if (ATTENTION_RELAY_STATUSES.has(relayStatus)) status = 'attention';
    else if (FAILED_RELAY_STATUSES.has(relayStatus)) status = 'degraded';
    else if (DONE_RELAY_STATUSES.has(relayStatus)) status = 'online';

    return {
        id: 'relay-engine',
        label: '推理结果',
        kind: 'relay',
        status,
        detail: relayDetail(relayStatus, relayExecution),
        heartbeat_age_secs: ageFrom(updatedAt, now),
        session_id: relayExecution.session_id || null,
        task: null
    };
}

function computeOverallStatus(targets, pendingConfirmation) {
    if (pendingConfirmation) return 'attention';
    return targets.reduce((highest, target) => {
        return STATUS_PRIORITY[target.status] > STATUS_PRIORITY[highest] ? target.status : highest;
    }, 'unknown');
}

function summaryFor(overallStatus, targets, pendingConfirmation, relayExecution) {
    if (pendingConfirmation) return '有任务正在等待确认。';
    if (overallStatus === 'degraded') return '至少一个组件出现异常。';
    if (overallStatus === 'offline') return 'Box Worker 已停止。';
    if (overallStatus === 'working') {
        const active = targets.find((target) => target.status === 'working');
        return active ? `${active.label} 正在工作。` : '系统正在工作。';
    }
    if (relayExecution?.session_id) return '最近的推理已完成。';
    return 'Box 待机，等待推理请求。';
}

function relayDetail(relayStatus, relayExecution) {
    if (!relayStatus) return '待机';
    if (relayStatus === 'running') return '推理进行中';
    if (relayStatus === 'completed' || relayStatus === 'done') return '推理已完成';
    if (relayStatus === 'failed' || relayStatus === 'error') return relayExecution?.error_message || '推理失败';
    return relayStatus;
}

function taskTextFrom(currentTask, pendingConfirmation) {
    return currentTask?.task_text || currentTask?.taskText || pendingConfirmation?.task_text || pendingConfirmation?.taskText || null;
}

function ageFrom(timestamp, now) {
    if (!timestamp) return null;
    return Math.max(0, now - Number(timestamp));
}

export function presenceStatusLabel(status) {
    return PRESENCE_LABELS[status] || PRESENCE_LABELS.unknown;
}

export function presenceToneClass(status) {
    return `tone-${status || 'unknown'}`;
}

export function pickPrimaryTarget(presence) {
    const targets = presence?.targets || [];
    return targets.slice().sort((a, b) => STATUS_PRIORITY[b.status] - STATUS_PRIORITY[a.status])[0] || null;
}

export function compactAgeLabel(age) {
    if (age == null) return '无心跳';
    if (age < 3) return '刚刚';
    if (age < 60) return `${age}s 前`;
    return `${Math.floor(age / 60)}m 前`;
}
