const { invoke } = window.__TAURI__.core;

export { invoke };

export const DEFAULT_ADAPTERS = [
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

export function escapeHtml(text) {
    const div = document.createElement('div');
    div.textContent = text == null ? '' : String(text);
    return div.innerHTML;
}

export function formatTime(timestamp) {
    if (!timestamp) return '未知/不可用';
    const value = Number(timestamp);
    const date = Number.isNaN(value)
        ? new Date(timestamp)
        : new Date(value > 100000000000 ? value : value * 1000);
    if (Number.isNaN(date.getTime())) return '未知/不可用';
    return `${String(date.getHours()).padStart(2, '0')}:${String(date.getMinutes()).padStart(2, '0')}:${String(date.getSeconds()).padStart(2, '0')}`;
}

export function statusLabel(status) {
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

export function evalJudgmentLabel(judgment) {
    const labels = {
        pass: '通过',
        partial: '待复核',
        fail: '失败'
    };
    return labels[judgment] || judgment || '未知';
}

export function connectionLabel(status) {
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

export function eventKindLabel(kind) {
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

export function kindLabel(kind) {
    const labels = {
        execution_dispatch: '调度层',
        coding_agent: '代码执行端',
        shell: '命令行',
        browser_agent: '浏览器执行端'
    };
    return labels[kind] || kind || '未知类型';
}

export function statusTone(status) {
    if (status === 'connected' || status === 'idle' || status === 'completed') return 'online';
    if (status === 'running') return 'working';
    if (status === 'waiting_for_permission') return 'attention';
    if (status === 'failed' || status === 'not_connected') return 'offline';
    return 'unknown';
}

export function capability(name, available, detail) {
    return { name, available, detail };
}

export function capabilityLabel(name) {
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

export function renderCapabilities(capabilities, compact = false) {
    if (!Array.isArray(capabilities) || capabilities.length === 0) {
        return '<span class="capability-pill unavailable">未知/不可用</span>';
    }
    return capabilities.map((capabilityItem) => `
        <span class="capability-pill ${capabilityItem.available ? 'available' : 'unavailable'}" title="${escapeHtml(capabilityItem.detail || '')}">
            ${escapeHtml(capabilityLabel(capabilityItem.name))}${compact ? '' : `：${capabilityItem.available ? '可用' : '不可用'}`}
        </span>
    `).join('');
}
