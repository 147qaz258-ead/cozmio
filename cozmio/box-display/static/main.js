import { buildExecutionPresence, agentVisualState, agentImageForVisualState } from './components/PresenceModel.js';
import { updateStatusPanel, createKioskPanel } from './components/StatusPanel.js';
import { createEyeScreen } from './components/EyeCanvas.js';
import { deriveEyeEmotion } from './components/EmotionBridge.js';
import { initSwipeManager } from './components/SwipeManager.js';
import { KioskOrchestrator } from './components/KioskOrchestrator.js';

let ws = null;
let reconnectTimer = null;
const RECONNECT_DELAY = 2000;
const HEARTBEAT_DEGRADED_SECONDS = 90;

// Eye screen, swipe manager, and orchestrator
const eyeScreen = createEyeScreen(document.getElementById('eyeCanvas'));
const swipe = initSwipeManager(document.getElementById('swipe-container'));
const orchestrator = new KioskOrchestrator(swipe, eyeScreen.actor);

function connect() {
    const protocol = location.protocol === 'https:' ? 'wss:' : 'ws:';
    const wsUrl = `${protocol}//${location.host}/ws`;

    ws = new WebSocket(wsUrl);

    ws.onopen = () => {
        console.log('WebSocket connected');
        setConnectionStatus(true);
    };

    ws.onmessage = (event) => {
        try {
            const state = JSON.parse(event.data);
            applyState(state);
        } catch (e) {
            console.warn('Failed to parse state:', e);
        }
    };

    ws.onclose = () => {
        console.log('WebSocket disconnected');
        setConnectionStatus(false);
        scheduleReconnect();
    };

    ws.onerror = (err) => {
        console.error('WebSocket error:', err);
        setConnectionStatus(false);
    };
}

function scheduleReconnect() {
    if (reconnectTimer) return;
    reconnectTimer = setTimeout(() => {
        reconnectTimer = null;
        connect();
    }, RECONNECT_DELAY);
}

function setConnectionStatus(connected) {
    const dot = document.getElementById('connection-dot');
    const label = document.getElementById('connection-label');
    if (dot) {
        dot.className = `status-dot ${connected ? 'connected' : ''}`;
    }
    if (label) {
        label.textContent = connected ? '已连接' : '连接中...';
    }
}

// Initialize the kiosk panel on first state received
let panel = null;

function applyState(displayState) {
    // Update eye emotion
    const emotion = deriveEyeEmotion(displayState);
    eyeScreen.actor._emotionSource = 'ws';
    eyeScreen.actor.setEmotion(emotion);

    // If emotion is neutral, let idle wander take over again
    if (emotion === 'neutral') {
        setTimeout(() => { eyeScreen.actor._emotionSource = 'idle'; }, 3000);
    }

    // Notify orchestrator for auto-switch
    orchestrator.onStateUpdate(emotion, displayState);

    // Update status panel
    const body = document.getElementById('kiosk-body');
    if (!body) return;

    if (!panel) {
        panel = createKioskPanel();
        body.innerHTML = '';
        body.appendChild(panel);
    }

    const homepageState = deriveHomepageState(displayState);
    updateStatusPanel(panel, homepageState);
}

function deriveHomepageState(displayState) {
    const workerStatus = displayState?.worker_status ?? null;
    const modelStatus = displayState?.model_status ?? null;
    const currentInference = displayState?.current_inference ?? null;
    const lastInference = displayState?.last_inference ?? null;
    const connected = displayState?.connected === true;
    const heartbeatAgeSeconds = heartbeatAgeFrom(displayState?.last_heartbeat_ts ?? null);
    const workerOnline = workerStatus?.status === 'online';
    const workerError = workerStatus?.status === 'error';
    const runtimeStatus = modelStatus?.runtime_status ?? 'unknown';
    const runtimeError = runtimeStatus === 'error';
    const hasCurrentInference = currentInference !== null;
    const lastInferenceFailed = lastInference?.success === false;
    const heartbeatDegraded = heartbeatAgeSeconds !== null && heartbeatAgeSeconds > HEARTBEAT_DEGRADED_SECONDS;

    const uiState = deriveUiState({
        connected,
        workerStatus,
        workerOnline,
        workerError,
        runtimeError,
        hasCurrentInference,
        lastInferenceFailed
    });

    const legacyRelayExecution = buildLegacyRelayExecution(lastInference);
    const legacyCurrentTask = buildLegacyCurrentTask(currentInference);
    const legacyAgentState = connected && workerOnline ? 'Running' : 'Stopped';
    const legacyTrayState = hasCurrentInference ? 'processing' : '';
    const connectionLabel = buildConnectionLabel(uiState, connected, workerOnline, heartbeatDegraded);

    const presence = buildExecutionPresence({
        agentState: legacyAgentState,
        tray_state: legacyTrayState,
        currentTask: legacyCurrentTask,
        relayExecution: legacyRelayExecution,
        pendingConfirmation: null,
        interval: 30
    });

    const visualState = deriveVisualState(uiState, presence, {
        agentState: legacyAgentState,
        tray_state: legacyTrayState,
        currentTask: legacyCurrentTask,
        relayExecution: legacyRelayExecution,
        pendingConfirmation: null
    });

    const hero = buildHero({
        uiState,
        workerOnline,
        heartbeatDegraded,
        currentInference,
        lastInference,
        modelStatus,
        connectionLabel,
        visualState
    });

    const primaryCard = buildPrimaryCard({
        uiState,
        currentInference,
        lastInference,
        heartbeatDegraded,
        workerOnline,
        runtimeStatus
    });

    const secondaryCards = buildSecondaryCards({
        uiState,
        currentInference,
        lastInference,
        heartbeatDegraded,
        heartbeatAgeSeconds,
        modelStatus,
        connectionLabel
    });

    const statusCards = buildStatusCards({
        uiState,
        workerStatus,
        modelStatus,
        lastInference,
        heartbeatDegraded,
        heartbeatAgeSeconds,
        connectionLabel
    });

    const footerItems = buildFooterItems({
        uiState,
        connected,
        runtimeStatus,
        modelStatus,
        currentInference,
        lastInference,
        heartbeatAgeSeconds
    });

    const rawFacts = {
        workerStatus,
        modelStatus,
        currentInference,
        lastInference,
        lastHeartbeatTs: displayState?.last_heartbeat_ts ?? null,
        heartbeatAgeSeconds,
        connected
    };

    return {
        uiState,
        visualState,
        connectionLabel,
        hero,
        primaryCard,
        secondaryCards,
        statusCards,
        footerItems,
        presence: {
            ...presence,
            imageSrc: agentImageForVisualState(visualState)
        },
        rawFacts,

        // Legacy compatibility for the current StatusPanel renderer.
        agentState: legacyAgentState,
        tray_state: legacyTrayState,
        interval: 30,
        ollamaUrl: 'box-worker',
        modelName: modelStatus?.model_name || '未加载',
        windowInfo: currentInference ? {
            title: currentInference.context_preview || '-',
            processName: 'Box Worker'
        } : null,
        lastJudgment: buildLegacyLastJudgment(lastInference),
        pendingConfirmation: null,
        currentTask: legacyCurrentTask,
        relayExecution: legacyRelayExecution,
        inferenceSource: `Box Worker · ${runtimeStatus}`,
        runGuide: null,
        memoryDebug: null
    };
}

function deriveUiState({
    connected,
    workerStatus,
    workerOnline,
    workerError,
    runtimeError,
    hasCurrentInference,
    lastInferenceFailed
}) {
    const missingWorkerStatus = workerStatus === null;

    if (!connected || missingWorkerStatus || !workerOnline) {
        return 'offline';
    }

    if (lastInferenceFailed || workerError || runtimeError) {
        return 'alert';
    }

    if (hasCurrentInference) {
        return 'active';
    }

    return 'idle';
}

function deriveVisualState(uiState, presence, state) {
    if (uiState === 'offline') {
        return 'offline';
    }

    if (uiState === 'alert') {
        return 'error';
    }

    if (uiState === 'idle') {
        return state.agentState === 'Running' ? 'monitoring' : 'idle';
    }

    return agentVisualState(state, presence);
}

function buildHero({
    uiState,
    workerOnline,
    heartbeatDegraded,
    currentInference,
    lastInference,
    modelStatus,
    connectionLabel,
    visualState
}) {
    const modelName = modelStatus?.model_name || '未加载模型';
    const contextPreview = trimText(currentInference?.context_preview || lastInference?.output_preview || '');

    if (uiState === 'offline') {
        return {
            kicker: 'Cozmio Box',
            title: '首页暂时离线',
            summary: '设备正在等待 Box Worker 连接，首页内容会在服务恢复后继续更新。',
            meta: [connectionLabel, modelName, '保留已知状态']
        };
    }

    if (uiState === 'alert') {
        return {
            kicker: 'Cozmio Box',
            title: '需要处理的提醒',
            summary: contextPreview || '最近一次推理或运行时状态出现异常，首页已切换到提醒视图。',
            meta: [connectionLabel, modelName, heartbeatDegraded ? '心跳偏旧' : '等待恢复']
        };
    }

    if (uiState === 'active') {
        return {
            kicker: 'Cozmio Box',
            title: '正在处理当前内容',
            summary: contextPreview || '设备正在分析当前输入。',
            meta: [connectionLabel, modelName, visualState]
        };
    }

    return {
        kicker: 'Cozmio Box',
        title: workerOnline ? '随时准备开始' : '等待服务就绪',
        summary: heartbeatDegraded
            ? '设备在线，但最近一次心跳较早；首页保留待机内容。'
            : '设备在线，当前没有活跃推理，首页保持待机内容。',
        meta: [connectionLabel, modelName, workerOnline ? '待机中' : '初始化中']
    };
}

function buildPrimaryCard({
    uiState,
    currentInference,
    lastInference,
    heartbeatDegraded,
    workerOnline,
    runtimeStatus
}) {
    if (uiState === 'offline') {
        return {
            title: '正在等待设备返回',
            body: '首页暂时没有新的推理内容。连接恢复后，这里会重新显示当前内容与摘要。',
            tone: 'offline',
            facts: [
                `运行时: ${runtimeStatus || 'unknown'}`,
                workerOnline ? 'Worker 已上次在线' : 'Worker 尚未上线'
            ]
        };
    }

    if (uiState === 'alert') {
        return {
            title: '最近结果需要注意',
            body: trimText(lastInference?.output_preview) || '最近一次推理失败或组件状态异常，需要先恢复服务。',
            tone: 'alert',
            facts: [
                `请求: ${lastInference?.request_id || '无'}`,
                `时间: ${formatTimestamp(lastInference?.ts)}`
            ]
        };
    }

    if (uiState === 'active') {
        return {
            title: '当前正在处理',
            body: trimText(currentInference?.context_preview) || '设备正在执行当前推理。',
            tone: 'active',
            facts: [
                `请求: ${currentInference?.request_id || '无'}`,
                `开始: ${formatTimestamp(currentInference?.ts)}`
            ]
        };
    }

    return {
        title: '今天的首页内容',
        body: heartbeatDegraded
            ? '当前没有新的推理结果，且最近心跳较早；可以稍后再查看新的内容。'
            : '当前没有活跃推理。设备会在收到新内容后自动切换到处理视图。',
        tone: 'idle',
        facts: [
            `运行时: ${runtimeStatus || 'unknown'}`,
            lastInference?.request_id ? `最近请求: ${lastInference.request_id}` : '最近请求: 无'
        ]
    };
}

function buildSecondaryCards({
    uiState,
    currentInference,
    lastInference,
    heartbeatDegraded,
    heartbeatAgeSeconds,
    modelStatus,
    connectionLabel
}) {
    const cards = [];

    if (uiState === 'active') {
        cards.push({
            title: '当前活动',
            body: trimText(currentInference?.context_preview) || '正在执行推理。',
            meta: `开始于 ${formatTimestamp(currentInference?.ts)}`
        });
        cards.push({
            title: '最近摘要',
            body: trimText(lastInference?.output_preview) || '暂无最近结果。',
            meta: lastInference?.ts ? `更新于 ${formatTimestamp(lastInference.ts)}` : '暂无历史结果'
        });
        return cards;
    }

    if (uiState === 'alert') {
        cards.push({
            title: '异常来源',
            body: trimText(lastInference?.output_preview) || '推理结果或模型运行时报告了异常。',
            meta: lastInference?.request_id ? `请求 ${lastInference.request_id}` : connectionLabel
        });
        cards.push({
            title: '恢复建议',
            body: '先确认 Box Worker 与模型运行时是否恢复在线，再等待新的推理结果覆盖当前提醒。',
            meta: heartbeatDegraded ? `心跳 ${formatHeartbeatAge(heartbeatAgeSeconds)}` : '等待下一次状态更新'
        });
        return cards;
    }

    if (uiState === 'offline') {
        cards.push({
            title: '连接状态',
            body: connectionLabel,
            meta: '首页保留离线占位内容'
        });
        cards.push({
            title: '模型状态',
            body: modelStatus?.model_name || '尚未检测到模型',
            meta: `运行时 ${modelStatus?.runtime_status || 'unknown'}`
        });
        return cards;
    }

    cards.push({
        title: '最近推理',
        body: trimText(lastInference?.output_preview) || '暂无推理记录。',
        meta: lastInference?.ts ? `更新于 ${formatTimestamp(lastInference.ts)}` : '等待第一条结果'
    });
    cards.push({
        title: '设备节奏',
        body: heartbeatDegraded ? '设备在线，但最近心跳较早。' : '设备在线，等待新的推理内容。',
        meta: heartbeatDegraded ? `心跳 ${formatHeartbeatAge(heartbeatAgeSeconds)}` : connectionLabel
    });
    return cards;
}

function buildStatusCards({
    uiState,
    workerStatus,
    modelStatus,
    lastInference,
    heartbeatDegraded,
    heartbeatAgeSeconds,
    connectionLabel
}) {
    const cards = [
        {
            label: '设备',
            value: connectionLabel,
            tone: uiState === 'offline' ? 'offline' : 'normal'
        },
        {
            label: '模型',
            value: modelStatus?.model_name || '未加载',
            tone: modelStatus?.runtime_status === 'error' ? 'alert' : 'normal'
        },
        {
            label: '状态',
            value: lastInference?.success === false ? '最近推理失败' : heartbeatDegraded ? `心跳 ${formatHeartbeatAge(heartbeatAgeSeconds)}` : '暂无异常',
            tone: lastInference?.success === false ? 'alert' : heartbeatDegraded ? 'muted' : 'normal'
        }
    ];

    if (uiState === 'alert') {
        cards.unshift({
            label: '提醒',
            value: workerStatus?.status === 'error' ? 'Worker 异常' : modelStatus?.runtime_status === 'error' ? '运行时异常' : '最近推理失败',
            tone: 'alert'
        });
    }

    return cards;
}

function buildFooterItems({
    uiState,
    connected,
    runtimeStatus,
    modelStatus,
    currentInference,
    lastInference,
    heartbeatAgeSeconds
}) {
    return [
        `首页状态: ${uiState}`,
        `连接: ${connected ? 'online' : 'offline'}`,
        `运行时: ${runtimeStatus}`,
        `模型: ${modelStatus?.model_name || '未加载'}`,
        `当前请求: ${currentInference?.request_id || '无'}`,
        `最近请求: ${lastInference?.request_id || '无'}`,
        `心跳: ${formatHeartbeatAge(heartbeatAgeSeconds)}`
    ];
}

function buildConnectionLabel(uiState, connected, workerOnline, heartbeatDegraded) {
    if (uiState === 'offline' || !connected || !workerOnline) {
        return '设备离线';
    }

    if (heartbeatDegraded) {
        return '设备在线，心跳较早';
    }

    return '设备在线';
}

function buildLegacyCurrentTask(currentInference) {
    if (!currentInference) {
        return null;
    }

    return {
        task_text: currentInference.context_preview || '正在推理...',
        source_window: 'Box Worker',
        source_process: 'cozmio-box-worker',
        created_at: currentInference.ts,
        task_state: 'running'
    };
}

function buildLegacyRelayExecution(lastInference) {
    if (!lastInference) {
        return null;
    }

    return {
        relay_status: lastInference.success ? 'completed' : 'failed',
        session_id: lastInference.request_id,
        transport: 'box-worker',
        updated_at: lastInference.ts,
        progress: [],
        result_summary: lastInference.success ? '推理完成' : '推理失败',
        result_output: lastInference.output_preview || '',
        error_message: lastInference.success ? '' : (lastInference.output_preview || '推理失败')
    };
}

function buildLegacyLastJudgment(lastInference) {
    if (!lastInference) {
        return null;
    }

    return {
        judgment: lastInference.success ? 'CONTINUE' : 'ERROR',
        status_label: lastInference.success ? '已完成推理' : '推理失败',
        model_text: lastInference.output_preview || '-',
        system_action: lastInference.success ? '继续' : '重试'
    };
}

function heartbeatAgeFrom(lastHeartbeatTs) {
    if (typeof lastHeartbeatTs !== 'number' || !Number.isFinite(lastHeartbeatTs)) {
        return null;
    }

    const now = Math.floor(Date.now() / 1000);
    return Math.max(0, now - lastHeartbeatTs);
}

function formatHeartbeatAge(ageSeconds) {
    if (ageSeconds === null) {
        return '未知';
    }

    if (ageSeconds < 60) {
        return `${ageSeconds}s 前`;
    }

    return `${Math.floor(ageSeconds / 60)}m 前`;
}

function formatTimestamp(timestamp) {
    if (typeof timestamp !== 'number' || !Number.isFinite(timestamp)) {
        return '未知时间';
    }

    return new Date(timestamp * 1000).toLocaleTimeString('zh-CN', {
        hour: '2-digit',
        minute: '2-digit'
    });
}

function trimText(value) {
    if (typeof value !== 'string') {
        return '';
    }

    const normalized = value.trim();
    if (normalized.length <= 160) {
        return normalized;
    }

    return `${normalized.slice(0, 157)}...`;
}

// Start connection
connect();
