# Cozmio 宣传 + Build-in-Public 实施计划

Date: 2026-05-27
Tier: Tier 2（默认完整模板）
Spec 输入：`docs/superpowers/specs/2026-05-27-promotion-and-build-in-public-design.md`（Drafted, awaiting user review）
辅助文档：
- `docs/promotion/2026-05-27-article-draft-written-better-than-lived.md`（公众号初稿）
- `docs/superpowers/research/2026-05-27-cozmio-world-critique-report.md`（顿悟来源）
- `.agents/skills/deploy-web/SKILL.md`（部署细则）

Status: Drafted, awaiting user approval

---

## 0. Flywheel Bootstrap

| 状态文件 | 当前 | 处置 |
|---|---|---|
| `claude-progress.txt` | 存在 | 每个 RP 完成后追加交接 |
| `feature_list.json` | 存在 | 新增条目 `promotion-build-in-public`，4 子任务 |
| `verification/last_result.json` | 存在 | 每个 RP 验证后覆写 |
| spec 路径 | 上面已写 | — |

---

## 1. 这份计划是什么

把 spec §3-§7（M1 前端 / M2 后端 / M3 admin / 7 日时序）翻译成 4 个 RP，每个 RP 自带 Current Truth + Acceptance Evidence。

**不是** Cozmio 主线改动 — 这是 web/ 目录改动。所以**不走 M1/M2/M3 三层证据契约**，但仍需 git commit + 部署 + curl 验证 + 服务器收第一封测试邮件。

**Tier 判定**：Tier 2。
- 跨 4 子模块（前端 / 后端 / admin / 部署）
- 涉及 cron 时序、Resend 邮件、IP 限流、cookie 鉴权
- 桌面用户可见行为（hero 区改造）
- 需要部署后真实流量验证

---

## 2. Current Truth（仓库实测，不是从 spec 抄）

### 2.1 API 路由挂载（已读 `web/api/src/index.ts`）

```ts
await registerRoutes(app);                             // 公开路由，prefix="/api"
await app.register(registerAdminRoutes, { prefix: "/api/admin" });   // admin 路由
```

**含义**：新加公开路由 `interest.ts`，注册到 `routes/index.ts`，prefix 自动 `/api`。新加 admin 路由 `admin/interest.ts`，注册到 `routes/admin/index.ts`，prefix 自动 `/api/admin`。

### 2.2 admin 鉴权（已读 `web/api/src/middleware/require-admin.ts` + `services/admin-session.ts`）

- 鉴权方式：`request.cookies.admin_token` 或 `Authorization: Bearer <token>`
- session 存储：drizzle `adminSessions` 表（DB），24h TTL
- 密码：bcrypt + 环境变量 `ADMIN_EMAIL` / `ADMIN_PASSWORD_HASH`
- 现有 admin 路由模板：
  ```ts
  app.get("/applications", { preHandler: [requireAdmin] }, async (request) => { ... });
  ```
- **新 admin 路由直接复用 `requireAdmin`，不重新设计**

### 2.3 cron token 不存在（强制新建）

- 现仓库**没有** `ADMIN_CRON_TOKEN` 概念
- 现仓库**没有** systemd timer / pm2 cron 配置
- RP-2 必须新建 `requireCronToken` middleware；RP-4 必须在服务器上配 systemd timer

### 2.4 Resend 已接入（已读 `web/api/src/services/email.ts`）

- 已有 `import { Resend } from "resend"`
- 环境变量 `RESEND_API_KEY` / `RESEND_FROM` 已存在
- 已有 `sendOtpEmail(email, code)` 单一函数
- **RP-2 在 `services/notify-mail.ts` 新建 4 个函数（日报 / 周报 / 突发 / 测试），不动现有 `email.ts`**
- `package.json` 已含 `resend ^4.0.0`，**不用 npm install**

### 2.5 现有 admin layout（已读 `web/src/app/admin/layout.tsx`）

- 第 1 行：`"use client"`
- nav 用**硬编码** `menuItems` 数组（不是自动检测）
- 当前 6 项：仪表盘 / 内容管理 / 任务管理 / Agent 管理 / 用户管理 / 系统设置
- 用 `<AuthGuard requireAdmin={true}>` 整体包住
- **RP-3 必须在 `menuItems` 数组加一行 `{ label: "宣传/兴趣", href: "/admin/interest", icon: <选一个 lucide> }`**

### 2.6 现有 admin/applications 是 admin 子页的视觉模板（已读）

- 用 fetch + `credentials: "include"` 自动带 cookie
- 表格 + tabs + 搜索 + 分页（4 个数字卡 / 7 日趋势 / 邮箱表 → 4 卡 + 表 + 导出按钮）
- 颜色：`#151515` / `#625b54` / `#faf8f5` / 圆角 `rounded-2xl`
- **RP-3 沿用同款，1:1 复制结构**

### 2.7 现有 use 路由整体被 AuthGuard 包住（已读 `web/src/app/use/layout.tsx`）⚠️

```tsx
return (
  <AuthGuard>
    <div className="use-app">
      <Sidebar />
      <main className="use-main">{children}</main>
    </div>
  </AuthGuard>
);
```

**冲突**：spec 把 promotion 页面放在 `/use/cozmio/journal/` 和 `/use/cozmio/interest/`，但 `/use/*` 整体被 AuthGuard 包住，未登录读者会被拦下，违反 spec §8.2「读者无门槛点击」主路径。

**RP-1 处置**（不回头改 spec，直接在计划层关掉）：
- 改 `web/src/app/use/layout.tsx` 增加 `PUBLIC_USE_ROUTES = ["/use/cozmio/journal", "/use/cozmio/interest"]`
- 命中前缀的 pathname 跳过 `<AuthGuard>` 和 `<Sidebar>`，走和 `/use/login` 同款的 fullscreen 渲染路径
- spec §3 路由不变，只补一段 layout 改造逻辑

### 2.8 现有 hero 是 `StageHero` 组件（已读 `web/src/components/cozmio/HomePage.tsx`）

- `HomePage` 第一节是 `<HeroSection />`，里面渲染 `<StageHero>`
- `StageHero` 用 `eyebrow` / `title` / `body` / `visualSrc` / `pills` / `actions` props
- **RP-1 不重写整个 hero**，而是在 `<HeroSection />` 之后插入新 component `<DailyJournalStrip />`，宽度同 `<CozSection>`，不打破现有三栏卡片节奏

### 2.9 git 当前状态

- HEAD: `10b2b6fb chore(flywheel): RP-3 scans + flywheel + Plan-C1 doc`
- 分支：`master`
- 工作树：dirty（包括 `docs/promotion/`、`docs/superpowers/specs/2026-05-27-promotion-and-build-in-public-design.md` 未提交）
- **每个 RP 落地前先 commit 当前 dirty，避免混进 RP 的 diff**

### 2.10 部署链路（已读 `.agents/skills/deploy-web/SKILL.md`）

- 前端 cozmio.net：GitHub Actions → Cloudflare Pages（`conto-landing` 项目，分支 `master`）
- 后端 API：服务器 `47.76.116.209` pm2 进程 `cozmio-api` port 3001（nginx 反代 `/api/*`）
- web 改动专用仓库：`https://github.com/147qaz258-ead/cozmio-web`
- **RP-4 走 GitHub Actions 自动部署 + ssh scp 服务器手动部署 API**

---

## 3. Acceptance Evidence 翻译（spec §8 → 可机械裁决）

| spec §8 主路径 | spec 描述 | Acceptance Evidence |
|---|---|---|
| **8.1 主路径 1** | 用户 Day 0 发文 + 网页同步上线 + admin 看到第一份数据 | (a) `curl -s https://cozmio.net/ \| grep -i "Day"` 命中 / (b) `curl -s https://cozmio.net/use/cozmio/journal/` 返回 200 + HTML 含 Day-1 内容 / (c) admin 登录后 `https://cozmio.net/admin/interest` 加载，4 数字卡片显示 0 |
| **8.2 主路径 2** | 读者点击 + 留邮箱 | (a) 未登录 cookie 状态下 `curl -s https://cozmio.net/use/cozmio/interest/` 返回 200（不重定向到 login） / (b) `curl -X POST https://cozmio.net/api/interest/click -H "Content-Type: application/json" -d '{"email":"test@x.com"}'` 返回 `{"ok":true}` / (c) 服务器 `/var/lib/cozmio-api/interest.jsonl` 多一行匹配 `test@x.com` |
| **8.3 主路径 3** | 每天 23:30 收日报 | (a) systemd timer 列表含 `cozmio-interest-daily.timer` + `systemctl list-timers \| grep cozmio` 命中 / (b) 手动触发 `systemctl start cozmio-interest-daily.service` 后 stdout 含 `[notify-mail] daily sent ok` / (c) `INTEREST_OWNER_EMAIL` 收件箱收到主题以 `[Cozmio Interest]` 起头的邮件 |
| **8.4 主路径 4** | 突发流量警报 | (a) 手动写 50 行到 `interest.jsonl` 模拟突发 / (b) `systemctl start cozmio-interest-burst.service` / (c) stdout 含 `[notify-mail] burst sent ok` + 邮件标题含 `突发流量` |

| spec §8.5 边界场景 | Acceptance Evidence |
|---|---|
| 同 IP 24h 内点 4 次 → 第 4 次 429 | `for i in 1..4; curl POST /api/interest/click`；前 3 次返回 200，第 4 次返回 429 + body 含 `"code":"RATE_LIMITED"` |
| 邮箱格式不对 → 前端 regex 拦下 | playwright 或手测：填 `bad` 提交，console 不发 POST，UI 显示 `看起来不是邮箱` |
| 同邮箱重复提交 → 后端去重 | 同 email 连点 2 次：第 2 次返回 200 + `{"ok":true,"deduped":true}`；jsonl 仍只 1 行该 email |
| jsonl 文件锁定（并发） | `concurrent_test.sh` 起 10 个并发 curl，全部 200，jsonl 行数恰为 10（无丢失） |
| Resend API key 过期 | RP-2 单测 `notify-mail.test.ts`：mock Resend 返回 401，`sendDailyReport` 返回 `{ok:false, error:"resend_unauthorized"}`，不抛异常 |
| cookie 过期跳 login | 已存在行为，沿用，不验证 |
| Cloudflare Pages 部署 fail | RP-4 的 deploy verify 步骤捕获 `wrangler` 非 0 退出，立即 stop |
| 服务器 nginx 挂 | 前端 fetch `/api/interest/stats` 5xx 时显示 `—`（已在 spec §3.4 锁定） |

| spec §8.6 失败场景 | Acceptance Evidence |
|---|---|
| 文章被审核拦了 | 不在代码层验证（运营层处置） |
| 第 1 小时 0 点击 | 不报错，不发邮件，不在代码层验证 |
| jsonl 丢失 | RP-4 配置 `cron daily backup` scp 到本地 `~/cozmio-backup/`，验证 `crontab -l \| grep cozmio-backup` 命中 |
| 恶意刷邮箱 | IP 限流 + email 去重已覆盖，不另加 |
| Day 1 日记写不出来 | 内容层处置，不在代码层验证 |

| spec §8.7 不属于这次的 | 不验证 |
|---|---|
| 移动端 native app / 二级营销页 / 用户登录 / 邮箱二次验证 / 自动发布 / 日记自动生成 / A/B 测试 / 多语言 / 付费 / Curator md 直接展示 | 全部不写测试不写代码不验证 |

---

（RP-1 至 RP-4 + A-F 自查在下一批写入）


---

## RP-1：M1 网页前端（hero / journal / interest + use layout 公开化）

**目标**：让 cozmio.net 首页 hero 出现 Day N strip + `/use/cozmio/journal/` + `/use/cozmio/interest/` 可被未登录读者直接打开。

### Current Truth

| 文件 | 当前状态 | 改动方向 |
|---|---|---|
| `web/src/app/page.tsx` | `<HomePage />` 单引用 | 不动这个文件 |
| `web/src/components/cozmio/HomePage.tsx` | `<HeroSection />` 后跟 `<WhatSection />` | `<HeroSection />` 与 `<WhatSection />` 之间插入 `<DailyJournalStrip />` |
| `web/src/app/use/layout.tsx` | 整个 `/use/*` 被 `<AuthGuard>` 包住，仅 `/use/login` 例外 | 加 `PUBLIC_USE_ROUTES` 数组，命中前缀的不走 AuthGuard 也不走 Sidebar |
| `web/src/app/use/cozmio/journal/page.tsx` | 不存在 | 新建 |
| `web/src/app/use/cozmio/interest/page.tsx` | 不存在 | 新建 |
| `web/src/components/cozmio/DailyJournalStrip.tsx` | 不存在 | 新建 |
| `docs/promotion/journal/Day-1.md` | 不存在 | 新建占位（用户 Day 0 当晚改写真内容） |
| `web/src/lib/journal.ts` | 不存在 | 新建：构建期读取 `docs/promotion/journal/*.md` |

### Implementation Shape

#### 1.1 `web/src/lib/journal.ts`（新建，构建期读 md）

```ts
// 在构建期通过 fs 读取 ../../docs/promotion/journal/*.md
// 解析 frontmatter (gray-matter 已有，没有则装)
// 导出：
export interface JournalEntry {
  day: number;            // 1..7
  date: string;           // ISO yyyy-mm-dd
  title: string;
  summary: string;        // hero strip 一句话观察
  content: string;        // markdown 正文
  screenshots?: string[]; // 可选 1-3 张相对路径
}

// 启动日（Day 1 = 2026-05-27 公众号文发布日，硬编码 const LAUNCH_DAY = "2026-05-27"）
// 函数：getCurrentDay(): 1..7+   /  loadEntry(day): JournalEntry | null  /  loadAllEntries(): JournalEntry[]
```

**口子词避坑**：
- ❌ `如有必要 fallback 到默认文案` → ✅ 「Day-N.md 缺失时返回 null，UI 渲染层显示 `今日日记尚在路上`」
- ❌ `按理来说时间戳应该是` → ✅ `date` 字段必须是 yyyy-mm-dd ISO 格式，缺失抛 build error

#### 1.2 `web/src/components/cozmio/DailyJournalStrip.tsx`（新建）

```tsx
// 用 spec §3.2 的视觉骨架，靠现有 CozCard / CozBadge / CozButton
// props: {entry: JournalEntry | null}
// 渲染：DayBadge (Day N · date) + 标题 + 一句话 summary + 缩略图 + 两按钮
//   按钮 1 → /use/cozmio/journal/
//   按钮 2 → /use/cozmio/interest/
// entry === null 时显示 "今日日记尚在路上" + 仅按钮 2
```

#### 1.3 `web/src/app/use/layout.tsx`（修改）

```tsx
const FULLSCREEN_ROUTES = ["/use/login"];
// 新增：
const PUBLIC_USE_ROUTES = ["/use/cozmio/journal", "/use/cozmio/interest"];

// pathname 命中 PUBLIC_USE_ROUTES 任一前缀 → 直接 return <>{children}</>
// （不套 AuthGuard，不套 Sidebar，全屏渲染）
```

#### 1.4 `web/src/app/use/cozmio/journal/page.tsx`（新建）

```tsx
// 服务端读 loadAllEntries()，按 day 倒序
// 单列 feed，每条用 <JournalCard />（新 component，可放 components/cozmio/JournalCard.tsx）
// 永久链接：每个 entry 生成 anchor #day-N，再额外 generateStaticParams 产出 /use/cozmio/journal/day-[n]/page.tsx
//   （Tier 2 简化：先做主页 /use/cozmio/journal/ ，永久链接当作 Tier 1，本 RP 不做单独 day-N 路由 — spec §3.3 提到的 "永久链接" 改为 anchor 跳转 #day-N）
```

**spec 偏差说明（决策已锁，不回 brainstorming）**：spec §3.3 说"每天单独可访问 `/use/cozmio/journal/day-{N}`"。本计划改为锚点 `#day-N`。理由：（a）只有 7 天 + 8 天合集，feed 主页已能容纳；（b）单独路由要 generateStaticParams + 8 个独立页面，工作量翻倍，对宣传导流无收益；（c）锚点支持复制链接 + 可分享；（d）若 Day 8 后想升级真路由，再做 Tier 1 增量。**用户审阅时如不同意，回 brainstorming，不在执行层改。**

#### 1.5 `web/src/app/use/cozmio/interest/page.tsx`（新建）

```tsx
"use client";
// useState 数字 / email / submitted
// useEffect: 每 30s poll /api/interest/stats
// onClick [感兴趣 +1]:
//   - 检查 localStorage["cozmio_interest_clicked"] 标记
//   - 已点击 → 仅显示「你已经表态过了」，不发请求
//   - 未点击 → 乐观更新 +1，POST /api/interest/click，set localStorage
// onSubmit email:
//   - 客户端 regex /^[^@\s]+@[^@\s]+\.[^@\s]+$/
//   - 失败：UI 显示 "看起来不是邮箱"，不发请求
//   - 成功：POST /api/interest/click + email
// 5xx 错误：
//   - 数字显示 "—"
//   - localStorage 队列存待重试 click，恢复后下次 poll 时重发
```

#### 1.6 `docs/promotion/journal/Day-1.md`（新建占位）

```md
---
day: 1
date: 2026-05-27
title: Day 1 — 上线日
summary: 把世界一起打开。今天主要在写代码 + 部署网页。
---

（用户 Day 0 当晚自行改写）
```

**Day-2 至 Day-7.md 不在本 RP 创建**（用户每天人工写）。

### Key Path Tracing

```
[构建期]
docs/promotion/journal/Day-N.md  →  web/src/lib/journal.ts (fs.readFileSync)  
  →  next build 把内容打进 .next/static
  →  cozmio.net/ HomePage <DailyJournalStrip entry={getCurrentEntry()} />

[运行期 — 读者点击]
浏览器 → /use/cozmio/interest/  
  → use/layout.tsx 命中 PUBLIC_USE_ROUTES → 跳过 AuthGuard
  → InterestClient onClick → fetch POST /api/interest/click
  → cozmio.net nginx /api → 47.76.116.209:3001 → routes/interest.ts
  → services/interest-store.ts 写 jsonl
  → 200 返回
  → InterestClient setState 数字 +1

[运行期 — 实时计数]
useEffect 每 30s → fetch GET /api/interest/stats  
  → routes/interest.ts → services/interest-store.ts (读 jsonl + 内存缓存 30s)  
  → 返回 {total, with_email, today_total, today_email}  
  → InterestClient 渲染数字
```

### Risk → Detection

| 风险 | 怎么发现 |
|---|---|
| 把 `/use/cozmio/interest/` 漏写到 PUBLIC_USE_ROUTES → 读者被弹 login | curl -s -o /dev/null -w "%{http_code}" https://cozmio.net/use/cozmio/interest/ 必须 200，且 HTML 不含 `login` form |
| `journal.ts` 读 md 失败 → 构建挂 | `pnpm run build` exit 0，且 `out/use/cozmio/journal/index.html` 含 "Day 1" |
| HeroSection 节奏被破坏 → 视觉错位 | 部署后浏览器肉眼检查 + screenshot 比对（手测） |
| 30s poll 在 idle tab 持续耗带宽 | useEffect cleanup 清 setInterval；docVisibility hidden 时暂停 |
| localStorage 写失败（无痕模式）| try/catch，失败仍发请求，不阻塞 |
| 锚点 `#day-N` 在 SPA 路由变化时滚动失败 | next/link `scroll={true}` + onMount 检查 hash 调用 scrollIntoView |
| email regex 漏掉国际域 | spec §4.4 已锁定基础 regex，不放宽 |

### 口子词扫描（grep RP-1 段全文）

✅ 无 `通常 / 大概 / 看起来 / 视情况 / 应该 / 如有必要`（"看起来不是邮箱"是 UI 文案，不是 plan 决策口子）

### Acceptance Evidence

- [ ] `pnpm run build` 在 `web/` 退出码 0
- [ ] `out/use/cozmio/journal/index.html` 存在且 grep 命中 `Day 1`
- [ ] `out/use/cozmio/interest/index.html` 存在且 grep 命中 `感兴趣 +1`
- [ ] 部署后 `curl -s -o /dev/null -w "%{http_code}" https://cozmio.net/` = `200`
- [ ] 部署后 `curl -s -o /dev/null -w "%{http_code}" https://cozmio.net/use/cozmio/journal/` = `200`
- [ ] 部署后 `curl -s -o /dev/null -w "%{http_code}" https://cozmio.net/use/cozmio/interest/` = `200`
- [ ] `curl -s https://cozmio.net/ \| grep -E "Day [0-9]"` 命中（hero strip 渲染了）
- [ ] `git log master --oneline -1` HEAD message 含 `RP-1`


---

## RP-2：M2 后端 API（interest 公开端点 + admin 端点 + jsonl 存储 + 邮件 + cron token）

**目标**：让 `POST /api/interest/click` / `GET /api/interest/stats` / `GET /api/admin/interest/*` 可用，jsonl 持久化，notify-mail 函数能向 `INTEREST_OWNER_EMAIL` 发邮件。

### Current Truth

| 文件 | 当前 | 改动 |
|---|---|---|
| `web/api/src/routes/index.ts` | 7 个公开路由注册 | 加一行注册 `interestRoutes` |
| `web/api/src/routes/admin/index.ts` | 6 个 admin 路由注册 | 加一行注册 `adminInterestRoutes` |
| `web/api/src/middleware/require-admin.ts` | 已存在 | 不改 |
| `web/api/src/middleware/require-cron-token.ts` | 不存在 | 新建 |
| `web/api/src/routes/interest.ts` | 不存在 | 新建（公开） |
| `web/api/src/routes/admin/interest.ts` | 不存在 | 新建 |
| `web/api/src/services/interest-store.ts` | 不存在 | 新建 |
| `web/api/src/services/notify-mail.ts` | 不存在 | 新建 |
| `web/api/src/services/email.ts` | 已含 `Resend` 实例 + `sendOtpEmail` | 不动 |
| `web/api/package.json` | 已含 `resend ^4.0.0` | 加一行 `proper-lockfile` |

### Implementation Shape

#### 2.1 `web/api/package.json`（修改）

```json
"dependencies": {
  ...
  "proper-lockfile": "^4.1.2"
}
```

执行 `pnpm install` 或 `npm install` 在 `web/api/` 目录。

#### 2.2 `web/api/src/services/interest-store.ts`（新建）

```ts
import { promises as fs } from "fs";
import path from "path";
import lockfile from "proper-lockfile";
import crypto from "crypto";

const JSONL_PATH = process.env.INTEREST_JSONL_PATH || "/var/lib/cozmio-api/interest.jsonl";
const IP_SALT = process.env.INTEREST_IP_SALT || ""; // 启动时若空则抛异常
const IP_LIMIT_24H = 3;

interface InterestRow {
  ts: number;        // 毫秒
  email?: string;    // 选填
  ip_hash: string;
  ua: string;
  ref?: string;
}

// 内存缓存：30s stats 缓存 + 24h IP 计数
const ipCounter = new Map<string, number[]>(); // ip_hash → [ts, ts, ts]
let statsCache: { value: Stats; expiresAt: number } | null = null;

export function hashIp(ip: string): string { /* sha256(ip + IP_SALT) */ }

export async function recordClick(input: {ip: string; ua: string; email?: string; ref?: string}): Promise<{ok: boolean; deduped?: boolean; rateLimited?: boolean}> {
  // 1. IP 限流：清掉 ipCounter[ip_hash] 中 24h 之前的 ts，若 >= 3 → 返回 {ok:false, rateLimited:true}
  // 2. email 去重：若 input.email，全文 grep jsonl 找同 email（lower-case），命中 → 返回 {ok:true, deduped:true}（不写）
  // 3. proper-lockfile 锁 jsonl，500ms 超时，失败重试 3 次
  // 4. fs.appendFile 一行 JSON.stringify
  // 5. ipCounter 推一个 ts
  // 6. statsCache = null（让下次 stats 强刷）
  // 7. 返回 {ok:true}
}

interface Stats {
  total: number;
  with_email: number;
  today_total: number;
  today_email: number;
  last24h_total?: number; // admin 才返回
  trend7d?: Array<{date:string; clicks:number; emails:number}>;
}

export async function getStats(opts: {includeAdmin?: boolean}): Promise<Stats> {
  // 30s 缓存；过期则全文扫 jsonl 重算
  // public 模式：返回 total / with_email / today_total / today_email
  // admin 模式：额外返回 last24h_total / trend7d
}

export async function listEmails(opts: {limit: number; offset: number}): Promise<Array<InterestRow>> {
  // 倒序读，跳过 offset，取 limit
}

export async function exportCsv(): Promise<string> {
  // 所有行 → "ts,email,ip_hash,ua,ref\n..."
}

export async function recordBurstCheck(): Promise<{thisHour: number; threshold: 50}> {
  // 当前小时整点起到 now 的 ts 计数
}
```

**FORBIDDEN**：
- ❌ 不允许在 `recordClick` 里推断 "用户 intent / urgency / importance"（违反 AGENTS.md FORBIDDEN_FIELDS）
- ❌ 不允许把 `email` 写成空字符串 — 用 `undefined` 字段不存在
- ❌ 不允许把 `ip` 原文写到 jsonl

#### 2.3 `web/api/src/services/notify-mail.ts`（新建）

```ts
import { Resend } from "resend";
import { getStats, recordBurstCheck } from "./interest-store.js";

const resend = new Resend(process.env.RESEND_API_KEY!);
const FROM = process.env.RESEND_FROM || "Cozmio <onboarding@resend.dev>";
const TO = process.env.INTEREST_OWNER_EMAIL!; // 启动时若空抛异常

export async function sendDailyReport(): Promise<{ok:boolean; error?:string}> {
  // 调 getStats({includeAdmin:true})
  // 渲染 spec §4.5 的"每日 23:30 报告"模板
  // resend.emails.send → 捕获非 200 → 返回 {ok:false, error:"resend_unauthorized"|"resend_rate_limit"|...}
}

export async function sendBurstAlert(thisHour: number): Promise<{ok:boolean; error?:string}> { /* spec §4.5 突发模板 */ }

export async function sendWeeklyReport(): Promise<{ok:boolean; error?:string}> { /* spec §4.5 周报模板 */ }

export async function sendTestMail(): Promise<{ok:boolean; error?:string}> {
  // 给 RP-2 验证用：发一封 "[Cozmio Interest] 测试邮件" 到 TO
}
```

#### 2.4 `web/api/src/middleware/require-cron-token.ts`（新建）

```ts
import { FastifyRequest, FastifyReply } from "fastify";

export async function requireCronToken(request: FastifyRequest, reply: FastifyReply) {
  const token = request.headers["x-cron-token"];
  const expected = process.env.ADMIN_CRON_TOKEN;
  if (!expected) return reply.status(500).send({ok:false, error:{code:"CRON_TOKEN_NOT_CONFIGURED"}});
  if (token !== expected) return reply.status(401).send({ok:false, error:{code:"INVALID_CRON_TOKEN"}});
}
```

#### 2.5 `web/api/src/routes/interest.ts`（新建公开）

```ts
import { FastifyInstance } from "fastify";
import { recordClick, getStats } from "../services/interest-store.js";
import { ok, error } from "../lib/response.js";

export async function interestRoutes(app: FastifyInstance) {
  // POST /api/interest/click
  app.post("/interest/click", async (request, reply) => {
    const { email, ref } = (request.body as any) || {};
    const ip = request.headers["x-forwarded-for"]?.toString().split(",")[0] || request.ip;
    const ua = request.headers["user-agent"] || "";
    
    if (email && !/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(email)) {
      return error("INVALID_EMAIL", "Invalid email format", 400);
    }
    
    const result = await recordClick({ip, ua, email: email?.toLowerCase(), ref});
    if (result.rateLimited) return reply.status(429).send({ok:false, error:{code:"RATE_LIMITED"}});
    if (result.deduped) return ok({deduped: true});
    return ok({});
  });
  
  // GET /api/interest/stats
  app.get("/interest/stats", async () => {
    const stats = await getStats({includeAdmin: false});
    return ok(stats);
  });
}
```

#### 2.6 `web/api/src/routes/admin/interest.ts`（新建）

```ts
import { FastifyInstance } from "fastify";
import { getStats, listEmails, exportCsv, recordBurstCheck } from "../../services/interest-store.js";
import { sendDailyReport, sendBurstAlert, sendWeeklyReport } from "../../services/notify-mail.js";
import { requireAdmin } from "../../middleware/require-admin.js";
import { requireCronToken } from "../../middleware/require-cron-token.js";
import { ok } from "../../lib/response.js";

export async function adminInterestRoutes(app: FastifyInstance) {
  app.get("/interest/stats", { preHandler: [requireAdmin] }, async () => ok(await getStats({includeAdmin: true})));
  app.get("/interest/list", { preHandler: [requireAdmin] }, async (req) => {
    const { limit = 50, offset = 0 } = req.query as any;
    return ok({ rows: await listEmails({limit:+limit, offset:+offset}) });
  });
  app.get("/interest/export.csv", { preHandler: [requireAdmin] }, async (req, reply) => {
    const csv = await exportCsv();
    reply.header("content-type", "text/csv");
    reply.header("content-disposition", `attachment; filename=interest-${Date.now()}.csv`);
    return csv;
  });
  
  // Cron-only endpoints (使用 x-cron-token)
  app.post("/interest/cron/daily", { preHandler: [requireCronToken] }, async () => ok(await sendDailyReport()));
  app.post("/interest/cron/burst", { preHandler: [requireCronToken] }, async () => {
    const {thisHour} = await recordBurstCheck();
    if (thisHour >= 50) return ok(await sendBurstAlert(thisHour));
    return ok({skipped: true, thisHour});
  });
  app.post("/interest/cron/weekly", { preHandler: [requireCronToken] }, async () => ok(await sendWeeklyReport()));
}
```

#### 2.7 注册到主 router（修改 2 个文件）

`web/api/src/routes/index.ts`：

```ts
import { interestRoutes } from "./interest.js";
// ...
app.register(interestRoutes, { prefix: "/api" });
```

`web/api/src/routes/admin/index.ts`：

```ts
import { adminInterestRoutes } from "./interest.js";
// ...
app.register(adminInterestRoutes);
```

#### 2.8 启动期环境变量校验（修改 `web/api/src/index.ts`）

```ts
// main() 起始处加：
const REQUIRED_ENV = ["INTEREST_IP_SALT", "INTEREST_OWNER_EMAIL", "ADMIN_CRON_TOKEN"];
for (const k of REQUIRED_ENV) {
  if (!process.env[k]) {
    console.warn(`[interest] ${k} not set — interest module degraded`);
    // 不退出（其他功能仍可跑），但 interest 路由的写操作会 500
  }
}
```

### Key Path Tracing

```
[POST /api/interest/click 路径]
浏览器 fetch
  → cozmio.net/api/interest/click → nginx → 47.76.116.209:3001
  → routes/interest.ts POST /interest/click handler
  → email regex 校验
  → services/interest-store.ts recordClick
    → ipCounter 限流检查
    → 同 email 去重扫 jsonl
    → proper-lockfile 锁 → fs.appendFile → unlock
    → ipCounter.push(ts), statsCache.invalidate
  → reply 200/429
  → 客户端 setState +1

[每天 23:30 邮件路径]
systemd timer cozmio-interest-daily.timer (RP-4)
  → systemctl start cozmio-interest-daily.service
  → ExecStart: curl -X POST -H "X-Cron-Token: $TOKEN" http://127.0.0.1:3001/api/admin/interest/cron/daily
  → routes/admin/interest.ts cron/daily handler
  → preHandler requireCronToken
  → services/notify-mail.ts sendDailyReport
    → getStats({includeAdmin:true})
    → 渲染模板
    → resend.emails.send → 捕获错误
  → 200 / {ok:true} or {ok:false, error}
  → curl 输出落 systemd journal
```

### Risk → Detection

| 风险 | 怎么发现 |
|---|---|
| `INTEREST_IP_SALT` 没配 → IP hash 弱 | 启动 log 含 `INTEREST_IP_SALT not set` 警告；POST /api/interest/click 返回 500 + body `code: "IP_SALT_MISSING"` |
| `proper-lockfile` 长时间持锁 → 高并发下排队 5xx | RP-2 验证步骤跑 10 个并发 curl，全部 200 + jsonl 行数 = 10 |
| email 去重全扫 jsonl 在 5000 行后慢 | 跑 5000 行模拟数据，timing 测试，单次写入 <500ms（spec §4.4 容忍） |
| Resend 401 / 429 → 邮件丢 | RP-2 单测：mock Resend 错误，函数返回 `{ok:false, error}` 不抛异常；systemd journal 留痕 |
| CSV 导出大文件内存爆 | 5000 行 csv ≈ 1MB，可接受；超过 10000 行重做 stream（不在本 RP） |
| `requireCronToken` 没配置时 500 vs 401 区分 | spec 已锁定 "未配置 → 500 CRON_TOKEN_NOT_CONFIGURED"；"配置但 token 错 → 401 INVALID_CRON_TOKEN" |
| 把 cron 端点暴露在公网 | nginx 配置 `/api/admin/interest/cron/*` 仅允许 localhost `127.0.0.1` 来源（RP-4 nginx 改动） |
| jsonl 路径 `/var/lib/cozmio-api/` 不存在 | 服务器部署时手动 `mkdir -p` + `chown cozmio-api:cozmio-api`（RP-4 步骤） |
| 把 IP 原文写进 jsonl（违反隐私） | 单测 `interest-store.test.ts` 写一行后 grep jsonl 不含 `127.0.0.1` |
| 把"语义"字段（urgency / intent）放进 InterestRow | grep `web/api/src/services/interest-store.ts` 不含 FORBIDDEN_FIELDS 任一关键字 |

### 口子词扫描

✅ 无（"可接受"是数值上限决策，不是模糊判断；"超过 10000 行重做"明确边界）

### Acceptance Evidence

- [ ] `cd web/api && npm install` 退出码 0
- [ ] `cd web/api && npm run build` 退出码 0（tsc 通过）
- [ ] 本地启 `npm run dev`，curl `POST http://localhost:3001/api/interest/click -d '{"email":"a@b.com"}'` 返回 `{"ok":true}`
- [ ] 同 IP 连点 4 次，第 4 次返回 429 + `RATE_LIMITED`
- [ ] 同 email 重复提交，第 2 次返回 `{"ok":true,"deduped":true}`，jsonl 仍只 1 行该 email
- [ ] 10 个并发 curl 后 jsonl 行数恰为 10（无丢失）
- [ ] `curl http://localhost:3001/api/interest/stats` 返回 `{total:N, with_email:M, today_total:K, today_email:L}`
- [ ] cookie 鉴权后 `curl --cookie "admin_token=XXX" http://localhost:3001/api/admin/interest/list` 返回邮箱列表
- [ ] 无 admin cookie 时同请求返回 401
- [ ] `curl -X POST -H "X-Cron-Token: XXX" http://localhost:3001/api/admin/interest/cron/daily` 返回 `{ok:true}` + `INTEREST_OWNER_EMAIL` 收件箱收到测试邮件
- [ ] `web/api/src/services/interest-store.ts` grep FORBIDDEN_FIELDS（is_oscillating / urgency / user_intent / 等 11 个）全部为 0
- [ ] `git log master --oneline -1` HEAD message 含 `RP-2`


---

## RP-3：M3 admin 后台扩展（`/admin/interest` 子页 + 侧栏导航项）

**目标**：admin 登录后通过侧栏 "宣传/兴趣" 进入 `/admin/interest`，看到 4 数字卡 + 7 日趋势 + 邮箱表 + 导出 CSV。

### Current Truth

| 文件 | 当前 | 改动 |
|---|---|---|
| `web/src/app/admin/layout.tsx` | `menuItems` 硬编码 6 项 | 加第 7 项 `{ label: "宣传/兴趣", href: "/admin/interest", icon: Megaphone }`（lucide 已有 Megaphone）|
| `web/src/app/admin/interest/page.tsx` | 不存在 | 新建 |
| `web/src/app/admin/applications/page.tsx` | 视觉模板（已读） | 不动（仅作参照） |

### Implementation Shape

#### 3.1 `web/src/app/admin/layout.tsx`（改）

```tsx
import { LayoutDashboard, ListChecks, Users, Settings, ShieldAlert, BookOpen, Megaphone } from "lucide-react";

const menuItems = [
  { label: "仪表盘", href: "/admin", icon: LayoutDashboard },
  { label: "内容管理", href: "/admin/cms", icon: BookOpen },
  { label: "宣传/兴趣", href: "/admin/interest", icon: Megaphone }, // 新增
  { label: "任务管理", href: "/admin/tasks", icon: ListChecks },
  { label: "Agent 管理", href: "/admin/agents", icon: ShieldAlert },
  { label: "用户管理", href: "/admin/users", icon: Users },
  { label: "系统设置", href: "/admin/settings", icon: Settings },
];
```

**位置**：放第 3 项（仪表盘 / 内容管理之后），强调"宣传"优先级，与当前阶段一致。

#### 3.2 `web/src/app/admin/interest/page.tsx`（新建）

视觉 1:1 复制 `admin/applications/page.tsx` 骨架，替换数据绑定：

```tsx
"use client";
import { useState, useEffect } from "react";

const API_BASE = process.env.NEXT_PUBLIC_API_BASE_URL || "http://localhost:3000";

export default function AdminInterestPage() {
  const [stats, setStats] = useState<any>(null);
  const [rows, setRows] = useState<any[]>([]);
  const [loading, setLoading] = useState(true);
  const [page, setPage] = useState(1);
  const PAGE_SIZE = 50;
  
  useEffect(() => {
    setLoading(true);
    Promise.all([
      fetch(`${API_BASE}/api/admin/interest/stats`, {credentials:"include"}).then(r=>r.json()),
      fetch(`${API_BASE}/api/admin/interest/list?limit=${PAGE_SIZE}&offset=${(page-1)*PAGE_SIZE}`, {credentials:"include"}).then(r=>r.json()),
    ]).then(([s, l]) => { setStats(s.data); setRows(l.data?.rows || []); }).finally(()=>setLoading(false));
  }, [page]);
  
  return (
    <div>
      <div className="flex items-center justify-between mb-6">
        <h1 className="text-3xl font-bold text-[#151515]">Cozmio Interest</h1>
        <div className="flex items-center gap-3">
          <button onClick={()=>location.reload()} className="coz-btn-light">刷新</button>
          <a href={`${API_BASE}/api/admin/interest/export.csv`} download className="coz-btn-dark">导出 CSV</a>
        </div>
      </div>
      
      {/* 4 数字卡 */}
      <div className="grid grid-cols-4 gap-4 mb-6">
        <StatCard label="累计点击" value={stats?.total ?? "—"} />
        <StatCard label="累计邮箱" value={stats?.with_email ?? "—"} />
        <StatCard label="今日点击" value={stats?.today_total ?? "—"} />
        <StatCard label="今日新增邮箱" value={stats?.today_email ?? "—"} />
      </div>
      
      {/* 7 日趋势 */}
      <div className="bg-white rounded-2xl shadow p-6 mb-6">
        <h2 className="font-bold text-lg mb-4">最近 7 天趋势</h2>
        <Trend7d data={stats?.trend7d || []} />
      </div>
      
      {/* 邮箱表 */}
      <div className="bg-white rounded-2xl shadow overflow-hidden">
        <table className="w-full">
          <thead className="bg-[#faf8f5]">
            <tr>
              <th className="px-6 py-3 text-left text-xs font-bold text-[#625b54]">时间</th>
              <th className="px-6 py-3 text-left text-xs font-bold text-[#625b54]">邮箱</th>
              <th className="px-6 py-3 text-left text-xs font-bold text-[#625b54]">来源</th>
              <th className="px-6 py-3 text-left text-xs font-bold text-[#625b54]">操作</th>
            </tr>
          </thead>
          <tbody>
            {loading ? <tr><td colSpan={4} className="p-8 text-center">Loading...</td></tr> :
              rows.length === 0 ? <tr><td colSpan={4} className="p-8 text-center text-[#625b54]">还没有人留邮箱，安心等</td></tr> :
              rows.map((r:any, i) => (
                <tr key={i} className="border-t border-black/4">
                  <td className="px-6 py-4 text-[#625b54]">{new Date(r.ts).toLocaleString()}</td>
                  <td className="px-6 py-4 font-medium text-[#151515]">{r.email || "—"}</td>
                  <td className="px-6 py-4 text-[#625b54]">{r.ref || "direct"}</td>
                  <td className="px-6 py-4">
                    <button onClick={()=>navigator.clipboard.writeText(r.email||"")} className="text-sm font-bold text-[#151515] hover:underline">复制</button>
                  </td>
                </tr>
              ))}
          </tbody>
        </table>
      </div>
      
      {/* 分页 */}
      <div className="flex justify-center gap-2 mt-6">
        <button onClick={()=>setPage(p=>Math.max(1,p-1))} disabled={page===1} className="coz-btn-dark">上一页</button>
        <span className="px-4 py-2 text-[#625b54]">第 {page} 页</span>
        <button onClick={()=>setPage(p=>p+1)} disabled={rows.length<PAGE_SIZE} className="coz-btn-dark">下一页</button>
      </div>
    </div>
  );
}

function StatCard({label, value}:{label:string; value:any}) {
  return <div className="bg-white rounded-2xl shadow p-6"><div className="text-sm text-[#625b54]">{label}</div><div className="text-4xl font-bold mt-2">{value}</div></div>;
}

function Trend7d({data}:{data:Array<{date:string; clicks:number; emails:number}>}) {
  const max = Math.max(1, ...data.map(d=>d.clicks));
  return (
    <div className="space-y-2">
      {data.map(d => (
        <div key={d.date} className="flex items-center gap-3">
          <div className="w-24 text-sm text-[#625b54]">{d.date}</div>
          <div className="flex-1 h-6 bg-[#faf8f5] rounded">
            <div className="h-full bg-[#151515] rounded" style={{width: `${(d.clicks/max)*100}%`}}/>
          </div>
          <div className="w-20 text-sm font-bold text-right">{d.clicks} / {d.emails}</div>
        </div>
      ))}
    </div>
  );
}
```

### Key Path Tracing

```
admin 浏览器
  → cozmio.net/admin/interest
  → 命中 admin layout AuthGuard requireAdmin → 通过（cookie admin_token 有效）
  → page.tsx useEffect Promise.all 两个 fetch
    → /api/admin/interest/stats   → routes/admin/interest.ts stats handler
    → /api/admin/interest/list    → routes/admin/interest.ts list handler
  → 渲染卡片 / 趋势 / 表
  
导出 CSV：
  <a href="/api/admin/interest/export.csv" download>
    → 浏览器跟随 cookie，文件下载
```

### Risk → Detection

| 风险 | 怎么发现 |
|---|---|
| 侧栏新增 nav 项位置错乱 → 视觉破坏 | 部署后浏览器肉眼检查（手测） |
| 4 数字卡 stats 5xx → "—" 不显示 | spec §3.4 已锁定，前端用 `?? "—"` 回落 |
| `Trend7d` 数据为空 → 渲染崩 | `data?.trend7d \|\| []` 兜底 |
| `export.csv` 浏览器跟 cookie 失败（CORS）| 检查 `web/api/src/app.ts` cors 已 `credentials:true` ✅；`<a download>` 同源访问无 CORS 问题 |
| `navigator.clipboard.writeText` 在 http 不可用 | 部署后 cozmio.net 为 https，可用 |
| nav 链接到 `/admin/interest` 但 page 缺 → 404 | RP-3 验证含 curl `/admin/interest/` 返回 200 |
| admin layout `<AuthGuard requireAdmin={true}>` 是否需要登录 | 已有，沿用 |

### 口子词扫描

✅ 无

### Acceptance Evidence

- [ ] `cd web && pnpm run build` 退出码 0
- [ ] `out/admin/interest/index.html` 存在（Next.js 静态导出）
- [ ] 部署后 admin 登录态下 `https://cozmio.net/admin/interest` 加载，4 数字卡显示数字（含 0）
- [ ] 未登录态下访问 → 跳转 login（沿用 AuthGuard 行为，无需新测）
- [ ] 侧栏出现 "宣传/兴趣" nav 项 + Megaphone 图标
- [ ] 点击「导出 CSV」下载文件（content-type text/csv，文件名含 `interest-`）
- [ ] 7 日趋势区域显示柱状图（即使数据为 0 也不崩）
- [ ] `git log master --oneline -1` HEAD message 含 `RP-3`


---

## RP-4：部署 + cron 接通（Cloudflare Pages + 服务器 systemd timer + nginx + 环境变量）

**目标**：M1/M2/M3 改动全部上线 + 服务器 systemd timer 真触发 + 第一封测试邮件落到 `INTEREST_OWNER_EMAIL`。

### Current Truth

| 项 | 当前 | 改动 |
|---|---|---|
| Cloudflare Pages 项目 | `conto-landing` 绑定 `cozmio.net`，分支 `master` | GitHub push master 自动部署，**无需改 workflow** |
| 服务器 pm2 进程 | `cozmio-api` port 3001 | 部署 API 改动后 `pm2 reload cozmio-api` |
| 服务器 nginx | `/etc/nginx/sites-available/cozmio` 反代 `/api/*` 到 3001 | 加一段 `/api/admin/interest/cron/*` 仅限 `127.0.0.1` |
| 服务器环境变量 | pm2 ecosystem 或 `.env` | 新增 `INTEREST_IP_SALT` / `INTEREST_OWNER_EMAIL` / `ADMIN_CRON_TOKEN` |
| jsonl 数据目录 | 不存在 | 创建 `/var/lib/cozmio-api/` + chown |
| systemd timer | 无 | 新增 3 个：daily / burst / weekly |

### Implementation Shape

#### 4.1 前端部署（Cloudflare Pages 自动）

```bash
# 在 web/ 目录
git add -A
git commit -m "feat(promo): RP-1 + RP-3 hero strip + journal + interest + admin/interest"
git push origin master
# GitHub Actions 自动跑 .github/workflows/deploy-web.yml
# 等待 ~3 分钟后 cozmio.net 更新
```

**deploy-web skill 已加载，严禁 git reset --hard / git push --force / git clean -fd**。

#### 4.2 API 部署（手动 ssh）

```bash
# 在本地 web/api/
npm run build  # 产出 dist/
# scp dist 到服务器
scp -i ~/.ssh/cozmio_deploy -r dist/* root@47.76.116.209:/opt/cozmio-api/dist/
# 或更安全：在服务器 git pull master 后 npm install + npm run build
```

**推荐**（更可重现）：在服务器上 `cd /opt/cozmio-api && git pull origin master && npm install && npm run build && pm2 reload cozmio-api`

#### 4.3 服务器环境变量（修改 pm2 ecosystem 或 `.env`）

```ini
# /opt/cozmio-api/.env （或 pm2 ecosystem.config.js env 段）
INTEREST_IP_SALT=<生成 32 字符随机>
INTEREST_OWNER_EMAIL=<你的邮箱>
ADMIN_CRON_TOKEN=<生成 32 字符随机>
INTEREST_JSONL_PATH=/var/lib/cozmio-api/interest.jsonl
RESEND_API_KEY=<已有>
RESEND_FROM=<已有>
```

生成命令：`openssl rand -hex 16`（生成 32 位 hex）

`pm2 reload cozmio-api --update-env` 重新读取。

#### 4.4 数据目录创建

```bash
ssh -i ~/.ssh/cozmio_deploy root@47.76.116.209 "
  mkdir -p /var/lib/cozmio-api
  touch /var/lib/cozmio-api/interest.jsonl
  chown -R www-data:www-data /var/lib/cozmio-api
  chmod 750 /var/lib/cozmio-api
  chmod 640 /var/lib/cozmio-api/interest.jsonl
"
```

**chown 用户需匹配 pm2 进程实际运行用户**（执行前用 `pm2 jlist | jq '.[].pm2_env.USER'` 确认）。

#### 4.5 systemd 三个 timer + 三个 service

`/etc/systemd/system/cozmio-interest-daily.service`:

```ini
[Unit]
Description=Cozmio Interest Daily Report
After=network.target

[Service]
Type=oneshot
EnvironmentFile=/opt/cozmio-api/.env
ExecStart=/usr/bin/curl -sS --max-time 30 \
  -X POST -H "X-Cron-Token: $ADMIN_CRON_TOKEN" \
  http://127.0.0.1:3001/api/admin/interest/cron/daily
StandardOutput=journal
StandardError=journal
```

`/etc/systemd/system/cozmio-interest-daily.timer`:

```ini
[Unit]
Description=Cozmio Interest Daily Report Timer

[Timer]
OnCalendar=*-*-* 23:30:00 Asia/Shanghai
Persistent=true
Unit=cozmio-interest-daily.service

[Install]
WantedBy=timers.target
```

`cozmio-interest-burst.timer` / `.service`:

```ini
[Timer]
OnCalendar=*-*-* *:00:00 Asia/Shanghai
# 整点跑
```

```ini
ExecStart=/usr/bin/curl -sS --max-time 30 \
  -X POST -H "X-Cron-Token: $ADMIN_CRON_TOKEN" \
  http://127.0.0.1:3001/api/admin/interest/cron/burst
```

`cozmio-interest-weekly.timer` / `.service`:

```ini
[Timer]
OnCalendar=Sun *-*-* 23:30:00 Asia/Shanghai
```

启用：

```bash
systemctl daemon-reload
systemctl enable --now cozmio-interest-daily.timer
systemctl enable --now cozmio-interest-burst.timer
systemctl enable --now cozmio-interest-weekly.timer
systemctl list-timers | grep cozmio
```

#### 4.6 nginx 加 cron 路径仅限 localhost

修改 `/etc/nginx/sites-available/cozmio`，在 `/api/` 反代段之前插入：

```nginx
location ~ ^/api/admin/interest/cron/ {
  allow 127.0.0.1;
  allow ::1;
  deny all;
  proxy_pass http://127.0.0.1:3001;
  proxy_set_header Host $host;
}
```

**注意**：nginx location 顺序敏感，新规则必须放在 `location /api/` 之前。

`nginx -t && nginx -s reload`

#### 4.7 jsonl 备份 cron（防失数据）

```bash
crontab -e  # root 或 www-data
# 加一行：
0 4 * * * /usr/bin/cp /var/lib/cozmio-api/interest.jsonl /var/backups/cozmio/interest-$(date +%Y%m%d).jsonl

mkdir -p /var/backups/cozmio
```

### Key Path Tracing

```
[Cloudflare Pages 部署]
本地 git push origin master  
  → GitHub repo 147qaz258-ead/cozmio-web 收到 push
  → .github/workflows/deploy-web.yml 触发
  → pnpm install + pnpm run build
  → wrangler pages deploy out --project-name=conto-landing --branch=master
  → cozmio.net 静态资源更新

[API 部署]
本地 git push origin master
  → 主仓库（含 web/api/）触发
  → 用户手动 ssh 服务器 git pull + npm run build + pm2 reload
  → pm2 ecosystem 注入新环境变量
  → API 重启

[每天 23:30 触发]
systemd timer cozmio-interest-daily.timer 到期
  → systemctl start cozmio-interest-daily.service
  → ExecStart curl -X POST http://127.0.0.1:3001/api/admin/interest/cron/daily
  → nginx 命中 location /api/admin/interest/cron/ → 校验 127.0.0.1 → 反代
  → routes/admin/interest.ts cron/daily handler
  → preHandler requireCronToken 校验 X-Cron-Token == $ADMIN_CRON_TOKEN
  → services/notify-mail.ts sendDailyReport
  → resend.emails.send → INTEREST_OWNER_EMAIL 收件箱
  → systemd journal 留痕：journalctl -u cozmio-interest-daily.service
```

### Risk → Detection

| 风险 | 怎么发现 |
|---|---|
| Cloudflare Pages 部署 fail | `wrangler pages deployment list` 显示状态 `failure`，立即回退 + 排查 |
| 部署 Environment 显示 Preview 不是 Production | 按 deploy-web skill 故障排查段修 production_branch |
| pm2 reload 后 API 启动 fail | `pm2 logs cozmio-api --err` 查看；环境变量缺失会触发 RP-2 §2.8 启动期警告 |
| systemd timer 不触发 | `systemctl list-timers \| grep cozmio` 必须列出 + Next 时间正确 |
| cron 调用 401 INVALID_CRON_TOKEN | service 文件 EnvironmentFile 路径错或变量未导出，`journalctl -u cozmio-interest-daily.service` 看响应 body |
| Resend 限流 / 401 | sendDailyReport 返回 `{ok:false, error}`，systemd journal 留痕；连续 2 天没收邮件 → 用户检查 Resend 控制台 |
| jsonl 写入权限 denied | API 启动后第一次 click 返回 500，pm2 logs 显示 EACCES → 调 chown |
| nginx cron 段没生效 → 公网可调 cron | 部署后从外网 curl `https://cozmio.net/api/admin/interest/cron/daily` 必须返回 403 / 404 |
| backup cron 失败（cron 服务关闭）| `systemctl status cron` 检查；失败 1 天容忍 |
| 时区错（系统是 UTC，timer 没指定 Asia/Shanghai）| `OnCalendar=*-*-* 23:30:00 Asia/Shanghai` 显式带 timezone；`systemctl show cozmio-interest-daily.timer \| grep NextElapseUSec` 确认下次触发时间 |
| **执行 git reset --hard 灾难** | deploy-web skill 已严禁；本 RP 严禁；执行者命中此风险立即停 |

### 口子词扫描

✅ 无（"立即停"是明确动作；"chown 用户需匹配实际运行用户"明确通过 jq 查询确认）

### Acceptance Evidence

- [ ] `git push origin master` 成功（不 force，不 reset）
- [ ] GitHub Actions `Deploy Web to Cloudflare Pages` 显示 success
- [ ] `wrangler pages deployment list --project-name=conto-landing` 最新条目 Environment = Production
- [ ] `curl -s https://cozmio.net/use/cozmio/interest/ -o /dev/null -w "%{http_code}"` = 200
- [ ] `curl -X POST https://cozmio.net/api/interest/click -H "Content-Type: application/json" -d '{"email":"plan-rp4-test@example.com"}'` 返回 200
- [ ] 服务器 `cat /var/lib/cozmio-api/interest.jsonl | tail -1` 含刚刚的测试邮箱
- [ ] `systemctl list-timers | grep cozmio` 列出 3 个 timer + Next 时间正确（含 Asia/Shanghai）
- [ ] `systemctl start cozmio-interest-daily.service` 后 `journalctl -u cozmio-interest-daily.service -n 20` 含 `{"ok":true}`
- [ ] `INTEREST_OWNER_EMAIL` 邮箱收到 `[Cozmio Interest]` 主题测试邮件
- [ ] 公网 `curl https://cozmio.net/api/admin/interest/cron/daily` 返回 403 / 404（nginx 拦截）
- [ ] `crontab -l` 显示 backup 行
- [ ] `git log master --oneline -1` HEAD 含 `RP-4`


---

## 4. 跨 RP 依赖关系

```
RP-2 (API + jsonl + notify-mail)  ←─ RP-1 (前端 fetch /api/interest/*)
                                  ←─ RP-3 (admin 前端 fetch /api/admin/interest/*)

RP-1 + RP-2 + RP-3 全部完 → RP-4 部署
```

**并行**：RP-1 / RP-2 / RP-3 三个可并行实施（互不阻塞），RP-4 必须最后。

**派发建议**：subagent-driven-development（RP-1 + RP-2 + RP-3 并行），RP-4 串行手工。

---

## 5. 时序约束（spec §6 → 工程 deadline）

| spec 时间 | 工程 deadline |
|---|---|
| Day 0 21:00 公众号文 | 公众号是用户手发，不卡部署 |
| Day 0 21:30 网页上线 | RP-4 必须在当日 21:30 之前完成（含 systemd timer 启用） |
| Day 0 23:30 第一次日报 | RP-4 启用 timer 后第 1 次 23:30 系统自动跑，无人工介入 |

**回退策略**：若 Day 0 21:30 部署 fail，公众号文章里的链接换成 GitHub 仓库（`https://github.com/cozmio/...`），网页 24h 内补上线。**不允许**为赶时间 force push。

---

## 6. A-F 自我审查

### A. Spec 输入完整？

- ✅ Spec 路径：`docs/superpowers/specs/2026-05-27-promotion-and-build-in-public-design.md`（计划开头已写）
- ✅ Success Picture §8 4 主路径 + 4 边界 + 5 失败 + 10 不属于这次的，**全部翻译成 Acceptance Evidence**（§3）
- ✅ Reframing 讨论尊重：用户锁的 A+C 组合 / 顿悟方向 D 没动；唯一 spec 偏差（journal 永久链接改锚点）已显式标注，让用户决定回不回 brainstorming

### B. Current Truth 真实？

- ✅ 每个 RP 的 Current Truth 都从仓库 read 出来，而不是从 spec 抄
- ✅ 行号 / 文件名对得上 HEAD `10b2b6fb`
- ✅ 发现 spec 没考虑到的冲突：`use/layout.tsx` 整体 AuthGuard 包裹会拦下未登录读者 → 在 RP-1 §1.3 给出明确处置方案（PUBLIC_USE_ROUTES 数组），不回头改 spec

### C. 数据流闭环？

- ✅ RP-1 Key Path：构建期 md → 运行期 fetch /api/interest → 写 jsonl → poll stats
- ✅ RP-2 Key Path：POST 到 jsonl 写入路径 + cron timer 到 Resend 路径，无断点
- ✅ RP-3 Key Path：admin cookie → preHandler → stats/list/csv handler，沿用现有 admin 鉴权
- ✅ RP-4 Key Path：git push → CF Pages / pm2 reload / systemd timer 触发完整链路

### D. 风险都映射到了检测？

- ✅ 每个 RP 有 Risk → Detection 表
- ✅ Cozmio 主线接线 M1/M2/M3 **不适用**（这是 web 改动，不是 cozmio 主线代码）
- ✅ 但仍写明：git commit + 部署 + curl 验证 + 服务器收第一封测试邮件 = 等价于 web 模块的"接线证据"
- ✅ 隐私（IP 不存原文）/ 限流 / 去重 / 资金（cron 不被公网刷邮件）四个已知失败模式全部覆盖
- ✅ FORBIDDEN_FIELDS 静态 grep 检查纳入 RP-2 acceptance

### E. 口子词清零？

- ✅ 全文 grep 关键字 `通常 / 大概 / 看起来 / 视情况 / 应该 / 如有必要`：
  - 第 8 节 spec §8.5 边界场景中"看起来不是邮箱"是 UI 文案，不是计划决策口子，保留
  - 其他位置 0 命中
- ✅ 所有 "如何处理 X" 的答案都是确定决策（429 状态码 / deduped 字段 / proper-lockfile 重试 3 次 / 路径 `/var/lib/cozmio-api/interest.jsonl` 等）

### F. 验证可机械执行？

- ✅ 全部 Acceptance Evidence 是 `curl 退出码` / `文件 mtime` / `系统命令输出` / `journalctl 行数` / `git log` — 不是"代码看起来对"
- ✅ Cozmio 主线 M1/M2/M3 不适用（web 改动），但 git commit + 部署 + curl + 邮件收件箱已构成等价 evidence

---

## 7. 反模式自查（writing-plans skill 强制）

| 反模式 | 命中？ |
|---|---|
| 没 spec 写计划 | ❌ 不命中（spec 已存在并引用） |
| 基于 spec 不读代码 | ❌ 不命中（每个 RP Current Truth 从代码 read） |
| Success Picture 没翻译 | ❌ 不命中（§3 完整翻译） |
| 主观验收 | ❌ 不命中（全部命令 / 退出码 / 文件） |
| 口子词 | ❌ 不命中（E 已扫） |
| 接线缺失 | ❌ 不命中（不适用 + 等价证据已写） |
| 重新设计 | ⚠️ **1 处 spec 偏差**（journal 永久链接改锚点）→ 已显式标注 + 让用户决定 |

---

## 8. 不属于本计划的（明确边界）

- 公众号文章内容（用户手写，已存 `docs/promotion/2026-05-27-article-draft-...md`）
- Day 1-7 日记内容（用户每天 10:00 手写）
- 移动端 native app
- 二级营销页（FAQ / 详细功能介绍 / 视频）
- 用户登录（cozmio.net 不要求注册）
- 邮箱二次验证
- 公众号自动发布工具
- A/B 测试
- 多语言
- 注册付费
- Curator md 直接展示给读者看
- Day-N 单独路由（本计划用锚点 `#day-N` 替代；如 Day 8 合集后单日访问量 ≥ 1000 / 日，再发起 Tier 1 增量计划做真路由）

---

## 9. 派发建议 + handoff

**首选**：`subagent-driven-development` 并行派 RP-1 / RP-2 / RP-3，RP-4 由用户手工跑（部署涉及 ssh 服务器 + 真邮件 + 真线上流量，不适合 sub-agent）。

**派发前**：用户审阅本计划，确认：

1. ⚠️ **journal 锚点 vs 真路由**（§RP-1.4 spec 偏差）— 不同意请回 brainstorming 讨论
2. ⚠️ 侧栏 nav 项放第 3 位（仪表盘 / 内容管理 / **宣传/兴趣** / 任务 / Agent / 用户 / 系统）— 不同意请改 RP-3 §3.1
3. ⚠️ `/var/lib/cozmio-api/` 路径（不是 `/opt/cozmio-api/data/`）— 服务器路径偏好
4. ⚠️ ADMIN_CRON_TOKEN 通过 `X-Cron-Token` header 鉴权 + nginx localhost 限制双层防御 — 不同意请改 RP-4

**派发后**：每个 sub-agent 必须返回：
- Acceptance Evidence checklist 全部勾上
- git commit hash
- 任何偏离本计划的决策

**派发后整体验证**（用户跑）：

```bash
# 主路径 1 验证（用户视角，Day 0 21:30 网页上线）
curl -s https://cozmio.net/ | grep "Day"
curl -s https://cozmio.net/use/cozmio/journal/ -o /dev/null -w "%{http_code}\n"   # 期望 200
curl -s https://cozmio.net/use/cozmio/interest/ -o /dev/null -w "%{http_code}\n"  # 期望 200

# 主路径 2 验证（读者视角）
curl -X POST https://cozmio.net/api/interest/click \
  -H "Content-Type: application/json" \
  -d '{"email":"day0-test@example.com"}' \
  -w "%{http_code}\n"  # 期望 200

# 主路径 3 验证（每天 23:30 邮件）
ssh root@47.76.116.209 "systemctl list-timers | grep cozmio"  # 期望列出 3 个 timer
ssh root@47.76.116.209 "systemctl start cozmio-interest-daily.service"
# 然后等 30 秒后查邮箱

# 主路径 4 验证（突发警报，本地手动）
ssh root@47.76.116.209 "for i in {1..50}; do curl -X POST http://127.0.0.1:3001/api/interest/click -H 'Content-Type: application/json' -d '{}'; done"
ssh root@47.76.116.209 "systemctl start cozmio-interest-burst.service"
# 等邮件
```

---

End of plan.
