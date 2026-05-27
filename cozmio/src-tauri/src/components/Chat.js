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
 *   2. Static UI chrome (panel labels, glyphs ※/●/⎿, CSS) — anchor §2.2 #2.
 *   3. The user's own input echoed in their bubble — anchor §2.2 #3.
 *
 * No code-synthesized phrases like "调用失败", "思考完成 (step N, Mtok)",
 * "model 出错: ...", "EmptyCompletion: ..." are allowed in this file.
 * The CI scan `verification/scan_no_synthesized_language.ps1` rejects them.
 */

const tauriCore = window.__TAURI__ && window.__TAURI__.core;
const tauriEvent = window.__TAURI__ && window.__TAURI__.event;
const invoke = tauriCore && tauriCore.invoke ? tauriCore.invoke : async () => null;

// Number of consecutive send failures that should force the session to be
// destroyed and re-created on the next user message. Keeps a transient
// network/model glitch recoverable without trapping the user in a dead session.
const MAX_CONSECUTIVE_SEND_FAILURES = 3;

// Static UI chrome (anchor §2.2 #2). These strings introduce the panel
// itself; they are not synthesized agent voice.
const EMPTY_STATE_TEXT = '问我你刚才在屏幕上看过什么。每个回答都会带证据帧引用。';
const INPUT_PLACEHOLDER = '我刚才在哪里看到 ... ？';
const PANEL_TITLE = '聊天';
const SEND_BUTTON_TEXT = '发送';
const USER_LABEL = '你';
const AGENT_LABEL = 'Cozmio';

export function createChat() {
    const panel = document.createElement('div');
    panel.id = 'panel-chat';
    panel.className = 'content-panel chat-panel';
    panel.innerHTML = `
        <div class="panel-title">${escapeHtml(PANEL_TITLE)}</div>
        <div class="chat-container">
            <div class="chat-messages" id="chat-messages">
                <div class="empty-state">${escapeHtml(EMPTY_STATE_TEXT)}</div>
            </div>
            <div class="chat-input-area">
                <input type="text" class="chat-input" id="chat-input" placeholder="${escapeHtml(INPUT_PLACEHOLDER)}" />
                <button class="btn btn-primary btn-small" id="chat-send-btn">${escapeHtml(SEND_BUTTON_TEXT)}</button>
            </div>
        </div>
    `;

    panel.__recall = {
        sessionId: null,
        starting: null,
        sendFailures: 0,
        wasActive: false,
        unlistenProgress: null,
        activeTurn: null
    };

    bindChatEvents(panel);
    bindLifecycleEvents(panel);
    return panel;
}

function bindChatEvents(panel) {
    const input = panel.querySelector('#chat-input');
    const sendBtn = panel.querySelector('#chat-send-btn');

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

        input.value = '';
        input.disabled = true;
        sendBtn.disabled = true;

        try {
            const sessionId = await ensureSession(panel);
            const reply = await invoke('recall_send_message', {
                sessionId,
                text: question
            });

            if (reply && Array.isArray(reply.chunks)) {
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
            }

            finalizeAssistantTurn(turn, reply && reply.abstained ? 'error' : 'success');
            panel.__recall.sendFailures = 0;
        } catch (err) {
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

        input.disabled = false;
        sendBtn.disabled = false;
        input.focus();
        scrollToBottom(panel);
    }

    sendBtn.addEventListener('click', sendMessage);
    input.addEventListener('keydown', (e) => {
        if (e.key === 'Enter' && !e.shiftKey) {
            e.preventDefault();
            sendMessage();
        }
    });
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
        const isActive = panel.classList.contains('active');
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
                finalizeAssistantTurn(turn, 'error');
                scrollToBottom(panel);
            });
        } else if (!isActive && wasActive) {
            closeSession(panel, 'panel_switch');
        }
    });
    observer.observe(panel, { attributes: true, attributeFilter: ['class'] });

    const exitHandler = () => closeSession(panel, 'app_close');
    window.addEventListener('beforeunload', exitHandler);
    window.addEventListener('pagehide', exitHandler);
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
    invoke('recall_close_session', { sessionId, reason }).catch(() => {});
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
    const turn = panel.__recall && panel.__recall.activeTurn;
    if (!turn || !turn.isConnected) return;
    const stream = turn.querySelector('.chat-progress-stream');
    if (!stream) return;

    const kind = String(payload.kind || '');
    if (kind !== 'raw_chunks') {
        // Drop legacy events; the matching RawChunk arrives separately.
        return;
    }
    const data = payload.data || {};
    const chunks = Array.isArray(data.chunks) ? data.chunks : [];
    for (const chunk of chunks) {
        renderChunk(stream, chunk, turn);
    }
    scrollToBottom(panel);
}

/**
 * Append one RawChunk to the stream. The chunk's only synthesized chrome
 * is glyph characters (`※`, `●`, `⎿`) which are anchor §2.2 #2 static UI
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
        const node = document.createElement('div');
        node.className = 'rc-tool-call';
        // `name(args_json)` — both fields verbatim from the model.
        node.innerHTML =
            `<span class="rc-glyph">●</span> ` +
            `<span class="rc-tool-name">${escapeHtml(String(chunk.name || ''))}</span>` +
            `<span class="rc-paren">(</span>` +
            `<span class="rc-args">${escapeHtml(String(chunk.args_json || ''))}</span>` +
            `<span class="rc-paren">)</span>`;
        stream.appendChild(node);
        return;
    }
    if (k === 'tool_call_returned') {
        const node = document.createElement('details');
        node.className = 'rc-tool-result';
        const body = String(chunk.response_json || '');
        node.open = body.length < 400; // short responses default open
        node.innerHTML =
            `<summary><span class="rc-glyph-indent">⎿</span> <span class="rc-tool-name">${escapeHtml(String(chunk.name || ''))}</span></summary>` +
            `<pre class="rc-raw">${escapeHtml(body)}</pre>`;
        stream.appendChild(node);
        return;
    }
    if (k === 'provider_raw_line') {
        const node = document.createElement('details');
        node.className = 'rc-provider-raw';
        node.innerHTML =
            `<summary><span class="rc-glyph-dim">▸</span> raw</summary>` +
            `<pre class="rc-raw rc-dim">${escapeHtml(String(chunk.raw || ''))}</pre>`;
        stream.appendChild(node);
        return;
    }
    if (k === 'provider_ended') {
        // Mechanical fact, kept folded by default — useful for audits but
        // not a primary UI element.
        const node = document.createElement('details');
        node.className = 'rc-provider-ended';
        const fr = String(chunk.finish_reason || '');
        const pt = chunk.prompt_tokens != null ? String(chunk.prompt_tokens) : '';
        const ct = chunk.completion_tokens != null ? String(chunk.completion_tokens) : '';
        node.innerHTML =
            `<summary><span class="rc-glyph-dim">▸</span> provider_ended</summary>` +
            `<pre class="rc-raw rc-dim">finish_reason=${escapeHtml(fr)}\nprompt_tokens=${escapeHtml(pt)}\ncompletion_tokens=${escapeHtml(ct)}</pre>`;
        stream.appendChild(node);
        return;
    }
    if (k === 'error') {
        const node = document.createElement('details');
        node.className = 'rc-error';
        node.open = true;
        const ek = String(chunk.error_kind || 'unknown');
        node.innerHTML =
            `<summary><span class="rc-glyph-error">●</span> <span class="rc-error-kind">${escapeHtml(ek)}</span></summary>` +
            `<pre class="rc-raw">${escapeHtml(String(chunk.raw || ''))}</pre>`;
        stream.appendChild(node);
        return;
    }
    if (k === 'retry') {
        const attempt = chunk.attempt || '?';
        const max = chunk.max_retries || '?';
        const wait = chunk.wait_secs || '?';
        const node = document.createElement('div');
        node.className = 'rc-retry';
        node.innerHTML =
            `<span class="rc-retry-glyph">⟳</span> ` +
            `<span class="rc-retry-text">retry ${attempt}/${max}</span>` +
            `<span class="rc-retry-wait"> ${wait}s</span>`;
        stream.appendChild(node);
        return;
    }
    // Unknown kind — drop silently.
}

function appendDelta(stream, byStep, cssKind, delta) {
    if (!delta) return;
    // Group deltas of the same kind into one paragraph; new node when no
    // current span exists. We use a simple "current run" pattern keyed by
    // `cssKind` rather than `step` because the new RawChunk shape doesn't
    // carry step on each chunk — the reactor emits them in order and the UI
    // simply concatenates contiguous deltas of the same kind.
    let span = stream.lastElementChild;
    if (!span || !span.classList || !span.classList.contains(`rc-${cssKind}`)) {
        const wrap = document.createElement('div');
        wrap.className = `rc-${cssKind}`;
        if (cssKind === 'thinking') {
            wrap.innerHTML = `<span class="rc-thinking-prefix">※ Thinking…</span><span class="rc-thinking-body"></span>`;
        } else {
            wrap.innerHTML = `<span class="rc-content-body"></span>`;
        }
        stream.appendChild(wrap);
        span = wrap;
    }
    const body = cssKind === 'thinking'
        ? span.querySelector('.rc-thinking-body')
        : span.querySelector('.rc-content-body');
    if (body) body.textContent += delta;
}

function scrollToBottom(panel) {
    const messages = panel.querySelector('#chat-messages');
    if (messages) messages.scrollTop = messages.scrollHeight;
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
        `<div class="chat-progress-stream"></div>`;
    node.__rcState = { thinkingByStep: new Map(), contentByStep: new Map() };
    messagesEl.appendChild(node);
    return node;
}

function finalizeAssistantTurn(turn, outcome) {
    if (!turn || !turn.isConnected) return;
    turn.classList.remove('chat-msg-loading');
    // CSS reflects state via class; no synthesized "已完成" / "调用失败"
    // text is written into the DOM.
    turn.classList.add(outcome === 'success' ? 'chat-progress-complete' : 'chat-progress-failed');
}

function escapeHtml(text) {
    const div = document.createElement('div');
    div.textContent = text == null ? '' : String(text);
    return div.innerHTML;
}
