# Cozmio 宣传 + Build-in-Public 启动设计

Date: 2026-05-27
Type: 传统软件实现型 + 内容运营策略
Status: Drafted, awaiting user review
Anchors（参考，不修改）：
- `docs/superpowers/specs/2026-05-27-world-anchor.md`（世界初衷）
- `docs/superpowers/research/2026-05-27-cozmio-world-critique-report.md`（Claude Code 视角批判）
- `docs/promotion/2026-05-27-article-draft-written-better-than-lived.md`（公众号文章初稿）

---

## 0. 这份 spec 是什么

把今天讨论锁定的"build-in-public 7 日 + 兴趣计数 + admin 扩展"3 件事变成可执行设计。

具体覆盖：

1. 公众号 Day 0 文章（已起草，存 `docs/promotion/`）
2. 网页前端：hero 区改造 + 2 个新路由（`/use/cozmio/journal/` + `/use/cozmio/interest/`）
3. 后端 API：`interest.ts` 公开端点 + `admin/interest.ts` 管理端点
4. admin 后台：复用现有 admin layout，加 `/admin/interest` 子页
5. 邮件通知：每日 23:30 + 单次 ≥50 突发 + 周报
6. 7 日发文时序

**不覆盖**：

- 公众号文章内容创作（你手写）
- Day 1-7 日记内容（你每天人工写）
- 移动端 native app
- 二级营销页（FAQ / 详细功能介绍 / 视频）

---

## 1. 高层 Reframing 讨论记录（brainstorming skill 强制留痕）

### 1.1 用户原 framing

公众号顿悟文 + 招募页（点击 + 邮箱）+ admin 后台看数据 + 主动联系。

### 1.2 三个备选 framing

**A. 已经活着的证据（build-in-public）**：不做 waitlist，做"用 Cozmio 一周"日记系列；每天发一条真实截图 + 一句话观察。

**B. 集体推理 / 行业讨论**：把"写得比活得好"做成公开测验，让别人提交他们用过的"名不副实"AI 产品；做行业 ranking，Cozmio 当配角。

**C. 用户原方案极简版**：公众号文 + 招募页 + admin 看数据，按用户原想法做。

### 1.3 推荐与最终选择

**推荐**：A + C 组合（不是单选）。

**最终选择**：A + C 组合。

**理由记录**（用户原话引述）：
- 用户："我希望的话首先你可以写一个计划然后去做一个对于网页的一个桌面端的一个上传"
- 用户："我的想法只是入口，不是终局，肯定是最优方案"
- 用户："关键我是要正反馈，同时还要人来使用"

A + C 组合解释：
- A 提供"真活着的证据"（7 日 daily log），强迫 Cozmio 这一周必须能跑
- C 提供"立刻可行动的入口"（waitlist 第 1 天就开），让点击的人立刻有动作
- 两者并行而非串行，避免"先做完才宣传"的传统路径风险

### 1.4 不推荐的方案

- **不推荐 B**：narrative 力强但 Cozmio 是配角，转化率最低；如果目标是"让人用 Cozmio"，不适合
- **不推荐严格 7 日 A**：要求 Cozmio 1-2 天内修到完美才能开拍，当前状态不允许
- **不推荐严格 C**：waitlist 疲劳是真问题，缺差异化

### 1.5 顿悟方向锁定（公众号文章方向）

用户从 4 个候选（A "工具就是消费层" / B "AI 没有世界" / C "代码不该承接语义" / D "写得比活得好"）中选 D。

D 的优势（用户接受的理由）：
- 对外有杀伤力（其他 AI 产品也中枪）
- 对内有说服力（被外部 AI 当头一棒）
- 引发讨论 + 引出 A/B/C 当支撑
- 第一人称 + 自爆 + 第三方权威，3 件事都打满

---

## 2. 产品类型识别

```
产品类型：传统软件实现型 + 内容运营策略
判断依据：
  - 网页 next.js + Fastify api + Cloudflare Pages 部署
  - 不调模型 / 不改 agent 行为 / 不改 Bronze 数据元设计
  - 公众号是内容产物，不是 agent 产物
  - 涉及 admin 后台密码 / 邮件通知 / 跨平台部署
```

**不是 Agent 系统型** — 不需要走 agent-design skill。

---

## 3. 模块 M1：网页前端

### 3.1 改动范围

```
web/src/app/
├── page.tsx                       ← 改 hero 区（其余不动）
└── use/cozmio/
    ├── journal/
    │   └── page.tsx               ← 新建
    └── interest/
        └── page.tsx               ← 新建

web/src/components/
└── (按需新建：JournalCard / InterestCounter / DayBadge 等)
```

### 3.2 hero 区改造

替换首页 hero block。新文案：

```
┌──────────────────────────────────────────────────┐
│  我们正在拿 Cozmio 记录我们自己                  │
│                                                  │
│  Day {N}                                         │
│  ───────                                         │
│  {当天日记一句话观察}                            │
│  [当天屏幕截图缩略图，可点击放大]                │
│                                                  │
│  [看 7 日完整日记 →]   [对 Cozmio 感兴趣 →]      │
└──────────────────────────────────────────────────┘
```

`{N}` 计算规则：
- 启动日（Day 1）= 公众号文章发布日
- `Day N = floor((今天 - 启动日).days) + 1`
- N > 7 时显示 "Day 7+"，并在按钮上加 "看完整记录" 提示

`{当天日记一句话观察}` 来源：构建时读取 `docs/promotion/journal/Day-{N}.md` 的 frontmatter `summary` 字段。

### 3.3 `/use/cozmio/journal/`

**布局**：单列 feed，按 Day 倒序（Day 7 在最上）。

**单条 Card 内容**：
- DayBadge："Day N · 2026-05-MM"
- 标题（`title` frontmatter 字段）
- 正文（markdown 渲染，~200 字）
- 截图组（可选，1-3 张）
- 分享按钮（复制永久链接 `/use/cozmio/journal/day-{N}`）

**永久链接**：每一天的 Day-N 也单独可访问 `/use/cozmio/journal/day-{N}`。

### 3.4 `/use/cozmio/interest/`

**主区**：

```
对 Cozmio 感兴趣？

[感兴趣 + 1]  ← 大按钮，初始显示当前总数

────────────

邮箱（选填，留下我会主动联系你装机）
[______________________]
[提交]

────────────

实时统计

累计感兴趣：N 人
其中留下邮箱：M 人
最近 24h 新增：K 人
```

**交互细节**：
- 点击 [感兴趣 + 1]：立即乐观更新数字 +1，触发 POST /api/interest/click
- 提交邮箱：客户端 regex 验证 → POST /api/interest/click（带 email）→ 显示"已记录"
- 已点击过的访客（cookie / localStorage 标记）：按钮变灰显示"已表态过"，**不阻止**点击但前端不重复 POST
- 实时计数：每 30 秒 poll /api/interest/stats

**404 / 错误处理**：
- /api/interest/click 5xx → 显示 toast "暂时网络故障，已为你保留这次表态"，存 localStorage 队列，恢复后重试
- /api/interest/stats 失败 → 数字显示 "—"（不显示 0）+ 小重试图标

### 3.5 数据来源

- Day 日记：`docs/promotion/journal/Day-{N}.md`（git 仓库 / 构建时读取）
- 兴趣计数：实时 fetch /api/interest/stats（30s poll 缓存）

### 3.6 视觉风格

复用现有 cozmio.net 设计系统（`web/src/app/design-system.css` + 现有组件）。**不另起一套设计**。

---

（M2 / M3 / Success Picture / 后续段落在下一批写入）


---

## 4. 模块 M2：后端 API

### 4.1 改动范围

```
web/api/src/routes/
├── interest.ts                    ← 新建（公开端点）
└── admin/
    └── interest.ts                ← 新建（admin 端点）

web/api/src/services/             （如果需要）
├── interest-store.ts              ← jsonl 读写封装
└── notify-mail.ts                 ← Resend 邮件发送封装
```

### 4.2 端点清单

| Method | Path | 用途 | 鉴权 | 限流 |
|---|---|---|---|---|
| POST | `/api/interest/click` | 点击 +1（可选 email） | 无 | IP 24h ≤ 3 / 同 email 去重 |
| GET | `/api/interest/stats` | 实时计数（cache 30s） | 无 | 无 |
| GET | `/api/admin/interest/list` | 邮箱列表（按时间倒序） | admin（沿用现有 auth） | 无 |
| GET | `/api/admin/interest/today` | 今日新增（用于 cron 邮件） | admin / cron token | 无 |
| GET | `/api/admin/interest/export.csv` | CSV 导出 | admin | 无 |

### 4.3 数据存储

**单一 jsonl 文件**：

```
/var/lib/cozmio-api/interest.jsonl   ← 服务器路径
```

每行一条 JSON：

```json
{
  "ts": 1779800000,
  "email": "user@example.com",
  "ip_hash": "sha256:abc...",
  "ua": "Mozilla/...",
  "ref": "wechat-day1"
}
```

字段说明：
- `ts`: 毫秒时间戳
- `email`: 选填字符串；无邮箱时不设此字段（不要 `null`）
- `ip_hash`: `sha256(ip + INTEREST_IP_SALT)` — 不存原始 IP（隐私）
- `ua`: User-Agent 全文
- `ref`: 来源标识 — 客户端通过 query param 传（如 `?ref=wechat-day1`），无则不设

**写入并发**：用 `fs.promises.appendFile` + `flock`-style 文件锁（Node.js `proper-lockfile` 库）。500ms 内重试 3 次。

**为什么 jsonl 不用 SQLite**：
- 招募阶段累积 < 5000 条
- 服务器 cat / grep 直接看（运维友好）
- 每天 23:30 cron 全扫够用
- 数据量超 10000 条再迁 SQLite

### 4.4 防刷规则

**IP 限流**（同 IP 24h ≤ 3 次）：
- Redis 不引入。用内存 `Map<ip_hash, [ts, ts, ts]>`，每写一条扫一次过期 ts
- 服务器进程重启 → counter 清零（可接受）
- 第 4 次返回 429，前端显示"你已经表态过了"

**email 去重**：
- 写入前扫 jsonl 找同 email（lower-case），存在则不重复写
- 写入响应里告诉前端"this_email_already_recorded: true"

**email 验证**：
- 仅 regex：`/^[^@\s]+@[^@\s]+\.[^@\s]+$/`
- **不发验证邮件**（成本 + 时延都不允许）
- 假邮箱进库无所谓 — admin 看到就忽略

### 4.5 Resend 邮件发送

**环境变量**（部署时设）：

```
RESEND_API_KEY=re_xxxx           ← Resend API key
RESEND_FROM=hello@cozmio.net    ← 发件邮箱（需在 Resend 验证 cozmio.net 域名）
INTEREST_OWNER_EMAIL=you@xxx.com ← 收件邮箱（你的）
INTEREST_IP_SALT=随机32字符       ← IP hash 用
ADMIN_CRON_TOKEN=随机32字符       ← cron 调 admin 端点用
```

**为什么选 Resend**：免费档 3000 emails/月，简单 REST API，不用 SMTP；可换成 Mailgun / Sendgrid，配置同。

**邮件模板**（hardcode 在 `notify-mail.ts`）：

每日 23:30 报告：
```
Subject: [Cozmio Interest] 2026-05-27 日报

今日点击：23
今日新增邮箱：5
累计点击：87
累计邮箱：19

今日新增邮箱：
- user1@xxx.com (10:23)
- user2@xxx.com (14:11)
- ...

24h 趋势：↑15%（vs 昨天 20）

详情：https://cozmio.net/admin/interest
```

突发流量（单次点击触发条件 ≥ 50/小时）：
```
Subject: [Cozmio Interest] 突发流量警报

最近 1 小时内新增 53 次点击。
当前总计：140 / 邮箱 32

可能在某处被分享了。

详情：https://cozmio.net/admin/interest
```

每周日 23:30 周报：
```
Subject: [Cozmio Interest] 第 N 周周报

本周点击：156
本周新增邮箱：38
本周日均：22.3

7 日趋势：[简单 ASCII 柱状图]

最高单日：周三 31 次

详情：https://cozmio.net/admin/interest
```

### 4.6 cron 触发

**部署方式**：服务器 `47.76.116.209` 上加 systemd timer 或 pm2 cron。

3 个定时任务：

| 任务 | 时间 | 触发动作 |
|---|---|---|
| 日报 | 每天 23:30 (Asia/Shanghai) | curl `/api/admin/interest/today` + 调 `notify-mail.ts` |
| 突发监测 | 每小时整点 | 内存 buffer 比对：本小时新增 ≥ 50 → 发警报 |
| 周报 | 每周日 23:30 | curl 7 日聚合 + 邮件 |

**鉴权**：cron 任务携带 `X-Cron-Token: $ADMIN_CRON_TOKEN` header；后端校验通过则放行（替代 admin cookie session）。

---

## 5. 模块 M3：admin 后台扩展

### 5.1 改动范围（最小化）

```
web/src/app/admin/
└── interest/
    └── page.tsx                   ← 新建。复用现有 admin layout（自动套侧栏 + 鉴权）

（不动）web/src/app/admin/layout.tsx  ← 已有 layout，可能需要在侧栏加 "Interest" 链接
（不动）web/src/app/admin/login/      ← 已有
（不动）web/api/src/routes/admin/auth.ts  ← 已有，沿用
```

### 5.2 现有 admin layout 是否要改

**默认假设**：现有 layout 自动枚举子路由 → 不用改。
**fallback**：如果 layout 是手动列侧栏项 → 加一行 `<NavItem href="/admin/interest">Interest</NavItem>`。

**子 agent 实施时 grep 确定**：`web/src/app/admin/layout.tsx` 是用 `usePathname` + 自动检测，还是写死 nav 项。

### 5.3 `/admin/interest` 页面布局

```
┌────────────────────────────────────────────────────────┐
│  （沿用现有 admin layout 侧栏 + topbar）               │
│  ────────────────────────────────────────────          │
│  Cozmio Interest                          [刷新][导出CSV]│
│                                                        │
│  累计点击   累计邮箱   今日点击   今日新增邮箱         │
│   87        19         23         5                    │
│                                                        │
│  ────────────────────────────                          │
│  最近 7 天趋势                                         │
│  Day 1 ██████████████ 23                               │
│  Day 2 ████████ 14                                     │
│  Day 3 ██████████ 18                                   │
│  Day 4 ███████ 12                                      │
│  Day 5 █████████ 16                                    │
│  Day 6 ████ 7                                          │
│  Day 7 ██████ 11                                       │
│                                                        │
│  ────────────────────────────                          │
│  邮箱列表（按时间倒序，分页 50 条/页）                 │
│                                                        │
│  时间             邮箱             来源    操作        │
│  ────────────  ──────────────   ────── ────           │
│  10:23 今天     user1@xxx.com    wechat   [复制]      │
│  09:45 今天     user2@xxx.com    direct   [复制]      │
│  ...                                                   │
│                                                        │
│  [上一页] 1/3 [下一页]                                 │
└────────────────────────────────────────────────────────┘
```

### 5.4 数据获取

- 4 个数字卡片：fetch `/api/admin/interest/stats`（admin 鉴权版本，比公开 stats 多今日数）
- 7 日趋势：fetch `/api/admin/interest/list?days=7&group_by=day`
- 邮箱列表：fetch `/api/admin/interest/list?with_email=1&limit=50&offset=0`
- 导出 CSV：浏览器直接 `<a href="/api/admin/interest/export.csv" download>` — 浏览器跟随 cookie 鉴权

### 5.5 视觉风格

**复用现有 admin design tokens / components**。具体：
- 数字卡片：跟 `/admin/dashboard` 同款（如果 dashboard 有）
- 表格：跟 `/admin/users` 或 `/admin/applications` 同款
- 按钮：复用现有 `<Button>` 组件
- 颜色 / 字体 / 间距：完全沿用 `design-system.css`

**不另起一套样式**。

### 5.6 鉴权

**完全沿用现有 admin 鉴权**（`auth.ts`）。子 agent 实施时 grep `auth.ts` 确定具体机制（cookie session / JWT / bearer），把 `interest.ts` 路由用同一 middleware 包住即可。

---

## 6. 7 日发文时序（运营层）

| 时间 | 平台 | 内容 | 谁做 |
|---|---|---|---|
| Day 0 21:00 | 公众号 | 顿悟文 "我自己的产品被 Claude Code 一句话挂了" | 用户手发 |
| Day 0 21:00 | 朋友圈 + X + 即刻 | 顿悟文 120 字短版 | 用户手发 |
| Day 0 21:30 | 网页上线 | hero / journal / interest 三个区 + admin/interest 子页 | 实施 plan |
| Day 1 10:00 | 公众号 + journal/Day-1.md | Day 1 日记 | 用户手写 |
| Day 1 10:30 | 朋友圈 + X | Day 1 短版 | 用户手发 |
| Day 2-7 10:00 | 同上 | Day N 日记 | 用户手写 |
| Day 8 21:00 | 公众号 | 7 日合集长文 + waitlist 升级（"看完合集 + 留邮箱 = 下载链接 + 30 分钟 onboarding"） | 用户手发 |

**Cozmio 必须在 Day 0 21:30 前能跑出第一份 Curator md**（不然 Day 1 日记没素材）。这件事和已派出的 `2026-05-27-curator-evolution-and-bootstrap-plan.md` 同步推进。

---

## 7. 跨模块决策汇总

| 决策点 | 默认值 | 部署时可改 |
|---|---|---|
| 数据存储 | jsonl (`/var/lib/cozmio-api/interest.jsonl`) | 否 |
| IP 限流 | 24h ≤ 3 次 | 否 |
| email 去重 | lower-case + jsonl 全扫 | 否 |
| 邮件服务 | Resend | 是（可换 Mailgun） |
| OWNER_EMAIL | 部署时填 | 是 |
| ADMIN_CRON_TOKEN | 部署时随机 32 字符 | 是 |
| 突发警报阈值 | 1 小时内 ≥ 50 次 | 是 |
| 周报触发时间 | 每周日 23:30 (Asia/Shanghai) | 是 |
| admin 鉴权 | 沿用现有（auth.ts） | 否 |
| 视觉风格 | 复用 design-system.css | 否 |

---

（Success Picture / 自查 / 不在范围内 / 状态机 在下一批写入）


---

## 8. Success Picture（成功画面）

### 8.1 主路径 1 — 用户（创业者，Day 0 发文）

1. 用户 21:00 在公众号编辑器粘贴顿悟文 + 配图（电脑屏幕真截图）→ 发布
2. 用户复制朋友圈 / X 短版 → 同步 3 个平台
3. 用户打开 `cozmio.net`，看到首页 hero 区已经显示 "Day 1" + 当天日记预览
4. 用户打开 `cozmio.net/admin/interest`（或在 admin 侧栏点 "Interest"）
5. 看到 4 个数字卡片：累计点击 0 / 累计邮箱 0 / 今日点击 0 / 今日新增邮箱 0
6. 看到空邮箱列表（"还没有人感兴趣，安心等"）
7. **15 分钟后**：刷新 → 看到累计点击 12 / 邮箱 3 / 今日点击 12 / 邮箱 3
8. 用户决定：先写一封 follow-up 邮件给最早留邮箱的 3 个人

### 8.2 主路径 2 — 读者（普通用户）

1. 读者在公众号订阅号收到推送 "我自己的产品被 Claude Code 一句话挂了"
2. 读完文章，往下滑到末尾，看到链接 `cozmio.net`
3. 点击链接，落到首页 hero 区，看到 "Day 1" + 当天日记预览
4. 觉得有意思，往下滑或点 [看 7 日完整日记]
5. 看到 Day 1 完整日记（短，~200 字 + 截图）
6. 觉得想自己试 / 想被通知 / 想表态，点回 hero 或 [对 Cozmio 感兴趣]
7. 跳到 `/use/cozmio/interest/`，看到 [感兴趣 + 1] 大按钮
8. 点击 → 数字立即 +1，下面 "已记录" 闪一下
9. 邮箱框选填，读者填了邮箱 → [提交] → 看到 "已记录，我会主动联系你"
10. 读者关掉网页继续工作

### 8.3 主路径 3 — 用户（每天 23:30 收邮件）

1. 23:30 服务器 cron 触发 `/api/admin/interest/today` + Resend 发邮件
2. 用户邮箱收到 `[Cozmio Interest] 2026-05-MM 日报`
3. 用户读到："今日点击 23 / 今日新增邮箱 5 / 累计 87 / 邮箱 19 / 24h 趋势 ↑15%"
4. 邮件里看到当日新增邮箱 5 个 + 时间戳
5. 用户决定：明天给这 5 个人写 follow-up

### 8.4 主路径 4 — 用户（看到突发流量警报）

1. 某小时内 53 次点击（公众号文章被某个大号转发了）
2. 整点 cron 检测：本小时 ≥ 50 → 触发突发警报
3. 用户邮箱收到 `[Cozmio Interest] 突发流量警报`
4. 用户立刻打开 admin/interest 看趋势 + 看是否被某 ref 标识带量
5. 用户决定：在朋友圈 / X 立刻补一条"接住这波关注"

### 8.5 边界场景

- **同一 IP 24h 内点 4 次**：第 4 次返回 429，前端显示"你已经表态过了，不重复"，**不计数**
- **邮箱格式不对**：前端 regex 验证，提示"看起来不是邮箱"
- **同一邮箱重复提交**：后端去重，前端显示"这个邮箱已经留过了"
- **后端 jsonl 文件锁定**（多个并发写）：proper-lockfile 500ms 内重试 3 次
- **Resend API key 过期 / 邮件服务挂**：cron 任务记录失败到 `interest-cron.log`，下次跑时不重复发；用户两天没收日报会主动检查
- **admin 密码错 5 次**：沿用现有 admin 鉴权失败行为（不重新设计）
- **cookie 过期**：自动跳 `/admin/login`，登录后跳回原页
- **cozmio.net Cloudflare Pages 部署 fail**：用户从 `wrangler pages deployment list` 看到 fail → 立即 rollback
- **服务器 nginx 挂**：API 502 → 前端 hero 区计数 "—"（不显示 0）+ 30s 后重试

### 8.6 失败场景

- **公众号文章被审核拦了**：用户立即转发 X / HackerNews / 即刻 backup
- **网页上线后第一小时 0 点击**：用户收不到任何邮件（因为 cron 才跑），不慌；继续观察 24h
- **interest.jsonl 文件丢失（服务器盘损坏）**：每日服务器 backup（scp 到本地），最差掉一天数据
- **被恶意刷邮箱**（脚本攻击）：IP hash 限流 + 同 IP 24h ≤ 3 应该挡 99%；剩余 1% 看邮件去重就过滤
- **Day 1 日记写不出来**（产品没数据）：用户老实承认 "今天 Curator 又 abstain 了"，把问题本身当内容（这是 build-in-public 的全部要点）

### 8.7 不属于这次的

- 移动端 native app
- 二级营销页（FAQ / 详细功能介绍 / 视频）
- 用户登录系统（cozmio.net 不需要注册）
- 邮箱二次验证（interest 邮箱 vs waitlist 邮箱不同语义，不验证）
- 公众号文章自动发布工具
- Day 1-7 日记自动生成
- A/B 测试（数据量不够）
- 多语言（中文 only，英文版后续单独）
- 注册付费 / 商业化（这次是 free interest signal）
- Curator md 直接展示给读者看（隐私 + 数据量都不允许）

---

## 9. Agent 边界（Code / Model / User / Executor / UI 职责）

| 角色 | 责任 |
|---|---|
| **Code** | jsonl 读写 / IP 限流 / email regex 验证 / cron 触发 / Resend 发邮件 / admin 鉴权（沿用） |
| **Model** | 不参与（这次没调模型） |
| **User** | 写公众号文章 / 每天写日记 / admin 后台看数据 / 主动联系留邮箱的人 |
| **Executor** | 不涉及（不需要派外部执行 agent） |
| **UI** | 网页 hero 区 / journal / interest / admin/interest，全部 next.js + design-system.css |

**禁止跨界**：
- Code 不替 user 写日记
- Code 不替 user 决定主动联系谁
- Code 不替 model 做"哪些人是真用户"判断（这是 user 看邮箱列表自己决定的）
- 邮件内容硬编码模板，**不调模型生成**

---

## 10. 自查清单（brainstorming skill §7 强制）

- ✅ 占位符：无 TBD / TODO（除非明确标"部署时填"）
- ✅ 内部一致性：M1 / M2 / M3 / 时序 / 决策汇总互相对齐
- ✅ 范围检查：3 个独立子模块（前端 / 后端 / admin）+ 内容运营 + 邮件通知 — 适合做 1 份 plan，3-4 个 RP，不需拆分
- ✅ 歧义检查：每个端点 / 字段 / 触发条件都有明确 default
- ✅ 产品体验锁定：4 条主路径 + 边界 + 失败 + 不属于这次的 4 段齐全
- ✅ Agent 边界：§9 列了 5 个角色责任 + 4 条禁止跨界
- ✅ Reframing 讨论留痕：§1 完整记录用户原方案、3 备选、最终选择、原话引述
- ✅ Success Picture：§8 是用户视角的可观察行为，不是退出码 / 测试通过数

---

## 11. 状态机

| 状态 | 触发 |
|---|---|
| **Draft（当前）** | 主 agent 起草 |
| **Active** | 用户审阅通过，调 writing-plans skill 生成实施 plan |
| **Implementing** | plan 已派出去，部分 RP 已实施 |
| **Live** | 网页 + admin + 邮件 + 公众号文章都上线，开始收数据 |
| **Done** | Day 8 合集发布完，waitlist 升级完，本次运营周期结束 |
| **Superseded** | 后续运营周期（第二波内容）取代本设计 |

---

## 12. 关于已派出的 plan 不冲突说明

本次 spec 不影响以下已派 plan：

- `2026-05-27-curator-evolution-and-bootstrap-plan.md`（继续跑，但 Day 0 21:30 之前必须有第一份 bootstrap.md，否则 Day 1 日记无素材 — 这是依赖关系，不是冲突）
- `2026-05-27-projection-bootstrap-now-md-plan.md`（同上，是 build-in-public 的内容来源）
- `2026-05-27-deprecation-of-old-active-and-decision-modules-plan.md`（无关）
- `2026-05-27-no-code-synthesized-language-fix-plan.md`（无关）
- `2026-05-27-system-prompt-claude-code-style-rewrite-plan.md`（无关）

本次 spec **新增 1 份实施 plan**，不动既有 plan。

---

## 13. handoff

下一步：用户审阅本 spec 通过后，调 `writing-plans` skill 起草：

`docs/superpowers/plans/2026-05-27-promotion-build-in-public-implementation-plan.md`

预估 RP 数量：4 个（M1 前端 / M2 api / M3 admin / 部署 + cron 接通）。

每个 RP 单独可验证（M1 浏览器看页面 / M2 curl 端点 / M3 admin 登录 / 部署后 curl https://cozmio.net + 收一封测试邮件）。

End of spec.
