const tauriCore = window.__TAURI__ && window.__TAURI__.core;
const invoke = tauriCore && tauriCore.invoke ? tauriCore.invoke : async () => null;

export function createRecallRightRail() {
    const rail = document.createElement('aside');
    rail.className = 'right-rail recall-right-rail';
    rail.innerHTML = `
        <div class="right-rail-header">
            <div>
                <div class="right-rail-kicker">Evidence</div>
                <div class="right-rail-title">运行证据</div>
            </div>
            <button class="right-rail-toggle" type="button" aria-label="toggle evidence rail">⌄</button>
        </div>
        <div class="right-rail-body"></div>
    `;
    rail.__rightRailState = createRightRailState();
    rail.querySelector('.right-rail-toggle')?.addEventListener('click', () => {
        rail.classList.toggle('is-collapsed');
    });
    renderRecallRightRail(rail);
    return rail;
}

export function createRightRailState() {
    return {
        route: {
            tone: 'pending',
            rows: [],
            diagnostics: ['等待 route snapshot']
        },
        world: {
            tone: 'pending',
            rows: [],
            diagnostics: ['等待 world freshness / diagnostics surface']
        },
        tools: [],
        evidenceRefs: [],
        canonicalEvents: [],
        subagents: [],
        runs: [],
        errors: [],
        previewRef: null,
        artifactPreview: null,
        artifactLoading: false,
        activeRun: null,
        currentSession: null,
        chunkKeys: new Set(),
        evidenceKeys: new Set(),
        contextSurfaces: {
            tone: 'pending',
            rows: [],
            diagnostics: ['等待 context surface 刷新']
        },
        readFiles: [],
        writeResults: [],
        memoryActivity: [],
        readFileKeys: new Set(),
        writeFileKeys: new Set()
    };
}

export async function refreshRecallRightRailDiagnostics(rail) {
    const state = getState(rail);
    await Promise.all([
        refreshRouteDiagnostics(state),
        refreshWorldDiagnostics(state),
        refreshContextSurfaces(state)
    ]);
    renderRecallRightRail(rail);
}

export function applyRecallRightRailEvent(rail, name, payload = {}) {
    const state = getState(rail);

    if (name === 'thread_reset') {
        const preserved = {
            route: state.route,
            world: state.world,
            currentSession: state.currentSession
        };
        rail.__rightRailState = createRightRailState();
        Object.assign(rail.__rightRailState, preserved);
        renderRecallRightRail(rail);
        return;
    }

    if (name === 'session_changed') {
        state.currentSession = payload.sessionId || null;
    } else if (name === 'turn_created') {
        state.activeRun = {
            runId: payload.runId || '',
            requestId: payload.requestId || '',
            turnId: payload.turnId || '',
            question: payload.question || '',
            status: 'started',
            ts: Date.now()
        };
        state.runs.unshift(state.activeRun);
        state.runs = state.runs.slice(0, 12);
    } else if (name === 'run_state') {
        updateActiveRun(state, payload.status || 'state', payload);
    } else if (name === 'runtime_events') {
        for (const event of payload.events || []) {
            ingestRuntimeEvent(state, event);
        }
    } else if (name === 'chunks') {
        for (const chunk of payload.chunks || []) {
            ingestChunk(state, chunk);
        }
    } else if (name === 'run_finished') {
        updateActiveRun(state, payload.status || 'finished', payload);
        ingestReplyEvidenceRefs(state, payload.reply);
        if (payload.reply && payload.reply.no_evidence_warning === true) {
            addError(state, 'no_evidence_warning', 'reply.no_evidence_warning=true');
        }
    } else if (name === 'run_error') {
        addError(state, 'error', payload.raw || '');
        updateActiveRun(state, 'error', payload);
    }

    renderRecallRightRail(rail);
}

function getState(rail) {
    if (!rail.__rightRailState) rail.__rightRailState = createRightRailState();
    return rail.__rightRailState;
}

async function refreshRouteDiagnostics(state) {
    try {
        const snapshot = await invoke('get_agent_route_snapshot', { agentKey: 'recall_agent' });
        state.route = routeModelFromSnapshot(snapshot || {});
    } catch (err) {
        state.route = {
            tone: 'missing',
            rows: [
                ['agent', 'recall_agent'],
                ['status', 'red']
            ],
            diagnostics: [`missing: get_agent_route_snapshot failed: ${stringifyErr(err)}`]
        };
    }
}

async function refreshWorldDiagnostics(state) {
    try {
        const status = await invoke('worldbench_status');
        state.world = worldModelFromWorldbenchStatus(status || {});
    } catch (err) {
        state.world = {
            tone: 'missing',
            rows: [
                ['command', 'worldbench_status'],
                ['status', 'unavailable']
            ],
            diagnostics: [`missing: world diagnostics command failed: ${stringifyErr(err)}`]
        };
    }
}

async function refreshContextSurfaces(state) {
    try {
        const status = await invoke('worldbench_status') || {};
        const rows = [];
        const diagnostics = [];
        rows.push(['worldbench artifact root', status.latest_artifact_root || '-']);
        rows.push(['manifest', status.manifest_exists === true ? 'present' : 'missing']);
        rows.push(['latest run', status.latest_run_id || '-']);
        if (!status.manifest_exists) diagnostics.push('worldbench replay manifest is missing');
        state.contextSurfaces = {
            tone: status.manifest_exists === true ? 'diagnostic' : 'missing',
            rows,
            diagnostics
        };
    } catch (err) {
        state.contextSurfaces = {
            tone: 'missing',
            rows: [['status', 'unavailable']],
            diagnostics: [`context surfaces unavailable: ${stringifyErr(err)}`]
        };
    }
}

function routeModelFromSnapshot(snapshot) {
    const status = String(snapshot.status || 'red').toLowerCase();
    const diagnostics = Array.isArray(snapshot.diagnostics)
        ? snapshot.diagnostics
            .map((diagnostic) => {
                const level = diagnostic && diagnostic.level ? `${diagnostic.level}: ` : '';
                const code = diagnostic && diagnostic.code ? `${diagnostic.code} - ` : '';
                const message = (diagnostic && (diagnostic.message || diagnostic.detail)) || '';
                return `${level}${code}${message}`.trim();
            })
            .filter(Boolean)
        : [];
    if (!diagnostics.length && status !== 'green') {
        diagnostics.push(`missing: recall_agent route snapshot status is ${status}`);
    }
    return {
        tone: status === 'green' ? 'diagnostic' : (status === 'amber' ? 'stale' : 'missing'),
        rows: [
            ['agent', snapshot.agent_key || 'recall_agent'],
            ['status', snapshot.status || 'red'],
            ['source', snapshot.source || 'unknown'],
            ['route', snapshot.route_key || 'missing'],
            ['provider', snapshot.provider_key || 'missing'],
            ['type', snapshot.provider_type || 'missing'],
            ['model', snapshot.model || 'missing'],
            ['timeout', snapshot.timeout_secs ? `${snapshot.timeout_secs}s` : 'missing'],
            ['endpoint', snapshot.endpoint || 'missing']
        ],
        diagnostics
    };
}

function worldModelFromWorldbenchStatus(status) {
    const diagnostics = [];
    if (!status.manifest_exists) diagnostics.push('worldbench replay manifest is missing');
    return {
        tone: status.manifest_exists ? 'diagnostic' : 'missing',
        rows: [
            ['artifact root', status.latest_artifact_root || '-'],
            ['manifest', status.manifest_exists ? 'present' : 'missing'],
            ['latest run', status.latest_run_id || '-'],
            ['server', status.server_url || '-']
        ],
        diagnostics
    };
}

function ingestRuntimeEvent(state, event) {
    if (!event || typeof event !== 'object') return;
    addCanonicalEvent(state, event);
    const run = state.activeRun || {
        runId: '',
        requestId: event.request_id || '',
        turnId: event.turn_id || '',
        status: 'runtime_event',
        ts: Date.now()
    };
    run.requestId = run.requestId || event.request_id || '';
    run.turnId = run.turnId || event.turn_id || '';
    run.status = event.kind || run.status;
    run.lastEventAt = event.ts_ms || Date.now();
    state.activeRun = run;
    if (!state.runs.includes(run)) state.runs.unshift(run);

    const kind = String(event.kind || '');
    if (kind === 'tool_call_started') {
        addTool(state, {
            name: event.data && event.data.tool_name,
            status: 'started',
            step: event.step,
            source: 'runtime_event'
        });
    } else if (kind === 'tool_call_returned') {
        markToolReturned(state, event.data && event.data.tool_name, {
            step: event.step,
            ok: event.data && event.data.ok,
            elapsedMs: event.data && event.data.elapsed_ms,
            responseBytes: event.data && event.data.response_bytes
        });
    } else if (kind === 'subagent_started') {
        upsertSubagent(state, {
            agentId: event.data && event.data.agent_id,
            directive: event.data && event.data.directive,
            status: 'running',
            source: 'runtime_event'
        });
    } else if (kind === 'subagent_completed') {
        upsertSubagent(state, {
            agentId: event.data && event.data.agent_id,
            status: event.data && event.data.success === false ? 'failed' : 'completed',
            success: event.data && event.data.success,
            stepsUsed: event.data && event.data.steps_used,
            source: 'runtime_event'
        });
    } else if (kind === 'task_output_path') {
        const data = event.data || {};
        upsertSubagent(state, {
            agentId: data.agent_id,
            taskId: data.task_id,
            outputPath: data.output_path,
            source: 'runtime_event'
        });
        addEvidenceRef(state, data.output_path || '', 'task_output_path');
    } else if (kind.includes('error')) {
        addError(state, kind, JSON.stringify(event.data || {}));
    }
}

function addCanonicalEvent(state, event) {
    state.canonicalEvents.unshift({
        kind: String(event.kind || ''),
        step: event.step,
        tsMs: event.ts_ms,
        data: event.data || {}
    });
    state.canonicalEvents = state.canonicalEvents.slice(0, 24);
}

function ingestChunk(state, chunk) {
    if (!chunk || typeof chunk !== 'object') return;
    const key = stableChunkKey(chunk);
    if (state.chunkKeys.has(key)) return;
    state.chunkKeys.add(key);

    const kind = String(chunk.kind || '');
    if (kind === 'tool_call_started') {
        addTool(state, {
            name: chunk.name || '',
            status: 'started',
            argsText: chunk.args_json || '',
            args: parseJsonSafe(chunk.args_json),
            source: 'raw_chunk'
        });
        collectRefs(state, chunk.args_json || '', 'tool_args');
    } else if (kind === 'tool_call_returned') {
        const parsed = parseJsonSafe(chunk.response_json);
        const output = parsed && typeof parsed === 'object' ? String(parsed.output || '') : String(chunk.response_json || '');
        markToolReturned(state, chunk.name || '', {
            responseText: output,
            responseJson: chunk.response_json || '',
            refs: collectRefs(state, `${chunk.response_json || ''}\n${output}`, 'tool_result')
        });
        const agentPayload = extractAgentToolPayload(chunk.name, parsed);
        if (agentPayload) ingestAgentToolResult(state, agentPayload);
        ingestFileActivity(state, chunk.name || '', parsed, chunk.args_json);
    } else if (kind === 'content_delta' || kind === 'thinking_delta') {
        collectRefs(state, chunk.raw || '', kind);
    } else if (kind === 'subagent_started') {
        upsertSubagent(state, {
            agentId: chunk.agent_id || '',
            directive: chunk.directive || '',
            status: 'running',
            source: 'raw_chunk'
        });
    } else if (kind === 'subagent_completed') {
        upsertSubagent(state, {
            agentId: chunk.agent_id || '',
            status: chunk.success === false ? 'failed' : 'completed',
            success: chunk.success,
            stepsUsed: chunk.steps_used,
            source: 'raw_chunk'
        });
    } else if (kind === 'task_output_path') {
        upsertSubagent(state, {
            agentId: chunk.agent_id || '',
            taskId: chunk.task_id || '',
            outputPath: chunk.output_path || '',
            source: 'raw_chunk'
        });
        addEvidenceRef(state, chunk.output_path || '', 'task_output_path');
    } else if (kind === 'error') {
        addError(state, chunk.error_kind || 'error', chunk.raw || '');
    }
}

function ingestReplyEvidenceRefs(state, reply) {
    if (!reply || typeof reply !== 'object') return;
    const refs = Array.isArray(reply.evidence_refs)
        ? reply.evidence_refs
        : (Array.isArray(reply.evidenceRefs) ? reply.evidenceRefs : []);
    for (const item of refs) {
        if (typeof item === 'string') {
            addEvidenceRef(state, item, 'reply.evidence_refs');
        } else if (item && typeof item === 'object') {
            addEvidenceRef(
                state,
                item.source_ref || item.sourceRef || item.path || item.display_path || JSON.stringify(item),
                'reply.evidence_refs'
            );
        }
    }
}

function addTool(state, entry) {
    const tool = {
        id: `${Date.now()}-${state.tools.length}`,
        name: entry.name || 'unknown',
        status: entry.status || 'started',
        argsText: entry.argsText || '',
        args: entry.args || null,
        step: entry.step,
        source: entry.source || '',
        ts: Date.now()
    };
    state.tools.unshift(tool);
    state.tools = state.tools.slice(0, 24);
    return tool;
}

function markToolReturned(state, name, patch) {
    const tool = state.tools.find((item) => item.name === name && item.status !== 'returned') ||
        addTool(state, { name, status: 'returned' });
    Object.assign(tool, patch, { status: 'returned', returnedAt: Date.now() });
    return tool;
}

function ingestAgentToolResult(state, payload) {
    if (!payload || typeof payload !== 'object') return;
    const patch = {
        agentId: payload.agent_id || payload.agentId || '',
        taskId: payload.task_id || payload.taskId || '',
        directive: payload.directive || '',
        status: payload.status || (payload.success === false ? 'failed' : 'completed'),
        success: payload.success,
        stepsUsed: payload.steps_used ?? payload.stepsUsed,
        outputPath: payload.output_path || payload.outputPath || '',
        transcriptPath: payload.transcript_path || payload.transcriptPath || '',
        finalText: payload.final_text || payload.finalText || '',
        error: payload.error || '',
        source: 'agent_tool_result'
    };
    upsertSubagent(state, patch);
    if (patch.outputPath) addEvidenceRef(state, patch.outputPath, 'agent.output_path');
    if (patch.transcriptPath) addEvidenceRef(state, patch.transcriptPath, 'agent.transcript_path');
}

function upsertSubagent(state, patch) {
    const agentId = String(patch.agentId || '').trim();
    const taskId = String(patch.taskId || '').trim();
    if (!agentId && !taskId) return null;
    const item = state.subagents.find((entry) =>
        (agentId && entry.agentId === agentId) || (taskId && entry.taskId === taskId)
    ) || {
        agentId,
        taskId,
        status: 'running',
        directive: '',
        source: '',
        ts: Date.now()
    };
    Object.assign(item, {
        ...patch,
        agentId: agentId || item.agentId,
        taskId: taskId || item.taskId,
        updatedAt: Date.now()
    });
    if (!state.subagents.includes(item)) state.subagents.unshift(item);
    state.subagents = state.subagents.slice(0, 12);
    return item;
}

function collectRefs(state, text, source) {
    const refs = extractEvidenceRefs(text);
    for (const ref of refs) addEvidenceRef(state, ref, source);
    return refs;
}

function addEvidenceRef(state, ref, source) {
    const value = String(ref || '').trim();
    if (!value) return;
    const key = `${source}:${value}`;
    if (state.evidenceKeys.has(key)) return;
    state.evidenceKeys.add(key);
    state.evidenceRefs.unshift({ ref: value, source, ts: Date.now() });
    state.evidenceRefs = state.evidenceRefs.slice(0, 32);
}

function addError(state, kind, raw) {
    state.errors.unshift({
        kind: String(kind || 'error'),
        raw: String(raw || ''),
        ts: Date.now()
    });
    state.errors = state.errors.slice(0, 16);
}

function updateActiveRun(state, status, payload) {
    const run = state.activeRun || {
        runId: payload.runId || '',
        requestId: payload.requestId || '',
        turnId: payload.turnId || '',
        ts: Date.now()
    };
    run.status = status;
    run.runId = run.runId || payload.runId || '';
    run.requestId = run.requestId || payload.requestId || '';
    run.turnId = run.turnId || payload.turnId || '';
    run.updatedAt = Date.now();
    state.activeRun = run;
    if (!state.runs.includes(run)) state.runs.unshift(run);
}

function ingestFileActivity(state, toolName, parsed, argsJson) {
    const args = parseJsonSafe(argsJson);
    const isRead = ['read', 'grep', 'glob'].includes(toolName);
    const isWrite = toolName === 'write';
    if (!isRead && !isWrite) return;
    if (isRead) {
        const path = (args && args.path) || (parsed && parsed.path) || '';
        if (!path) return;
        const key = `read:${path}`;
        if (state.readFileKeys.has(key)) return;
        state.readFileKeys.add(key);
        state.readFiles.unshift({
            path,
            tool: toolName,
            lines: (parsed && parsed.lines) || (args && args.lines) || null,
            ts: Date.now()
        });
        state.readFiles = state.readFiles.slice(0, 24);
    }
    if (isWrite) {
        const path = (args && args.path) || '';
        if (!path) return;
        const key = `write:${path}`;
        if (state.writeFileKeys.has(key)) return;
        state.writeFileKeys.add(key);
        state.writeResults.unshift({
            path,
            mode: (args && args.mode) || 'overwrite',
            oldHash: (parsed && parsed.old_hash) || '',
            newHash: (parsed && parsed.new_hash) || '',
            auditPath: (parsed && parsed.audit_path) || '',
            ts: Date.now()
        });
        state.writeResults = state.writeResults.slice(0, 24);
    }
}

function renderContextSurfaces(model) {
    if (!model) return renderFactCard('Context Surfaces', { tone: 'pending', rows: [], diagnostics: ['等待 context surface 刷新'] });
    return renderFactCard('Context Surfaces', model);
}

function renderReadFiles(files) {
    const rows = files.length ? files.map((f, idx) => `
        <div class="rail-readfile-row" data-readfile-index="${idx}">
            <div class="rail-readfile-main">
                <span class="rail-readfile-path">${escapeHtml(f.path)}</span>
                <small>${escapeHtml(f.tool)}${f.lines ? ` · ${f.lines} lines` : ''}</small>
            </div>
        </div>
    `).join('') : `<div class="rail-diagnostic">等待文件读取</div>`;
    return `
        <section class="rail-card tone-${files.length ? 'diagnostic' : 'pending'}">
            <div class="rail-card-title">Read Files</div>
            <div class="rail-readfile-list">${rows}</div>
        </section>
    `;
}

function renderWriteResults(results) {
    const rows = results.length ? results.map((w, idx) => `
        <div class="rail-writeresult-row">
            <div class="rail-writeresult-main">
                <span class="rail-writeresult-path">${escapeHtml(w.path)}</span>
                <small>${escapeHtml(w.mode)}</small>
            </div>
            ${w.oldHash || w.newHash ? `<div class="rail-writeresult-meta"><small>${escapeHtml(w.oldHash || '-')} → ${escapeHtml(w.newHash || '-')}</small></div>` : ''}
            ${w.auditPath ? `<div class="rail-writeresult-audit"><small>audit: ${escapeHtml(w.auditPath)}</small></div>` : ''}
        </div>
    `).join('') : `<div class="rail-diagnostic">等待文件写入</div>`;
    return `
        <section class="rail-card tone-${results.length ? 'diagnostic' : 'pending'}">
            <div class="rail-card-title">Write Results</div>
            <div class="rail-writeresult-list">${rows}</div>
        </section>
    `;
}

function renderMemoryActivity(items) {
    const rows = items.length ? items.map((m) => `
        <div class="rail-memory-row">
            <div class="rail-memory-main">
                <span>${escapeHtml(m.kind || 'memory')}</span>
                <small>${escapeHtml(m.source || '')}</small>
            </div>
            ${m.auditPath ? `<div class="rail-memory-audit"><small>audit: ${escapeHtml(m.auditPath)}</small></div>` : ''}
        </div>
    `).join('') : `<div class="rail-diagnostic">等待 memory activity event</div>`;
    return `
        <section class="rail-card tone-${items.length ? 'diagnostic' : 'pending'}">
            <div class="rail-card-title">Memory Activity</div>
            <div class="rail-memory-list">${rows}</div>
        </section>
    `;
}

function renderRecallRightRail(rail) {
    const state = getState(rail);
    const body = rail.querySelector('.right-rail-body');
    if (!body) return;
    body.innerHTML = [
        renderFactCard('Route Snapshot', state.route),
        renderFactCard('World Freshness', state.world),
        renderContextSurfaces(state.contextSurfaces),
        renderTools(state.tools),
        renderReadFiles(state.readFiles),
        renderWriteResults(state.writeResults),
        renderSubagents(state.subagents, state.artifactPreview, state.artifactLoading),
        renderMemoryActivity(state.memoryActivity),
        renderEvidence(state.evidenceRefs, state.previewRef),
        renderRuns(state.runs, state.errors)
    ].join('');

    for (const btn of body.querySelectorAll('[data-evidence-index]')) {
        btn.addEventListener('click', () => {
            const idx = Number(btn.getAttribute('data-evidence-index'));
            state.previewRef = state.evidenceRefs[idx] || null;
            renderRecallRightRail(rail);
        });
    }

    for (const btn of body.querySelectorAll('[data-agent-artifact-kind]')) {
        btn.addEventListener('click', async () => {
            const idx = Number(btn.getAttribute('data-agent-index'));
            const kind = btn.getAttribute('data-agent-artifact-kind') || '';
            const agent = state.subagents[idx];
            const path = kind === 'transcript' ? agent?.transcriptPath : agent?.outputPath;
            if (!path) return;
            state.artifactLoading = true;
            state.artifactPreview = {
                path,
                kind,
                content: ''
            };
            renderRecallRightRail(rail);
            try {
                const preview = await invoke('recall_read_agent_artifact', { path });
                state.artifactPreview = preview || { path, kind, content: '' };
            } catch (err) {
                state.artifactPreview = {
                    path,
                    kind: 'error',
                    content: stringifyErr(err)
                };
            } finally {
                state.artifactLoading = false;
                renderRecallRightRail(rail);
            }
        });
    }

    for (const row of body.querySelectorAll('[data-readfile-index]')) {
        row.addEventListener('click', async () => {
            const idx = Number(row.getAttribute('data-readfile-index'));
            const f = state.readFiles[idx];
            if (!f || !f.path) return;
            state.artifactLoading = true;
            state.artifactPreview = { path: f.path, kind: 'read', content: '' };
            renderRecallRightRail(rail);
            try {
                const preview = await invoke('recall_read_agent_artifact', { path: f.path });
                state.artifactPreview = preview || { path: f.path, kind: 'read', content: '' };
            } catch (err) {
                state.artifactPreview = { path: f.path, kind: 'error', content: stringifyErr(err) };
            } finally {
                state.artifactLoading = false;
                renderRecallRightRail(rail);
            }
        });
    }
}

function renderCanonicalEvents(events) {
    const rows = events.length ? events.slice(0, 8).map((event) => `
        <div class="rail-event-row">
            <div>
                <span>${escapeHtml(event.kind || 'event')}</span>
                <small>${escapeHtml(event.step == null ? '' : `step=${event.step}`)}</small>
            </div>
            <small>${escapeHtml(formatEventTime(event.tsMs))}</small>
        </div>
    `).join('') : `<div class="rail-diagnostic">等待 canonical runtime event</div>`;
    return `
        <section class="rail-card tone-${events.length ? 'diagnostic' : 'pending'}">
            <div class="rail-card-title">Canonical Events</div>
            <div class="rail-event-list">${rows}</div>
        </section>
    `;
}

function renderFactCard(title, model) {
    const tone = model && model.tone ? model.tone : 'missing';
    const rows = model && Array.isArray(model.rows) ? model.rows : [];
    const diagnostics = model && Array.isArray(model.diagnostics) ? model.diagnostics : [];
    return `
        <section class="rail-card tone-${escapeAttr(tone)}">
            <div class="rail-card-title">${escapeHtml(title)}</div>
            ${rows.length ? `<dl class="rail-kv">${rows.map(([k, v]) => `
                <div><dt>${escapeHtml(k)}</dt><dd>${escapeHtml(v)}</dd></div>
            `).join('')}</dl>` : ''}
            ${diagnostics.length ? `<div class="rail-diagnostics">${diagnostics.map((d) => `
                <div class="rail-diagnostic">${escapeHtml(d)}</div>
            `).join('')}</div>` : ''}
        </section>
    `;
}

function renderTools(tools) {
    const rows = tools.length ? tools.map((tool) => `
        <div class="rail-tool-row">
            <div class="rail-tool-main">
                <span class="rail-tool-name">${escapeHtml(tool.name)}</span>
                <span class="rail-tool-status">${escapeHtml(tool.status)}</span>
            </div>
            <div class="rail-tool-meta">${escapeHtml(toolSummary(tool))}</div>
        </div>
    `).join('') : `<div class="rail-diagnostic">等待本轮 tool call</div>`;
    return `
        <section class="rail-card tone-${tools.length ? 'diagnostic' : 'pending'}">
            <div class="rail-card-title">Tool Calls</div>
            <div class="rail-tool-list">${rows}</div>
        </section>
    `;
}

function renderSubagents(subagents, preview, loading) {
    const rows = subagents.length ? subagents.map((agent, idx) => `
        <div class="rail-subagent-row tone-${escapeAttr(subagentTone(agent))}">
            <div class="rail-subagent-head">
                <div>
                    <span>${escapeHtml(agent.agentId || agent.taskId || 'agent')}</span>
                    <small>${escapeHtml(agent.status || 'unknown')}</small>
                </div>
                <strong>${escapeHtml(agent.stepsUsed == null ? '-' : `${agent.stepsUsed} steps`)}</strong>
            </div>
            ${agent.directive ? `<div class="rail-subagent-directive">${escapeHtml(agent.directive)}</div>` : ''}
            ${agent.error ? `<div class="rail-subagent-error">${escapeHtml(agent.error)}</div>` : ''}
            <div class="rail-subagent-actions">
                ${agent.outputPath ? `<button type="button" data-agent-index="${idx}" data-agent-artifact-kind="output">Output</button>` : ''}
                ${agent.transcriptPath ? `<button type="button" data-agent-index="${idx}" data-agent-artifact-kind="transcript">Transcript</button>` : ''}
            </div>
        </div>
    `).join('') : `<div class="rail-diagnostic">等待 agent runtime</div>`;
    const previewBlock = preview ? `
        <div class="rail-artifact-preview">
            <div class="rail-artifact-head">
                <span>${escapeHtml(preview.kind || 'artifact')}</span>
                <small>${escapeHtml(loading ? 'loading' : artifactMeta(preview))}</small>
            </div>
            <code>${escapeHtml(preview.path || '')}</code>
            <pre>${escapeHtml(preview.content || '')}</pre>
        </div>
    ` : '';
    return `
        <section class="rail-card tone-${subagents.length ? 'diagnostic' : 'pending'}">
            <div class="rail-card-title">Subagents</div>
            <div class="rail-subagent-list">${rows}</div>
            ${previewBlock}
        </section>
    `;
}

function renderEvidence(refs, previewRef) {
    const list = refs.length ? refs.map((item, idx) => `
        <button class="rail-evidence-ref" type="button" data-evidence-index="${idx}">
            <span>${escapeHtml(item.ref)}</span>
            <small>${escapeHtml(item.source)}</small>
        </button>
    `).join('') : `<div class="rail-diagnostic">等待本轮 source ref</div>`;
    const preview = previewRef ? `
        <div class="rail-preview">
            <div class="rail-preview-title">Selected Ref</div>
            <pre>${escapeHtml(previewRef.ref)}</pre>
        </div>
    ` : '';
    return `
        <section class="rail-card tone-${refs.length ? 'diagnostic' : 'pending'}">
            <div class="rail-card-title">Evidence Refs</div>
            <div class="rail-evidence-list">${list}</div>
            ${preview}
        </section>
    `;
}

function renderRuns(runs, errors) {
    const runRows = runs.length ? runs.slice(0, 5).map((run) => `
        <div class="rail-run-row">
            <span>${escapeHtml(run.status || 'unknown')}</span>
            <small>${escapeHtml(shortId(run.runId || run.turnId || run.requestId))}</small>
        </div>
    `).join('') : `<div class="rail-diagnostic">等待 runtime event</div>`;
    const errorRows = errors.length ? errors.slice(0, 5).map((err) => `
        <div class="rail-error-row">
            <span>${escapeHtml(err.kind)}</span>
            <small>${escapeHtml(err.raw)}</small>
        </div>
    `).join('') : `<div class="rail-diagnostic">本轮尚无错误事件</div>`;
    return `
        <section class="rail-card tone-${errors.length ? 'missing' : runs.length ? 'diagnostic' : 'pending'}">
            <div class="rail-card-title">Run / Errors</div>
            <div class="rail-run-list">${runRows}</div>
            <div class="rail-error-list">${errorRows}</div>
        </section>
    `;
}

function extractEvidenceRefs(text) {
    const value = String(text || '');
    const refs = [];
    const patterns = [
        /\b(?:world|memory|workspace|skills)[/\\][\w./\\-]+(?::\d+(?::\d+)?)?/g,
        /path="([^"]+)"/g,
        /source_ref[s]?:\s*([^\n\r]+)/gi
    ];
    for (const pattern of patterns) {
        let match;
        while ((match = pattern.exec(value)) !== null) {
            refs.push(match[1] || match[0]);
        }
    }
    return refs.map((ref) => ref.replace(/[,\]\)]+$/g, '')).filter(Boolean);
}

function toolSummary(tool) {
    if (tool.responseText) return String(tool.responseText).slice(0, 140);
    if (tool.argsText) return String(tool.argsText).slice(0, 140);
    if (tool.elapsedMs != null) return `${tool.elapsedMs}ms`;
    return tool.source || '';
}

function subagentTone(agent) {
    if (agent.status === 'failed' || agent.success === false) return 'missing';
    if (agent.status === 'running' || agent.status === 'started') return 'stale';
    return 'diagnostic';
}

function artifactMeta(preview) {
    const parts = [];
    if (preview.bytes != null) parts.push(`${preview.bytes} bytes`);
    if (preview.truncated) parts.push('truncated');
    return parts.join(' · ');
}

function formatEventTime(value) {
    if (!value) return '';
    const date = new Date(Number(value));
    if (Number.isNaN(date.getTime())) return String(value);
    return date.toISOString().slice(11, 23);
}

function stableChunkKey(chunk) {
    return JSON.stringify([
        chunk.kind || '',
        chunk.name || '',
        chunk.args_json || '',
        chunk.response_json || '',
        chunk.raw || '',
        chunk.finish_reason || '',
        chunk.agent_id || '',
        chunk.task_id || '',
        chunk.output_path || '',
        chunk.directive || '',
        chunk.steps_used == null ? '' : String(chunk.steps_used)
    ]).slice(0, 12000);
}

function parseJsonSafe(text) {
    if (!text) return null;
    try { return JSON.parse(String(text)); } catch (_) { return null; }
}

function extractAgentToolPayload(name, parsed) {
    if (!parsed || typeof parsed !== 'object') return null;
    if (String(name || '') === 'agent' && (parsed.agent_id || parsed.agentId || parsed.output_path || parsed.transcript_path)) {
        return parsed;
    }
    if (parsed.agent_id || parsed.agentId) return parsed;
    const candidates = [parsed.output, parsed.body, parsed.content, parsed.result];
    for (const candidate of candidates) {
        if (!candidate) continue;
        const nested = typeof candidate === 'string' ? parseJsonSafe(candidate) : candidate;
        if (nested && typeof nested === 'object' && (nested.agent_id || nested.agentId || nested.output_path || nested.transcript_path)) {
            return nested;
        }
    }
    return null;
}

function shortId(value) {
    const text = String(value || '');
    if (!text) return '';
    return text.length > 12 ? `${text.slice(0, 6)}…${text.slice(-4)}` : text;
}

function stringifyErr(err) {
    return String(err && err.message ? err.message : err);
}

function escapeAttr(text) {
    return String(text || '').replace(/[^a-z0-9_-]/gi, '');
}

function escapeHtml(text) {
    const div = document.createElement('div');
    div.textContent = text == null ? '' : String(text);
    return div.innerHTML;
}
