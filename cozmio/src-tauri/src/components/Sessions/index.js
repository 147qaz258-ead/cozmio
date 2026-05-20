import { DEFAULT_ADAPTERS, escapeHtml } from './utils.js';
import { renderAdapterCards, loadExecutorAdapters } from './adapter-cards.js';
import { loadSessionList } from './session-list.js';
import {
    showSessionDetail,
    recordSessionFeedback,
    recordEpisodeFeedback,
    convertSessionToEval,
    acceptMemorySuggestion,
    acceptMemorySuggestionCorrected,
    ignoreMemorySuggestion,
    createSelfIterationProposal,
    dispatchSelfIteration
} from './session-detail.js';
import {
    loadShadowProposals,
    resolveShadowProposal,
    convertShadowProposal,
    createEvalCaseFromShadow,
    runShadowBehaviorEval
} from './shadow-proposals.js';
import { loadDecisions, resolveDecision, dismissDecision } from './decision-queue.js';

export function createSessions() {
    const panel = document.createElement('div');
    panel.id = 'panel-history';
    panel.className = 'content-panel sessions-panel';
    panel.innerHTML = `
        <div class="panel-title">会话</div>
        <div class="sessions-toolbar">
            <div>
                <div class="section-title">执行会话</div>
                <div class="section-subtitle">按统一执行端事件显示真实会话，不把某个执行来源当作产品中心。</div>
            </div>
            <button class="btn btn-primary" data-action="create-self-iteration">创建自我迭代会话</button>
        </div>

        <div class="executor-status-grid" id="executor-status-grid">
            ${renderAdapterCards(DEFAULT_ADAPTERS)}
        </div>

        <div class="module-card shadow-panel" id="shadow-proposals-panel">
            <div class="module-header">
                <span class="module-name">影子提案</span>
                <span class="module-tag">Shadow Mode</span>
            </div>
            <div class="empty-state">正在读取影子提案...</div>
        </div>

        <div class="module-card decision-queue-panel" id="decision-queue-panel">
            <div class="module-header">
                <span class="module-name">决策队列</span>
                <span class="module-tag">Decisions</span>
            </div>
            <div class="empty-state">正在读取决策...</div>
        </div>

        <div class="sessions-layout">
            <div class="session-list" id="session-list">
                <div class="empty-state">暂无会话</div>
            </div>
            <div class="session-detail-pane" id="session-detail">
                <div class="empty-state">选择一个会话查看统一事件轨迹。</div>
            </div>
        </div>
    `;

    panel.addEventListener('click', async (event) => {
        const action = event.target.closest('[data-action]')?.dataset.action;
        if (action === 'create-self-iteration') {
            await createSelfIterationProposal(panel);
        }
        if (action === 'dispatch-self-iteration') {
            await dispatchSelfIteration(panel);
        }
        if (action === 'accept-shadow') {
            await resolveShadowProposal(panel, event.target.closest('[data-shadow-id]')?.dataset.shadowId, 'accept');
        }
        if (action === 'reject-shadow') {
            await resolveShadowProposal(panel, event.target.closest('[data-shadow-id]')?.dataset.shadowId, 'reject');
        }
        if (action === 'convert-shadow') {
            await convertShadowProposal(panel, event.target.closest('[data-shadow-id]')?.dataset.shadowId);
        }
        if (action === 'shadow-to-eval') {
            await createEvalCaseFromShadow(panel, event.target.closest('[data-shadow-id]')?.dataset.shadowId);
        }
        if (action === 'run-shadow-behavior-eval') {
            await runShadowBehaviorEval(panel);
        }
        if (action === 'resolve-decision') {
            const id = event.target.closest('[data-decision-id]')?.dataset.decisionId;
            const resolution = prompt('Resolution:');
            if (id && resolution) await resolveDecision(panel, id, resolution);
        }
        if (action === 'dismiss-decision') {
            const id = event.target.closest('[data-decision-id]')?.dataset.decisionId;
            if (id) await dismissDecision(panel, id);
        }
        if (action === 'session-feedback') {
            await recordSessionFeedback(panel, event.target.closest('[data-session-feedback]'));
        }
        if (action === 'episode-feedback') {
            await recordEpisodeFeedback(panel, event.target.closest('[data-action="episode-feedback"]'));
        }
        if (action === 'accept-memory-suggestion') {
            await acceptMemorySuggestion(panel, event.target.closest('[data-suggestion-id]'));
        }
        if (action === 'accept-memory-suggestion-corrected') {
            await acceptMemorySuggestionCorrected(panel, event.target.closest('[data-suggestion-id]'));
        }
        if (action === 'ignore-memory-suggestion') {
            await ignoreMemorySuggestion(panel, event.target.closest('[data-suggestion-id]'));
        }
        if (action === 'session-to-eval') {
            await convertSessionToEval(panel, event.target.closest('[data-session-id]'));
        }
    });

    return panel;
}

export async function loadSessions(panel) {
    await Promise.all([
        loadExecutorAdapters(panel),
        loadSessionList(panel, showSessionDetail),
        loadShadowProposals(panel),
        loadDecisions(panel)
    ]);
}
