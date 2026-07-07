const tauriCore = window.__TAURI__ && window.__TAURI__.core;
const invoke = tauriCore && tauriCore.invoke ? tauriCore.invoke : async () => null;

import {
    escapeHtml,
    formatTime,
    connectionLabel,
    statusTone,
    kindLabel,
    renderCapabilities,
    capability
} from './Sessions/utils.js';

const REFRESH_MS = 4000;

const MODULE_TARGETS = {
    relay: 'history',
    'claude-code': 'history'
};

const CATALOG_STATUSES = new Set([
    'not_found',
    'installable',
    'installing',
    'failed',
    'disabled',
    'unsupported_platform',
    'unavailable'
]);

const LIVE_STATUSES = new Set(['installed', 'available', 'running']);
const INSTALL_CONFIRM_PHASES = new Set(['awaiting_user_confirm', 'planned']);
const INSTALL_DONE_PHASES = new Set(['completed']);
const INSTALL_BAD_PHASES = new Set(['failed', 'blocked', 'policy_blocked', 'cancelled']);

const ACTION_LABELS = {
    summon: '召唤',
    install: '安装',
    cancel: '停止',
    capture_uia: '采集 UIA'
};

const ACTION_COMMANDS = {
    summon: 'summon_executor_adapter',
    install: 'install_executor_adapter',
    capture_uia: 'capture_uia_snapshot'
};

export function createAgentOffice() {
    const panel = document.createElement('div');
    panel.id = 'panel-office';
    panel.className = 'content-panel agent-office-panel';
    panel.__officeState = {
        snapshot: emptySnapshot('initial'),
        selectedId: null,
        controlResult: null,
        installConsent: null,
        installJob: null,
        pendingInstallConfirmJob: null,
        loadError: null,
        lastRefreshAt: null,
        refreshTimer: null
    };
    panel.innerHTML = `
        <div class="office-shell">
            <section class="office-main">
                <header class="office-hero office-entity-hero">
                    <div>
                        <div class="office-kicker">Live Agent Floor</div>
                        <h1>Marvis 办公室</h1>
                        <p>后端注册实体 / 实时状态 / 控制边界</p>
                    </div>
                    <div class="office-hero-actions">
                        <button class="btn btn-secondary" type="button" data-office-refresh>刷新状态</button>
                        <button class="btn btn-primary" data-switch-panel="history">查看会话</button>
                    </div>
                </header>
                <div class="office-live-strip" id="office-live-strip"></div>
                <div class="office-fallback" id="office-fallback"></div>
                <div class="office-map" id="office-map"></div>
                <section class="office-catalog" id="office-catalog"></section>
            </section>
            <aside class="office-side" id="office-side"></aside>
        </div>
    `;

    panel.addEventListener('click', (event) => {
        const switchTarget = event.target.closest('[data-switch-panel]');
        if (switchTarget) {
            panel.dispatchEvent(new CustomEvent('cozmio:switch-panel', {
                bubbles: true,
                detail: { panel: switchTarget.dataset.switchPanel }
            }));
            return;
        }

        if (event.target.closest('[data-office-refresh]')) {
            loadAgentOffice(panel);
            return;
        }

        const station = event.target.closest('[data-office-entity]');
        if (station) {
            panel.__officeState.selectedId = station.dataset.officeEntity;
            panel.__officeState.controlResult = null;
            panel.__officeState.installConsent = null;
            renderOffice(panel);
            return;
        }

        const catalog = event.target.closest('[data-office-catalog]');
        if (catalog) {
            panel.__officeState.selectedId = catalog.dataset.officeCatalog;
            panel.__officeState.controlResult = null;
            panel.__officeState.installConsent = null;
            renderOffice(panel);
            return;
        }

        const control = event.target.closest('[data-office-control]');
        if (control) {
            controlOfficeEntity(panel, control.dataset.officeControl).catch((err) => {
                panel.__officeState.controlResult = {
                    accepted: false,
                    status: 'failed',
                    detail: String(err && err.message ? err.message : err)
                };
                renderOffice(panel);
            });
            return;
        }

        const confirm = event.target.closest('[data-office-confirm-install]');
        if (confirm) {
            confirmInstall(panel).catch((err) => {
                panel.__officeState.controlResult = {
                    accepted: false,
                    status: 'failed',
                    detail: String(err && err.message ? err.message : err)
                };
                renderOffice(panel);
            });
            return;
        }

        const confirmJob = event.target.closest('[data-office-confirm-install-job]');
        if (confirmJob) {
            confirmInstallJob(panel, confirmJob.dataset.officeConfirmInstallJob).catch((err) => {
                panel.__officeState.controlResult = {
                    accepted: false,
                    status: 'failed',
                    detail: String(err && err.message ? err.message : err)
                };
                renderOffice(panel);
            });
            return;
        }

        const cancelJob = event.target.closest('[data-office-cancel-install-job]');
        if (cancelJob) {
            cancelInstallJob(panel, cancelJob.dataset.officeCancelInstallJob).catch((err) => {
                panel.__officeState.controlResult = {
                    accepted: false,
                    status: 'failed',
                    detail: String(err && err.message ? err.message : err)
                };
                renderOffice(panel);
            });
            return;
        }

        if (event.target.closest('[data-office-cancel-install]')) {
            panel.__officeState.installConsent = null;
            panel.__officeState.controlResult = {
                accepted: false,
                status: 'cancelled',
                detail: 'install consent dismissed before any backend install command'
            };
            renderOffice(panel);
        }
    });

    renderOffice(panel);
    return panel;
}

export async function loadAgentOffice(panel) {
    stopOfficeRefresh(panel);
    await refreshOfficeAdapters(panel);
    panel.__officeState.refreshTimer = window.setInterval(() => {
        refreshOfficeAdapters(panel);
    }, REFRESH_MS);
}

async function refreshOfficeAdapters(panel) {
    try {
        if (!tauriCore || !tauriCore.invoke) {
            throw new Error('Tauri invoke bridge unavailable');
        }
        const adapters = await invoke('refresh_executor_adapters');
        const normalized = normalizeRegistrySnapshot(adapters);
        await hydrateExecutorRuntimeRefs(normalized);
        panel.__officeState.snapshot = normalized;
        panel.__officeState.loadError = null;
        panel.__officeState.lastRefreshAt = Date.now();
        if (!findEntityById(panel.__officeState.selectedId, normalized)) {
            panel.__officeState.selectedId = normalized.live[0]?.id || normalized.catalog[0]?.id || null;
        }
    } catch (err) {
        panel.__officeState.snapshot = fallbackSnapshot(err);
        panel.__officeState.loadError = String(err && err.message ? err.message : err);
        panel.__officeState.lastRefreshAt = Date.now();
        if (!findEntityById(panel.__officeState.selectedId, panel.__officeState.snapshot)) {
            panel.__officeState.selectedId = panel.__officeState.snapshot.catalog[0]?.id || null;
        }
    }
    renderOffice(panel);
}

async function hydrateExecutorRuntimeRefs(snapshot) {
    try {
        const events = await invoke('read_executor_events', { adapterId: null, adapter_id: null, limit: 20 });
        snapshot.eventRefs = normalizeEventRefs(events);
        attachLatestEvents(snapshot, Array.isArray(events) ? events : []);
    } catch (err) {
        snapshot.eventReadError = String(err && err.message ? err.message : err);
    }

    const jobs = Array.isArray(snapshot.installJobs) ? snapshot.installJobs : [];
    const hydratedJobs = [];
    for (const job of jobs) {
        const jobId = job?.job_id || job?.jobId || job?.id;
        if (!jobId) {
            hydratedJobs.push(job);
            continue;
        }
        try {
            const latest = await invoke('read_executor_install_job', { jobId, job_id: jobId });
            hydratedJobs.push(latest || job);
        } catch (err) {
            hydratedJobs.push({
                ...job,
                read_error: String(err && err.message ? err.message : err)
            });
        }
    }
    snapshot.installJobs = normalizeInstallJobs(hydratedJobs);
}

function attachLatestEvents(snapshot, events) {
    const latestByAdapter = new Map();
    events.forEach((event) => {
        const adapterId = event?.adapter_id || event?.adapterId;
        if (!adapterId) return;
        const current = latestByAdapter.get(adapterId);
        const timestamp = Number(event?.timestamp_ms || event?.timestampMs || 0);
        const currentTimestamp = Number(current?.timestamp_ms || current?.timestampMs || 0);
        if (!current || timestamp > currentTimestamp) {
            latestByAdapter.set(adapterId, event);
        }
    });
    [...snapshot.live, ...snapshot.catalog].forEach((entity) => {
        const event = latestByAdapter.get(entity.id);
        if (!event) return;
        entity.eventRef = event.event_id || event.event_ref || entity.eventRef;
        entity.processRef = event.process_ref || entity.processRef;
        entity.session = event.session_id || entity.session;
        entity.lastEventAt = event.timestamp_ms || entity.lastEventAt;
        entity.artifactRef = event.artifact_ref || entity.artifactRef;
    });
}

function stopOfficeRefresh(panel) {
    if (panel.__officeState.refreshTimer) {
        window.clearInterval(panel.__officeState.refreshTimer);
        panel.__officeState.refreshTimer = null;
    }
}

function renderOffice(panel) {
    const snapshot = panel.__officeState.snapshot || emptySnapshot('render');
    const agents = snapshot.live;
    const catalog = snapshot.catalog;
    const selected = findEntityById(panel.__officeState.selectedId, snapshot) || agents[0] || catalog[0] || null;
    const map = panel.querySelector('#office-map');
    const side = panel.querySelector('#office-side');
    const strip = panel.querySelector('#office-live-strip');
    const catalogTarget = panel.querySelector('#office-catalog');
    const fallback = panel.querySelector('#office-fallback');
    if (!map || !side || !strip || !catalogTarget || !fallback) return;

    strip.innerHTML = renderLiveStrip(snapshot, panel.__officeState);
    fallback.innerHTML = renderFallback(snapshot, panel.__officeState);
    map.innerHTML = agents.length
        ? agents.map((agent, index) => renderAgentStation(agent, index, agent.id === selected?.id)).join('')
        : renderEmptyFloor();
    catalogTarget.innerHTML = renderCatalog(catalog, selected?.id);
    side.innerHTML = renderOfficeSide(selected, snapshot, panel.__officeState);
}

function normalizeRegistrySnapshot(raw) {
    const snapshot = emptySnapshot('list_executor_adapters');
    const entries = Array.isArray(raw)
        ? raw
        : [
            ...(Array.isArray(raw?.adapters) ? raw.adapters : []),
            ...(Array.isArray(raw?.live) ? raw.live : [])
        ];
    const catalogEntries = Array.isArray(raw?.catalog)
        ? raw.catalog
        : Array.isArray(raw?.candidates)
            ? raw.candidates
            : [];

    entries.forEach((entry) => placeEntity(snapshot, normalizeEntity(entry, 'adapters')));
    catalogEntries.forEach((entry) => placeEntity(snapshot, normalizeEntity(entry, 'catalog')));

    snapshot.installJobs = normalizeInstallJobs(raw?.install_jobs || raw?.installJobs);
    snapshot.eventRefs = normalizeEventRefs(raw?.events || raw?.event_refs || raw?.eventRefs);
    snapshot.snapshotId = raw?.snapshot_id || raw?.snapshotId || null;
    snapshot.generatedAt = raw?.generated_at || raw?.generatedAt || null;
    return snapshot;
}

function normalizeEntity(adapter, source) {
    const status = normalizeStatus(adapter);
    const capabilities = Array.isArray(adapter?.capabilities) ? adapter.capabilities : [];
    const supportedActions = normalizeSupportedActions(adapter, capabilities);
    const installManifest = adapter?.install_manifest || adapter?.installer || adapter?.install || null;
    const officialSource = adapter?.official_source || adapter?.officialSource || null;
    return {
        id: adapter?.id || adapter?.adapter_id || adapter?.name || 'unknown-adapter',
        name: adapter?.display_name || adapter?.name || adapter?.id || '未知执行端',
        kind: adapter?.kind || adapter?.adapter_kind || 'adapter',
        station: stationLabel(adapter),
        tone: statusToneForEntity(status),
        status,
        statusLabel: presenceLabel(status),
        detail: adapter?.connection_status?.detail || adapter?.detail || adapter?.reason || '后端没有补充状态',
        capabilities,
        supportedActions,
        session: adapter?.active_provider_session_id || adapter?.session_id || null,
        processRef: adapter?.process_ref || adapter?.processRef || null,
        eventRef: adapter?.event_ref || adapter?.eventRef || adapter?.last_event_ref || null,
        artifactRef: adapter?.artifact_ref || adapter?.artifactRef || null,
        lastEventAt: adapter?.last_event_time || adapter?.last_event_at || adapter?.last_seen_at || null,
        module: MODULE_TARGETS[adapter?.id] || adapter?.module || 'history',
        source,
        live: false,
        unavailable: Boolean(adapter?.unavailable),
        discoveryEvidence: normalizeEvidence(adapter?.discovery_evidence || adapter?.evidence || adapter?.probes),
        installManifest,
        installJob: adapter?.install_job || null,
        version: adapter?.version || adapter?.detected_version || null,
        path: adapter?.path || adapter?.executable_path || adapter?.runtime_path || null,
        publisher: adapter?.publisher || installManifest?.publisher || null,
        license: adapter?.license_ref || adapter?.license || installManifest?.license_ref || null,
        policyStatus: adapter?.policy_status || adapter?.policyStatus || officialSource?.verified,
        risk: adapter?.risk || adapter?.risk_status || adapter?.policy_risk || null,
        officialSource,
        logRefs: normalizeLogRefs(adapter)
    };
}

function normalizeStatus(adapter) {
    const raw = adapter?.presence
        || adapter?.presence_state
        || adapter?.presence_status
        || adapter?.status
        || adapter?.connection_status?.status
        || (adapter?.unavailable ? 'unavailable' : 'unknown');
    return String(raw || 'unknown').toLowerCase();
}

function normalizeSupportedActions(adapter, capabilities) {
    const explicit = adapter?.supported_actions || adapter?.supportedActions || adapter?.actions;
    if (Array.isArray(explicit)) {
        return explicit.map((action) => normalizeActionName(action)).filter(Boolean);
    }
    if (explicit && typeof explicit === 'object') {
        return Object.entries(explicit)
            .filter(([, enabled]) => Boolean(enabled))
            .map(([action]) => normalizeActionName(action))
            .filter(Boolean);
    }
    if (adapter?.id === 'relay' && capabilityAvailable(capabilities, 'interrupt_session')) {
        return ['cancel'];
    }
    return [];
}

function normalizeEvidence(evidence) {
    if (!evidence) return [];
    if (Array.isArray(evidence)) return evidence.slice(0, 8);
    if (typeof evidence === 'object') {
        return Object.entries(evidence).map(([name, value]) => ({ name, value })).slice(0, 8);
    }
    return [{ name: 'evidence', value: evidence }];
}

function placeEntity(snapshot, entity) {
    if (!entity.id) return;
    const target = shouldRenderLive(entity) ? snapshot.live : snapshot.catalog;
    if (target.some((existing) => existing.id === entity.id)) return;
    if (target === snapshot.catalog && snapshot.live.some((existing) => existing.id === entity.id)) return;
    target.push({
        ...entity,
        live: shouldRenderLive(entity)
    });
}

function shouldRenderLive(entity) {
    if (!entity || entity.unavailable) return false;
    if (CATALOG_STATUSES.has(entity.status)) return false;
    return entity.source === 'adapters' && LIVE_STATUSES.has(entity.status);
}

function emptySnapshot(source) {
    return {
        live: [],
        catalog: [],
        installJobs: [],
        eventRefs: [],
        source,
        snapshotId: null,
        generatedAt: null
    };
}

function fallbackSnapshot(err) {
    const detail = `执行端 registry snapshot 不可用：${String(err && err.message ? err.message : err)}`;
    return {
        ...emptySnapshot('fallback'),
        catalog: [{
            id: 'registry-unavailable',
            name: 'Registry snapshot unavailable',
            kind: 'diagnostic',
            station: '候补/诊断区',
            tone: 'unknown',
            status: 'unavailable',
            statusLabel: '不可用',
            detail,
            capabilities: [
                capability('list_executor_adapters', false, detail),
                capability('summon', false, '等待后端命令注册'),
                capability('install', false, '等待后端命令注册')
            ],
            supportedActions: [],
            session: null,
            lastEventAt: null,
            module: 'settings',
            source: 'fallback',
            live: false,
            unavailable: true,
            discoveryEvidence: [{ name: 'error', value: detail }],
            installManifest: null,
            installJob: null,
            version: null,
            path: null,
            publisher: null,
            license: null,
            policyStatus: null,
            risk: null,
            officialSource: null,
            processRef: null,
            eventRef: null,
            artifactRef: null,
            logRefs: []
        }]
    };
}

function findEntityById(selectedId, snapshot) {
    if (!selectedId || !snapshot) return null;
    return snapshot.live.find((agent) => agent.id === selectedId)
        || snapshot.catalog.find((agent) => agent.id === selectedId)
        || null;
}

function statusToneForEntity(status) {
    if (status === 'installed' || status === 'available') return 'online';
    if (status === 'installing') return 'attention';
    if (status === 'not_found' || status === 'installable' || status === 'unsupported_platform' || status === 'disabled') return 'unknown';
    return statusTone(status);
}

function presenceLabel(status) {
    const labels = {
        installed: '已连接',
        available: '可用',
        running: '运行中',
        not_found: '待激活',
        installable: '可安装',
        installing: '安装中',
        failed: '失败',
        disabled: '已禁用',
        unsupported_platform: '平台不支持',
        unavailable: '不可用'
    };
    return labels[status] || connectionLabel(status);
}

function stationLabel(adapter) {
    if (adapter?.station_label) return adapter.station_label;
    if (adapter?.id === 'claude-code') return '代码执行工位';
    if (adapter?.id === 'relay') return '执行调度工位';
    if (adapter?.kind === 'coding_agent') return '代码工位';
    if (adapter?.kind === 'execution_dispatch') return '调度工位';
    if (adapter?.kind === 'model_worker') return '模型工位';
    if (adapter?.kind === 'browser_agent') return '浏览器工位';
    if (adapter?.kind === 'browser_automation') return '浏览器工位';
    if (adapter?.kind === 'gui_readonly') return '观察工位';
    if (adapter?.kind === 'gui_observer') return '观察工位';
    return 'Agent 工位';
}

function renderLiveStrip(snapshot, state) {
    const agents = snapshot.live;
    const catalog = snapshot.catalog;
    const runningCount = agents.filter((agent) => agent.status === 'running').length;
    const installedCount = agents.filter((agent) => agent.status === 'installed' || agent.status === 'available').length;
    const installingCount = catalog.filter((agent) => agent.status === 'installing').length;
    const failedCount = [...agents, ...catalog].filter((agent) => agent.status === 'failed').length;
    return `
        <div class="office-live-pill">
            <span class="office-live-dot"></span>
            <strong>${agents.length}</strong>
            <small>真实工位</small>
        </div>
        <div class="office-live-pill"><strong>${runningCount}</strong><small>运行中</small></div>
        <div class="office-live-pill"><strong>${installedCount}</strong><small>已连接/可用</small></div>
        <div class="office-live-pill"><strong>${catalog.length}</strong><small>目录/队列</small></div>
        <div class="office-live-pill"><strong>${installingCount}</strong><small>安装中</small></div>
        <div class="office-live-pill"><strong>${failedCount}</strong><small>失败</small></div>
        <div class="office-live-pill wide">
            <small>刷新</small>
            <strong>${escapeHtml(formatTime(state.lastRefreshAt))}</strong>
        </div>
        ${state.loadError ? `<div class="office-live-pill error"><small>状态接口</small><strong>${escapeHtml(state.loadError)}</strong></div>` : ''}
    `;
}

function renderFallback(snapshot, state) {
    if (!state.loadError && snapshot.live.length) return '';
    if (!state.loadError && snapshot.catalog.length) return '';
    return `
        <div class="office-fallback-note">
            <strong>没有可渲染的 live station</strong>
            <span>${escapeHtml(state.loadError || '后端 registry snapshot 为空；候补区也没有返回可安装或未发现的执行端。')}</span>
        </div>
    `;
}

function renderEmptyFloor() {
    return `
        <div class="office-empty-floor">
            <strong>Live floor 暂无工位</strong>
            <span>只有后端 snapshot 中真实发现的执行端会成为办公室工位。</span>
        </div>
    `;
}

function renderAgentStation(agent, index, selected) {
    const gridClass = `office-station office-agent-station office-pos-${index % 8} tone-${escapeHtml(agent.tone)} state-${escapeHtml(agent.status)} ${selected ? 'selected' : ''}`;
    const activeCaps = agent.capabilities.filter((item) => item.available).length;
    return `
        <button class="${gridClass}" type="button" data-office-entity="${escapeHtml(agent.id)}">
            <span class="office-status-beacon"></span>
            <span class="office-desk">
                <span class="office-monitor"><span class="office-screen-line"></span></span>
                <span class="office-avatar">
                    <span class="office-avatar-head"></span>
                    <span class="office-avatar-body"></span>
                </span>
            </span>
            <span class="office-station-label">
                <strong>${escapeHtml(agent.name)}</strong>
                <small>${escapeHtml(agent.station)}</small>
            </span>
            <span class="office-status-row">
                <span class="office-status-chip">${escapeHtml(agent.statusLabel)}</span>
                <span class="office-source-chip">${escapeHtml(agent.source)}</span>
            </span>
            <span class="office-mini-meta">${activeCaps}/${agent.capabilities.length} 能力可用</span>
        </button>
    `;
}

function renderCatalog(catalog, selectedId) {
    return `
        <div class="office-catalog-head">
            <div>
                <div class="office-kicker">目录 / 召唤队列</div>
                <h2>候补与可召唤区</h2>
            </div>
            <p>未安装、未发现、安装中或失败的执行端只在这里出现，不计入 live station。</p>
        </div>
        <div class="office-catalog-grid">
            ${catalog.length ? catalog.map((item) => renderCatalogItem(item, item.id === selectedId)).join('') : `
                <div class="office-catalog-empty">后端没有返回 catalog 条目。</div>
            `}
        </div>
    `;
}

function renderCatalogItem(item, selected) {
    return `
        <button class="office-catalog-item tone-${escapeHtml(item.tone)} state-${escapeHtml(item.status)} ${selected ? 'selected' : ''}" type="button" data-office-catalog="${escapeHtml(item.id)}">
            <span class="office-catalog-status">${escapeHtml(item.statusLabel)}</span>
            <strong>${escapeHtml(item.name)}</strong>
            <span>${escapeHtml(kindLabel(item.kind))}</span>
            <small>${escapeHtml(item.detail)}</small>
            <em>${escapeHtml(item.supportedActions.length ? item.supportedActions.join(' / ') : '无支持操作')}</em>
        </button>
    `;
}

function renderOfficeSide(entity, snapshot, state) {
    if (!entity) {
        return '<div class="office-side-header"><div class="office-kicker">无实体</div><h2>等待注册快照</h2><p>没有后端实体可选择。</p></div>';
    }
    const result = state.controlResult;
    return `
        <div class="office-side-header">
            <div class="office-kicker">${entity.live ? '在线工位' : '目录候选'}</div>
            <h2>${escapeHtml(entity.name)}</h2>
            <p>${escapeHtml(entity.detail)}</p>
        </div>
        <div class="office-side-stats">
            <div><strong>${snapshot.live.length}</strong><span>真实工位</span></div>
            <div><strong>${snapshot.catalog.length}</strong><span>候补条目</span></div>
        </div>
        <section class="office-side-card">
            <div class="office-side-card-title">注册快照</div>
            <dl class="office-kv">
                <div><dt>来源</dt><dd>${escapeHtml(entity.source)}</dd></div>
                <div><dt>调度层</dt><dd>${escapeHtml(kindLabel(entity.kind))}</dd></div>
                <div><dt>状态</dt><dd>${escapeHtml(entity.statusLabel)}</dd></div>
                <div><dt>版本</dt><dd>${escapeHtml(entity.version || '未返回')}</dd></div>
                <div><dt>路径</dt><dd>${escapeHtml(entity.path || '未返回')}</dd></div>
            </dl>
        </section>
        <section class="office-side-card">
            <div class="office-side-card-title">发现证据</div>
            ${renderEvidence(entity.discoveryEvidence)}
        </section>
        <section class="office-side-card">
            <div class="office-side-card-title">能力</div>
            <div class="capability-list">${renderCapabilities(entity.capabilities, true)}</div>
        </section>
        <section class="office-side-card">
            <div class="office-side-card-title">控制</div>
            <div class="office-action-list">
                ${renderControlButtons(entity)}
            </div>
            <p class="office-note">${entity.supportedActions.length ? '操作已根据支持的动作启用' : '后端快照未返回此实体的支持动作'}</p>
            ${result ? renderControlResult(result) : ''}
        </section>
        ${renderInstallConsent(entity, state)}
        ${renderInstallJob(entity, state)}
    `;
}

function renderEvidence(evidence) {
    if (!Array.isArray(evidence) || !evidence.length) {
        return '<p class="office-note">后端没有返回 discovery evidence。</p>';
    }
    return `
        <dl class="office-kv">
            ${evidence.map((item) => {
                const name = item?.name || item?.probe || item?.kind || 'evidence';
                const value = item?.value ?? item?.detail ?? item?.path ?? item?.status ?? JSON.stringify(item);
                return `<div><dt>${escapeHtml(name)}</dt><dd>${escapeHtml(formatEvidenceValue(value))}</dd></div>`;
            }).join('')}
        </dl>
    `;
}

function formatEvidenceValue(value) {
    if (value == null) return '无';
    if (typeof value === 'string') return value;
    try {
        return JSON.stringify(value);
    } catch (_) {
        return String(value);
    }
}

function renderControlButtons(entity) {
    const actions = visibleSupportedActions(entity);
    const buttons = actions.map((action) => {
        const label = ACTION_LABELS[action] || action;
        const className = action === 'install'
            ? 'btn btn-primary'
            : action === 'cancel'
                ? 'btn btn-danger'
                : 'btn btn-secondary';
        return `<button class="${className}" type="button" data-office-control="${escapeHtml(action)}">${escapeHtml(label)}</button>`;
    });

    if (!buttons.length) {
        return '<button class="btn btn-secondary" type="button" disabled title="No supported_actions returned">无可用控制</button>';
    }
    return buttons.join('');
}

async function controlOfficeEntity(panel, action) {
    const selected = findEntityById(panel.__officeState.selectedId, panel.__officeState.snapshot);
    if (!selected || !selected.supportedActions.includes(action)) return;

    if (action === 'install') {
        panel.__officeState.installConsent = {
            adapterId: selected.id,
            openedAt: Date.now()
        };
        panel.__officeState.controlResult = {
            accepted: false,
            status: 'awaiting_user_confirm',
            detail: 'install requires explicit confirmation before backend command'
        };
        renderOffice(panel);
        return;
    }

    panel.__officeState.controlResult = {
        accepted: false,
        status: 'pending',
        detail: `requesting ${action}`
    };
    renderOffice(panel);

    const result = await invokeAction(selected, action);
    panel.__officeState.controlResult = result || {
        accepted: false,
        status: 'empty',
        detail: `${action} command returned no result`
    };
    await refreshOfficeAdapters(panel);
}

async function invokeAction(entity, action) {
    if (action === 'cancel') {
        return invoke('control_executor_adapter', {
            adapterId: entity.id,
            action
        });
    }
    const command = ACTION_COMMANDS[action];
    if (!command) {
        return {
            accepted: false,
            status: 'unsupported',
            detail: `No frontend command mapping for ${action}`,
            supported_actions: entity.supportedActions
        };
    }
    try {
        return await invoke(command, { adapterId: entity.id, adapter_id: entity.id });
    } catch (err) {
        return {
            accepted: false,
            status: 'command_unavailable',
            detail: `${command}: ${String(err && err.message ? err.message : err)}`,
            supported_actions: entity.supportedActions
        };
    }
}

async function confirmInstall(panel) {
    const selected = findEntityById(panel.__officeState.selectedId, panel.__officeState.snapshot);
    const consent = panel.__officeState.installConsent;
    if (!selected || !consent || consent.adapterId !== selected.id) return;
    panel.__officeState.controlResult = {
        accepted: false,
        status: 'install_requested',
        detail: 'install confirmation accepted by user; requesting backend job'
    };
    renderOffice(panel);
    const result = await invokeAction(selected, 'install');
    panel.__officeState.installConsent = null;
    panel.__officeState.installJob = result;
    panel.__officeState.pendingInstallConfirmJob = isInstallConfirmPhase(result)
        ? getJobId(result)
        : null;
    panel.__officeState.controlResult = result || {
        accepted: false,
        status: 'empty',
        detail: 'install command returned no job'
    };
    await refreshOfficeAdapters(panel);
}

async function confirmInstallJob(panel, jobId) {
    if (!jobId) return;
    panel.__officeState.controlResult = {
        accepted: false,
        status: 'confirm_requested',
        detail: `requesting confirm_executor_install_job for ${jobId}`
    };
    renderOffice(panel);
    const result = await invokeOptionalInstallJobCommand('confirm_executor_install_job', jobId);
    panel.__officeState.installJob = result;
    panel.__officeState.pendingInstallConfirmJob = null;
    panel.__officeState.controlResult = result;
    await refreshOfficeAdapters(panel);
}

async function cancelInstallJob(panel, jobId) {
    if (!jobId) return;
    panel.__officeState.controlResult = {
        accepted: false,
        status: 'cancel_requested',
        detail: `requesting cancel_executor_install_job for ${jobId}`
    };
    renderOffice(panel);
    const result = await invokeOptionalInstallJobCommand('cancel_executor_install_job', jobId);
    panel.__officeState.installJob = result;
    panel.__officeState.pendingInstallConfirmJob = null;
    panel.__officeState.controlResult = result;
    await refreshOfficeAdapters(panel);
}

function renderInstallConsent(entity, state) {
    if (!state.installConsent || state.installConsent.adapterId !== entity.id) return '';
    const manifest = normalizedManifest(entity);
    const policy = policyLabel(entity, manifest);
    return `
        <section class="office-side-card office-install-consent">
            <div class="office-side-card-title">安装确认</div>
            <dl class="office-kv">
                <div><dt>发布者</dt><dd>${escapeHtml(manifest.publisher)}</dd></div>
                <div><dt>许可证</dt><dd>${escapeHtml(manifest.license)}</dd></div>
                <div><dt>版本</dt><dd>${escapeHtml(manifest.version)}</dd></div>
                <div><dt>策略</dt><dd>${escapeHtml(policy)}</dd></div>
                <div><dt>风险</dt><dd>${escapeHtml(manifest.risk)}</dd></div>
            </dl>
            <p class="office-note">点击确认后才会调用安装接口；当前面板本身不会启动下载或安装。</p>
            <div class="office-action-list">
                <button class="btn btn-primary" type="button" data-office-confirm-install>确认安装</button>
                <button class="btn btn-secondary" type="button" data-office-cancel-install>取消</button>
            </div>
        </section>
    `;
}

function renderInstallJob(entity, state) {
    const job = state.installJob || entity.installJob;
    if (!job) return '';
    const jobId = getJobId(job);
    const phase = getJobPhase(job);
    const completed = INSTALL_DONE_PHASES.has(phase);
    const bad = INSTALL_BAD_PHASES.has(phase);
    const canConfirm = INSTALL_CONFIRM_PHASES.has(phase);
    return `
        <section class="office-side-card office-install-job phase-${escapeHtml(phase)}">
            <div class="office-side-card-title">安装任务</div>
            <dl class="office-kv">
                <div><dt>阶段</dt><dd>${escapeHtml(phase || '未知')}</dd></div>
                <div><dt>状态</dt><dd>${escapeHtml(job.status || job.result_status || '未返回')}</dd></div>
            </dl>
            ${completed ? '<p class="office-job-note good">安装已完成</p>' : ''}
            ${bad ? '<p class="office-job-note bad">安装失败或被策略阻止</p>' : ''}
            ${canConfirm && jobId ? `
                <div class="office-action-list office-install-job-actions">
                    <button class="btn btn-primary" type="button" data-office-confirm-install-job="${escapeHtml(jobId)}">确认执行</button>
                    <button class="btn btn-secondary" type="button" data-office-cancel-install-job="${escapeHtml(jobId)}">取消</button>
                </div>
            ` : jobId && !completed && !bad ? `
                <div class="office-action-list office-install-job-actions">
                    <button class="btn btn-secondary" type="button" data-office-cancel-install-job="${escapeHtml(jobId)}">取消</button>
                </div>
            ` : ''}
        </section>
    `;
}

function capabilityAvailable(capabilities, name) {
    return Array.isArray(capabilities)
        && capabilities.some((item) => item && item.name === name && item.available === true);
}

function renderControlResult(result) {
    const tone = result.accepted ? 'accepted' : 'rejected';
    return `
        <div class="office-control-result tone-${escapeHtml(tone)}">
            <strong>${escapeHtml(result.status || result.phase || 'unknown')}</strong>
            <span>${escapeHtml(result.detail || result.message || '')}</span>
            ${Array.isArray(result.supported_actions) && result.supported_actions.length
                ? `<small>supported: ${escapeHtml(result.supported_actions.join(', '))}</small>`
                : ''}
            ${result.session_id ? `<small>${escapeHtml(result.session_id)}</small>` : ''}
            ${result.event_ref || result.event_id ? `<small>event_ref: ${escapeHtml(result.event_ref || result.event_id)}</small>` : ''}
            ${result.process_ref ? `<small>process_ref: ${escapeHtml(result.process_ref)}</small>` : ''}
            ${result.last_event_time || result.timestamp_ms ? `<small>last_event_time: ${escapeHtml(formatTime(result.last_event_time || result.timestamp_ms))}</small>` : ''}
            ${result.job_id || result.jobId ? `<small>job: ${escapeHtml(result.job_id || result.jobId)}</small>` : ''}
        </div>
    `;
}

function normalizeActionName(action) {
    if (!action) return null;
    if (typeof action === 'string') return action;
    if (typeof action === 'object') {
        if (action.available === false) return null;
        return action.name || action.action || null;
    }
    return String(action);
}

function visibleSupportedActions(entity) {
    const actions = Array.isArray(entity.supportedActions) ? entity.supportedActions : [];
    const visible = actions.filter((action) => {
        if (action === 'capture_uia') {
            return entity.id === 'windows-uia' && capabilityAvailable(entity.capabilities, 'capture_uia_snapshot');
        }
        return action === 'summon' || action === 'install' || action === 'cancel';
    });
    if (
        entity.id === 'windows-uia'
        && capabilityAvailable(entity.capabilities, 'capture_uia_snapshot')
        && !visible.includes('capture_uia')
    ) {
        visible.push('capture_uia');
    }
    return visible;
}

function normalizeInstallJobs(jobs) {
    return Array.isArray(jobs) ? jobs : [];
}

function normalizeEventRefs(events) {
    if (!Array.isArray(events)) return [];
    return events.map((event) => event?.event_ref || event?.event_id || event?.id).filter(Boolean);
}

function normalizeLogRefs(source) {
    return [
        source?.job_log_ref,
        source?.log_ref,
        source?.stdout_ref,
        source?.stderr_ref,
        source?.policy_log_ref
    ].filter(Boolean);
}

function normalizedManifest(entity) {
    const manifest = entity.installManifest || {};
    const official = entity.officialSource || {};
    return {
        sourceKind: manifest.source_kind || manifest.sourceKind || official.source_kind || manifest.mode || '未返回',
        sourceUrl: manifest.source_url || manifest.sourceUrl || manifest.manual_url || official.source_ref || '未返回',
        publisher: manifest.publisher || entity.publisher || '未返回',
        license: manifest.license_ref || manifest.license || entity.license || '未返回',
        version: manifest.version || entity.version || '未返回',
        expectedHash: manifest.expected_hash || manifest.expectedHash || manifest.sha256 || manifest.hash || '未返回',
        commandPreview: manifest.command_preview || manifest.commandPreview || manifest.command || '后端未返回命令预览',
        requiresAdmin: Boolean(manifest.requires_admin ?? manifest.requiresAdmin),
        installRoot: manifest.install_root || manifest.installRoot || '未返回',
        risk: manifest.risk || manifest.risk_status || entity.risk || '未返回',
        logRefs: [
            manifest.job_log_ref,
            manifest.log_ref,
            manifest.policy_log_ref,
            ...entity.logRefs
        ].filter(Boolean).join(' / ') || '未返回'
    };
}

function policyLabel(entity, manifest) {
    if (entity.policyStatus === true) return 'verified';
    if (entity.policyStatus === false) return 'source policy not verified';
    return manifest.sourceUrl === 'source verification pending' ? 'source policy pending' : (entity.policyStatus || '未返回');
}

function getJobId(job) {
    return job?.job_id || job?.jobId || job?.id || null;
}

function getJobPhase(job) {
    return String(job?.phase || job?.status || '').toLowerCase();
}

function isInstallConfirmPhase(job) {
    return INSTALL_CONFIRM_PHASES.has(getJobPhase(job));
}

async function invokeOptionalInstallJobCommand(command, jobId) {
    try {
        return await invoke(command, { jobId, job_id: jobId });
    } catch (err) {
        return {
            accepted: false,
            status: 'command_unavailable',
            detail: `${command}: ${String(err && err.message ? err.message : err)}`,
            job_id: jobId
        };
    }
}

function renderEntityRefs(entity) {
    if (!entity.eventRef && !entity.processRef && !entity.artifactRef && !entity.session) return '';
    return `
        <section class="office-side-card office-ref-card">
            <div class="office-side-card-title">Event Refs</div>
            <dl class="office-kv">
                <div><dt>event_ref</dt><dd>${escapeHtml(entity.eventRef || '未返回')}</dd></div>
                <div><dt>process_ref</dt><dd>${escapeHtml(entity.processRef || '未返回')}</dd></div>
                <div><dt>session_id</dt><dd>${escapeHtml(entity.session || '未返回')}</dd></div>
                <div><dt>artifact_ref</dt><dd>${escapeHtml(entity.artifactRef || '未返回')}</dd></div>
                <div><dt>last_event_time</dt><dd>${escapeHtml(formatTime(entity.lastEventAt))}</dd></div>
            </dl>
        </section>
    `;
}
