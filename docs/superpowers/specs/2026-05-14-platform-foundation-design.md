# P1: Platform Foundation — 仓库整理 + SSR 迁移 + 前端接真实 API

Date: 2026-05-14  
Status: Design  
Scope: 仓库结构、部署架构、前端数据层

---

## 1. 现状问题

### 1.1 仓库结构混乱

```
cozmio/                    ← 主仓库根目录
├── web/                   ← 当前 Next.js 前端（在用）
├── cozmio-api/            ← 当前 API 后端（在用，但位置错误）
├── cozmio-web-deploy/     ← 废弃，有独立 .git，应删除
└── cozmio-web-new/        ← 废弃，有独立 .git，应删除
```

`cozmio-api/` 和 `web/` 是同一个产品的前后端，但分散在仓库根目录的不同位置，没有统一管理。

### 1.2 Next.js 静态导出导致网站是"死的"

`web/next.config.ts` 中 `output: "export"` 意味着：
- 构建时生成静态 HTML，部署后无法在运行时调用后端
- 博客页面 `/blog/[slug]` 依赖 `/api/cms-public`，构建时如果 API 不通则内容为空
- `/use` shell 里所有数据只能是 mock，无法实时拿用户真实数据

### 1.3 前端数据层全是 mock

- `Sidebar.tsx`：`recentHistory` 是硬编码数组
- `tasks/page.tsx`：`mockTasks` 是硬编码数组，注释写着"Mock fetching tasks from /api/tasks"
- `Workspace.tsx`：`DEMO_USER` 是硬编码对象

后端 API 实际上是通的（`/api/tasks` 返回 401 未认证，说明路由正常），但前端完全没有接上。

### 1.4 服务器上 API 没有进程守护

API 通过 `nohup node dist/index.js` 启动，服务器重启后进程丢失。没有 PM2 或 systemd。

---

## 2. 目标状态

```
cozmio/
├── web/                   ← Next.js 前端（SSR 模式）
│   ├── src/
│   ├── api/               ← 原 cozmio-api/，移入此处
│   │   ├── src/
│   │   ├── package.json
│   │   └── ...
│   ├── package.json
│   └── next.config.ts     ← 移除 output: "export"
├── cozmio/                ← Rust/Tauri 桌面端（不变）
└── docs/
```

服务器上：
```
nginx :80
  ├── /api/  → proxy → localhost:3001 (cozmio-api, PM2 守护)
  └── /      → proxy → localhost:3000 (next start, PM2 守护)
```

---

## 3. 仓库整理方案

### 3.1 删除废弃目录

直接删除，无需备份（各自有独立 `.git`，历史在各自 git 里）：
- `cozmio-web-deploy/`
- `cozmio-web-new/`

### 3.2 移动 cozmio-api 到 web/api

```bash
# 在主仓库根目录执行
mv cozmio-api web/api
```

移动后需要更新：
- `AGENTS.md` 中的架构说明（路径从 `cozmio-api/` 改为 `web/api/`）
- 服务器上的启动脚本路径（从 `/root/cozmio-api` 改为新路径）
- GitHub Actions workflow 中如果有引用 `cozmio-api/` 的路径

### 3.3 更新 .github/workflows/deploy-web.yml

当前 workflow 只触发 `web/**` 变更。移动后 `web/api/` 也在 `web/**` 下，自动覆盖，无需修改触发条件。

但需要确认：workflow 只部署前端，不部署 API。API 部署是独立的服务器操作。

---

## 4. Next.js SSR 迁移方案

### 4.1 修改 next.config.ts

**移除：**
```typescript
output: "export",
trailingSlash: true,
images: { unoptimized: true },
```

**保留：**
```typescript
typescript: { ignoreBuildErrors: true }
```

**影响：**
- 构建产物从 `out/` 目录（静态文件）变为 `.next/` 目录（SSR 产物）
- 部署方式从 `wrangler pages deploy out/` 变为服务器上 `next start`
- Cloudflare Pages 不再适用（不支持 Node.js SSR）

### 4.2 部署方式变更

**之前（静态）：**
```
GitHub push → Actions build → wrangler deploy out/ → Cloudflare Pages
```

**之后（SSR）：**
```
GitHub push → Actions build → SSH 到服务器 → pm2 restart next
```

或者更简单的方案：
```
本地 build → scp .next/ 到服务器 → pm2 restart
```

推荐用 GitHub Actions + SSH 部署，保持自动化。

### 4.3 nginx 配置更新

当前 nginx 配置（`/etc/nginx/sites-available/cozmio`）：
```nginx
location / {
    root /var/www/cozmio;
    try_files $uri $uri/ /index.html;  # 静态文件服务
}
```

改为：
```nginx
location / {
    proxy_pass http://127.0.0.1:3000;  # 代理到 next start
    proxy_http_version 1.1;
    proxy_set_header Upgrade $http_upgrade;
    proxy_set_header Connection 'upgrade';
    proxy_set_header Host $host;
    proxy_cache_bypass $http_upgrade;
}

location /api/ {
    proxy_pass http://127.0.0.1:3001;  # API 改到 3001，避免与 next 冲突
    proxy_http_version 1.1;
    proxy_set_header Host $host;
    proxy_set_header X-Real-IP $remote_addr;
}
```

**注意：** API 端口从 3000 改为 3001，因为 Next.js 默认占用 3000。需要同步更新 `web/api/.env`。

### 4.4 PM2 进程管理

服务器上创建 `ecosystem.config.js`：
```javascript
module.exports = {
  apps: [
    {
      name: 'cozmio-web',
      cwd: '/root/cozmio-web',
      script: 'node_modules/.bin/next',
      args: 'start',
      env: {
        NODE_ENV: 'production',
        PORT: 3000,
        NEXT_PUBLIC_API_BASE_URL: '/api'
      }
    },
    {
      name: 'cozmio-api',
      cwd: '/root/cozmio-api',
      script: 'dist/index.js',
      env: {
        NODE_ENV: 'production',
        PORT: 3001,
        DATABASE_URL: 'postgresql://cozmio:cozmio_db_pass_2026@localhost:5432/cozmio',
        CORS_ORIGIN: 'https://cozmio.net'
      }
    }
  ]
}
```

---

## 5. 前端数据层修复

### 5.1 Sidebar — 会话历史接真实 API

**当前问题：** `recentHistory` 是硬编码数组，点击没有任何响应。

**设计：**
- 登录后，从 `/api/tasks?pageSize=10&sort=recent` 拉取最近任务
- 每条历史项点击后跳转到 `/use/tasks/[id]`
- 未登录时显示空状态（"登录后查看历史"）

**数据流：**
```
Sidebar mount
  → getMe() 检查登录状态
  → 已登录: getTasks({ pageSize: 10 }) → 渲染真实历史
  → 未登录: 显示空状态
```

**状态：**
```typescript
type SidebarState = {
  user: User | null
  recentTasks: Task[]
  loading: boolean
}
```

### 5.2 TasksPage — 接真实 API

**当前问题：** `useEffect` 里直接 `setTasks(mockTasks)`，没有调用 API。

**设计：**
- 调用 `getTasks()` 拉取真实数据
- 处理 401（未登录）→ 跳转登录页
- 处理 API 错误 → 显示错误状态
- 支持分页（后续）

**错误处理：**
```
API 调用
  → 成功: 渲染任务列表
  → 401: redirect('/use/login')
  → 其他错误: 显示"加载失败，请刷新"
  → 网络错误: 显示"无法连接服务器"
```

### 5.3 AuthGuard — 统一鉴权

当前 `AuthGuard.tsx` 存在但 `UseLayout` 里没有用（被注释掉了）。

**设计：**
- `UseLayout` 包裹 `AuthGuard`
- `AuthGuard` 调用 `getMe()`，失败则跳转 `/use/login`
- 登录状态通过 `UserContext` 全局共享，避免每个页面重复请求

**UserContext 设计：**
```typescript
type UserContextValue = {
  user: User | null
  loading: boolean
  refresh: () => Promise<void>
}
```

### 5.4 博客页面 — 构建时预取内容

博客内容来自 `/api/cms-public`，静态模式下构建时需要 API 可用。

改为 SSR 后，博客页面可以在请求时从 API 拉取内容，不再依赖构建时的 API 状态。

`/blog/[slug]/page.tsx` 改为：
```typescript
// 服务端组件，每次请求时从 API 拉取
export default async function BlogPost({ params }) {
  const article = await fetch(`${process.env.API_BASE_URL}/api/cms-public/articles/${params.slug}`)
  // ...
}
```

---

## 6. GitHub Actions 更新

当前 workflow 部署到 Cloudflare Pages，改为 SSH 部署到服务器：

```yaml
- name: Deploy to Server
  uses: appleboy/ssh-action@v1
  with:
    host: 47.76.116.209
    username: root
    key: ${{ secrets.SSH_PRIVATE_KEY }}
    script: |
      cd /root/cozmio-web
      git pull origin master
      pnpm install --frozen-lockfile
      pnpm run build
      pm2 restart cozmio-web
```

需要在 GitHub Secrets 中添加 `SSH_PRIVATE_KEY`（即 `~/.ssh/cozmio_deploy` 的私钥内容）。

---

## 7. 数据库 CORS 配置修复

当前 `web/api/.env`（原 `cozmio-api/.env`）中：
```
CORS_ORIGIN=http://47.76.116.209:3000,https://cozmio.net
```

改为：
```
CORS_ORIGIN=https://cozmio.net,http://localhost:3031
```

本地开发时前端跑在 `localhost:3031`，需要加入 CORS 白名单。

---

## 8. 实施顺序

1. 删除 `cozmio-web-deploy/` 和 `cozmio-web-new/`
2. 移动 `cozmio-api/` → `web/api/`，更新 `AGENTS.md`
3. 修改 `next.config.ts`，移除静态导出
4. 修复前端数据层（Sidebar、TasksPage、AuthGuard）
5. 更新 nginx 配置（本地测试通过后）
6. 服务器安装 PM2，创建 `ecosystem.config.js`
7. 更新 GitHub Actions workflow
8. 部署验证

---

## 9. 成功标准

- [ ] `cozmio-web-deploy/` 和 `cozmio-web-new/` 已删除
- [ ] `web/api/` 存在，原 `cozmio-api/` 内容完整
- [ ] `next build` 不报错（SSR 模式）
- [ ] 登录后 `/use/tasks` 显示真实任务数据（非 mock）
- [ ] 侧边栏历史显示真实最近任务
- [ ] `/blog/1` 不再显示"无法连接后端 API"
- [ ] 服务器重启后 API 和 Web 自动恢复（PM2）
- [ ] GitHub Actions push 后自动部署到服务器
