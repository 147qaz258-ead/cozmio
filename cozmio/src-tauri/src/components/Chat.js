/**
 * Chat - Memory verification chat page
 */

const tauriCore = window.__TAURI__ && window.__TAURI__.core;
const invoke = tauriCore && tauriCore.invoke ? tauriCore.invoke : async () => null;

export function createChat() {
    const panel = document.createElement('div');
    panel.id = 'panel-chat';
    panel.className = 'content-panel chat-panel';
    panel.innerHTML = `
        <div class="panel-title">聊天</div>
        <div class="chat-container">
            <div class="chat-messages" id="chat-messages">
                <div class="empty-state">输入问题，验证 Cozmio 的记忆是否在工作。</div>
            </div>
            <div class="chat-input-area">
                <input type="text" class="chat-input" id="chat-input" placeholder="你现在记得关于我项目的什么？" />
                <button class="btn btn-primary btn-small" id="chat-send-btn">发送</button>
            </div>
        </div>
    `;
    bindChatEvents(panel);
    return panel;
}

function bindChatEvents(panel) {
    const input = panel.querySelector('#chat-input');
    const sendBtn = panel.querySelector('#chat-send-btn');

    async function sendMessage() {
        const question = input.value.trim();
        if (!question) return;

        const messages = panel.querySelector('#chat-messages');
        // Remove empty state if present
        const emptyState = messages.querySelector('.empty-state');
        if (emptyState) emptyState.remove();

        // Add user message
        messages.innerHTML += `<div class="chat-msg chat-msg-user"><div class="chat-msg-label">你</div><div class="chat-msg-text">${escapeHtml(question)}</div></div>`;

        // Add loading indicator
        messages.innerHTML += `<div class="chat-msg chat-msg-loading" id="chat-loading"><div class="chat-msg-label">Cozmio</div><div class="chat-msg-text">思考中...</div></div>`;
        messages.scrollTop = messages.scrollHeight;

        input.value = '';
        input.disabled = true;
        sendBtn.disabled = true;

        try {
            const answer = await invoke('chat_with_memory', { question });
            const loading = panel.querySelector('#chat-loading');
            if (loading) loading.remove();
            messages.innerHTML += `<div class="chat-msg chat-msg-assistant"><div class="chat-msg-label">Cozmio</div><div class="chat-msg-text">${escapeHtml(answer || '(空回答)')}</div></div>`;
        } catch (err) {
            const loading = panel.querySelector('#chat-loading');
            if (loading) loading.remove();
            messages.innerHTML += `<div class="chat-msg chat-msg-error"><div class="chat-msg-label">错误</div><div class="chat-msg-text">${escapeHtml(String(err))}</div></div>`;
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

function escapeHtml(text) {
    const div = document.createElement('div');
    div.textContent = text;
    return div.innerHTML;
}
