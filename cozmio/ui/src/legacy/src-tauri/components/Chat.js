/**
 * Chat - Recall Agent chat panel (v3 raw-passthrough)
 *
 * Drives a session-scoped multi-turn conversation against the Recall Agent
 * (`recall_start_session` / `recall_send_message` / `recall_close_session`).
 * The panel itself is pure UI.
 *
 * Anchor: docs/superpowers/specs/2026-05-27-no-code-synthesized-language-anchor.md
 *
 * Every byte that ends up on screen is one of:
 *   1. Verbatim model / tool / HTTP output, carried through a `RawChunk` from
 *      the backend (anchor §2.1).
 *   2. Static UI chrome (panel labels, glyphs ∴/●/⎿, CSS) — anchor §2.2 #2.
 *   3. The user's own input echoed in their bubble — anchor §2.2 #3.
 *
 * No code-synthesized phrases like "调用失败", "思考完成 (step N, Mtok)",
 * "model 出错: ...", "EmptyCompletion: ..." are allowed in this file.
 * The CI scan `verification/scan_no_synthesized_language.ps1` rejects them.
 */

import { getToolRenderer } from './tool_registry.js';
import { getErrorRenderer } from './error_registry.js';

// Display mode: quiet (default) / verbose / debug
// Read from localStorage, synced by Settings.js
let displayMode = 'quiet';
try { displayMode = localStorage.getItem('cozmio_chat_display_mode') || 'quiet'; } catch (_) {}

// Thinking display mode: dim (default) / fold / hide / normal
let thinkingMode = 'dim';
try { thinkingMode = localStorage.getItem('cozmio_thinking_display_mode') || 'dim'; } catch (_) {}

const tauriCore = window.__TAURI__ && window.__TAURI__.core;
const tauriEvent = window.__TAURI__ && window.__TAURI__.event;
const invoke = tauriCore && tauriCore.invoke ? tauriCore.invoke : async () => null;

// Number of consecutive send failures that should force the session to be
// destroyed and re-created on the next user message. Keeps a transient
// network/model glitch recoverable without trapping the user in a dead session.
const MAX_CONSECUTIVE_SEND_FAILURES = 3;

function makeClientId(prefix) {
    const raw =
        typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function'
            ? crypto.randomUUID()
            : `${Date.now()}-${Math.random().toString(16).slice(2)}`;
    return `${prefix}_${String(raw).replace(/[^A-Za-z0-9_-]/g, '_')}`;
}

// Static UI chrome (anchor §2.2 #2). These strings introduce the panel
// itself; they are not synthesized agent voice.
const EMPTY_STATE_TEXT = '问我你刚才在屏幕上看过什么。有证据时会显示来源；缺证据时会说明缺口。';
const INPUT_PLACEHOLDER = '我刚才在哪里看到 ... ？';
const PANEL_TITLE = '聊天';
const SEND_BUTTON_TEXT = '发送';
const STOP_BUTTON_TEXT = '停止';
const DRAFT_BUTTON_TEXT = '提炼 Skill 草稿';
const DRAFT_BUSY_TEXT = '生成中';
const DRAFT_REJECT_TEXT = '拒绝草稿';
const DRAFT_EXPORT_TEXT = '标记为可导出';
const USER_LABEL = '你';
const AGENT_LABEL = 'Cozmio';

export function createChat(options = {}) {
    const opts = {
        panelId: 'panel-chat',
        title: PANEL_TITLE,
        showTitle: true,
        embedded: false,
        className: '',
        emptyStateText: EMPTY_STATE_TEXT,
        inputPlaceholder: INPUT_PLACEHOLDER,
        showDraftButton: true,
        ...options
    };
    const panel = document.createElement('div');
    panel.id = opts.panelId;
    panel.className = [
        opts.embedded ? '' : 'content-panel',
        'chat-panel',
        opts.className
    ].filter(Boolean).join(' ');
    panel.__recallOptions = opts;
    panel.innerHTML = `
        ${opts.showTitle ? `<div class="panel-title">${escapeHtml(opts.title)}</div>` : ''}
        <div class="chat-container">
            <div class="chat-messages" id="chat-messages">
                <div class="empty-state">${escapeHtml(opts.emptyStateText)}</div>
            </div>
            <div class="chat-input-area">
                <div class="chat-input-toolbar">
                    <button class="chat-toolbar-btn" id="chat-attach-btn" title="附件">
                        <svg viewBox="0 0 24 24" width="16" height="16" stroke="currentColor" stroke-width="1.8" fill="none" stroke-linecap="round" stroke-linejoin="round"><path d="M21.44 11.05l-9.19 9.19a6 6 0 0 1-8.49-8.49l9.19-9.19a4 4 0 0 1 5.66 5.66l-9.2 9.19a2 2 0 0 1-2.83-2.83l8.49-8.48"/></svg>
                    </button>
                    <button class="chat-toolbar-btn" id="chat-code-btn" title="代码">
                        <svg viewBox="0 0 24 24" width="16" height="16" stroke="currentColor" stroke-width="1.8" fill="none" stroke-linecap="round" stroke-linejoin="round"><polyline points="16 18 22 12 16 6"/><polyline points="8 6 2 12 8 18"/></svg>
                    </button>
                    <button class="chat-toolbar-btn" id="chat-agent-btn" title="Agent">
                        <svg viewBox="0 0 24 24" width="16" height="16" stroke="currentColor" stroke-width="1.8" fill="none" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3"/><path d="M12 1v6M12 17v6M4.22 4.22l4.24 4.24M15.54 15.54l4.24 4.24M1 12h6M17 12h6M4.22 19.78l4.24-4.24M15.54 8.46l4.24-4.24"/></svg>
                    </button>
                </div>
                <input type="text" class="chat-input" id="chat-input" placeholder="${escapeHtml(opts.inputPlaceholder)}" />
                ${opts.showDraftButton ? `<button class="btn btn-secondary btn-small" id="chat-skill-draft-btn" title="${escapeHtml(DRAFT_BUTTON_TEXT)}">${escapeHtml(DRAFT_BUTTON_TEXT)}</button>` : ''}
                <button class="btn btn-primary btn-small" id="chat-send-btn">${escapeHtml(SEND_BUTTON_TEXT)}</button>
            </div>
            <div class="chat-skill-draft-panel" id="chat-skill-draft-panel" hidden></div>
        </div>
    `;

    panel.__recall = {
        sessionId: null,
        starting: null,
        sendFailures: 0,
        wasActive: false,
        unlistenProgress: null,
        activeTurn: null,
        activeRunId: null,
        stoppedRunIds: new Set()
    };

    bindChatEvents(panel);
    bindLifecycleEvents(panel);
    panel.__recallApi = {
        ensureSession: () => ensureSession(panel),
        startNewThread: () => resetRecallSession(panel),
        getSessionId: () => panel.__recall.sessionId
    };
    if (opts.embedded && opts.autoStart !== false) {
        setTimeout(() => ensureSession(panel).catch((err) => emitChatEvent(panel, 'run_error', {
            raw: String(err && err.message ? err.message : err)
        })), 0);
    }
    return panel;
}

function bindChatEvents(panel) {
    const input = panel.querySelector('#chat-input');
    const sendBtn = panel.querySelector('#chat-send-btn');
    const draftBtn = panel.querySelector('#chat-skill-draft-btn');

    // User scroll tracking: if user scrolls up, don't auto-scroll on new messages.
    // Reset when user scrolls back to bottom.
    panel.__userScrolled = false;
    const messagesEl = panel.querySelector('#chat-messages');
    if (messagesEl) {
        messagesEl.addEventListener('scroll', () => {
            const atBottom = messagesEl.scrollHeight - messagesEl.scrollTop - messagesEl.clientHeight < 60;
            panel.__userScrolled = !atBottom;
        });
    }

    async function sendMessage() {
        const question = input.value.trim();
        if (!question) return;

        const messages = panel.querySelector('#chat-messages');
        const emptyState = messages.querySelector('.empty-state');
        if (emptyState) emptyState.remove();

        // User bubble — verbatim user input (anchor §2.2 #3).
        appendUserMessage(messages, question);

        // Open a fresh assistant turn; chunks streamed via
        // `recall_progress:<sid>` events flow into `.chat-progress-stream`.
        const turn = createAssistantTurn(messages);
        panel.__recall.activeTurn = turn;
        scrollToBottom(panel);

        // Generate request/turn IDs for runtime event correlation.
        const requestId = makeClientId('req');
        const turnId = makeClientId('turn');
        turn.dataset.requestId = requestId;
        turn.dataset.turnId = turnId;

        // Generate a run ID for stop control.
        const runId = makeClientId('run');
        panel.__recall.activeRunId = runId;
        turn.dataset.runId = runId;
        emitChatEvent(panel, 'turn_created', { requestId, turnId, runId, question });
        emitChatEvent(panel, 'run_state', { status: 'running', requestId, turnId, runId });

        input.value = '';
        input.disabled = true;
        // Switch send button to stop button.
        sendBtn.textContent = STOP_BUTTON_TEXT;
        sendBtn.classList.remove('btn-primary');
        sendBtn.classList.add('btn-danger');
        sendBtn.disabled = false;

        // Set up stop handler.
        const stopHandler = () => {
            if (panel.__recall.activeRunId !== runId) return;
            panel.__recall.stoppedRunIds.add(runId);
            panel.__recall.activeRunId = null;
            emitChatEvent(panel, 'run_state', {
                status: 'cancel_requested',
                requestId,
                turnId,
                runId,
                sessionId: panel.__recall.sessionId
            });
            // Restore input and button immediately.
            input.disabled = false;
            sendBtn.textContent = SEND_BUTTON_TEXT;
            sendBtn.classList.remove('btn-danger');
            sendBtn.classList.add('btn-primary');
            sendBtn.disabled = false;
            sendBtn.removeEventListener('click', stopHandler);
            input.focus();
            // Tell backend to stop. Best-effort: if the command doesn't
            // exist or fails, log and continue.
            const sessionId = panel.__recall.sessionId;
            if (sessionId) {
                invoke('recall_stop_generation', {
                    sessionId,
                    runId
                }).catch((err) => {
                    console.warn('[chat] recall_stop_generation failed:', err);
                });
            }
        };
        sendBtn.addEventListener('click', stopHandler);

        try {
            const sessionId = await ensureSession(panel);
            if (panel.__recall.stoppedRunIds.has(runId)) {
                throw new Error('cancelled_before_send');
            }
            const reply = await invoke('recall_send_message', {
                sessionId,
                text: question,
                requestId,
                turnId,
                runId
            });
            const backendRunId = (reply && (reply.run_id || reply.runId)) || runId;
            if (backendRunId !== runId) {
                turn.dataset.runId = backendRunId;
            }

            // If this run was stopped, ignore the reply.
            if (panel.__recall.stoppedRunIds.has(runId)) {
                finalizeAssistantTurn(turn, 'error');
            } else if (reply && Array.isArray(reply.chunks)) {
                // Late chunks: progress events stream in real time, but
                // a race could land the final reply before the last
                // event. Re-render the full chunk list deterministically
                // so the transcript matches `reply.chunks` exactly.
                const stream = turn.querySelector('.chat-progress-stream');
                stream.innerHTML = '';
                turn.__rcState = { thinkingByStep: new Map(), contentByStep: new Map() };
                for (const chunk of reply.chunks) {
                    renderChunk(stream, chunk, turn);
                }
                emitChatEvent(panel, 'chunks', {
                    chunks: reply.chunks,
                    source: 'reply',
                    requestId,
                    turnId,
                    runId
                });
                finalizeAssistantTurn(turn, reply && reply.abstained ? 'error' : 'success');
            } else {
                finalizeAssistantTurn(turn, reply && reply.abstained ? 'error' : 'success');
            }
            emitChatEvent(panel, 'run_finished', {
                status: reply && reply.abstained ? 'abstained' : 'finished',
                requestId,
                turnId,
                runId,
                reply
            });
            panel.__recall.sendFailures = 0;
        } catch (err) {
            // If stopped, the error is expected.
            if (panel.__recall.stoppedRunIds.has(runId)) {
                finalizeAssistantTurn(turn, 'error');
            } else {
                finalizeAssistantTurn(turn, 'error');
                // Backend errors travel verbatim — no synthesized "调用失败"
                // prefix. The error string is whatever Rust threw (anchor
                // §2.1 #4).
                const stream = turn.querySelector('.chat-progress-stream');
                renderChunk(stream, {
                    kind: 'error',
                    error_kind: 'unknown',
                    raw: String(err && err.message ? err.message : err)
                }, turn);
                emitChatEvent(panel, 'run_error', {
                    requestId,
                    turnId,
                    runId,
                    raw: String(err && err.message ? err.message : err)
                });
                scrollToBottom(panel);

                if (panel.__recall.sessionId) {
                    panel.__recall.sendFailures += 1;
                    if (panel.__recall.sendFailures >= MAX_CONSECUTIVE_SEND_FAILURES) {
                        const staleId = panel.__recall.sessionId;
                        panel.__recall.sessionId = null;
                        panel.__recall.sendFailures = 0;
                        if (panel.__recall.unlistenProgress) {
                            try { panel.__recall.unlistenProgress(); } catch (_) {}
                            panel.__recall.unlistenProgress = null;
                        }
                        invoke('recall_close_session', {
                            sessionId: staleId,
                            reason: 'consecutive_send_failures'
                        }).catch(() => {});
                    }
                }
            }
        }

        // Clean up: restore button and input if not already done by stop.
        if (panel.__recall.activeRunId === runId) {
            panel.__recall.activeRunId = null;
            input.disabled = false;
            sendBtn.textContent = SEND_BUTTON_TEXT;
            sendBtn.classList.remove('btn-danger');
            sendBtn.classList.add('btn-primary');
            sendBtn.disabled = false;
            sendBtn.removeEventListener('click', stopHandler);
        }
        emitChatEvent(panel, 'run_state', {
            status: 'idle',
            requestId,
            turnId,
            runId,
            sessionId: panel.__recall.sessionId
        });
        // Clean up stopped set after a delay.
        setTimeout(() => panel.__recall.stoppedRunIds.delete(runId), 30000);
        input.focus();
        scrollToBottom(panel);
    }

    sendBtn.addEventListener('click', sendMessage);
    if (draftBtn) {
        draftBtn.addEventListener('click', () => createReviewDraft(panel, draftBtn));
    }
    input.addEventListener('keydown', (e) => {
        if (e.key === 'Enter' && !e.shiftKey) {
            e.preventDefault();
            sendMessage();
        }
    });
}

async function createReviewDraft(panel, draftBtn) {
    if (!draftBtn || draftBtn.disabled) return;
    draftBtn.disabled = true;
    const oldText = draftBtn.textContent;
    draftBtn.textContent = DRAFT_BUSY_TEXT;
    renderReviewDraftPending(panel);

    try {
        const sessionId = await ensureSession(panel);
        const result = await invoke('skill_review_create_from_recall_session', {
            sessionId,
            turnId: null,
            maxEvents: 120
        });
        renderReviewDraftResult(panel, result);
    } catch (err) {
        renderReviewDraftError(panel, String(err && err.message ? err.message : err));
    } finally {
        draftBtn.disabled = false;
        draftBtn.textContent = oldText || DRAFT_BUTTON_TEXT;
    }
}

async function ensureSession(panel) {
    const state = panel.__recall;
    if (state.sessionId) return state.sessionId;
    if (state.starting) return state.starting;

    state.starting = (async () => {
        try {
            const sessionId = await invoke('recall_start_session');
            if (!sessionId) {
                // Plain Error — no synthesized prefix.
                throw new Error('empty session_id');
            }
            state.sessionId = sessionId;
            state.sendFailures = 0;
            emitChatEvent(panel, 'session_changed', { sessionId });

            if (tauriEvent && tauriEvent.listen) {
                try {
                    const unlisten = await tauriEvent.listen(
                        `recall_progress:${sessionId}`,
                        (event) => handleProgress(panel, event.payload)
                    );
                    state.unlistenProgress = unlisten;
                } catch (e) {
                    console.warn('recall_progress listen failed', e);
                }
            }

            return sessionId;
        } catch (err) {
            // Backend transport / health_check errors travel verbatim.
            throw err;
        } finally {
            state.starting = null;
        }
    })();

    return state.starting;
}

function bindLifecycleEvents(panel) {
    const observer = new MutationObserver(() => {
        const isActive = isChatActive(panel);
        const wasActive = panel.__recall.wasActive;
        panel.__recall.wasActive = isActive;

        if (isActive && !wasActive) {
            ensureSession(panel).catch((err) => {
                const messages = panel.querySelector('#chat-messages');
                if (!messages) return;
                const emptyState = messages.querySelector('.empty-state');
                if (emptyState) emptyState.remove();
                // Surface raw error inside a one-shot assistant turn so
                // the transcript shows it as a Cozmio-side event, not
                // a synthesized "错误" bubble.
                const turn = createAssistantTurn(messages);
                const stream = turn.querySelector('.chat-progress-stream');
                renderChunk(stream, {
                    kind: 'error',
                    error_kind: 'unknown',
                    raw: String(err && err.message ? err.message : err)
                }, turn);
                emitChatEvent(panel, 'run_error', {
                    raw: String(err && err.message ? err.message : err)
                });
                finalizeAssistantTurn(turn, 'error');
                scrollToBottom(panel);
            });
        }
        // Keep the Recall session alive while the user visits other panels.
        // The chat page is the validation surface for whether Cozmio has a
        // continuous world model; panel navigation must not erase the short
        // conversation history.
    });
    observer.observe(panel, { attributes: true, attributeFilter: ['class'] });

    const exitHandler = () => closeSession(panel, 'app_close');
    window.addEventListener('beforeunload', exitHandler);
    window.addEventListener('pagehide', exitHandler);
}

async function resetRecallSession(panel) {
    const messages = panel.querySelector('#chat-messages');
    const input = panel.querySelector('#chat-input');
    const sendBtn = panel.querySelector('#chat-send-btn');
    closeSession(panel, 'new_thread');
    panel.__recall.activeTurn = null;
    panel.__recall.activeRunId = null;
    panel.__recall.stoppedRunIds.clear();
    if (messages) {
        messages.innerHTML = `<div class="empty-state">${escapeHtml(panel.__recallOptions.emptyStateText || EMPTY_STATE_TEXT)}</div>`;
    }
    if (input) {
        input.disabled = false;
        input.value = '';
        input.focus();
    }
    if (sendBtn) {
        sendBtn.textContent = SEND_BUTTON_TEXT;
        sendBtn.classList.remove('btn-danger');
        sendBtn.classList.add('btn-primary');
        sendBtn.disabled = false;
    }
    emitChatEvent(panel, 'thread_reset', {});
    return ensureSession(panel);
}

function isChatActive(panel) {
    const opts = panel.__recallOptions || {};
    if (!opts.embedded) return panel.classList.contains('active');
    const owner = panel.closest('.content-panel');
    return owner ? owner.classList.contains('active') : panel.isConnected;
}

function closeSession(panel, reason) {
    const state = panel.__recall;
    const sessionId = state.sessionId;
    if (!sessionId) return;
    if (state.unlistenProgress) {
        try { state.unlistenProgress(); } catch (_) {}
        state.unlistenProgress = null;
    }
    state.sessionId = null;
    state.sendFailures = 0;
    emitChatEvent(panel, 'session_changed', { sessionId: null, closedSessionId: sessionId, reason });
    invoke('recall_close_session', { sessionId, reason }).catch(() => {});
}

function renderReviewDraftPending(panel) {
    const host = panel.querySelector('#chat-skill-draft-panel');
    if (!host) return;
    host.hidden = false;
    host.innerHTML = `<div class="skill-draft-status">${escapeHtml(DRAFT_BUSY_TEXT)}</div>`;
}

function renderReviewDraftError(panel, text) {
    const host = panel.querySelector('#chat-skill-draft-panel');
    if (!host) return;
    host.hidden = false;
    host.innerHTML =
        `<div class="skill-draft-status skill-draft-error">${escapeHtml(text)}</div>`;
}

function renderReviewDraftResult(panel, result) {
    const host = panel.querySelector('#chat-skill-draft-panel');
    if (!host) return;
    const draft = result && result.draft ? result.draft : {};
    const refs = draft.source_packet && Array.isArray(draft.source_packet.source_refs)
        ? draft.source_packet.source_refs
        : [];
    host.hidden = false;
    host.innerHTML =
        `<div class="skill-draft-header">` +
        `<div>` +
        `<div class="skill-draft-title">${escapeHtml(draft.title || '')}</div>` +
        `<div class="skill-draft-meta">${escapeHtml(draft.draft_id || '')} · ${escapeHtml(String(draft.status || 'draft'))} · review-only</div>` +
        `</div>` +
        `<div class="skill-draft-actions">` +
        `<button class="btn btn-secondary btn-small" data-skill-draft-status="rejected">${escapeHtml(DRAFT_REJECT_TEXT)}</button>` +
        `<button class="btn btn-secondary btn-small" data-skill-draft-status="exported">${escapeHtml(DRAFT_EXPORT_TEXT)}</button>` +
        `</div>` +
        `</div>` +
        `<div class="skill-draft-paths">${escapeHtml(result.json_display_path || '')} · ${escapeHtml(result.preview_display_path || '')}</div>` +
        `<div class="skill-draft-status">disabled: no installer/export consumer is invoked from this panel.</div>` +
        `<div class="skill-draft-source-list">${refs.map(renderReviewDraftSourceRef).join('')}</div>` +
        `<pre class="skill-draft-preview">${escapeHtml(result.preview_markdown || '')}</pre>`;

    for (const btn of host.querySelectorAll('[data-skill-draft-status]')) {
        btn.addEventListener('click', async () => {
            const status = btn.getAttribute('data-skill-draft-status');
            btn.disabled = true;
            try {
                const updated = await invoke('skill_review_update_status', {
                    draftId: draft.draft_id,
                    status
                });
                renderReviewDraftResult(panel, updated);
            } catch (err) {
                renderReviewDraftError(panel, String(err && err.message ? err.message : err));
            }
        });
    }
}

function renderReviewDraftSourceRef(sourceRef) {
    const kind = sourceRef && sourceRef.kind ? sourceRef.kind : '';
    const path = sourceRef && sourceRef.display_path ? sourceRef.display_path : '';
    const span = sourceRef && sourceRef.span ? sourceRef.span : '';
    const hash = sourceRef && sourceRef.hash ? sourceRef.hash : '';
    return `<div class="skill-draft-source">${escapeHtml(kind)} · ${escapeHtml(path)} · ${escapeHtml(span)} · ${escapeHtml(hash)}</div>`;
}

function renderRuntimeEvents(turn, events) {
    if (!events.length) return;
    if (!turn.__runtime) {
        turn.__runtime = { events: [] };
    }
    for (const ev of events) {
        turn.__runtime.events.push(ev);
        appendRuntimeTimelineRow(turn, ev);
    }
    const ol = turn.querySelector('.chat-runtime-events');
    if (ol) {
        while (ol.children.length > 200) {
            ol.removeChild(ol.firstChild);
        }
    }
    updateRuntimePill(turn);
}

function updateRuntimePill(turn) {
    const pill = turn.querySelector('.chat-runtime-pill');
    if (!pill) return;
    const events = (turn.__runtime && turn.__runtime.events) || [];
    if (!events.length) return;
    const last = events[events.length - 1];
    pill.textContent = runtimeLabel(last.kind);
    const terminal = ['complete', 'empty_completion', 'length_limit_reached', 'error', 'cancel_observed'];
    if (terminal.includes(last.kind)) {
        pill.classList.add('chat-runtime-pill-terminal');
    }
}

function appendRuntimeTimelineRow(turn, event) {
    const ol = turn.querySelector('.chat-runtime-events');
    if (!ol) return;
    const li = document.createElement('li');
    li.className = 'chat-runtime-event';
    const ts = event.ts_ms ? new Date(event.ts_ms).toISOString().slice(11, 23) : '';
    const kind = String(event.kind || '');
    const step = event.step != null ? ' step=' + event.step : '';
    if (displayMode === 'debug') {
        li.textContent = ts + ' ' + kind + step + ' ' + JSON.stringify(event.data || {});
    } else {
        li.textContent = ts + ' ' + runtimeLabel(kind) + step;
    }
    ol.appendChild(li);
}

function runtimeLabel(kind) {
    var labels = {
        turn_created: 'turn created',
        queued: 'queued',
        model_slot_wait_started: 'waiting for model slot',
        model_slot_acquired: 'model slot acquired',
        model_slot_released: 'model slot released',
        provider_request_started: 'requesting provider',
        provider_raw_line: 'raw line',
        thinking_delta: 'thinking',
        content_delta: 'content',
        provider_ended: 'provider ended',
        chat_response_status: 'response status',
        tool_call_started: 'tool started',
        tool_call_returned: 'tool returned',
        tool_result_injected: 'tool result injected',
        final_answer_started: 'final answer',
        complete: 'complete',
        empty_completion: 'empty completion',
        length_limit_reached: 'length limit',
        error: 'error',
        cancel_requested: 'cancel requested',
        cancel_observed: 'cancelled'
    };
    return labels[kind] || kind;
}

/**
 * Receive a progress event from the backend.
 *
 * Two event shapes are supported (Rust side may emit either):
 *   - `kind: "raw_chunks"`, `data.chunks: RawChunk[]` (the canonical
 *     post-RP-7 shape; one event may batch several chunks).
 *   - Legacy kinds (`step_start`, `tool_call`, `tool_result`,
 *     `model_step_end`, `error`, `abstain`, `model_chunk`) — these are
 *     ignored here. The reactor still emits them for trace audit but
 *     the canonical UI render comes from the matching `raw_chunks` event
 *     emitted next to each one. Ignoring legacy events avoids
 *     double-render and ensures the screen content stays a 1:1 mirror
 *     of `RawChunk` values.
 */
function handleProgress(panel, payload) {
    if (!payload || typeof payload !== 'object') return;
    emitChatEvent(panel, 'progress', { payload });
    const turn = panel.__recall && panel.__recall.activeTurn;
    if (!turn || !turn.isConnected) return;
    // Ignore progress for stopped runs.
    const runId = turn.dataset && turn.dataset.runId;
    if (runId && panel.__recall.stoppedRunIds && panel.__recall.stoppedRunIds.has(runId)) {
        return;
    }
    const stream = turn.querySelector('.chat-progress-stream');
    if (!stream) return;

    const kind = String(payload.kind || '');
    if (kind === 'runtime_events') {
        const events = Array.isArray((payload.data || {}).events) ? payload.data.events : [];
        renderRuntimeEvents(turn, events);
        emitChatEvent(panel, 'runtime_events', { events, payload });
        return;
    }
    if (kind !== 'raw_chunks') {
        // Drop legacy events; the matching RawChunk arrives separately.
        return;
    }
    const data = payload.data || {};
    const chunks = Array.isArray(data.chunks) ? data.chunks : [];
    emitChatEvent(panel, 'chunks', { chunks, payload, source: 'progress' });
    for (const chunk of chunks) {
        renderChunk(stream, chunk, turn);
    }
    scrollToBottom(panel);
}

/**
 * Append one RawChunk to the stream. The chunk's only synthesized chrome
 * is glyph characters (`∴`, `●`, `⎿`) which are anchor §2.2 #2 static UI
 * chrome — they have no semantic meaning, only visual structure.
 */
function renderChunk(stream, chunk, turn) {
    if (!chunk || typeof chunk !== 'object') return;
    if (!turn.__rcState) {
        turn.__rcState = { thinkingByStep: new Map(), contentByStep: new Map() };
    }
    const state = turn.__rcState;
    const k = String(chunk.kind || '');

    if (k === 'thinking_delta') {
        appendDelta(stream, state.thinkingByStep, 'thinking', String(chunk.raw || ''));
        return;
    }
    if (k === 'content_delta') {
        appendDelta(stream, state.contentByStep, 'content', String(chunk.raw || ''));
        return;
    }
    if (k === 'tool_call_started') {
        const tool = getToolRenderer(String(chunk.name || ''));
        let inputStr = '';
        try {
            const args = JSON.parse(String(chunk.args_json || '{}'));
            inputStr = tool.renderInput(args);
        } catch (_) {
            inputStr = String(chunk.args_json || '').slice(0, 80);
        }
        const node = document.createElement('div');
        node.className = 'rc-tool-call rc-tool-running';
        node.innerHTML =
            `<span class="rc-glyph">🔍</span> ` +
            `<span class="rc-tool-name">${escapeHtml(tool.userFacingName)}中...</span>` +
            `<span class="rc-args">${escapeHtml(inputStr.slice(0, 60))}</span>`;
        stream.appendChild(node);
        // Show thinking indicator while tool is running
        const thinkingEl = turn.querySelector('.chat-thinking-indicator');
        if (thinkingEl) thinkingEl.hidden = false;
        return;
    }
    if (k === 'tool_call_returned') {
        const tool = getToolRenderer(String(chunk.name || ''));
        const summary = tool.renderResultSummary(chunk.response_json || '');
        // Update the tool_call from "🔍 搜索中..." to "✅ 搜索"
        const lastToolCall = stream.querySelector('.rc-tool-call:last-of-type');
        if (lastToolCall) {
            const glyphEl = lastToolCall.querySelector('.rc-glyph');
            const nameEl = lastToolCall.querySelector('.rc-tool-name');
            if (glyphEl) glyphEl.textContent = '✅';
            if (nameEl) nameEl.textContent = tool.userFacingName;
            lastToolCall.classList.remove('rc-tool-running');
            lastToolCall.classList.add('rc-tool-done');
        }
        if (displayMode === 'quiet') {
            const node = document.createElement('div');
            node.className = 'rc-tool-result-summary';
            node.innerHTML =
                `<span class="rc-glyph-indent">⎿</span> ` +
                `<span class="rc-tool-summary">${escapeHtml(summary)}</span>`;
            stream.appendChild(node);
        } else {
            const node = document.createElement('details');
            node.className = 'rc-tool-result';
            node.open = displayMode === 'debug';
            const body = String(chunk.response_json || '');
            node.innerHTML =
                `<summary><span class="rc-glyph-indent">⎿</span> <span class="rc-tool-summary">${escapeHtml(summary)}</span></summary>` +
                `<pre class="rc-raw">${escapeHtml(body)}</pre>`;
            stream.appendChild(node);
        }
        // Hide thinking indicator
        const thinkingEl = turn.querySelector('.chat-thinking-indicator');
        if (thinkingEl) thinkingEl.hidden = true;
        return;
    }
    if (k === 'provider_raw_line') {
        if (displayMode === 'quiet') return;
        const node = document.createElement('details');
        node.className = 'rc-provider-raw';
        node.open = displayMode === 'debug';
        node.innerHTML =
            `<summary><span class="rc-glyph-dim">▸</span> Provider stream</summary>` +
            `<pre class="rc-raw rc-dim">${escapeHtml(String(chunk.raw || ''))}</pre>`;
        stream.appendChild(node);
        return;
    }
    if (k === 'provider_ended') {
        if (displayMode === 'quiet') return;
        const node = document.createElement('details');
        node.className = 'rc-provider-ended';
        node.open = displayMode === 'debug';
        const fr = String(chunk.finish_reason || '');
        const pt = chunk.prompt_tokens != null ? String(chunk.prompt_tokens) : '';
        const ct = chunk.completion_tokens != null ? String(chunk.completion_tokens) : '';
        node.innerHTML =
            `<summary><span class="rc-glyph-dim">▸</span> Provider end</summary>` +
            `<pre class="rc-raw rc-dim">finish_reason: ${escapeHtml(fr)}\nprompt_tokens: ${escapeHtml(pt)}\ncompletion_tokens: ${escapeHtml(ct)}</pre>`;
        stream.appendChild(node);
        return;
    }
    if (k === 'error') {
        const errRenderer = getErrorRenderer(String(chunk.error_kind || 'unknown'));
        if (displayMode === 'quiet') {
            const node = document.createElement('div');
            node.className = 'rc-error';
            node.innerHTML =
                `<span class="rc-glyph-error">⚠</span> ` +
                `<span class="rc-error-chrome">${escapeHtml(errRenderer.chrome)}</span>`;
            stream.appendChild(node);
        } else {
            const node = document.createElement('details');
            node.className = 'rc-error';
            node.open = displayMode === 'debug';
            node.innerHTML =
                `<summary><span class="rc-glyph-error">⚠</span> <span class="rc-error-chrome">${escapeHtml(errRenderer.chrome)}</span></summary>` +
                `<pre class="rc-raw">${escapeHtml(String(chunk.raw || ''))}</pre>`;
            stream.appendChild(node);
        }
        return;
    }
    if (k === 'retry') {
        const attempt = chunk.attempt || '?';
        const max = chunk.max_retries || '?';
        const wait = chunk.wait_secs || '?';
        const node = document.createElement('div');
        node.className = 'rc-retry';
        node.innerHTML =
            `<span class="rc-retry-glyph">↻</span> ` +
            `<span class="rc-retry-text">retry ${attempt}/${max}</span>` +
            `<span class="rc-retry-wait"> ${wait}s</span>`;
        stream.appendChild(node);
        return;
    }
    if (k === 'subagent_started') {
        const agentId = String(chunk.agent_id || '').slice(0, 12);
        const directive = String(chunk.directive || '');
        const node = document.createElement('div');
        node.className = 'rc-subagent-started';
        node.innerHTML =
            `<span class="rc-glyph">▶</span> ` +
            `<span class="rc-subagent-label">Agent</span> ` +
            `<span class="rc-subagent-id">${escapeHtml(agentId)}</span>` +
            `<span class="rc-subagent-directive"> ${escapeHtml(directive.slice(0, 80))}</span>`;
        stream.appendChild(node);
        return;
    }
    if (k === 'subagent_completed') {
        const agentId = String(chunk.agent_id || '').slice(0, 12);
        const success = chunk.success === true;
        const steps = chunk.steps_used || '?';
        const glyph = success ? '✓' : '✗';
        const cssClass = success ? 'rc-subagent-success' : 'rc-subagent-failure';
        const node = document.createElement('div');
        node.className = `rc-subagent-completed ${cssClass}`;
        node.innerHTML =
            `<span class="rc-glyph">${glyph}</span> ` +
            `<span class="rc-subagent-label">Agent</span> ` +
            `<span class="rc-subagent-id">${escapeHtml(agentId)}</span>` +
            `<span class="rc-subagent-steps"> ${steps} steps</span>`;
        stream.appendChild(node);
        return;
    }
    if (k === 'task_output_path') {
        const outputPath = String(chunk.output_path || '');
        const taskId = String(chunk.task_id || '');
        const node = document.createElement('div');
        node.className = 'rc-task-output';
        node.innerHTML =
            `<span class="rc-glyph">📄</span> ` +
            `<span class="rc-task-output-link">${escapeHtml(outputPath)}</span>`;
        node.style.cursor = 'pointer';
        node.title = outputPath;
        stream.appendChild(node);
        return;
    }
    if (k === 'compact_boundary') {
        const compactId = String(chunk.compact_id || '');
        const excerpt = String(chunk.summary_excerpt || '').slice(0, 200);
        const node = document.createElement('div');
        node.className = 'rc-compact-boundary';
        node.innerHTML =
            `<span class="rc-compact-glyph">───</span> ` +
            `<span class="rc-compact-label">compact</span>` +
            `<span class="rc-compact-id"> ${escapeHtml(compactId)}</span>`;
        if (excerpt) {
            const details = document.createElement('details');
            details.className = 'rc-compact-details';
            const summary = document.createElement('summary');
            summary.textContent = '摘要';
            const body = document.createElement('pre');
            body.className = 'rc-raw rc-dim';
            body.textContent = excerpt;
            details.appendChild(summary);
            details.appendChild(body);
            node.appendChild(details);
        }
        stream.appendChild(node);
        return;
    }
    // Unknown kind — drop silently.
}

function appendDelta(stream, byStep, cssKind, delta) {
    if (!delta) return;
    let span = stream.lastElementChild;
    if (!span || !span.classList || !span.classList.contains(`rc-${cssKind}`)) {
        const wrap = document.createElement('div');
        wrap.className = `rc-${cssKind}`;
        if (cssKind === 'thinking') {
            wrap.innerHTML = '<span class="rc-thinking-prefix">∴</span><span class="rc-thinking-body"></span>';
            applyThinkingMode(wrap);
        } else {
            wrap.innerHTML = '<span class="rc-content-body"></span>';
        }
        stream.appendChild(wrap);
        span = wrap;
    }
    const body = cssKind === 'thinking'
        ? span.querySelector('.rc-thinking-body')
        : span.querySelector('.rc-content-body');
    if (body) body.textContent += delta;
}

function applyThinkingMode(container) {
    const body = container.querySelector('.rc-thinking-body');
    const prefix = container.querySelector('.rc-thinking-prefix');
    if (!body) return;

    switch (thinkingMode) {
        case 'dim':
            container.classList.add('rc-thinking-dim');
            break;
        case 'fold': {
            const details = document.createElement('details');
            const summary = document.createElement('summary');
            summary.textContent = '∴ Thinking';
            summary.className = 'rc-thinking-summary';
            if (prefix) container.removeChild(prefix);
            container.removeChild(body);
            details.appendChild(summary);
            details.appendChild(body);
            container.appendChild(details);
            break;
        }
        case 'hide':
            container.style.display = 'none';
            break;
        case 'normal':
            container.classList.add('rc-thinking-normal');
            break;
    }
}

function scrollToBottom(panel) {
    const messages = panel.querySelector('#chat-messages');
    if (!messages) return;
    // Respect user scroll: if user has scrolled up, don't force scroll.
    if (panel.__userScrolled) return;
    messages.scrollTop = messages.scrollHeight;
}

function appendUserMessage(messagesEl, text) {
    const node = document.createElement('div');
    node.className = 'chat-msg chat-msg-user';
    node.innerHTML =
        `<div class="chat-msg-label">${escapeHtml(USER_LABEL)}</div>` +
        `<div class="chat-msg-text">${escapeHtml(text)}</div>`;
    messagesEl.appendChild(node);
    return node;
}

function createAssistantTurn(messagesEl) {
    const node = document.createElement('div');
    node.className = 'chat-msg chat-msg-assistant chat-progress-turn chat-msg-loading';
    node.innerHTML =
        `<div class="chat-msg-label">${escapeHtml(AGENT_LABEL)}</div>` +
        `<div class="chat-thinking-indicator" hidden>` +
        `<span class="thinking-dot"></span>` +
        `<span class="thinking-dot"></span>` +
        `<span class="thinking-dot"></span>` +
        `<span class="thinking-text">正在思考...</span>` +
        `</div>` +
        `<div class="chat-progress-stream"></div>`;
    node.__rcState = { thinkingByStep: new Map(), contentByStep: new Map() };
    messagesEl.appendChild(node);
    return node;
}

function finalizeAssistantTurn(turn, outcome) {
    if (!turn || !turn.isConnected) return;
    turn.classList.remove('chat-msg-loading');
    turn.classList.add(outcome === 'success' ? 'chat-progress-complete' : 'chat-progress-failed');

    // Convert content textContent to markdown HTML on finalization
    const contentBodies = turn.querySelectorAll('.rc-content-body');
    for (const body of contentBodies) {
        const raw = body.textContent;
        if (raw) {
            body.innerHTML = renderMarkdown(raw);
        }
    }

}

function renderMarkdown(text) {
    if (!text) return '';
    let html = escapeHtml(text);
    // Code blocks ```...```
    html = html.replace(/```(\w*)\n([\s\S]*?)```/g, '<pre><code>$2</code></pre>');
    // Inline code `...`
    html = html.replace(/`([^`]+)`/g, '<code>$1</code>');
    // Bold **...**
    html = html.replace(/\*\*(.+?)\*\*/g, '<strong>$1</strong>');
    // Italic *...*
    html = html.replace(/(?<!\*)\*(?!\*)(.+?)(?<!\*)\*(?!\*)/g, '<em>$1</em>');
    // Links [text](url)
    html = html.replace(/\[([^\]]+)\]\(([^)]+)\)/g, '<a href="$2" target="_blank" rel="noopener">$1</a>');
    // Unordered list items - xxx or * xxx
    html = html.replace(/^[-*] (.+)$/gm, '<li>$1</li>');
    html = html.replace(/(<li>[\s\S]*?<\/li>\n?)+/g, '<ul>$&</ul>');
    // Paragraphs (double newline)
    html = html.replace(/\n\n/g, '</p><p>');
    // Single newlines
    html = html.replace(/\n/g, '<br>');
    return '<p>' + html + '</p>';
}

function escapeHtml(text) {
    const div = document.createElement('div');
    div.textContent = text == null ? '' : String(text);
    return div.innerHTML;
}

function emitChatEvent(panel, name, payload = {}) {
    const opts = panel.__recallOptions || {};
    const enriched = {
        ...payload,
        sessionId: payload.sessionId !== undefined
            ? payload.sessionId
            : panel.__recall && panel.__recall.sessionId
    };
    const callbackMap = {
        session_changed: 'onSessionChange',
        turn_created: 'onTurnCreated',
        run_state: 'onRunState',
        progress: 'onProgress',
        chunks: 'onChunks',
        runtime_events: 'onRuntimeEvents',
        run_finished: 'onRunFinished',
        run_error: 'onRunError',
        thread_reset: 'onThreadReset'
    };
    try {
        if (typeof opts.onEvent === 'function') {
            opts.onEvent(name, enriched, panel);
        }
        const callbackName = callbackMap[name];
        if (callbackName && typeof opts[callbackName] === 'function') {
            opts[callbackName](enriched, panel);
        }
    } catch (err) {
        console.warn('[chat] event callback failed:', err);
    }
}
