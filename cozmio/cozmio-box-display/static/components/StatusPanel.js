/**
 * StatusPanel - Kiosk homepage renderer for Box Display.
 * Homepage-first composition using the derived homepage state from static/main.js.
 */

import {
    agentImageForVisualState,
    compactAgeLabel,
    pickPrimaryTarget,
    presenceStatusLabel,
    presenceToneClass
} from './PresenceModel.js';

export function createKioskPanel() {
    const panel = document.createElement('div');
    panel.id = 'panel-status';
    panel.className = 'content-panel kiosk-homepage';
    return panel;
}

export function updateStatusPanel(panel, state) {
    if (!panel) return;

    const mergedState = {
        uiState: 'offline',
        visualState: 'offline',
        connectionLabel: '连接中...',
        hero: null,
        primaryCard: null,
        secondaryCards: [],
        statusCards: [],
        footerItems: [],
        presence: null,
        rawFacts: null,
        ...state
    };

    panel.__pendingState = mergedState;

    if (panel.__renderQueued) return;

    panel.__renderQueued = true;
    requestAnimationFrame(() => {
        panel.__renderQueued = false;
        const nextState = panel.__pendingState || mergedState;
        const nextSignature = buildPanelSignature(nextState);
        if (panel.__lastRenderSignature === nextSignature) return;

        panel.__lastRenderSignature = nextSignature;
        panel.dataset.uiState = nextState.uiState || 'offline';
        panel.dataset.visualState = nextState.visualState || 'offline';
        panel.innerHTML = renderPanel(nextState);
    });
}

function buildPanelSignature(state) {
    return JSON.stringify({
        uiState: state.uiState || 'offline',
        visualState: state.visualState || 'offline',
        connectionLabel: state.connectionLabel || '',
        heroTitle: state.hero?.title || '',
        heroSummary: state.hero?.summary || '',
        heroMeta: Array.isArray(state.hero?.meta) ? state.hero.meta.join('|') : '',
        primaryTitle: state.primaryCard?.title || '',
        primaryBody: state.primaryCard?.body || '',
        primaryTone: state.primaryCard?.tone || '',
        secondaryCards: (state.secondaryCards || []).map(card => [card.title, card.body, card.meta].join('|')),
        statusCards: (state.statusCards || []).map(card => [card.label, card.value, card.tone].join('|')),
        footerItems: (state.footerItems || []).join('|'),
        presenceStatus: state.presence?.overall_status || '',
        presenceSummary: state.presence?.summary || '',
        presenceTargets: (state.presence?.targets || []).map(target => [target.id, target.status, target.detail, target.heartbeat_age_secs].join('|')),
        rawFacts: JSON.stringify(state.rawFacts || null)
    });
}

function renderPanel(state) {
    return `
        <div class="home-shell tone-${escapeHtml(state.uiState || 'offline')}">
            ${renderHomeHero(state)}
            <section class="home-main-grid">
                ${renderPrimaryCard(state)}
                ${renderSecondaryCards(state)}
            </section>
            ${renderStatusRail(state)}
            ${renderFooterRail(state)}
        </div>
    `;
}

function renderHomeHero(state) {
    const presence = state.presence || { overall_status: 'unknown', summary: '', targets: [] };
    const primary = pickPrimaryTarget(presence);
    const visualState = state.visualState || 'idle';
    const imageSrc = agentImageForVisualState(visualState);
    const hero = state.hero || {};

    return `
        <section class="home-hero ${escapeHtml(presenceToneClass(presence.overall_status))}" data-visual-state="${escapeHtml(visualState)}">
            <div class="home-hero-character" aria-hidden="true">
                <div class="home-hero-character-stage">
                    <img class="home-hero-agent-img" src="${escapeHtml(imageSrc)}" alt="">
                </div>
            </div>
            <div class="home-hero-copy">
                <div class="section-label">${escapeHtml(hero.kicker || 'Cozmio Box')}</div>
                <h1 class="home-hero-title">${escapeHtml(hero.title || '首页准备中')}</h1>
                <p class="home-hero-summary">${escapeHtml(hero.summary || '设备正在整理当前首页内容。')}</p>
                <div class="home-hero-meta">
                    ${(hero.meta || []).map(item => `<span>${escapeHtml(item)}</span>`).join('')}
                </div>
                <div class="home-hero-presence">
                    <div class="home-presence-pill ${escapeHtml(presenceToneClass(presence.overall_status))}">
                        <span class="presence-led"></span>
                        <span>${escapeHtml(presenceStatusLabel(presence.overall_status))}</span>
                    </div>
                    <div class="home-presence-copy">${escapeHtml(primary?.detail || presence.summary || state.connectionLabel || '等待状态更新')}</div>
                </div>
            </div>
        </section>
    `;
}

function renderPrimaryCard(state) {
    const card = state.primaryCard || {};
    const tone = card.tone || state.uiState || 'offline';
    const facts = Array.isArray(card.facts) ? card.facts : [];

    return `
        <article class="home-primary-card tone-${escapeHtml(tone)}">
            <div class="module-header home-card-header">
                <span class="module-name">今天的首页内容</span>
                <span class="module-tag">${escapeHtml(primaryCardTag(state.uiState, tone))}</span>
            </div>
            <div class="home-primary-title">${escapeHtml(card.title || '正在准备内容')}</div>
            <div class="home-primary-body">${escapeHtml(card.body || '当前没有更多首页内容。')}</div>
            ${facts.length > 0 ? `
                <div class="home-fact-list">
                    ${facts.map(item => `<div class="home-fact-chip">${escapeHtml(item)}</div>`).join('')}
                </div>
            ` : ''}
        </article>
    `;
}

function renderSecondaryCards(state) {
    const cards = Array.isArray(state.secondaryCards) ? state.secondaryCards : [];

    return `
        <section class="home-secondary-column">
            <div class="section-label">继续看看</div>
            <div class="home-secondary-grid">
                ${cards.length > 0
                    ? cards.map(renderSecondaryCard).join('')
                    : renderSecondaryEmpty(state.uiState)}
            </div>
        </section>
    `;
}

function renderSecondaryCard(card) {
    return `
        <article class="home-secondary-card">
            <div class="home-secondary-title">${escapeHtml(card.title || '更多内容')}</div>
            <div class="home-secondary-body">${escapeHtml(card.body || '暂无内容')}</div>
            ${card.meta ? `<div class="home-secondary-meta">${escapeHtml(card.meta)}</div>` : ''}
        </article>
    `;
}

function renderSecondaryEmpty(uiState) {
    const copy = uiState === 'offline'
        ? '设备恢复连接后，这里会重新出现最近活动与补充内容。'
        : '当前没有更多次级内容，首页会在收到新事实后自动补全。';

    return `
        <article class="home-secondary-card is-empty">
            <div class="home-secondary-title">更多内容稍后出现</div>
            <div class="home-secondary-body">${escapeHtml(copy)}</div>
        </article>
    `;
}

function renderStatusRail(state) {
    const statusCards = Array.isArray(state.statusCards) ? state.statusCards : [];
    const presence = state.presence || { targets: [] };

    return `
        <section class="home-status-section">
            <div class="home-section-head">
                <div>
                    <div class="section-label">轻量状态</div>
                    <div class="home-section-title">设备状态一眼可读</div>
                </div>
            </div>
            <div class="home-status-grid">
                ${(statusCards.length > 0 ? statusCards.map(renderStatusCard).join('') : '')}
                ${presence.targets.map(renderPresenceSupportCard).join('')}
            </div>
        </section>
    `;
}

function renderStatusCard(card) {
    return `
        <article class="home-status-card tone-${escapeHtml(card.tone || 'idle')}">
            <div class="home-status-label">${escapeHtml(card.label || '状态')}</div>
            <div class="home-status-value">${escapeHtml(card.value || '-')}</div>
            ${card.detail ? `<div class="home-status-detail">${escapeHtml(card.detail)}</div>` : ''}
        </article>
    `;
}

function renderPresenceSupportCard(target) {
    return `
        <article class="home-status-card support ${escapeHtml(presenceToneClass(target.status))}">
            <div class="home-status-label">${escapeHtml(target.label)}</div>
            <div class="home-status-value">${escapeHtml(presenceStatusLabel(target.status))}</div>
            <div class="home-status-detail">${escapeHtml(target.detail || compactAgeLabel(target.heartbeat_age_secs))}</div>
        </article>
    `;
}

function renderFooterRail(state) {
    const items = Array.isArray(state.footerItems) ? state.footerItems.filter(Boolean) : [];
    const rawFacts = state.rawFacts;

    return `
        <section class="home-footer-rail">
            <div class="home-footer-items">
                ${items.map(item => `<span class="home-footer-pill">${escapeHtml(item)}</span>`).join('')}
            </div>
            ${rawFacts ? `
                <details class="raw-detail">
                    <summary>查看底层事实</summary>
                    <pre>${escapeHtml(JSON.stringify(rawFacts, null, 2))}</pre>
                </details>
            ` : ''}
        </section>
    `;
}

function primaryCardTag(uiState, tone) {
    if (uiState === 'alert' || tone === 'alert') return '提醒';
    if (uiState === 'active' || tone === 'active') return '处理中';
    if (uiState === 'offline' || tone === 'offline') return '离线';
    return '待机';
}

function escapeHtml(text) {
    if (typeof text !== 'string') return String(text ?? '');
    const div = document.createElement('div');
    div.textContent = text;
    return div.innerHTML;
}
