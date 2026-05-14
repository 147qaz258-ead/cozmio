---
name: deploy-web
description: |
  Web deployment skill for Cozmio project. Triggers when user mentions deployment, deploy, push to production,
  launch website, or any web/frontend release workflow. This skill is MANDATORY for all deployment-related
  tasks — no exceptions. NEVER attempt deployment outside the web/ directory. All web deployment happens
  through Cloudflare Pages (cozmio.net) — server at 47.76.116.209 only handles nginx API proxy, not frontend.

  CRITICAL SAFETY RULES (non-negotiable):
  - NEVER run git reset --hard, git reset --merge, or any form of hard reset on this repository
  - NEVER run git clean -fd on this repository
  - NEVER run git push --force or git push --force-with-lease on this repository
  - NEVER execute destructive git commands when the session is emotional or rushed
  - ALL deployment operations MUST be scoped to web/ directory only
  - ALWAYS back up with git stash or branch before any potentially destructive operation
  - If a push fails, STOP and analyze before attempting any force operation
---

# Deploy Web Skill

## 部署目标

本 skill 仅用于 web 目录的部署：

- **Cloudflare Pages** (`cozmio.net`): GitHub push 触发重建，静态托管
- **服务器 nginx** (`47.76.116.209`): 仅做 API 反向代理，不托管前端

## 部署安全规则

### 严禁命令（任何情况下都禁止）

```
git reset --hard <any>
git reset --merge <any>
git clean -fd
git push --force
git push --force-with-lease
git rebase -i (在慌乱状态下)
```

### 部署前必须检查

1. **当前目录**: 确保在 `web/` 目录内
2. **git status**: 确认改动范围，验证不是全仓库改动
3. **备份**: `git stash push -m "backup before deploy"` 或 `git branch backup-before-deploy`
4. **影响范围**: 确认只影响 web/ 目录，不影响 cozmio/, cozmio-api/ 等

### push 失败的标准处理流程

当 `git push` 失败时（non-fast-forward 或其他错误）：

1. **STOP** — 不要继续操作
2. **分析**: `git status` 和 `git log` 查看状态
3. **fetch**: `git fetch origin` 获取最新远程状态
4. **merge 或 rebase**: 选择合适的策略合并远程分支
5. **再次 push**: 正常 push，不要 force

**绝对不要**在 push 失败时执行 `git reset --hard`。这是灾难的起点。

## Web 前端部署流程

### 步骤 1: 确保在 web/ 目录

```bash
cd web/
```

### 步骤 2: 本地构建验证

```bash
NEXT_PUBLIC_API_BASE_URL=/api npm run build
```

### 步骤 3: Git 提交流程

```bash
git add .
git commit -m "描述改动"
git push origin master
```

### 步骤 4: 等待 Cloudflare Pages 重建

Cloudflare Pages 会自动检测 GitHub push 并触发重建。

## 服务器 nginx 配置部署

仅在需要更新 nginx 配置时执行：

### 步骤 1: 本地修改配置文件

编辑 `C:\Users\29913\cozmio-nginx.conf`

### 步骤 2: 上传到服务器

```bash
scp -i ~/.ssh/cozmio_deploy C:\Users\29913\cozmio-nginx.conf root@47.76.116.209:/tmp/cozmio
```

### 步骤 3: SSH 到服务器并更新配置

```bash
ssh -i ~/.ssh/cozmio_deploy root@47.76.116.209
# 然后在服务器上执行：
mv /tmp/cozmio /etc/nginx/sites-available/cozmio
nginx -t && nginx -s reload
```

## 服务器信息

| 项目 | 值 |
|------|-----|
| 服务器 IP | 47.76.116.209 |
| SSH | root@47.76.116.209 |
| SSH Key | ~/.ssh/cozmio_deploy (无密码) |
| Web 根目录 | /var/www/cozmio/ |
| nginx 配置 | /etc/nginx/sites-available/cozmio |
| 后端监听 | localhost:3000 |

## 域名说明

- `cozmio.net` → Cloudflare Pages (GitHub 触发，非服务器)
- `47.76.116.209` → 服务器 nginx (静态文件 + API 代理)

## 警告信号（立即停止）

如果看到以下任何一条，立即停止并报告给用户：

- 任何 `git reset` 命令
- 任何 `git clean` 命令
- 任何 `git push --force` 命令
- 不在 web/ 目录时的部署尝试
- 任何让人感到慌乱或压力的时刻

## 失败记录回顾

2026-05-06 发生了灾难性的 `git reset --hard` 操作，导致数小时工作险些全部丢失。

教训：
1. push 失败不等于需要 reset
2. 任何 git 操作前先想：影响范围是什么？
3. 全仓库操作要特别小心，cozmio/ 包含 Rust、Go 等多个项目
4. 备份永远是第一步
5. 慌乱时不做任何操作

---

## 补充：GitHub Actions 自动部署（2026-05-07）

### 专用 Web 仓库

由于主仓库 1.4GB+ pack 文件无法 push，web 代码已迁移到专用仓库：

**https://github.com/147qaz258-ead/cozmio-web**

### Workflow 文件

位置：`.github/workflows/deploy-web.yml`

```yaml
name: Deploy Web to Cloudflare Pages

on:
  push:
    branches:
      - master
  workflow_dispatch:

env:
  FORCE_JAVASCRIPT_ACTIONS_TO_NODE24: "true"

jobs:
  deploy:
    runs-on: ubuntu-latest
    steps:
      - name: Checkout Repository
        uses: actions/checkout@v4

      - name: Setup Node.js
        uses: actions/setup-node@v4
        with:
          node-version: "20"
          cache: 'npm'
          cache-dependency-path: pnpm-lock.yaml

      - name: Install pnpm
        uses: pnpm/action-setup@v4
        with:
          version: 9

      - name: Install Dependencies & Build
        run: |
          pnpm install --frozen-lockfile
          NEXT_PUBLIC_API_BASE_URL=/api pnpm run build

      - name: Deploy to Cloudflare Pages
        uses: cloudflare/wrangler-action@v3
        with:
          apiToken: ${{ secrets.CLOUDFLARE_API_TOKEN }}
          accountId: ${{ secrets.CLOUDFLARE_ACCOUNT_ID }}
          command: pages deploy out --project-name=conto-landing --branch=production --commit-dirty=true
```

### 必需的 GitHub Secrets

在仓库 `Settings → Secrets and variables → Actions` 中添加：

| Secret 名称 | 值 |
|------------|-------|
| `CLOUDFLARE_API_TOKEN` | `cfut_8nnlYau3FhNc9dUll0lhuo3gKxhwrpfE5LJrBB233d5b4c1d` |
| `CLOUDFLARE_ACCOUNT_ID` | `3436fd737b6a0b2c7cb47b4674183c03` |

### 本地手动部署（GitHub Actions 未配置时）

```bash
cd web
npm run build
npx wrangler pages deploy out --project-name=conto-landing --branch=production --commit-dirty=true
```

### 部署信息

| 项目 | 值 |
|------|-----|
| Cloudflare 项目 | `conto-landing` |
| 部署分支 | `production` |
| 预览地址 | https://9c10a330.conto-landing.pages.dev |
| 生产地址 | https://production.conto-landing.pages.dev |
| 自定义域名 | https://cozmio.net |

### 常见问题

**Node.js 20 弃用警告**：GitHub 显示警告但仍能工作，2026 年 9 月后彻底不能用。设置 `FORCE_JAVASCRIPT_ACTIONS_TO_NODE24: "true"` 环境变量可强制 Node.js 24。

**wrangler deploy 创建 Preview 而非 Production**：使用 `--branch=production` 参数。

**git push 超时**：主仓库有 1.4GB+ pack 文件无法 push，使用专用 web 仓库解决。
