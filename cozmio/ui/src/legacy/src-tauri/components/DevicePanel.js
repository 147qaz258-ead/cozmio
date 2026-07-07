const tauriCore = window.__TAURI__ && window.__TAURI__.core;
const tauriEvent = window.__TAURI__ && window.__TAURI__.event;
const invoke = tauriCore && tauriCore.invoke ? tauriCore.invoke : async () => null;
const listen = tauriEvent && tauriEvent.listen ? tauriEvent.listen : async () => () => {};

const MAX_EVENTS = 120;
const FILTERS = [['all', '全部'], ['mark', '标记'], ['audio', '音频'], ['status', '状态'], ['hid', 'HID']];

export function createDevicePanel() {
    const panel = document.createElement('div');
    panel.id = 'panel-device';
    panel.className = 'content-panel device-panel';
    Object.assign(panel, {
        __deviceEvents: [], __deviceEventKeys: new Set(), __deviceStatus: offlineStatus('未连接'),
        __deviceState: { state: 'disconnected' }, __deviceSessions: [], __deviceAudio: [],
        __eventFilter: 'all', __streamPaused: false, __pausedEventCount: 0,
        __syncState: { state: 'no_device', message: '待连接' }, __deviceMessage: '',
        __selectedSessionId: ''
    });
    panel.innerHTML = renderPanel(panel);
    panel.addEventListener('click', (event) => {
        const actionEl = event.target.closest('[data-action]');
        if (!actionEl) return;
        handleAction(panel, actionEl).catch((err) => {
            panel.__deviceMessage = `操作失败：${errorMessage(err)}`;
            renderDevicePanel(panel);
        });
    });
    return panel;
}

export async function loadDevicePanel(panel) {
    await ensureDeviceListeners(panel);
    const [stateResult, sessionsResult] = await Promise.allSettled([invoke('get_device_connection_state'), invoke('list_pebble_sessions')]);
    if (stateResult.status === 'fulfilled' && stateResult.value) panel.__deviceState = stateResult.value;
    if (sessionsResult.status === 'fulfilled' && Array.isArray(sessionsResult.value)) panel.__deviceSessions = sessionsResult.value;
    try {
        panel.__deviceStatus = await invoke('get_device_status') || offlineStatus('未连接');
        panel.__deviceMessage = '';
    } catch (err) {
        panel.__deviceStatus = offlineStatus(errorMessage(err));
    }
    selectCurrentSession(panel);
    await loadCurrentAudio(panel);
    panel.__syncState = deriveSyncState(panel);
    renderDevicePanel(panel);
}

function renderDevicePanel(panel) {
    panel.innerHTML = renderPanel(panel);
}

function renderPanel(panel) {
    const status = panel.__deviceStatus || offlineStatus('未连接');
    const state = panel.__deviceState || { state: 'disconnected' };
    const session = currentSession(panel);
    return `<div class="device-console">
        ${renderHeader(panel, status, state)}
        ${panel.__deviceMessage ? `<div class="device-message">${escapeHtml(panel.__deviceMessage)}</div>` : ''}
        <section class="device-presence">${renderDeviceVisual(status, state)}${renderStatusMatrix(status, state)}</section>
        <div class="device-workgrid"><main class="device-mainstack">
            ${renderEventStream(panel)}${renderSyncPanel(panel, status)}${renderAudioMarks(panel, session)}
        </main><aside class="device-side">${renderCurrentSession(session, panel.__deviceAudio)}${renderChecklist(panel, status, session)}</aside></div>
    </div>`;
}

function renderHeader(panel, status, state) {
    const sync = panel.__syncState || {};
    return `<div class="device-topbar"><div><div class="device-kicker">设备控制台</div>
        <div class="device-title-row"><h2>Pebble D1</h2><span class="device-pill state-${status.online ? 'normal' : 'pending'}">${status.online ? '在线' : '离线'}</span><span class="device-muted">${escapeHtml(connectionStateLabel(state))}</span></div></div>
        <div class="device-actions"><button class="btn btn-primary" data-action="sync-device">同步新数据</button><button class="btn btn-small" data-action="refresh-device">刷新</button><button class="btn btn-small" data-action="connect-device">连接</button><button class="btn btn-small" data-action="disconnect-device">断开</button></div></div>
        <div class="device-sync-strip state-${escapeAttr(sync.state || 'pending')}"><span>${escapeHtml(syncLabel(sync.state))}</span><span>${escapeHtml(sync.message || syncEvidence(sync.state))}</span></div>`;
}

function renderDeviceVisual(status, state) {
    const battery = clamp(Number(status?.battery?.percent || 0), 0, 100);
    return `<div class="pebble-visual"><div class="pebble-render"><div class="pebble-screen"><span>${status.online ? 'D1' : '--'}</span><small>${escapeHtml(status.session_id || 'no session')}</small></div><div class="pebble-button top"></div><div class="pebble-button bottom"></div></div>
        <div class="pebble-visual-meta"><div class="device-status-line"><span class="device-dot ${status.online ? 'online' : 'offline'}"></span><strong>${status.online ? 'Connected' : 'Pending'}</strong></div><div class="device-muted">${escapeHtml(status.device_id || 'device id not available')}</div><div class="device-mini-meter"><span style="width:${battery}%"></span></div><div class="device-muted">${escapeHtml(endpointLabel(state, status) || 'endpoint not available')}</div></div></div>`;
}

function renderStatusMatrix(status, state) {
    const battery = hasNumber(status?.battery?.percent) ? `${clamp(Number(status.battery.percent), 0, 100)}%` : 'not available';
    const storage = status?.storage?.status || 'not available';
    const storageState = ['ready', 'ok', 'mounted'].includes(storage.toLowerCase()) ? 'normal' : (storage === 'not available' ? 'not_available' : 'pending');
    const wifi = endpointLabel(state, status) || 'not available';
    const rows = [
        ['音频隐私', privacyLabel(status?.privacy_audio), knownState(status?.privacy_audio)],
        ['电池', `${battery} · ${status?.battery?.charging == null ? 'charging not available' : (status.battery.charging ? 'charging' : 'not charging')}`, hasNumber(status?.battery?.percent) ? 'normal' : 'not_available'],
        ['存储', `${storage} · ${bytesLabel(status?.storage)}`, storageState],
        ['Wi-Fi', wifi, wifi === 'not available' ? 'not_available' : 'normal'],
        ['BLE Demo', bleLabel(status), status?.ble ? 'pending' : 'not_available'],
        ['固件', status?.firmware?.version || 'not available', status?.firmware?.version ? 'normal' : 'not_available']
    ];
    return `<div class="device-status-matrix">${rows.map(([label, value, stateName]) => `<div class="device-metric state-${stateName}"><span>${escapeHtml(label)}</span><strong>${escapeHtml(value)}</strong></div>`).join('')}</div>`;
}

function renderEventStream(panel) {
    const rows = visibleEvents(panel).map(renderEventRow).join('');
    const empty = unavailableBlock(panel.__deviceStatus?.online ? '事件端点 not available' : '等待设备连接', panel.__deviceStatus?.online ? 'firmware events route pending' : 'device offline');
    return panelBlock('实时设备流', `<div class="device-toolbar"><div class="device-segmented">${FILTERS.map(([key, label]) => `<button class="${panel.__eventFilter === key ? 'active' : ''}" data-action="set-event-filter" data-filter="${key}">${label}</button>`).join('')}</div><div class="device-actions"><button class="btn btn-small" data-action="toggle-stream">${panel.__streamPaused ? '继续' : '暂停'}</button><button class="btn btn-small" data-action="clear-stream">清空</button></div></div>${panel.__streamPaused ? `<div class="device-note">已暂停可见流，后台状态仍刷新 · ${panel.__pausedEventCount} new</div>` : ''}<div class="device-event-stream" data-device-event-stream>${rows || empty}</div>`, 'device-stream-card');
}

function renderEventRow(event) {
    return `<div class="device-event-row"><span class="device-event-time">${escapeHtml(event?.ts_ms == null ? '-' : `${event.ts_ms}ms`)}</span><span class="device-event-type">${escapeHtml(eventLabel(event?.event_type))}</span><span class="device-event-details">${escapeHtml(eventDetails(event))}</span><span class="device-source">${escapeHtml(sourceLabel(event))}</span></div>`;
}

function renderSyncPanel(panel, status) {
    const sessions = Array.isArray(panel.__deviceSessions) ? panel.__deviceSessions : [];
    const rows = sessions.map((session) => renderSessionRow(session, panel.__selectedSessionId)).join('');
    const empty = unavailableBlock(status.online ? '本地暂无 session' : '无设备连接', status.online ? 'device /sessions sync pending' : 'connect first');
    return panelBlock('Session 同步', `<div class="device-sync-summary"><span class="device-pill state-${escapeAttr(panel.__syncState?.state || 'pending')}">${escapeHtml(syncLabel(panel.__syncState?.state))}</span><span class="device-muted">${escapeHtml(panel.__syncState?.message || 'pending')}</span></div><div class="device-actions device-inline-actions"><button class="btn btn-primary" data-action="sync-device">同步新数据</button><button class="btn btn-small" data-action="import-session-file">文件导入</button></div><div class="device-session-list">${rows || empty}</div>`);
}

function renderSessionRow(session, selectedId) {
    const selected = session.session_id === selectedId ? ' selected' : '';
    return `<div class="device-session-row${selected}"><div><div class="device-session-id">${escapeHtml(session.session_id || 'unknown-session')}</div><div class="device-muted">${escapeHtml(session.device_id || 'unknown-device')} · events:${eventCount(session)} · ${escapeHtml(durationLabel(session))}</div></div><div class="device-session-state">${escapeHtml(session.sync_state || 'synced/local')}</div><button class="btn btn-small" data-action="select-session" data-session-id="${escapeAttr(session.session_id || '')}">查看</button></div>`;
}

function renderAudioMarks(panel, session) {
    const chunks = Array.isArray(panel.__deviceAudio) ? panel.__deviceAudio : [];
    const marks = panel.__deviceEvents.filter((event) => event?.event_type === 'mark_pressed');
    const range = audioRange(chunks, marks, session);
    const pins = range ? marks.map((event) => `<span class="device-mark-pin" style="left:${clamp(((Number(event.ts_ms || 0) - range.start) / Math.max(1, range.end - range.start)) * 100, 0, 100)}%"></span>`).join('') : '';
    const segments = chunks.map((chunk) => `<div class="device-segment-row"><span>${escapeHtml(msRange(chunk.start_ts_ms, chunk.end_ts_ms))}</span><strong>${escapeHtml(durationMs(Number(chunk.end_ts_ms || 0) - Number(chunk.start_ts_ms || 0)))}</strong><span>${escapeHtml(chunk.file || `chunk_${chunk.chunk_id}`)}</span><span class="device-pill state-normal">synced</span></div>`).join('');
    return panelBlock('音频与标记', `<div class="device-waveform">${renderAudioBars(chunks, panel.__deviceEvents)}${pins}</div><div class="device-muted">marks:${marks.length} · chunks:${chunks.length}</div><div class="device-segment-list">${segments || unavailableBlock('音频 not available', session ? 'audio manifest/chunks pending' : 'no session')}</div><div class="device-actions device-inline-actions"><button class="btn btn-small" data-action="import-audio" data-device-id="${escapeAttr(session?.device_id || '')}" data-session-id="${escapeAttr(session?.session_id || '')}">导入音频目录</button><button class="btn btn-small" disabled>播放 not available</button></div>`);
}

function renderAudioBars(chunks, events) {
    const levels = events.filter((event) => event?.event_type === 'audio_level').slice(-32);
    if (levels.length) return levels.map((event) => `<span style="height:${clamp(Number(event.rms || event.peak || 1), 6, 38)}px"></span>`).join('');
    if (chunks.length) return chunks.slice(0, 32).map((chunk) => `<span style="height:${clamp(10 + (Number(chunk.end_ts_ms || 0) - Number(chunk.start_ts_ms || 0)) / 600, 10, 38)}px"></span>`).join('');
    return '<span class="muted"></span><span class="muted"></span><span class="muted"></span>';
}

function renderCurrentSession(session, chunks) {
    const fields = session ? [['Session ID', session.session_id], ['开始', startLabel(session)], ['时长', durationLabel(session)], ['大小', bytesLabel(session)], ['时间偏移', valueOr(session.device_time_offset_ms, 'pending')], ['存储', session.storage_path || session.timeline_path || 'not available'], ['格式', chunks.length ? audioFormat(chunks[0]) : 'not available']] : [['Session', 'not available']];
    return panelBlock('当前 Session', `<div class="device-inspector">${fields.map(([label, value]) => `<div><span>${escapeHtml(label)}</span><strong>${escapeHtml(value == null || value === '' ? 'pending' : value)}</strong></div>`).join('')}</div>`);
}

function renderChecklist(panel, status, session) {
    const chunks = panel.__deviceAudio || [];
    const failedStatus = !status.online && status.storage?.status && !['未连接', '已断开'].includes(status.storage.status);
    const items = [['设备状态', status.online ? 'normal' : (failedStatus ? 'failed' : 'pending'), status.online ? status.device_id : status.storage?.status], ['/status endpoint', status.online ? 'normal' : (failedStatus ? 'failed' : 'pending'), status.online ? formatTimeMs(status.last_seen_ms) : 'pending'], ['SD audio files', chunks.length ? 'normal' : (session ? 'pending' : 'not_available'), chunks.length ? `${chunks.length} chunks` : 'audio manifest pending'], ['UI click-through', 'pending', 'screenshot artifact pending'], ['BLE page control', status?.ble ? 'pending' : 'not_available', status?.ble ? bleLabel(status) : 'firmware field not available'], ['Runtime self-check', 'pending', 'live M3 pending']];
    return panelBlock('验证清单', `<div class="device-checklist">${items.map(([label, state, evidence]) => `<div class="device-check-row state-${state}"><span>${escapeHtml(label)}</span><strong>${escapeHtml(stateLabel(state))}</strong><small>${escapeHtml(evidence || 'pending')}</small></div>`).join('')}</div>`);
}

async function handleAction(panel, actionEl) {
    const action = actionEl.dataset.action;
    if (action === 'connect-device') return connectDevice(panel);
    if (action === 'refresh-device') return loadDevicePanel(panel);
    if (action === 'sync-device') return syncFromDevice(panel);
    if (action === 'import-session-file') return importSessionFile(panel);
    if (action === 'import-audio') return importAudio(panel, actionEl);
    if (action === 'disconnect-device') {
        panel.__deviceState = await invoke('disconnect_device');
        panel.__deviceStatus = offlineStatus('已断开');
        panel.__syncState = { state: 'no_device', message: '已断开' };
    } else if (action === 'select-session') {
        panel.__selectedSessionId = actionEl.dataset.sessionId || '';
        await loadCurrentAudio(panel);
    } else if (action === 'set-event-filter') {
        panel.__eventFilter = actionEl.dataset.filter || 'all';
    } else if (action === 'toggle-stream') {
        panel.__streamPaused = !panel.__streamPaused;
        if (!panel.__streamPaused) panel.__pausedEventCount = 0;
    } else if (action === 'clear-stream') {
        panel.__deviceEvents = [];
        panel.__deviceEventKeys = new Set();
        panel.__pausedEventCount = 0;
    }
    renderDevicePanel(panel);
}

async function connectDevice(panel) {
    panel.__deviceMessage = '连接中';
    renderDevicePanel(panel);
    panel.__deviceStatus = await invoke('connect_device', { ip: null }) || offlineStatus('未连接');
    panel.__deviceState = await invoke('get_device_connection_state');
    panel.__syncState = deriveSyncState(panel);
    panel.__deviceMessage = '';
    renderDevicePanel(panel);
}

async function syncFromDevice(panel) {
    panel.__syncState = { state: 'syncing', message: '正在调用 sync_pebble_session_from_device' };
    panel.__deviceMessage = '';
    renderDevicePanel(panel);
    try {
        const result = await invoke('sync_pebble_session_from_device');
        const results = Array.isArray(result) ? result : (result ? [result] : []);
        if (!results.length) throw new Error('sync_pebble_session_from_device 未返回结果');
        const selected = results.find((item) => item?.session_id) || results[0];
        panel.__syncState = { state: 'synced', message: syncResultText(results) };
        panel.__deviceSessions = await invoke('list_pebble_sessions') || panel.__deviceSessions;
        panel.__selectedSessionId = selected?.session_id || panel.__selectedSessionId;
        await loadCurrentAudio(panel);
    } catch (err) {
        panel.__syncState = { state: 'failed', message: errorMessage(err) };
        panel.__deviceMessage = `同步失败：${errorMessage(err)}`;
    }
    renderDevicePanel(panel);
}

async function importSessionFile(panel) {
    const path = window.prompt('events.jsonl 路径');
    if (!path) return;
    const result = await invoke('sync_pebble_session_from_file', { path });
    panel.__deviceSessions = await invoke('list_pebble_sessions') || [];
    panel.__selectedSessionId = result?.session_id || panel.__selectedSessionId;
    panel.__syncState = { state: 'synced', message: `文件导入 ${result?.events_count || 0} events` };
    await loadCurrentAudio(panel);
    renderDevicePanel(panel);
}

async function importAudio(panel, actionEl) {
    const session = currentSession(panel);
    const audioSourceDir = window.prompt('audio 目录路径');
    const deviceId = actionEl.dataset.deviceId || session?.device_id;
    const sessionId = actionEl.dataset.sessionId || session?.session_id;
    if (!deviceId || !sessionId || !audioSourceDir) return;
    const count = await invoke('import_pebble_audio', { deviceId, sessionId, audioSourceDir });
    panel.__deviceMessage = `已导入 ${count || 0} 个音频 chunk`;
    await loadCurrentAudio(panel);
    renderDevicePanel(panel);
}

async function ensureDeviceListeners(panel) {
    if (panel.__deviceListenersReady) return;
    panel.__deviceListenersReady = true;
    panel.__unlistenDeviceStatus = await listen('device-status', (event) => {
        panel.__deviceStatus = event.payload || offlineStatus('未连接');
        panel.__syncState = deriveSyncState(panel);
        renderDevicePanel(panel);
    });
    panel.__unlistenDeviceEvents = await listen('device-events', (event) => appendEvent(panel, event.payload));
    panel.__unlistenDeviceSync = await listen('device-sync-progress', (event) => {
        panel.__syncState = { state: event.payload?.status || event.payload?.state || 'syncing', message: syncResultText(event.payload || {}) };
        renderDevicePanel(panel);
    });
}

function appendEvent(panel, payload) {
    let added = 0;
    (Array.isArray(payload) ? payload : [payload]).forEach((event) => {
        if (!event) return;
        const key = [event.session_id || 'session', event.seq ?? event.ts_ms ?? Date.now(), event.event_type || 'event'].join(':');
        if (panel.__deviceEventKeys.has(key)) return;
        panel.__deviceEventKeys.add(key);
        panel.__deviceEvents.push(event);
        added += 1;
    });
    if (!added) return;
    panel.__deviceEvents = panel.__deviceEvents.slice(-MAX_EVENTS);
    if (panel.__streamPaused) {
        panel.__pausedEventCount += added;
        return;
    }
    renderDevicePanel(panel);
    const stream = panel.querySelector('[data-device-event-stream]');
    if (stream) stream.scrollTop = stream.scrollHeight;
}

async function loadCurrentAudio(panel) {
    const session = currentSession(panel);
    if (!session?.session_id) {
        panel.__deviceAudio = [];
        return;
    }
    try {
        panel.__deviceAudio = await invoke('list_pebble_audio', { sessionId: session.session_id }) || [];
    } catch (_) {
        panel.__deviceAudio = [];
    }
}

function selectCurrentSession(panel) {
    if (panel.__deviceStatus?.session_id) panel.__selectedSessionId = panel.__deviceStatus.session_id;
    if (!panel.__selectedSessionId && panel.__deviceSessions.length) panel.__selectedSessionId = panel.__deviceSessions[0].session_id || '';
}

function currentSession(panel) {
    const sessions = Array.isArray(panel.__deviceSessions) ? panel.__deviceSessions : [];
    const selected = panel.__selectedSessionId || panel.__deviceStatus?.session_id;
    return sessions.find((session) => session.session_id === selected)
        || (panel.__deviceStatus?.session_id ? { device_id: panel.__deviceStatus.device_id, session_id: panel.__deviceStatus.session_id } : null)
        || sessions[0] || null;
}

function deriveSyncState(panel) {
    const current = panel.__syncState || {};
    if (['syncing', 'failed', 'partial', 'synced'].includes(current.state)) return current;
    if (!panel.__deviceStatus?.online) return { state: 'no_device', message: 'no device connected' };
    if (!panel.__deviceSessions?.length) return { state: 'no_sessions', message: 'device sessions not pulled yet' };
    return { state: 'new_data', message: '可检查新数据' };
}

function visibleEvents(panel) {
    return (panel.__deviceEvents || []).filter((event) => panel.__eventFilter === 'all' || eventGroup(event) === panel.__eventFilter);
}

function panelBlock(title, body, extraClass = '') { return `<section class="device-section ${extraClass}"><div class="device-section-header"><div class="section-title">${title}</div></div>${body}</section>`; }
function unavailableBlock(title, detail) { return `<div class="device-unavailable"><strong>${escapeHtml(title)}</strong><span>${escapeHtml(detail)}</span></div>`; }
function offlineStatus(message) { return { device_id: '', session_id: '', privacy_audio: 'unknown', battery: { adc_raw: 0, vbat: 0, percent: 0 }, storage: { status: message || 'offline' }, online: false, last_seen_ms: Date.now() }; }
function eventGroup(event) { const type = event?.event_type || ''; if (type.includes('mark')) return 'mark'; if (type.includes('audio')) return 'audio'; if (type.includes('hid')) return 'hid'; return 'status'; }
function eventLabel(type) { return { mark_pressed: '标记', privacy_audio_enabled: '隐私开', privacy_audio_disabled: '隐私关', audio_level: '音频电平', battery_status: '电池', storage_status: '存储', hid_action_sent: 'HID', session_started: 'Session 开始', session_end_requested: 'Session 结束请求', session_ended: 'Session 结束' }[type] || type || 'event'; }
function eventDetails(event) { return [['seq', event?.seq], ['rms', event?.rms], ['peak', event?.peak], ['vbat', event?.vbat], ['%', event?.percent_bucket], ['status', event?.status], ['action', event?.action]].filter(([, v]) => v != null).map(([k, v]) => k === 'seq' ? `#${v}` : `${k} ${v}`).join(' · ') || 'raw device fact'; }
function sourceLabel(event) { const group = eventGroup(event); return group === 'mark' ? '用户' : (group === 'hid' ? '系统' : '设备'); }
function connectionStateLabel(state) { if (!state?.state) return '未连接'; if (state.state === 'connected') return `已连接 ${state.ip || ''}`; if (state.state === 'connecting') return `连接中 ${state.ip || ''}`; return '未连接'; }
function endpointLabel(state, status) { const ip = state?.ip || status?.wifi?.ip; return ip ? `http://${ip}` : ''; }
function privacyLabel(value) { if (value === 'enabled') return '音频启用'; if (value === 'disabled') return '音频禁用'; return 'pending'; }
function knownState(value) { return value && value !== 'unknown' ? 'normal' : 'pending'; }
function bleLabel(status) { if (!status?.ble) return 'not available'; return `${status.ble.connected ? 'connected' : 'pending'} · demo ${status.ble.demo_enabled ? 'on' : 'off'}`; }
function syncLabel(state) { return { no_device: '无设备', no_sessions: '无 session', new_data: '待同步', syncing: '同步中', synced: '已同步', partial: '部分同步', failed: '失败', pending: 'pending' }[state] || state || 'pending'; }
function syncEvidence(state) { if (state === 'failed') return 'retry available'; if (state === 'synced') return 'local sessions refreshed'; if (state === 'syncing') return 'device sync command running'; return 'pending'; }
function stateLabel(state) { return { normal: 'normal', pending: 'pending', failed: 'failed', not_available: 'not available' }[state] || state; }
function bytesLabel(value) { const bytes = value?.bytes_total ?? value?.total_bytes ?? value?.storage?.total_bytes; if (!hasNumber(bytes)) return 'not available'; const num = Number(bytes); if (num > 1073741824) return `${(num / 1073741824).toFixed(1)} GB`; if (num > 1048576) return `${(num / 1048576).toFixed(1)} MB`; return `${num} B`; }
function eventCount(session) { return Number(session.event_count ?? session.events_count ?? 0); }
function startLabel(session) { if (hasNumber(session.started_at_ms)) return timestampOrOffsetLabel(session.started_at_ms); if (hasNumber(session.first_event_ts_ms)) return timestampOrOffsetLabel(session.first_event_ts_ms); return 'pending'; }
function durationLabel(session) { if (hasNumber(session.duration_ms)) return durationMs(Number(session.duration_ms)); if (hasNumber(session.first_event_ts_ms) && hasNumber(session.last_event_ts_ms)) return durationMs(Number(session.last_event_ts_ms) - Number(session.first_event_ts_ms)); return 'pending'; }
function durationMs(ms) { const total = Math.max(0, Math.floor(Number(ms || 0) / 1000)); return `${Math.floor(total / 60)}m ${String(total % 60).padStart(2, '0')}s`; }
function valueOr(value, fallback) { return value == null || value === '' ? fallback : value; }
function audioFormat(chunk) { return `${chunk.sample_rate || 'pending'}Hz · ${chunk.bits || 'pending'}bit · ${chunk.channels || 'pending'}ch`; }
function audioRange(chunks, marks, session) { const starts = chunks.map((c) => c.start_ts_ms).concat(marks.map((e) => e.ts_ms), [session?.first_event_ts_ms]).filter(hasNumber); const ends = chunks.map((c) => c.end_ts_ms).concat(marks.map((e) => e.ts_ms), [session?.last_event_ts_ms]).filter(hasNumber); return starts.length && ends.length ? { start: Math.min(...starts.map(Number)), end: Math.max(...ends.map(Number)) } : null; }
function msRange(start, end) { return `${Number(start || 0)}..${Number(end || 0)}ms`; }
function formatTimeMs(value) { const num = Number(value || 0); if (!num) return 'pending'; const date = new Date(num); if (Number.isNaN(date.getTime())) return `${num}ms`; return `${String(date.getHours()).padStart(2, '0')}:${String(date.getMinutes()).padStart(2, '0')}:${String(date.getSeconds()).padStart(2, '0')}`; }
function timestampOrOffsetLabel(value) { const num = Number(value || 0); return num > 946684800000 ? formatTimeMs(num) : `${num}ms`; }
function syncResultText(result) {
    if (Array.isArray(result)) {
        const events = result.reduce((sum, item) => sum + Number(item?.events_count || 0), 0);
        const firstSession = result.find((item) => item?.session_id)?.session_id;
        return [[result.length, 'sessions'], [events, 'events'], [firstSession]].filter(([v]) => v != null && v !== '').map(([v, unit]) => unit ? `${v} ${unit}` : v).join(' · ') || 'sync progress pending';
    }
    return [[result?.session_id], [result?.events_count, 'events'], [result?.audio_chunk_count ?? result?.chunk_count, 'chunks'], [result?.status]].filter(([v]) => v != null && v !== '').map(([v, unit]) => unit ? `${v} ${unit}` : v).join(' · ') || 'sync progress pending';
}
function hasNumber(value) { return value != null && value !== '' && !Number.isNaN(Number(value)); }
function clamp(value, min, max) { return Number.isNaN(value) ? min : Math.max(min, Math.min(max, value)); }
function errorMessage(err) { if (typeof err === 'string') return err; if (err?.message) return err.message; return String(err || 'unknown error'); }
function escapeHtml(value) { const div = document.createElement('div'); div.textContent = value == null ? '' : String(value); return div.innerHTML; }
function escapeAttr(value) { return escapeHtml(value).replace(/"/g, '&quot;').replace(/'/g, '&#39;'); }
