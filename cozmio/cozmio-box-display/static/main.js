import { buildExecutionPresence, agentVisualState, agentImageForVisualState } from './components/PresenceModel.js';
import { updateStatusPanel, createKioskPanel } from './components/StatusPanel.js';

let ws = null;
let reconnectTimer = null;
const RECONNECT_DELAY = 2000;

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
    const body = document.getElementById('kiosk-body');
    if (!body) return;

    // Create panel on first use
    if (!panel) {
        panel = createKioskPanel();
        body.innerHTML = '';
        body.appendChild(panel);
    }

    // Transform display state into the format StatusPanel expects
    const workerStatus = displayState.worker_status;
    const modelStatus = displayState.model_status;
    const currentInference = displayState.current_inference;
    const lastInference = displayState.last_inference;
    const connected = displayState.connected;

    // Build the state object matching desktop's format
    const state = {
        agentState: connected ? (workerStatus?.status === 'online' ? 'Running' : 'Stopped') : 'Stopped',
        tray_state: currentInference ? 'processing' : '',
        interval: 30,
        ollamaUrl: 'box-worker',
        modelName: modelStatus?.model_name || '未加载',
        windowInfo: currentInference ? {
            title: currentInference.context_preview || '-',
            processName: 'Box Worker',
        } : null,
        lastJudgment: lastInference ? {
            judgment: lastInference.success ? 'CONTINUE' : 'ERROR',
            status_label: lastInference.success ? '已完成推理' : '推理失败',
            model_text: lastInference.output_preview || '-',
            system_action: lastInference.success ? '继续' : '重试',
        } : null,
        pendingConfirmation: null,
        currentTask: currentInference ? {
            task_text: currentInference.context_preview || '正在推理...',
            source_window: 'Box Worker',
            source_process: 'cozmio-box-worker',
            created_at: currentInference.ts,
            task_state: 'running',
        } : null,
        relayExecution: lastInference ? {
            relay_status: lastInference.success ? 'completed' : 'failed',
            session_id: lastInference.request_id,
            transport: 'box-worker',
            updated_at: lastInference.ts,
            progress: [],
            result_summary: lastInference.success ? '推理完成' : '推理失败',
            result_output: lastInference.output_preview || '',
            error_message: lastInference.success ? '' : lastInference.output_preview,
        } : null,
        inferenceSource: `Box Worker · ${modelStatus?.runtime_status || 'unknown'}`,
        runGuide: null,
        memoryDebug: null,
    };

    updateStatusPanel(panel, state);
}

// Start connection
connect();
