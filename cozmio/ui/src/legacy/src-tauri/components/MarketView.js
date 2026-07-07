/**
 * MarketView - Expert / Skill / Connector marketplace
 * Placeholder page with tab switching, featured scenarios, and expert grid.
 */

function icon(name) {
    const icons = {
        search: '<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="11" cy="11" r="8"/><line x1="21" y1="21" x2="16.65" y2="16.65"/></svg>',
        star: '<svg viewBox="0 0 24 24" aria-hidden="true"><polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2"/></svg>',
        code: '<svg viewBox="0 0 24 24" aria-hidden="true"><polyline points="16 18 22 12 16 6"/><polyline points="8 6 2 12 8 18"/></svg>',
        plug: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 22v-5"/><path d="M9 8V2"/><path d="M15 8V2"/><path d="M18 8v5a6 6 0 0 1-12 0V8z"/></svg>'
    };
    return icons[name] || '';
}

const FEATURED_SCENARIOS = [
    {
        name: '代码审查助手',
        description: '自动审查代码变更，提供改进建议',
        experts: ['Claude', 'GPT-4', 'DeepSeek'],
        color: '#C96442'
    },
    {
        name: '文档写作工坊',
        description: '技术文档、API 说明、用户手册一键生成',
        experts: ['Claude', 'Gemini'],
        color: '#2D8A4E'
    },
    {
        name: '数据分析专家',
        description: '数据清洗、可视化、统计分析全流程',
        experts: ['GPT-4', 'CodeLlama'],
        color: '#D4A843'
    }
];

const EXPERT_CARDS = [
    { name: 'Claude', desc: '通用推理与代码生成，擅长长文本理解和多步骤任务', tags: ['推理', '代码', '写作'], color: '#C96442' },
    { name: 'GPT-4', desc: '多模态理解，强大的指令遵循和创意生成', tags: ['多模态', '推理', '翻译'], color: '#2D8A4E' },
    { name: 'DeepSeek Coder', desc: '专注代码生成和理解，支持多种编程语言', tags: ['代码', '补全', '调试'], color: '#3898EC' },
    { name: 'Llama 3', desc: '开源大模型，本地部署，隐私优先', tags: ['开源', '本地', '隐私'], color: '#D4A843' },
    { name: 'Gemini', desc: 'Google 多模态模型，擅长图片理解和搜索', tags: ['多模态', '搜索', '图片'], color: '#B53333' },
    { name: 'CodeLlama', desc: 'Meta 代码专用模型，支持长上下文代码补全', tags: ['代码', '补全', '长上下文'], color: '#8B5CF6' }
];

const FILTER_TAGS = ['全部', '推理', '代码', '写作', '多模态', '开源', '本地', '搜索'];

export function createMarketView() {
    const panel = document.createElement('div');
    panel.id = 'panel-market';
    panel.className = 'content-panel market-panel';

    let activeTab = 'expert';
    let activeFilter = '全部';

    panel.innerHTML = renderMarket(activeTab, activeFilter);

    // Bind tab switching
    panel.addEventListener('click', (e) => {
        const tabBtn = e.target.closest('[data-market-tab]');
        if (tabBtn) {
            activeTab = tabBtn.dataset.marketTab;
            panel.innerHTML = renderMarket(activeTab, activeFilter);
            return;
        }

        const filterBtn = e.target.closest('[data-filter-tag]');
        if (filterBtn) {
            activeFilter = filterBtn.dataset.filterTag;
            panel.innerHTML = renderMarket(activeTab, activeFilter);
            return;
        }
    });

    return panel;
}

function renderMarket(activeTab, activeFilter) {
    const filteredExperts = activeFilter === '全部'
        ? EXPERT_CARDS
        : EXPERT_CARDS.filter(e => e.tags.includes(activeFilter));

    return `
        <div class="market-header">
            <div class="market-header-left">
                <div class="market-eyebrow">MARKETPLACE</div>
                <div class="market-title">专家</div>
                <div class="market-subtitle">发现、连接和管理你的 AI 专家与技能</div>
            </div>
            <div class="market-header-actions">
                <div class="market-search">
                    <span class="market-search-icon">${icon('search')}</span>
                    <input type="text" class="market-search-input" placeholder="搜索专家、技能...">
                </div>
                <button class="btn btn-secondary btn-small">我的专家</button>
            </div>
        </div>

        <div class="market-tabs">
            <button class="market-tab ${activeTab === 'expert' ? 'active' : ''}" data-market-tab="expert">
                <span class="market-tab-icon">${icon('star')}</span>
                专家
            </button>
            <button class="market-tab ${activeTab === 'skill' ? 'active' : ''}" data-market-tab="skill">
                <span class="market-tab-icon">${icon('code')}</span>
                技能
            </button>
            <button class="market-tab ${activeTab === 'connector' ? 'active' : ''}" data-market-tab="connector">
                <span class="market-tab-icon">${icon('plug')}</span>
                连接器
            </button>
        </div>

        ${activeTab === 'expert' ? renderExpertContent(filteredExperts, activeFilter) : renderPlaceholderContent(activeTab)}
    `;
}

function renderExpertContent(experts, activeFilter) {
    return `
        <div class="market-body">
            <div class="market-section">
                <div class="market-section-title">精选场景</div>
                <div class="market-scenarios">
                    ${FEATURED_SCENARIOS.map(s => `
                        <div class="market-scenario-card">
                            <div class="scenario-color-bar" style="background: ${s.color};"></div>
                            <div class="scenario-body">
                                <div class="scenario-name">${s.name}</div>
                                <div class="scenario-desc">${s.description}</div>
                                <div class="scenario-experts">
                                    ${s.experts.map(e => `<span class="scenario-expert-pill">${e}</span>`).join('')}
                                </div>
                            </div>
                        </div>
                    `).join('')}
                </div>
            </div>

            <div class="market-section">
                <div class="market-section-title">专家</div>
                <div class="market-filters">
                    ${FILTER_TAGS.map(tag => `
                        <button class="market-filter-tag ${activeFilter === tag ? 'active' : ''}" data-filter-tag="${tag}">${tag}</button>
                    `).join('')}
                </div>
                <div class="market-expert-grid">
                    ${experts.map(e => `
                        <div class="market-expert-card">
                            <div class="expert-avatar" style="background: ${e.color};">${e.name.charAt(0)}</div>
                            <div class="expert-name">${e.name}</div>
                            <div class="expert-desc">${e.desc}</div>
                            <div class="expert-tags">
                                ${e.tags.map(t => `<span class="expert-tag">${t}</span>`).join('')}
                            </div>
                        </div>
                    `).join('')}
                </div>
            </div>
        </div>
    `;
}

function renderPlaceholderContent(tab) {
    const labels = { skill: '技能', connector: '连接器' };
    const label = labels[tab] || tab;
    return `
        <div class="market-body">
            <div class="market-placeholder">
                <div class="market-placeholder-icon">${tab === 'skill' ? icon('code') : icon('plug')}</div>
                <h3>${label}市场</h3>
                <p>${label}市场正在建设中，敬请期待。</p>
                <p class="market-placeholder-hint">后续将支持自定义技能和外部连接器的浏览、安装和管理。</p>
            </div>
        </div>
    `;
}

export async function loadMarketView(panel) {
    // Future: load real data from backend
}
