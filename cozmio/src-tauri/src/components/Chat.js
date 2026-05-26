/**
 * Chat - Recall Agent chat panel
 *
 * Drives a session-scoped multi-turn conversation against the Recall Agent
 * (`recall_start_session` / `recall_send_message` / `recall_close_session`).
 * The panel itself is pure UI; all semantic work (question routing, evidence
 * synthesis, refusal logic) lives in the Rust Recall Agent.
 */

const tauriCore = window.__TAURI__ && window.__TAURI__.core;
const tauriEvent = window.__TAURI__ && window.__TAURI__.event;
const invoke = tauriCore && tauriCore.invoke ? tauriCore.invoke : async () => null;

// Number of consecutive send failures that should force the session to be
// destroyed and re-created on the next user message. Keeps a transient
// network/model glitch recoverable without trapping the user in a dead session.
const MAX_CONSECUTIVE_SEND_FAILURES = 3;

const EMPTY_STATE_TEXT = '问我你刚才在屏幕上看过什么。每个回答都会带证据帧引用。';
const INPUT_PLACEHOLDER = '我刚才在哪里看到 ... ？';

export function createChat() {
    const panel = document.createElement('div');
    panel.id = 'panel-chat';
    panel.className = 'content-panel chat-panel';
    panel.innerHTML = `
        <div class="panel-title">聊天</div>
        <div class="chat-container">
            <div class="chat-messages" id="chat-messages">
                <div class="empty-state">${escapeHtml(EMPTY_STATE_TEXT)}</div>
            </div>
            <div class="chat-input-area">
                <input type="text" class="chat-input" id="chat-input" placeholder="${escapeHtml(INPUT_PLACEHOLDER)}" />
                <button class="btn btn-primary btn-small" id="chat-send-btn">发送</button>
            </div>
        </div>
    `;

    // Per-panel session state. We attach to the DOM node so multiple panels
    // (or future re-mounts) don't collide on a module-level singleton.
    panel.__recall = {
        sessionId: null,
        starting: null, // in-flight start_session promise, if any
        sendFailures: 0,
        wasActive: false,
        unlistenProgress: null, // disposes the recall_progress:<sid> listener
        // Currently active progress turn. We keep completed turns in the DOM
        // so the user can revisit the full timeline after the request ends.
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

        // Render user bubble.
        appendMessage(messages, 'user', '你', question);

        // Render a persistent progress turn. Streaming progress events flow
        // into a <div class="chat-progress-stream"> inside this bubble and
        // the completed turn stays in the transcript after the request ends.
        const loading = appendMessage(messages, 'assistant', 'Cozmio', '');
        loading.classList.add('chat-msg-loading', 'chat-progress-turn');
        const loadingText = loading.querySelector('.chat-msg-text');
        loadingText.innerHTML = `
            <div class="chat-progress-status">思考中...</div>
            <div class="chat-progress-stream"></div>
        `;
        panel.__recall.activeTurn = loading;
        messages.scrollTop = messages.scrollHeight;

        input.value = '';
        input.disabled = true;
        sendBtn.disabled = true;

        try {
            const sessionId = await ensureSession(panel);
            // v1 RP-3: backend now returns a structured RecallChatReply instead
            // of a bare string so the UI can distinguish abstain / no-evidence /
            // empty bug paths instead of falling back to a hardcoded placeholder.
            const reply = await invoke('recall_send_message', {
                sessionId,
                text: question
            });
            const abstained = !!(reply && reply.abstained);
            finalizeProgressTurn(panel, abstained ? 'error' : 'success');

            if (!reply || typeof reply !== 'object') {
                appendMessage(messages, 'error', 'Cozmio',
                    '[reactor 返回非结构化结果，这是上游 bug] ' + String(reply));
            } else if (abstained) {
                appendMessage(messages, 'error', 'Cozmio',
                    reply.text || '[abstain 但 text 为空，这是上游 bug]');
            } else if (!reply.text || !reply.text.trim()) {
                appendMessage(messages, 'error', 'Cozmio',
                    `[reactor 返回 abstained=false 但 text 为空，这是上游 bug] steps_used=${reply.steps_used}`);
            } else {
                // v2 RP-7: assistant bubble carries the raw model answer with
                // no warning prefix injected by code. The optional
                // no_evidence_warning rides as a separate, smaller bubble so
                // the user sees the model's words verbatim.
                appendMessage(messages, 'assistant', 'Cozmio', reply.text);
                if (reply.no_evidence_warning) {
                    appendMessage(messages, 'evidence-warning', 'Cozmio',
                        '此回答没有引用屏幕证据帧 / 段。如需追溯，可以追问"哪些帧能证明"。');
                }
            }
            panel.__recall.sendFailures = 0;
        } catch (err) {
            finalizeProgressTurn(panel, 'error');
            const errText = String(err);
            appendMessage(messages, 'error', '错误', errText);

            // If the failure happened during start_session, the session is
            // already null and we just surface the backend error verbatim.
            if (panel.__recall.sessionId) {
                panel.__recall.sendFailures += 1;
                if (panel.__recall.sendFailures >= MAX_CONSECUTIVE_SEND_FAILURES) {
                    // Drop the session; next sendMessage will try to start a
                    // fresh one. We close best-effort but ignore any error
                    // because the session may already be unhealthy.
                    const staleId = panel.__recall.sessionId;
                    panel.__recall.sessionId = null;
                    panel.__recall.sendFailures = 0;
                    // Tear down any active progress listener for the stale
                    // session before invoking close — no point in receiving
                    // events for a session we already gave up on.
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
        messages.scrollTop = messages.scrollHeight;
    }

    sendBtn.addEventListener('click', sendMessage);
    input.addEventListener('keydown', (e) => {
        if (e.key === 'Enter' && !e.shiftKey) {
            e.preventDefault();
            sendMessage();
        }
    });
}

/**
 * Ensure a Recall Agent session exists for this panel. Surfaces backend
 * errors verbatim (e.g. ollama-not-running messages) by re-throwing.
 *
 * Concurrent callers share the same in-flight start promise so we never
 * issue two `recall_start_session` calls for one panel.
 */
async function ensureSession(panel) {
    const state = panel.__recall;
    if (state.sessionId) return state.sessionId;
    if (state.starting) return state.starting;

    state.starting = (async () => {
        try {
            const sessionId = await invoke('recall_start_session');
            if (!sessionId) {
                throw new Error('recall_start_session 返回空 session_id');
            }
            state.sessionId = sessionId;
            state.sendFailures = 0;

            // Subscribe to per-session progress events so the chat UI can
            // stream "thinking" / tool_call / tool_result / abstain / error
            // updates while `recall_send_message` is awaiting. The channel
            // name MUST match the Rust side's
            // `format!("recall_progress:{}", session_id)`.
            //
            // Best-effort: if `tauriEvent` is missing (e.g. running in a
            // browser harness) we just skip the listener. The await on
            // `recall_send_message` still produces the final answer; the
            // user will simply see the static "思考中..." until it resolves.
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
            // v2 #11: drop the "Recall Agent 启动失败：" Chinese wrapper —
            // anchor spec §5.2 says raw transport error reaches the user, no
            // friendly recoating.
            throw err;
        } finally {
            state.starting = null;
        }
    })();

    return state.starting;
}

/**
 * Detect when the chat panel becomes active vs inactive (sidebar nav) and
 * when the window is being closed. Start the session on first activation;
 * close it on deactivation or app exit.
 */
function bindLifecycleEvents(panel) {
    const observer = new MutationObserver(() => {
        const isActive = panel.classList.contains('active');
        const wasActive = panel.__recall.wasActive;
        panel.__recall.wasActive = isActive;

        if (isActive && !wasActive) {
            // Best-effort: kick off start so the first message has lower
            // latency and surface the start error early. Errors are also
            // surfaced (and re-attempted) inside ensureSession on send.
            ensureSession(panel).catch((err) => {
                const messages = panel.querySelector('#chat-messages');
                if (!messages) return;
                const emptyState = messages.querySelector('.empty-state');
                if (emptyState) emptyState.remove();
                appendMessage(messages, 'error', '错误', String(err.message || err));
                messages.scrollTop = messages.scrollHeight;
            });
        } else if (!isActive && wasActive) {
            closeSession(panel, 'panel_switch');
        }
    });
    observer.observe(panel, { attributes: true, attributeFilter: ['class'] });

    // App-exit / window-hide cleanup. `beforeunload` fires for full reloads;
    // for Tauri "hide on close" we additionally listen to `pagehide`.
    const exitHandler = () => closeSession(panel, 'app_close');
    window.addEventListener('beforeunload', exitHandler);
    window.addEventListener('pagehide', exitHandler);
}

function closeSession(panel, reason) {
    const state = panel.__recall;
    const sessionId = state.sessionId;
    if (!sessionId) return;
    // Dispose the per-session progress listener BEFORE clearing the
    // sessionId so a stray event arriving on the channel can't try to
    // touch a half-torn-down panel.
    if (state.unlistenProgress) {
        try { state.unlistenProgress(); } catch (_) {}
        state.unlistenProgress = null;
    }
    state.sessionId = null;
    state.sendFailures = 0;
    // Fire-and-forget: we don't block UI on close, and any error here is not
    // actionable from the user's perspective.
    invoke('recall_close_session', { sessionId, reason }).catch(() => {});
}

/**
 * Render a single progress event into the loading bubble.
 *
 * Streaming events are factual mirrors of the Rust trace: step_start,
 * tool_call, tool_result, model_step_end, error, abstain. The final answer
 * itself is rendered by the existing `recall_send_message` await path —
 * we deliberately ignore `final_answer` here to avoid double-rendering.
 *
 * Per AGENTS.md `语义边界原则`: this function only displays facts the
 * backend already emitted (tool name, ok flag, duration, error summary).
 * It does NOT compute its own labels like "stuck" / "fast" / "important".
 */
function handleProgress(panel, payload) {
    if (!payload || typeof payload !== 'object') return;
    const loading = panel.__recall?.activeTurn;
    if (!loading || !loading.isConnected) return; // No active turn — drop the event.
    const stream = loading.querySelector('.chat-progress-stream');
    const status = loading.querySelector('.chat-progress-status');
    if (!stream) return;

    const kind = String(payload.kind || '');
    const data = payload.data || {};
    const step = typeof payload.step === 'number' ? payload.step : null;

    // `final_answer` is rendered by the existing await path — ignore it
    // here so the user doesn't see the answer twice.
    if (kind === 'final_answer') return;
    // `session_end` shouldn't fire during an active send; if it does we
    // also don't have anything to show — drop it.
    if (kind === 'session_end') return;

    let line = null;

    if (kind === 'step_start') {
        if (status) {
            status.textContent = step != null
                ? `[step ${step}] 思考中...`
                : '思考中...';
        }
        return; // status updated in-place, nothing to append
    }

    if (kind === 'model_step_end') {
        const tok = typeof data.completion_tokens === 'number'
            ? data.completion_tokens : '?';
        const thinking = typeof data.thinking === 'string' ? data.thinking : '';

        if (thinking.trim().length === 0) {
            // No thinking text (non-reasoning model or empty stream): keep
            // the single-line summary so the timeline isn't cluttered.
            line = `<span class="chat-progress-model">✓ 思考完成 (step ${step ?? '?'}, ${escapeHtml(String(tok))}tok)</span>`;
        } else {
            // Reasoning model emitted thinking text. Show a foldable
            // <details> panel so the timeline stays compact by default but
            // the user can open it to inspect the reasoning trace
            // (Claude-Code style). Browser-native — no JS toggle needed.
            line = `<details class="chat-progress-thinking"><summary class="chat-progress-model">✓ 思考完成 (step ${step ?? '?'}, ${escapeHtml(String(tok))}tok) · 点击查看思考</summary><pre class="chat-progress-thinking-body">${escapeHtml(thinking)}</pre></details>`;
        }
    } else if (kind === 'tool_call') {
        const toolName = String(data.tool_name || 'unknown');
        let argsStr = '';
        try { argsStr = JSON.stringify(data.arguments ?? {}); }
        catch (_) { argsStr = String(data.arguments); }
        if (argsStr.length > 200) argsStr = argsStr.slice(0, 200) + '…';
        line = `<span class="chat-progress-tool">🔧 调用工具：${escapeHtml(toolName)} 参数：${escapeHtml(argsStr)}</span>`;
    } else if (kind === 'tool_result') {
        const toolName = String(data.tool_name || 'unknown');
        const ok = !!data.ok;
        const ms = typeof data.duration_ms === 'number' ? data.duration_ms : 0;
        let s = `<span class="chat-progress-tool-result">↳ ${escapeHtml(toolName)} ok=${ok ? 'true' : 'false'} 耗时${escapeHtml(String(ms))}ms</span>`;
        if (data.error_summary) {
            s += `<br><span class="chat-progress-error">  错误：${escapeHtml(String(data.error_summary))}</span>`;
        }
        line = s;
    } else if (kind === 'error') {
        const msg = String(data.message || '');
        const layer = String(data.layer || '');
        line = `<span class="chat-progress-error">✗ ${escapeHtml(layer)} 出错：${escapeHtml(msg)}</span>`;
    } else if (kind === 'abstain') {
        const reason = String(data.reason || '');
        line = `<span class="chat-progress-abstain">⚠️ 弃答：${escapeHtml(reason)}</span>`;
    } else if (kind === 'model_chunk') {
        // Streaming token chunks — appended to a single <span> per step so
        // they grow inline rather than producing one line per chunk.
        // Reactor emits `delta` (text) + `chunk_kind` ("thinking"|"content").
        // We render thinking and content into separate spans so the user
        // can distinguish "model is reasoning" from "model is answering".
        const delta = String(data.delta || '');
        const chunkKind = data.chunk_kind === 'thinking' ? 'thinking' : 'content';
        if (!delta) return;
        const sel = `.chat-progress-chunk[data-step="${step}"][data-chunk-kind="${chunkKind}"]`;
        let chunkSpan = stream.querySelector(sel);
        if (!chunkSpan) {
            chunkSpan = document.createElement('span');
            chunkSpan.className = `chat-progress-chunk chat-progress-chunk-${chunkKind}`;
            chunkSpan.setAttribute('data-step', String(step));
            chunkSpan.setAttribute('data-chunk-kind', chunkKind);
            const wrap = document.createElement('div');
            wrap.appendChild(chunkSpan);
            stream.appendChild(wrap);
        }
        chunkSpan.textContent += delta;
        scrollToBottom(panel);
        return;
    } else {
        // Unknown kind — drop silently rather than rendering arbitrary
        // payloads from a future Rust version.
        return;
    }

    const div = document.createElement('div');
    div.className = 'chat-progress-line';
    div.innerHTML = line;
    stream.appendChild(div);
    scrollToBottom(panel);
}

function scrollToBottom(panel) {
    const messages = panel.querySelector('#chat-messages');
    if (messages) messages.scrollTop = messages.scrollHeight;
}

function appendMessage(messagesEl, kind, label, text) {
    const node = document.createElement('div');
    node.className = `chat-msg chat-msg-${kind}`;
    node.innerHTML = `
        <div class="chat-msg-label">${escapeHtml(label)}</div>
        <div class="chat-msg-text">${escapeHtml(text)}</div>
    `;
    messagesEl.appendChild(node);
    return node;
}

function finalizeProgressTurn(panel, outcome) {
    const turn = panel.__recall?.activeTurn;
    if (!turn || !turn.isConnected) {
        panel.__recall.activeTurn = null;
        return;
    }

    const status = turn.querySelector('.chat-progress-status');
    if (status) {
        status.textContent = outcome === 'success' ? '已完成' : '调用失败';
    }
    turn.classList.remove('chat-msg-loading');
    turn.classList.add(outcome === 'success' ? 'chat-progress-complete' : 'chat-progress-failed');
    panel.__recall.activeTurn = null;
}

function escapeHtml(text) {
    const div = document.createElement('div');
    div.textContent = text == null ? '' : String(text);
    return div.innerHTML;
}
