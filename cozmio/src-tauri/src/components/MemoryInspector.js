const { invoke } = window.__TAURI__.core;

export function createMemoryInspector() {
    const panel = document.createElement('div');
    panel.id = 'panel-memory';
    panel.className = 'content-panel';
    panel.innerHTML = `
        <div class="panel-title">记忆</div>
        <div class="btn-group memory-toolbar">
            <button class="btn btn-primary" data-action="refresh-memory">刷新</button>
            <button class="btn btn-secondary" data-action="build-packet">构建上下文包</button>
            <button class="btn btn-secondary" data-action="view-hot-context">稳定指南</button>
            <button class="btn btn-secondary" data-action="run-consolidation">运行整理</button>
            <button class="btn btn-secondary" data-action="import-app-log-source">导入 App Log</button>
            <button class="btn btn-secondary" data-action="import-file-source">导入文件事实</button>
            <button class="btn btn-secondary" data-action="record-link-source">记录链接事实</button>
            <button class="btn btn-secondary" data-action="record-command-source">记录命令输出</button>
            <button class="btn btn-secondary" data-action="import-transcript-source">导入 Transcript</button>
            <button class="btn btn-secondary" data-action="check-screenpipe">检查 Screenpipe</button>
            <button class="btn btn-secondary" data-action="import-screenpipe">导入 Screenpipe</button>
            <button class="btn btn-secondary" data-action="replay-selected" style="display:none">对比选中来源</button>
        </div>
        <div id="memory-build-output" class="memory-build-output"></div>
        <div id="memory-inspector-body" class="memory-inspector-body">
            <div class="empty-state">暂无记忆快照</div>
        </div>
    `;

    // Track selected source refs
    const selectedSources = new Set();

    const updateReplayButton = () => {
        const btn = panel.querySelector('[data-action="replay-selected"]');
        if (btn) {
            btn.style.display = selectedSources.size >= 1 ? 'inline-block' : 'none';
        }
    };

    panel.addEventListener('click', async (event) => {
        const button = event.target.closest('button[data-action]');
        if (!button) return;
        const action = button.dataset.action;
        if (action === 'refresh-memory') {
            await loadMemoryInspector(panel);
            return;
        }
        if (action === 'build-packet') {
            await buildPacketPreview(panel);
            return;
        }
        if (action === 'reject-memory') {
            const memoryId = button.dataset.memoryId;
            const reason = window.prompt('记录拒绝这条记忆的原因：', '');
            await invoke('reject_agent_memory', {
                memoryId,
                reason: reason || null,
            });
            await loadMemoryInspector(panel);
        }
        if (action === 'archive-memory') {
            const memoryId = button.dataset.memoryId;
            await invoke('archive_memory', { memoryId: Number(memoryId) });
            await loadMemoryInspector(panel);
        }
        if (action === 'supersede-memory') {
            const memoryId = button.dataset.memoryId;
            const newBody = window.prompt('输入新的记忆正文以替换这条记忆：', '');
            if (newBody === null) return;
            await invoke('apply_memory_operation', {
                packet: { packet_id: '', created_at: 0, sources: [], related_memories: [], current_hot_context: '' },
                input: {
                    operation_type: 'remove_or_supersede',
                    target_memory_id: memoryId,
                    body: newBody,
                    layer: null,
                    source_refs: [],
                    producer: 'user',
                },
            });
            await loadMemoryInspector(panel);
        }
        if (action === 'apply-proposal') {
            const memoryId = button.dataset.memoryId;
            await invoke('apply_hot_context_proposal', { memoryId });
            alert('已用该提案更新稳定指南 human_context.md。');
            await loadMemoryInspector(panel);
        }
        if (action === 'view-hot-context') {
            await viewHotContext(panel);
        }
        if (action === 'toggle-source-select') {
            const sourceRef = button.dataset.sourceRef;
            if (selectedSources.has(sourceRef)) {
                selectedSources.delete(sourceRef);
                button.classList.remove('btn-selected');
            } else {
                selectedSources.add(sourceRef);
                button.classList.add('btn-selected');
            }
            updateReplayButton();
        }
        if (action === 'run-consolidation') {
            const output = panel.querySelector('#memory-build-output');
            if (output) output.textContent = '正在运行记忆整理...';
            try {
                await invoke('run_manual_memory_consolidation', {
                    triggerKind: 'manual_dev',
                    operations: [{ operation_type: 'abstain', layer: null, body: null, source_refs: [], target_memory_id: null, producer: 'user' }],
                });
                if (output) output.innerHTML = '<div class="empty-state">记忆整理已完成。</div>';
                await loadMemoryInspector(panel);
            } catch (err) {
                if (output) output.innerHTML = `<div class="empty-state">记忆整理失败：${escapeHtml(String(err))}</div>`;
            }
        }
        if (action === 'import-file-source') {
            const path = window.prompt('输入要导入的本地文件路径：', '');
            if (!path) return;
            await runBuiltInSourceImport(panel, 'import_file_path_to_memory', { path, maxChars: 4000 });
        }
        if (action === 'import-app-log-source') {
            const path = window.prompt('可选：输入 action_log.jsonl 路径；留空使用默认路径：', '') || null;
            await runBuiltInSourceImport(panel, 'import_app_log_to_memory', { path, limit: 100 });
        }
        if (action === 'import-transcript-source') {
            const path = window.prompt('输入要导入的 agent transcript 文件路径：', '');
            if (!path) return;
            await runBuiltInSourceImport(panel, 'import_agent_transcript_file_to_memory', { path, maxChars: 4000 });
        }
        if (action === 'record-link-source') {
            const url = window.prompt('输入链接 URL：', '');
            if (!url) return;
            const title = window.prompt('可选：链接标题：', '') || null;
            const excerpt = window.prompt('可选：原文摘录/备注：', '') || null;
            await runBuiltInSourceImport(panel, 'record_link_to_memory', {
                input: { url, title, excerpt },
            });
        }
        if (action === 'record-command-source') {
            const command = window.prompt('输入命令：', '');
            if (!command) return;
            const exitCodeText = window.prompt('可选：exit_code：', '');
            const outputText = window.prompt('粘贴命令输出事实：', '') || '';
            const exitCode = exitCodeText && exitCodeText.trim() !== ''
                ? Number(exitCodeText)
                : null;
            await runBuiltInSourceImport(panel, 'record_command_output_to_memory', {
                input: {
                    command,
                    exit_code: Number.isFinite(exitCode) ? exitCode : null,
                    output: outputText,
                    trace_id: null,
                },
            });
        }
        if (action === 'check-screenpipe') {
            const output = panel.querySelector('#memory-build-output');
            if (output) output.textContent = '正在检查 Screenpipe 事实源...';
            try {
                const result = await invoke('check_screenpipe_health', { baseUrl: null });
                if (output) output.innerHTML = renderScreenpipeHealth(result);
            } catch (err) {
                if (output) output.innerHTML = `<div class="empty-state">Screenpipe 检查失败：${escapeHtml(String(err))}</div>`;
            }
        }
        if (action === 'import-screenpipe') {
            const output = panel.querySelector('#memory-build-output');
            if (output) output.textContent = '正在导入 Screenpipe 最近事实...';
            const query = window.prompt('可选：关键词过滤（留空=最近事实）：', '') || null;
            const appName = window.prompt('可选：应用名过滤，如 Code.exe（留空=不限）：', '') || null;
            const startTime = window.prompt('可选：开始时间 ISO8601（留空=不限）：', '') || null;
            const endTime = window.prompt('可选：结束时间 ISO8601（留空=不限）：', '') || null;
            try {
                const result = await invoke('import_screenpipe_search_to_memory', {
                    query,
                    limit: 20,
                    appName,
                    windowName: null,
                    startTime,
                    endTime,
                    contentType: null,
                    baseUrl: null,
                });
                if (output) output.innerHTML = renderScreenpipeImportResult(result);
                await loadMemoryInspector(panel);
            } catch (err) {
                if (output) output.innerHTML = `<div class="empty-state">Screenpipe 导入失败：${escapeHtml(String(err))}</div>`;
            }
        }
        if (action === 'replay-selected') {
            if (selectedSources.size === 0) return;
            const output = panel.querySelector('#memory-build-output');
            if (output) output.textContent = '正在构建对比报告...';
            try {
                const result = await invoke('build_replay_comparison_report', { sourceRefs: Array.from(selectedSources) });
                if (output) {
                    output.innerHTML = renderComparisonReport(result);
                }
            } catch (err) {
                if (output) output.innerHTML = `<div class="empty-state">对比失败：${escapeHtml(String(err))}</div>`;
            }
        }
    });

    return panel;
}

export async function loadMemoryInspector(panel) {
    const body = panel.querySelector('#memory-inspector-body');
    if (!body) return;
    body.innerHTML = '<div class="empty-state">正在读取记忆快照...</div>';
    try {
        const snapshot = await invoke('get_memory_inspector_snapshot', { limit: 40 });
        const privacyStatus = await invoke('get_privacy_routing_status').catch(() => null);
        const procedureStats = await invoke('get_procedure_recall_stats').catch(() => null);
        body.innerHTML = renderSnapshot(snapshot || {}, privacyStatus, procedureStats);
    } catch (err) {
        body.innerHTML = `<div class="empty-state">记忆快照读取失败：${escapeHtml(String(err))}</div>`;
    }
}

async function buildPacketPreview(panel) {
    const output = panel.querySelector('#memory-build-output');
    if (!output) return;
    output.textContent = '正在构建上下文包...';
    try {
        const preview = await invoke('build_memory_consolidation_prompt');
        output.innerHTML = `
            <div class="module-card memory-preview">
                <div class="memory-row-title">packet_id=${escapeHtml(preview.packet_id || '-')}</div>
                <pre class="memory-pre">${escapeHtml(preview.prompt || '')}</pre>
            </div>
        `;
    } catch (err) {
        output.innerHTML = `<div class="empty-state">上下文包构建失败：${escapeHtml(String(err))}</div>`;
    }
}

async function viewHotContext(panel) {
    const body = panel.querySelector('#memory-inspector-body');
    if (!body) return;
    try {
        const content = await invoke('get_hot_context');
        body.innerHTML = renderSnapshot({});
        const output = panel.querySelector('#memory-build-output');
        if (output) {
            output.innerHTML = `
                <div class="module-card memory-preview">
                    <div class="memory-row-title">稳定指南 human_context.md</div>
                    <div class=”memory-meta”>此处只读。自由文本更新请通过稳定指南提案的”应用提案”；结构化目标/打断偏好请在 Run Guide 中维护。</div>
                    <pre class="memory-pre">${escapeHtml(content || '（空）')}</pre>
                </div>
            `;
        }
    } catch (err) {
        body.innerHTML = `<div class="empty-state">稳定指南读取失败：${escapeHtml(String(err))}</div>`;
    }
}

async function runBuiltInSourceImport(panel, command, payload) {
    const output = panel.querySelector('#memory-build-output');
    if (output) output.textContent = '正在记录内建事实源...';
    try {
        const result = await invoke(command, payload);
        if (output) output.innerHTML = Array.isArray(result)
            ? renderBuiltInSourceImportResults(result)
            : renderBuiltInSourceImportResult(result);
        await loadMemoryInspector(panel);
    } catch (err) {
        if (output) output.innerHTML = `<div class="empty-state">事实源记录失败：${escapeHtml(String(err))}</div>`;
    }
}

function renderBuiltInSourceImportResults(results) {
    if (!results.length) {
        return '<div class="empty-state">没有导入新的事实源记录。</div>';
    }
    return `
    <div class="module-card memory-preview">
        <div class="memory-row-title">内建事实源批量导入结果</div>
        <div class="memory-meta">count=${escapeHtml(String(results.length))}</div>
        ${results.slice(0, 20).map(renderBuiltInSourceImportResult).join('')}
    </div>
    `;
}

function renderSnapshot(snapshot, privacyStatus, procedureStats) {
    return `
        ${renderPrivacyStatus(privacyStatus)}
        ${renderProcedureStats(procedureStats)}
        ${renderRecallAdmission(snapshot.latest_runtime_recall_admission)}
        ${renderMemories('稳定记忆', snapshot.memories || [])}
        ${renderMemories('稳定指南提案', snapshot.hot_context_proposals || [])}
        ${renderSources(snapshot.recent_experience_sources || [])}
        ${renderRuns(snapshot.recent_consolidation_runs || [])}
        ${renderOperations(snapshot.recent_operations || [])}
    `;
}

function renderPrivacyStatus(status) {
    if (!status) {
        return section('隐私路由', '<div class="empty-state">隐私状态不可用</div>');
    }
    const routeInfo = status.route_distribution && status.route_distribution.length > 0
        ? status.route_distribution.map(r => `${r.route}: ${r.count}`).join(', ')
        : '暂无运行记录';
    return section('隐私路由', `
        <div class="memory-row">
            <div class="memory-row-head">
                <span class="memory-row-title">mode=${escapeHtml(status.current_mode || 'unknown')}</span>
            </div>
            <div class="memory-meta">allowed_material_count=${status.allowed_material_ids ? status.allowed_material_ids.length : 0}</div>
            <div class="memory-meta">route_distribution=${escapeHtml(routeInfo)}</div>
            <div class="memory-meta">distinct_routes=${status.consolidation_routes ? status.consolidation_routes.length : 0}</div>
            ${status.last_approval_source_refs && status.last_approval_source_refs.length > 0
                ? `<div class="memory-meta">last_approval_sources=${escapeHtml(status.last_approval_source_refs.join(', '))}</div>`
                : ''}
        </div>
    `);
}

function renderProcedureStats(stats) {
    if (!stats) {
        return section('过程记忆调用', '<div class="empty-state">过程记忆统计不可用</div>');
    }
    const topProcedures = stats.top_procedures && stats.top_procedures.length > 0
        ? stats.top_procedures.map(p => `
            <div class="memory-row">
                <div class="memory-row-head">
                    <span class="memory-row-title">#${escapeHtml(p.memory_id)}</span>
                    <span class="memory-meta">use_count=${p.use_count} last_used=${formatTime(p.last_used_at)}</span>
                </div>
                <div class="memory-body">${escapeHtml(p.body_preview || '')}</div>
            </div>`).join('')
        : '<div class="empty-state">暂无过程记忆</div>';
    return section('过程记忆调用', `
        <div class="memory-row">
            <div class="memory-row-head">
                <span class="memory-row-title">total=${stats.total_procedures} active=${stats.active_procedures}</span>
                <span class="memory-meta">total_use_count=${stats.total_use_count}</span>
            </div>
        </div>
        ${topProcedures}
    `);
}

function renderRecallAdmission(admission) {
    if (!admission) {
        return section('最近召回准入', '<div class="empty-state">暂无运行时召回准入记录</div>');
    }
    const b = admission.budget || {};
    const hc = admission.hot_context;
    const facts = admission.feedback_facts || [];
    const mems = admission.memories || [];
    return section('最近召回准入', `
        <div class="memory-row">
            <div class="memory-row-head">
                <span class="memory-row-title">captured_at=${formatTime(admission.captured_at)} route=${escapeHtml(admission.route)}</span>
            </div>
            <div class="memory-meta">context_surface=${escapeHtml(admission.context_surface || '-')} window=${escapeHtml(admission.window_title || '-')} process=${escapeHtml(admission.process_name || '-')}</div>
            <div class="memory-meta">budget: max_memories=${b.max_memories} max_feedback_facts=${b.max_recent_feedback_facts} max_hot_context_chars=${b.max_hot_context_chars} max_memory_chars=${b.max_memory_chars}</div>
        </div>
        ${hc ? `<div class="memory-row">
            <div class="memory-row-head"><span class="memory-row-title">hot_context admitted</span></div>
            <div class="memory-meta">source_type=${escapeHtml(hc.source_type)} chars=${hc.chars} admitted_chars=${hc.admitted_chars}</div>
            <div class="memory-meta">reason=${escapeHtml(hc.mechanical_reason)}</div>
        </div>` : ''}
        ${facts.length ? `<div class="memory-row-head" style="margin-top:4px"><span class="memory-row-title">feedback_facts (${facts.length})</span></div>
            ${facts.map(f => `
            <div class="memory-row">
                <div class="memory-meta">${escapeHtml(f.event_kind)} age=${f.age_seconds}s score=${f.mechanical_score} reason=${escapeHtml(f.mechanical_reason)}</div>
                <div class="memory-body">${escapeHtml(f.factual_text || '')}</div>
            </div>`).join('')}` : ''}
        ${mems.length ? `<div class="memory-row-head" style="margin-top:4px"><span class="memory-row-title">admitted_memories (${mems.length})</span></div>
            ${mems.map(m => `
            <div class="memory-row">
                <div class="memory-row-head"><span class="memory-row-title">#${escapeHtml(m.memory_id)} ${escapeHtml(m.layer)} score=${m.mechanical_score}</span></div>
                <div class="memory-body">${escapeHtml(m.body || '')}</div>
                <div class="memory-meta">reason=${escapeHtml(m.mechanical_reason)}</div>
            </div>`).join('')}` : ''}
    `);
}

function renderMemories(title, memories) {
    if (!memories.length) {
        return section(title, '<div class="empty-state">暂无记忆条目</div>');
    }
    return section(title, memories.map((memory) => `
        <div class="memory-row">
            <div class="memory-row-head">
                <span class="memory-row-title">#${escapeHtml(memory.memory_id)} ${escapeHtml(memory.layer)} / ${escapeHtml(memory.lifecycle)}</span>
                <span class="memory-meta">used=${escapeHtml(memory.use_count)} producer=${escapeHtml(memory.producer || '-')}</span>
            </div>
            <div class="memory-body">${escapeHtml(memory.body || '')}</div>
            <div class="memory-meta">source_refs=${escapeHtml((memory.source_refs || []).join(', ') || '-')}</div>
            <div class="memory-meta">supersedes=${escapeHtml(memory.supersedes || '-')} last_used_at=${formatTime(memory.last_used_at)}</div>
            ${memory.lifecycle === 'active' || memory.lifecycle === 'draft' ? `
                <button class="btn btn-danger btn-small" data-action="reject-memory" data-memory-id="${escapeHtml(memory.memory_id)}">拒绝</button>
                <button class="btn btn-secondary btn-small" data-action="archive-memory" data-memory-id="${escapeHtml(memory.memory_id)}">归档</button>
                <button class="btn btn-secondary btn-small" data-action="supersede-memory" data-memory-id="${escapeHtml(memory.memory_id)}">替换</button>
            ` : ''}
            ${memory.layer === 'hot_context_proposal' ? `
                <button class="btn btn-secondary btn-small" data-action="apply-proposal" data-memory-id="${escapeHtml(memory.memory_id)}">应用提案</button>
            ` : ''}
        </div>
    `).join(''));
}

function renderSources(sources) {
    if (!sources.length) {
        return section('最近事实来源', '<div class="empty-state">暂无最近经验来源</div>');
    }
    return section('最近事实来源', sources.map((source) => `
        <div class="memory-row">
            <div class="memory-row-head">
                <button class="btn btn-small btn-select" data-action="toggle-source-select" data-source-ref="${escapeHtml(source.source_ref)}">[ ]</button>
                <span class="memory-row-title">${escapeHtml(source.source_ref)}</span>
                <span class="memory-meta">${escapeHtml(source.event_kind)} ${escapeHtml(source.timestamp || '')}</span>
            </div>
            <div class="memory-body">${escapeHtml(source.factual_text || '')}</div>
            <div class="memory-meta">trace_id=${escapeHtml(source.trace_id || '-')} raw_ref=${escapeHtml(source.raw_ref || '-')}</div>
        </div>
    `).join(''));
}

function renderScreenpipeHealth(result) {
    return `
    <div class="module-card memory-preview">
        <div class="memory-row-title">Screenpipe 事实源 health</div>
        <div class="monitor-grid">
            <div class="monitor-cell">
                <div class="monitor-label">base_url</div>
                <div class="monitor-value">${escapeHtml(result?.base_url || '-')}</div>
            </div>
            <div class="monitor-cell">
                <div class="monitor-label">available</div>
                <div class="monitor-value">${escapeHtml(String(result?.available ?? false))}</div>
            </div>
            <div class="monitor-cell">
                <div class="monitor-label">enabled</div>
                <div class="monitor-value">${escapeHtml(String(result?.enabled ?? true))}</div>
            </div>
            <div class="monitor-cell">
                <div class="monitor-label">status_code</div>
                <div class="monitor-value">${escapeHtml(String(result?.status_code ?? '-'))}</div>
            </div>
            <div class="monitor-cell">
                <div class="monitor-label">checked_at</div>
                <div class="monitor-value">${escapeHtml(result?.checked_at || '-')}</div>
            </div>
            ${result?.error ? `
            <div class="monitor-cell monitor-cell-wide">
                <div class="monitor-label">error</div>
                <div class="monitor-value monitor-break">${escapeHtml(result.error)}</div>
            </div>
            ` : ''}
        </div>
    </div>
    `;
}

function renderScreenpipeImportResult(result) {
    const errors = Array.isArray(result?.errors) ? result.errors : [];
    return `
    <div class="module-card memory-preview">
        <div class="memory-row-title">Screenpipe 导入结果</div>
        <div class="monitor-grid">
            <div class="monitor-cell">
                <div class="monitor-label">base_url</div>
                <div class="monitor-value">${escapeHtml(result?.base_url || '-')}</div>
            </div>
            <div class="monitor-cell">
                <div class="monitor-label">requested_limit</div>
                <div class="monitor-value">${escapeHtml(String(result?.requested_limit ?? '-'))}</div>
            </div>
            <div class="monitor-cell">
                <div class="monitor-label">content_type</div>
                <div class="monitor-value">${escapeHtml(result?.content_type || '-')}</div>
            </div>
            <div class="monitor-cell monitor-cell-wide">
                <div class="monitor-label">filters</div>
                <div class="monitor-value monitor-break">${escapeHtml([
                    result?.query ? `q=${result.query}` : null,
                    result?.app_name ? `app=${result.app_name}` : null,
                    result?.window_name ? `window=${result.window_name}` : null,
                    result?.start_time ? `start=${result.start_time}` : null,
                    result?.end_time ? `end=${result.end_time}` : null,
                ].filter(Boolean).join(' · ') || 'none')}</div>
            </div>
            <div class="monitor-cell">
                <div class="monitor-label">fetched</div>
                <div class="monitor-value">${escapeHtml(String(result?.fetched ?? 0))}</div>
            </div>
            <div class="monitor-cell">
                <div class="monitor-label">imported</div>
                <div class="monitor-value">${escapeHtml(String(result?.imported ?? 0))}</div>
            </div>
            <div class="monitor-cell">
                <div class="monitor-label">skipped</div>
                <div class="monitor-value">${escapeHtml(String(result?.skipped ?? 0))}</div>
            </div>
            ${errors.length ? `
            <div class="monitor-cell monitor-cell-wide">
                <div class="monitor-label">errors</div>
                <div class="monitor-value monitor-break">${escapeHtml(errors.join('\n'))}</div>
            </div>
            ` : ''}
        </div>
    </div>
    `;
}

function renderBuiltInSourceImportResult(result) {
    return `
    <div class="module-card memory-preview">
        <div class="memory-row-title">内建事实源导入结果</div>
        <div class="monitor-grid">
            <div class="monitor-cell">
                <div class="monitor-label">source_type</div>
                <div class="monitor-value">${escapeHtml(result?.source_type || '-')}</div>
            </div>
            <div class="monitor-cell">
                <div class="monitor-label">event_id</div>
                <div class="monitor-value">${escapeHtml(String(result?.event_id ?? '-'))}</div>
            </div>
            <div class="monitor-cell">
                <div class="monitor-label">raw_chars</div>
                <div class="monitor-value">${escapeHtml(String(result?.raw_chars ?? 0))}</div>
            </div>
            <div class="monitor-cell">
                <div class="monitor-label">stored_chars</div>
                <div class="monitor-value">${escapeHtml(String(result?.stored_chars ?? 0))}</div>
            </div>
            <div class="monitor-cell monitor-cell-wide">
                <div class="monitor-label">source_ref</div>
                <div class="monitor-value monitor-break">${escapeHtml(result?.source_ref || '-')}</div>
            </div>
            <div class="monitor-cell monitor-cell-wide">
                <div class="monitor-label">content_hash</div>
                <div class="monitor-value monitor-break">${escapeHtml(result?.content_hash || '-')}</div>
            </div>
        </div>
    </div>
    `;
}

function renderRuns(runs) {
    if (!runs.length) {
        return section('整理运行记录', '<div class="empty-state">暂无整理运行记录</div>');
    }
    return section('整理运行记录', runs.map((run) => `
        <div class="memory-row">
            <div class="memory-row-head">
                <span class="memory-row-title">run=${escapeHtml(run.run_id)} ${escapeHtml(run.status)}</span>
                <span class="memory-meta">${formatTime(run.created_at)} route=${escapeHtml(run.route)}</span>
            </div>
            <div class="memory-meta">trigger=${escapeHtml(run.trigger_kind)} packet=${escapeHtml(run.packet_id || '-')} sources=${escapeHtml(run.packet_source_count)} related_memories=${escapeHtml(run.packet_related_memory_count)}</div>
            ${run.error_text ? `<div class="memory-body">${escapeHtml(run.error_text)}</div>` : ''}
        </div>
    `).join(''));
}

function renderOperations(operations) {
    if (!operations.length) {
        return section('记忆操作', '<div class="empty-state">暂无记忆操作</div>');
    }
    return section('记忆操作', operations.map((operation) => `
        <div class="memory-row">
            <div class="memory-row-head">
                <span class="memory-row-title">op=${escapeHtml(operation.operation_id)} ${escapeHtml(operation.operation_type)}</span>
                <span class="memory-meta">${formatTime(operation.created_at)} ${escapeHtml(operation.status)}</span>
            </div>
            <div class="memory-meta">target=${escapeHtml(operation.target_memory_id || '-')} result=${escapeHtml(operation.resulting_memory_id || '-')} producer=${escapeHtml(operation.producer || '-')}</div>
            <div class="memory-meta">source_refs=${escapeHtml((operation.source_refs || []).join(', ') || '-')}</div>
            ${operation.body ? `<div class="memory-body">${escapeHtml(operation.body)}</div>` : ''}
        </div>
    `).join(''));
}

function renderComparisonReport(result) {
    return `
    <div class="comparison-report">
        <div class="comparison-header">回放对比报告</div>
        <div class="comparison-section">
            <div class="comparison-label">使用记忆（${result.admitted_memory_count} 条记忆，稳定指南 ${result.hot_context_chars} 字符）</div>
            <pre class="memory-pre">${escapeHtml(result.with_memory_preview || '（空）')}</pre>
        </div>
        <div class="comparison-section">
            <div class="comparison-label">不使用记忆（基线）</div>
            <pre class="memory-pre">${escapeHtml(result.without_memory_preview || '（空）')}</pre>
        </div>
        <div class="comparison-footer">来源数：${result.source_count}</div>
    </div>
    `;
}

function section(title, content) {
    return `
        <div class="panel-title panel-title-secondary">${title}</div>
        <div class="module-card memory-section">${content}</div>
    `;
}

function formatTime(value) {
    if (!value) return '-';
    const date = new Date(Number(value) * 1000);
    if (Number.isNaN(date.getTime())) return escapeHtml(String(value));
    return escapeHtml(date.toLocaleString());
}

function escapeHtml(value) {
    return String(value ?? '')
        .replace(/&/g, '&amp;')
        .replace(/</g, '&lt;')
        .replace(/>/g, '&gt;')
        .replace(/"/g, '&quot;')
        .replace(/'/g, '&#039;');
}
