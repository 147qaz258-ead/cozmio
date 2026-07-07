import { createChat } from './Chat.js';

export function createRecallWorkbench() {
    const panel = document.createElement('div');
    panel.id = 'panel-recall';
    panel.className = 'content-panel recall-workbench-panel';

    const chat = createChat({
        panelId: 'panel-recall-chat',
        embedded: true,
        className: 'recall-center-chat',
        showTitle: false,
        showDraftButton: false,
        emptyStateText: '问我你刚才在屏幕上看过什么，或者让我帮你处理任务。',
        inputPlaceholder: '输入消息...',
        onEvent: () => {}
    });

    // Artifacts panel (collapsible, placeholder)
    const artifactsPanel = document.createElement('aside');
    artifactsPanel.className = 'artifacts-panel';
    artifactsPanel.id = 'artifacts-panel';
    artifactsPanel.innerHTML = `
        <div class="artifacts-header">
            <span class="artifacts-title">Artifacts</span>
            <button class="artifacts-close-btn" id="artifacts-close-btn" title="关闭面板">
                <svg viewBox="0 0 24 24" width="16" height="16" stroke="currentColor" stroke-width="1.8" fill="none" stroke-linecap="round" stroke-linejoin="round"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg>
            </button>
        </div>
        <div class="artifacts-body">
            <div class="artifacts-empty">
                <svg viewBox="0 0 24 24" width="32" height="32" stroke="currentColor" stroke-width="1.5" fill="none" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="18" height="18" rx="2"/><path d="M8 7h8"/><path d="M8 11h8"/><path d="M8 15h5"/></svg>
                <p>代码预览和 diff 将显示在这里</p>
            </div>
        </div>
    `;

    const shell = document.createElement('div');
    shell.className = 'recall-workbench';
    shell.appendChild(chat);
    shell.appendChild(artifactsPanel);
    panel.appendChild(shell);

    // Toggle artifacts panel
    panel.__artifactsOpen = false;
    panel.__recallWorkbench = { chat, artifactsPanel };

    // Close button
    setTimeout(() => {
        const closeBtn = artifactsPanel.querySelector('#artifacts-close-btn');
        if (closeBtn) {
            closeBtn.addEventListener('click', () => {
                panel.__artifactsOpen = false;
                shell.classList.remove('artifacts-visible');
                artifactsPanel.classList.remove('open');
            });
        }
    }, 0);

    setTimeout(() => loadRecallWorkbench(panel).catch(() => {}), 0);
    return panel;
}

export async function loadRecallWorkbench(panel) {
    const workbench = panel.__recallWorkbench;
    if (!workbench) return;
    if (panel.classList.contains('active') && workbench.chat && workbench.chat.__recallApi) {
        await workbench.chat.__recallApi.ensureSession();
    }
}

/**
 * Toggle the artifacts panel open/closed
 */
export function toggleArtifacts(panel) {
    const workbench = panel.__recallWorkbench;
    if (!workbench) return;
    const shell = panel.querySelector('.recall-workbench');
    const artifactsPanel = workbench.artifactsPanel;
    panel.__artifactsOpen = !panel.__artifactsOpen;
    if (panel.__artifactsOpen) {
        shell.classList.add('artifacts-visible');
        artifactsPanel.classList.add('open');
    } else {
        shell.classList.remove('artifacts-visible');
        artifactsPanel.classList.remove('open');
    }
}
