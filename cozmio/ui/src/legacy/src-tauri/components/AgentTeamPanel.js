const tauriCore = window.__TAURI__ && window.__TAURI__.core;
const invoke = tauriCore && tauriCore.invoke ? tauriCore.invoke : async () => null;

const FALLBACK_AGENT_KEYS = ['recall_agent', 'memory_curator'];

export function createAgentTeamPanel() {
    const panel = document.createElement('div');
    panel.id = 'panel-agent-team';
    panel.className = 'content-panel agent-team-panel';
    panel.innerHTML = renderShell({
        loadStatus: 'pending',
        configPath: '-',
        agentKeys: [],
        cards: [],
        notices: ['pending: get_runtime_config / get_runtime_config_path']
    });
    panel.addEventListener('click', (event) => {
        const button = event.target.closest('[data-action="refresh-agent-team"]');
        if (!button) return;
        loadAgentTeamPanel(panel).catch((err) => {
            renderAgentTeamError(panel, 'loadAgentTeamPanel', err);
        });
    });
    return panel;
}

export async function loadAgentTeamPanel(panel) {
    if (!panel) return;
    panel.innerHTML = renderShell({
        loadStatus: 'loading',
        configPath: panel.__agentTeamConfigPath || '-',
        agentKeys: panel.__agentTeamKeys || [],
        cards: panel.__agentTeamCards || [],
        notices: ['running: get_runtime_config / get_runtime_config_path']
    });

    const [configResult, pathResult] = await Promise.allSettled([
        invoke('get_runtime_config'),
        invoke('get_runtime_config_path')
    ]);

    const rootConfig = configResult.status === 'fulfilled' ? configResult.value : null;
    const configPath = pathResult.status === 'fulfilled'
        ? formatValue(pathResult.value)
        : `get_runtime_config_path failed: ${errorMessage(pathResult.reason)}`;
    const agentKeys = agentKeysFromConfig(rootConfig);
    const notices = [];

    if (configResult.status === 'rejected') {
        notices.push(`get_runtime_config failed: ${errorMessage(configResult.reason)}`);
    } else if (!agentKeys.length) {
        notices.push('root.agents.routes empty; fallback diagnostic keys used');
    } else {
        notices.push(`get_runtime_config loaded: ${agentKeys.length} route bindings`);
    }

    if (pathResult.status === 'rejected') {
        notices.push(`get_runtime_config_path failed: ${errorMessage(pathResult.reason)}`);
    }

    const keysForCards = agentKeys.length ? agentKeys : FALLBACK_AGENT_KEYS;
    const snapshotResults = await Promise.allSettled(keysForCards.map((agentKey) => (
        invoke('get_agent_route_snapshot', { agentKey })
    )));

    const cards = keysForCards.map((agentKey, index) => {
        const result = snapshotResults[index];
        if (result.status === 'fulfilled' && result.value) {
            return normalizeSnapshot(result.value, configPath);
        }
        return normalizeSnapshot({
            agent_key: agentKey,
            route_key: null,
            status: 'red',
            source: 'command_error',
            provider_key: null,
            provider_type: null,
            model: null,
            timeout_secs: null,
            diagnostics: [{
                level: 'red',
                code: 'get_agent_route_snapshot',
                message: `get_agent_route_snapshot failed: ${errorMessage(result.reason)}`
            }]
        }, configPath);
    });

    panel.__agentTeamConfigPath = configPath;
    panel.__agentTeamKeys = keysForCards;
    panel.__agentTeamCards = cards;
    panel.innerHTML = renderShell({
        loadStatus: configResult.status === 'fulfilled' ? 'loaded' : 'partial',
        configPath,
        agentKeys: keysForCards,
        cards,
        notices
    });
}

function renderAgentTeamError(panel, commandName, err) {
    const cards = FALLBACK_AGENT_KEYS.map((agentKey) => normalizeSnapshot({
        agent_key: agentKey,
        route_key: null,
        status: 'red',
        source: 'panel_error',
        provider_key: null,
        provider_type: null,
        model: null,
        timeout_secs: null,
        diagnostics: [{
            level: 'red',
            code: commandName,
            message: `${commandName} failed: ${errorMessage(err)}`
        }]
    }, panel.__agentTeamConfigPath || '-'));
    panel.innerHTML = renderShell({
        loadStatus: 'error',
        configPath: panel.__agentTeamConfigPath || '-',
        agentKeys: FALLBACK_AGENT_KEYS,
        cards,
        notices: [`${commandName} failed: ${errorMessage(err)}`]
    });
}

function renderShell({ loadStatus, configPath, agentKeys, cards, notices }) {
    return `
        <div class="agent-team-topbar">
            <div>
                <div class="panel-title">Agent Team</div>
                <div class="section-subtitle">route/config diagnostics only; no team runner is registered here</div>
            </div>
            <button class="btn btn-secondary" type="button" data-action="refresh-agent-team">刷新</button>
        </div>
        <div class="settings-summary-grid agent-team-summary">
            <div class="settings-summary-card">
                <div class="section-title">Root Config</div>
                <div class="settings-summary-value">${escapeHtml(loadStatus || '-')}</div>
                <div class="section-subtitle">command=get_runtime_config</div>
            </div>
            <div class="settings-summary-card">
                <div class="section-title">Agent Routes</div>
                <div class="settings-summary-value">${escapeHtml(String((agentKeys || []).length))}</div>
                <div class="section-subtitle">source=root.agents.routes</div>
            </div>
            <div class="settings-summary-card">
                <div class="section-title">Config Path</div>
                <div class="settings-summary-value agent-team-path">${escapeHtml(configPath || '-')}</div>
                <div class="section-subtitle">command=get_runtime_config_path</div>
            </div>
        </div>
        ${renderNotices(notices)}
        <div class="agent-team-notices agent-team-capability-gap">
            <div>disabled: this surface reads route snapshots and config paths only.</div>
            <div>missing runtime consumer: team run, auto assignment, shared transcript, and artifact ledger.</div>
        </div>
        <div class="agent-team-grid">
            ${(cards || []).length
                ? cards.map(renderAgentCard).join('')
                : renderEmptyCard(configPath)}
        </div>
    `;
}

function renderNotices(notices) {
    const rows = (notices || []).filter(Boolean);
    if (!rows.length) return '';
    return `
        <div class="agent-team-notices">
            ${rows.map((notice) => `<div>${escapeHtml(notice)}</div>`).join('')}
        </div>
    `;
}

function renderEmptyCard(configPath) {
    const card = normalizeSnapshot({
        agent_key: 'recall_agent',
        route_key: null,
        status: 'red',
        source: 'missing_agent_keys',
        diagnostics: [{
            level: 'red',
            code: 'missing_agent_keys',
            message: 'root.agents.routes returned no keys and fallback keys were unavailable'
        }]
    }, configPath || '-');
    return renderAgentCard(card);
}

function renderAgentCard(card) {
    return `
        <section class="agent-team-card tone-${escapeAttr(card.statusTone)}">
            <div class="agent-team-card-header">
                <div>
                    <div class="section-title">Agent Key</div>
                    <div class="agent-team-card-title">${escapeHtml(card.agentKey)}</div>
                </div>
                <span class="agent-team-status">${escapeHtml(card.status)}</span>
            </div>
            <div class="agent-team-facts">
                ${factRow('route key', card.routeKey)}
                ${factRow('status', card.status)}
                ${factRow('source', card.source)}
                ${factRow('provider', card.provider)}
                ${factRow('model', card.model)}
                ${factRow('timeout', card.timeout)}
                ${factRow('config path', card.configPath)}
            </div>
            <details class="agent-team-diagnostics" open>
                <summary>diagnostics</summary>
                <div>
                    ${card.diagnostics.length
                        ? card.diagnostics.map((item) => `<div>${escapeHtml(item)}</div>`).join('')
                        : '<div>none</div>'}
                </div>
            </details>
        </section>
    `;
}

function factRow(label, value) {
    return `
        <div class="agent-team-fact-row">
            <span>${escapeHtml(label)}</span>
            <strong>${escapeHtml(formatValue(value))}</strong>
        </div>
    `;
}

function normalizeSnapshot(snapshot, configPath) {
    const diagnostics = Array.isArray(snapshot?.diagnostics)
        ? snapshot.diagnostics.map(formatDiagnostic).filter(Boolean)
        : [];
    const providerParts = [snapshot?.provider_key, snapshot?.provider_type]
        .map(formatValue)
        .filter((value) => value && value !== '-');
    const timeout = snapshot?.timeout_secs == null
        ? '-'
        : `${snapshot.timeout_secs}s`;
    const status = formatValue(snapshot?.status || 'red').toLowerCase();

    if (!diagnostics.length && status !== 'green') {
        diagnostics.push(`status=${status}; get_agent_route_snapshot returned no diagnostics`);
    }

    return {
        agentKey: formatValue(snapshot?.agent_key),
        routeKey: formatValue(snapshot?.route_key),
        status,
        statusTone: status === 'green' ? 'green' : (status === 'amber' ? 'amber' : 'red'),
        source: formatValue(snapshot?.source),
        provider: providerParts.length ? providerParts.join(' / ') : '-',
        model: formatValue(snapshot?.model),
        timeout,
        diagnostics,
        configPath: formatValue(configPath)
    };
}

function agentKeysFromConfig(rootConfig) {
    const routes = rootConfig?.agents?.routes;
    if (!routes || typeof routes !== 'object') return [];
    return Object.keys(routes)
        .map((key) => String(key || '').trim())
        .filter(Boolean)
        .sort((a, b) => a.localeCompare(b));
}

function formatDiagnostic(diagnostic) {
    if (diagnostic == null) return '';
    if (typeof diagnostic === 'string') return diagnostic;
    const parts = [
        diagnostic.level ? `level=${diagnostic.level}` : '',
        diagnostic.code ? `code=${diagnostic.code}` : '',
        diagnostic.message || diagnostic.detail || ''
    ].filter(Boolean);
    return parts.join(' / ');
}

function formatValue(value) {
    if (value === null || value === undefined || value === '') return '-';
    return String(value);
}

function errorMessage(err) {
    if (typeof err === 'string') return err;
    if (err && err.message) return err.message;
    return String(err || 'unknown error');
}

function escapeHtml(value) {
    const div = document.createElement('div');
    div.textContent = value == null ? '' : String(value);
    return div.innerHTML;
}

function escapeAttr(value) {
    return String(value || '').replace(/[^a-z0-9_-]/gi, '');
}
