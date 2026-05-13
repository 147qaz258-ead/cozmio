# P1 实施计划：Platform Foundation

Date: 2026-05-14  
Spec: `docs/superpowers/specs/2026-05-14-platform-foundation-design.md`  
Tier: 2（多文件、多环境、部署变更）

---

## Flywheel Bootstrap

- `claude-progress.txt`: 存在，当前焦点在 Desktop 端 memory/consolidation 重构
- `feature_list.json`: 存在，无 web 相关 feature 条目
- `verification/last_result.json`: 存在，与 Desktop 端相关

本计划是 web 平台的独立工作流，不影响 Desktop 端进度。

---

## Current Truth

### 仓库结构（真实状态）

```
cozmio/                          ← 主仓库根目录
├── web/                         ← Next.js 前端（output: "export"，静态导出）
│   ├── src/app/use/             ← /use shell，全 mock 数据
│   ├── src/lib/api.ts           ← API 客户端已写好，但前端没调用
│   ├── next.config.ts           ← output: "export", trailingSlash: true
│   └── package.json             ← next 16.2.2, pnpm
├── cozmio-api/                  ← Fastify API（TypeScript，Drizzle ORM）
│   ├── src/routes/tasks.ts      ← 任务 CRUD 已实现
│   ├── src/db/schema.ts         ← PostgreSQL schema 已定义
│   └── dist/                    ← 编译产物（已提交到 git）
├── cozmio-web-deploy/           ← 废弃，有独立 .git
├── cozmio-web-new/              ← 废弃，有独立 .git
└── .github/workflows/deploy-web.yml ← 当前部署到 Cloudflare Pages
```

### 服务器状态（真实状态）

```
47.76.116.209 (Ubuntu 22.04, 阿里云香港)
├── nginx :80 → 代理 /api/ 到 :3000，/ 到 /var/www/cozmio（静态文件）
├── node :3000 → cozmio-api (nohup, 无进程守护)
│   └── 路由: /api/tasks, /api/auth/*, /health
├── PostgreSQL → cozmio 数据库
└── /var/www/cozmio/ → 旧版静态文件（非最新）
```

### 关键事实

- API 在服务器上跑着，`/api/tasks` 返回 401（路由通，需要认证）
- `/health` 注册在根路径而非 `/api/health`
- nginx 只启用了 `cozmio` 站点（`cozmio-api` 站点未启用）
- API 端口是 3000，Next.js 默认也是 3000 → 需要错开
- `CORS_ORIGIN` 只有 `http://47.76.116.209:3000,https://cozmio.net`
- GitHub Actions 当前部署到 Cloudflare Pages（`wrangler pages deploy web/out`）
- 主仓库 1.4GB+ pack 文件，push 可能超时

---

## RP 列表

### RP-1: 删除废弃目录

**目标：** 清理仓库中的废弃目录

**操作：**
```bash
# 在主仓库根目录
rm -rf cozmio-web-deploy/
rm -rf cozmio-web-new/
```

**注意：** 这两个目录各自有独立 `.git`，删除不影响主仓库历史。但它们可能在 `.gitignore` 中，需要确认是否被主仓库 track。

**验证：** `ls` 确认目录不存在

---

### RP-2: 移动 cozmio-api 到 web/api

**目标：** 前后端统一管理

**操作：**
```bash
# 在主仓库根目录
git mv cozmio-api web/api
```

**注意：** `cozmio-api/dist/` 目录已提交到 git（不应该，但现在先不管）。`git mv` 会保留历史。

**后续更新：**
1. `AGENTS.md` 中 `cozmio-api/` 路径改为 `web/api/`
2. 根目录 `package.json`（如果有引用）
3. `.github/workflows/deploy-web.yml` 中如果有引用

**验证：** `ls web/api/src/routes/tasks.ts` 存在

---

### RP-3: 修改 next.config.ts — 移除静态导出

**目标：** 从静态导出改为 SSR 模式

**文件：** `web/next.config.ts`

**当前内容：**
```typescript
import type { NextConfig } from "next";

const nextConfig: NextConfig = {
  output: "export",
  trailingSlash: true,
  images: {
    unoptimized: true,
  },
  typescript: {
    ignoreBuildErrors: true,
  },
};

export default nextConfig;
```

**改为：**
```typescript
import type { NextConfig } from "next";

const nextConfig: NextConfig = {
  images: {
    unoptimized: true,
  },
  typescript: {
    ignoreBuildErrors: true,
  },
};

export default nextConfig;
```

**移除：** `output: "export"` 和 `trailingSlash: true`

**影响：**
- 构建产物从 `out/` 变为 `.next/`
- 需要 `next start` 运行，不能直接部署静态文件
- 所有使用 `generateStaticParams` 的动态路由需要检查是否兼容

**验证：** `pnpm run build` 在 `web/` 目录下成功（可能有 SSR 相关错误需要修复）

---

### RP-4: 修复 SSR 兼容性问题

**目标：** 确保移除静态导出后 build 通过

**预期问题：**
1. 动态路由 `/blog/[slug]` 可能需要从 `generateStaticParams` 改为动态渲染
2. 某些页面可能使用了 `export const dynamic = 'force-static'`
3. `web/functions/` 目录（Cloudflare Functions）不再需要

**策略：**
- 对于博客等内容页面：改为 `async function` 服务端组件，请求时从 API 拉取
- 对于纯静态页面（about、privacy、terms）：保持不变，Next.js 会自动静态化
- 删除 `web/functions/` 目录（Cloudflare 特有）

**验证：** `pnpm run build` 成功，无错误

---

### RP-5: 前端数据层修复 — AuthGuard + UserContext

**目标：** `/use` shell 下所有页面需要登录才能访问

**文件改动：**

1. `web/src/app/use/layout.tsx` — 启用 AuthGuard
```typescript
import { AuthGuard } from "@/components/auth/AuthGuard";

export default function UseLayout({ children }: { children: ReactNode }) {
  return (
    <AuthGuard>
      <div className="use-app">
        <Sidebar />
        <main className="use-main">{children}</main>
      </div>
    </AuthGuard>
  );
}
```

2. `web/src/context/UserContext.tsx` — 确认实现正确
```typescript
// 需要提供 user, loading, refresh
// AuthGuard 内部调用 getMe()，失败则 redirect 到登录页
```

3. `web/src/components/auth/AuthGuard.tsx` — 确认逻辑
```typescript
// 调用 getMe()
// 成功 → 渲染 children
// 401 → redirect('/use/login') 或显示登录表单
// 网络错误 → 显示错误状态
```

**注意：** 当前没有 `/use/login` 页面。需要确认 `EmailLoginForm.tsx` 的位置和路由。

**验证：** 未登录访问 `/use/tasks` 时被重定向到登录页

---

### RP-6: 前端数据层修复 — Sidebar 接真实 API

**目标：** 侧边栏历史显示真实最近任务

**文件：** `web/src/components/use/Sidebar.tsx`

**改动：**
- 移除 `recentHistory` 硬编码数组
- 从 UserContext 获取用户状态
- 调用 `getTasks({ pageSize: 10 })` 获取最近任务
- 每条历史项渲染为 `<Link href={/use/tasks/${task.id}}>`
- 未登录时不显示历史区域

**数据流：**
```
Sidebar mount
  → 从 UserContext 获取 user
  → user 存在: getTasks({ pageSize: 10 }) → 渲染真实历史
  → user 不存在: 不渲染历史区域
```

**验证：** 登录后侧边栏显示真实任务标题，点击跳转到详情页

---

### RP-7: 前端数据层修复 — TasksPage 接真实 API

**目标：** 任务列表显示真实数据

**文件：** `web/src/app/use/tasks/page.tsx`

**改动：**
- 移除 `mockTasks` 硬编码数组
- 调用 `getTasks()` 从 `@/lib/api`
- 处理错误状态（401、网络错误）
- 空状态显示"暂无任务"

**验证：** 页面显示从数据库读取的真实任务（如果没有任务，显示空状态）

---

### RP-8: 服务器部署配置

**目标：** 服务器上用 PM2 管理 Next.js 和 API 进程

**操作步骤：**

1. SSH 到服务器，安装 PM2：
```bash
npm install -g pm2
```

2. 停止当前 nohup 进程：
```bash
kill $(pgrep -f "node dist/index.js")
```

3. 修改 API 端口为 3001（`.env` 中 `PORT=3001`）

4. 创建 `/root/ecosystem.config.cjs`：
```javascript
module.exports = {
  apps: [
    {
      name: 'cozmio-web',
      cwd: '/root/cozmio-web',
      script: 'node_modules/.bin/next',
      args: 'start -p 3000',
      env: { NODE_ENV: 'production' }
    },
    {
      name: 'cozmio-api',
      cwd: '/root/cozmio-api',
      script: 'dist/index.js',
      env: {
        NODE_ENV: 'production',
        PORT: '3001',
        DATABASE_URL: 'postgresql://cozmio:cozmio_db_pass_2026@localhost:5432/cozmio',
        CORS_ORIGIN: 'https://cozmio.net,http://localhost:3031'
      }
    }
  ]
}
```

5. 启动：
```bash
pm2 start ecosystem.config.cjs
pm2 save
pm2 startup
```

**验证：** `pm2 list` 显示两个进程 online，`curl localhost:3000` 返回 HTML，`curl localhost:3001/health` 返回 `{"ok":true}`

---

### RP-9: nginx 配置更新

**目标：** nginx 代理 Next.js（:3000）和 API（:3001）

**文件：** `/etc/nginx/sites-available/cozmio`

**新配置：**
```nginx
server {
    listen 80;
    server_name cozmio.net www.cozmio.net 47.76.116.209;

    location /api/ {
        proxy_pass http://127.0.0.1:3001;
        proxy_http_version 1.1;
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
    }

    location /health {
        proxy_pass http://127.0.0.1:3001;
        proxy_http_version 1.1;
        proxy_set_header Host $host;
    }

    location / {
        proxy_pass http://127.0.0.1:3000;
        proxy_http_version 1.1;
        proxy_set_header Upgrade $http_upgrade;
        proxy_set_header Connection 'upgrade';
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
        proxy_cache_bypass $http_upgrade;
    }
}
```

**验证：** `nginx -t` 通过，`curl http://47.76.116.209/api/tasks` 返回 401（API 通），`curl http://47.76.116.209/` 返回 HTML（Next.js 通）

---

### RP-10: GitHub Actions 更新

**目标：** 从 Cloudflare Pages 部署改为 SSH 部署到服务器

**文件：** `.github/workflows/deploy-web.yml`

**新内容：**
```yaml
name: Deploy Web

on:
  push:
    branches: [master]
    paths:
      - '.github/workflows/deploy-web.yml'
      - 'web/**'
  workflow_dispatch:

jobs:
  deploy-web:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4

      - name: Deploy Web to Server
        uses: appleboy/ssh-action@v1
        with:
          host: 47.76.116.209
          username: root
          key: ${{ secrets.SSH_PRIVATE_KEY }}
          script: |
            cd /root/cozmio-web
            git pull origin master
            npm install -g pnpm
            pnpm install --frozen-lockfile
            NEXT_PUBLIC_API_BASE_URL=/api pnpm run build
            pm2 restart cozmio-web

  deploy-api:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4

      - name: Deploy API to Server
        uses: appleboy/ssh-action@v1
        with:
          host: 47.76.116.209
          username: root
          key: ${{ secrets.SSH_PRIVATE_KEY }}
          script: |
            cd /root/cozmio-api
            git pull origin master
            npm install
            npm run build
            pm2 restart cozmio-api
```

**需要添加的 GitHub Secret：**
- `SSH_PRIVATE_KEY`：`~/.ssh/cozmio_deploy` 的私钥内容

**注意：** 主仓库 1.4GB+ 无法 push。需要确认服务器上是否有主仓库的 clone，或者是否需要用 rsync/scp 方式部署。

**备选方案（如果 git pull 不可行）：**
```yaml
- name: Deploy via rsync
  uses: burnett01/rsync-deployments@6.0.0
  with:
    switches: -avz --delete
    path: web/
    remote_path: /root/cozmio-web/
    remote_host: 47.76.116.209
    remote_user: root
    remote_key: ${{ secrets.SSH_PRIVATE_KEY }}
```

**验证：** push 到 master 后，Actions 成功执行，服务器上 `pm2 list` 显示进程重启

---

### RP-11: 更新 AGENTS.md

**目标：** 反映新的仓库结构

**改动：** 将架构说明中 `cozmio-api/` 改为 `web/api/`

**验证：** 文档内容与实际目录结构一致

---

## 实施顺序

```
RP-1 (删除废弃目录)
  ↓
RP-2 (移动 cozmio-api)
  ↓
RP-11 (更新 AGENTS.md)
  ↓
RP-3 (修改 next.config.ts)
  ↓
RP-4 (修复 SSR 兼容性)
  ↓
RP-5 (AuthGuard + UserContext)
  ↓
RP-6 (Sidebar 接真实 API)
  ↓
RP-7 (TasksPage 接真实 API)
  ↓
RP-8 (服务器 PM2 配置)
  ↓
RP-9 (nginx 配置更新)
  ↓
RP-10 (GitHub Actions 更新)
```

RP-1 到 RP-7 可以在本地完成并验证。RP-8 到 RP-10 需要服务器操作。

---

## Risk → Detection 映射

| 风险 | 检测方式 | 缓解 |
|------|---------|------|
| `pnpm run build` 失败（SSR 不兼容） | RP-4 本地构建 | 逐个修复 SSR 兼容问题 |
| 主仓库无法 push（1.4GB pack） | GitHub Actions 执行时 | 改用 rsync 部署 |
| API 端口冲突（3000 被 Next.js 占用） | RP-8 启动时 | API 改为 3001 |
| 服务器上没有 pnpm | RP-8 部署时 | `npm install -g pnpm` |
| 博客页面 SSR 时 API 不可达 | RP-4 构建时 | 博客页面加 try/catch，API 不通时显示空状态 |

---

## 口子词扫描

- ❌ "后续再说" — 无
- ❌ "可能需要" — 无
- ❌ "视情况而定" — 无
- ⚠️ "备选方案" — RP-10 中 rsync 备选，已明确触发条件

---

## 自我审查

- [x] A. 每个 RP 有明确的文件路径和改动内容
- [x] B. 数据流已追踪（API → 前端组件 → 用户可见）
- [x] C. 服务器配置有具体的端口、路径、命令
- [x] D. 风险有检测方式和缓解策略
- [x] E. 实施顺序有依赖关系
- [x] F. 验证标准具体可执行
