import { escapeHtml } from './Sessions/utils.js';

const PANEL_DEFS = {
    tasks: {
        title: '任务管理',
        subtitle: '诊断入口；没有任务队列 runtime consumer',
        badge: 'diagnostic',
        missing: 'task queue runtime, write/approve consumer, durable task event log',
        cards: [
            ['等待确认', 'Claude Code 请求写入权限', '来自执行端事件；确认入口仍以真实命令为准。'],
            ['运行中', 'Relay 手动执行会话', '只代表 manual executor，不代表自动调度。'],
            ['已完成', '最近验证产物', '通过会话/verification 文件回放，不靠卡片文字证明。']
        ]
    },
    messages: {
        title: '消息中心',
        subtitle: '诊断入口；没有统一消息 runtime consumer',
        badge: 'diagnostic',
        missing: 'message bus consumer, approval inbox, notification event ledger',
        cards: [
            ['权限请求', '写入、shell、外部连接都应落到真实 approval event。', '缺事件时显示为空诊断。'],
            ['执行事件', 'Relay / Claude Code / Recall 的事件可以在这里汇总。', '第一版不伪造后台调度。'],
            ['系统通知', '更新、硬件同步、OCR 状态可作为通知源。', '来源必须有命令或日志。']
        ]
    },
    marketplace: {
        title: 'Agent 市场',
        subtitle: '草稿位置；没有安装/运行 consumer',
        badge: 'draft',
        missing: 'package registry, installer command, permission contract, rollback ledger',
        cards: [
            ['本地可用', '只展示已注册 adapter / skill draft。', '安装路径未完成前不出现一键安装。'],
            ['推荐 Agent', '可展示候选 profile。', '不能把推荐当作已接线能力。'],
            ['发布', '未来连接 skill/export 审核。', '需要 artifact、版本、权限和撤回。']
        ]
    },
    team: {
        title: '专家团',
        subtitle: '草稿位置；没有 team runner consumer',
        badge: 'draft',
        missing: 'team runner, member event streams, parent/child transcript linkage',
        cards: [
            ['成员条件', 'profile、route、tool set、context surfaces、event stream。', '缺任一项就保持禁用。'],
            ['运行方式', '先做手动 team run，不做默认自动路由。', '代码不判断用户意图或任务阶段。'],
            ['回放', '父 run / 子 run 必须可关联。', '没有 transcript 就不能说团队完成。']
        ]
    },
    content: {
        title: '内容社区',
        subtitle: '草稿位置；没有发布/社区 consumer',
        badge: 'draft',
        missing: 'account sync, publish command, moderation/audit event trail',
        cards: [
            ['草稿', '可以从 Skill Draft Studio 生成经验草稿。', '草稿不等于已安装 skill。'],
            ['教程', '未来可发布验证过的流程。', '需要来源、适用条件和反例。'],
            ['收藏', '只做 UI 占位。', '没有同步/账号前不宣称社区能力。']
        ]
    }
};

export function createModulePanel(panelId) {
    const def = PANEL_DEFS[panelId];
    const panel = document.createElement('div');
    panel.id = `panel-${panelId}`;
    panel.className = `content-panel module-hub-panel module-${panelId}`;

    if (!def) {
        panel.innerHTML = '<div class="empty-state">未知模块</div>';
        return panel;
    }

    panel.innerHTML = `
        <div class="module-hub-shell">
            <header class="module-hub-header">
                <div>
                    <div class="module-hub-badge">${escapeHtml(def.badge)}</div>
                    <h1>${escapeHtml(def.title)}</h1>
                    <p>${escapeHtml(def.subtitle)}</p>
                </div>
                <button class="btn btn-secondary" type="button" data-switch-panel="office">返回办公室</button>
            </header>
            <section class="module-hub-grid">
                ${def.cards.map(([title, body, foot]) => renderCard(title, body, foot, def.badge)).join('')}
            </section>
            <section class="module-hub-contract">
                <h2>接线契约</h2>
                <p>disabled: ${escapeHtml(def.missing)}. Any action that changes agent behavior needs a config path, runtime consumer, event record, artifact/failure surface, and verification evidence first.</p>
            </section>
        </div>
    `;

    panel.addEventListener('click', (event) => {
        const switchTarget = event.target.closest('[data-switch-panel]');
        if (!switchTarget) return;
        panel.dispatchEvent(new CustomEvent('cozmio:switch-panel', {
            bubbles: true,
            detail: { panel: switchTarget.dataset.switchPanel }
        }));
    });

    return panel;
}

function renderCard(title, body, foot, badge) {
    return `
        <article class="module-hub-card state-${escapeHtml(badge)}">
            <span>${escapeHtml(badge)}</span>
            <h2>${escapeHtml(title)}</h2>
            <p>${escapeHtml(body)}</p>
            <small>${escapeHtml(foot)}</small>
            <button class="btn btn-secondary" type="button" disabled title="等待真实 runtime consumer">待接线</button>
        </article>
    `;
}
