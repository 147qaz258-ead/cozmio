export function createRecallThreadRail({ onNewThread } = {}) {
    const rail = document.createElement('aside');
    rail.className = 'recall-thread-rail';
    rail.__threadRailState = {
        currentSession: null,
        turns: [],
        runs: []
    };
    rail.innerHTML = `
        <div class="thread-rail-header">
            <div>
                <div class="thread-rail-kicker">Recall</div>
                <div class="thread-rail-title">线程</div>
            </div>
            <button class="thread-new-btn" type="button" title="New thread">＋</button>
        </div>
        <div class="thread-rail-body"></div>
    `;
    rail.querySelector('.thread-new-btn')?.addEventListener('click', () => {
        if (typeof onNewThread === 'function') onNewThread();
    });
    renderRecallThreadRail(rail);
    return rail;
}

export function applyRecallThreadRailEvent(rail, name, payload = {}) {
    const state = rail.__threadRailState;
    if (!state) return;

    if (name === 'thread_reset') {
        state.turns = [];
        state.runs = [];
    } else if (name === 'session_changed') {
        state.currentSession = payload.sessionId || null;
    } else if (name === 'turn_created') {
        state.turns.unshift({
            question: payload.question || '',
            turnId: payload.turnId || '',
            runId: payload.runId || '',
            ts: Date.now()
        });
        state.turns = state.turns.slice(0, 16);
    } else if (name === 'run_state' || name === 'run_finished') {
        recordRun(state, payload);
    }

    renderRecallThreadRail(rail);
}

function recordRun(state, payload) {
    const runId = payload.runId || payload.turnId || payload.requestId || '';
    if (!runId) return;
    const existing = state.runs.find((item) => item.runId === runId);
    if (existing) {
        existing.status = payload.status || existing.status;
        existing.updatedAt = Date.now();
        return;
    }
    state.runs.unshift({
        runId,
        status: payload.status || 'running',
        updatedAt: Date.now()
    });
    state.runs = state.runs.slice(0, 12);
}

function renderRecallThreadRail(rail) {
    const state = rail.__threadRailState || {};
    const body = rail.querySelector('.thread-rail-body');
    if (!body) return;
    const session = state.currentSession || 'waiting for session';
    const turns = state.turns || [];
    const runs = state.runs || [];

    body.innerHTML = `
        <section class="thread-card thread-current">
            <div class="thread-card-label">Current Thread</div>
            <div class="thread-session-id">${escapeHtml(shortId(session))}</div>
            <div class="thread-card-meta">${escapeHtml(session)}</div>
        </section>
        <section class="thread-card">
            <div class="thread-card-label">Turns</div>
            <div class="thread-list">
                ${turns.length ? turns.map(renderTurn).join('') : '<div class="thread-empty">no turns yet</div>'}
            </div>
        </section>
        <section class="thread-card">
            <div class="thread-card-label">Runs</div>
            <div class="thread-list">
                ${runs.length ? runs.map(renderRun).join('') : '<div class="thread-empty">no run state yet</div>'}
            </div>
        </section>
    `;
}

function renderTurn(turn) {
    return `
        <div class="thread-row">
            <div class="thread-row-title">${escapeHtml(turn.question || '(empty)')}</div>
            <div class="thread-row-meta">${escapeHtml(shortId(turn.turnId || turn.runId))}</div>
        </div>
    `;
}

function renderRun(run) {
    return `
        <div class="thread-row">
            <div class="thread-row-title">${escapeHtml(run.status || 'unknown')}</div>
            <div class="thread-row-meta">${escapeHtml(shortId(run.runId))}</div>
        </div>
    `;
}

function shortId(value) {
    const text = String(value || '');
    if (text.length <= 18) return text;
    return `${text.slice(0, 8)}…${text.slice(-6)}`;
}

function escapeHtml(text) {
    const div = document.createElement('div');
    div.textContent = text == null ? '' : String(text);
    return div.innerHTML;
}
