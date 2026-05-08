# Cozmio 网站全面重设计实施方案

> 设计规格：`docs/superpowers/specs/2026-05-09-cozmio-website-redesign-design.md`
> 视觉原型：`.superpowers/brainstorm/15833-1778256537/content/design-anchor.html`、`blog-v2.html`
> 产品类型：传统软件实现型（UI + 静态导出 + 内容管线）

## Current Truth

### 仓库状态

- **框架**：Next.js 16.2.2 + React 19.2.4，`output: "export"` 静态导出
- **部署**：Cloudflare Pages（项目 `conto-landing`，生产分支 `master`）
- **现有页面**：22 个路由（`/`, `/about`, `/agents`, `/blog`, `/cases`, `/desktop`, `/privacy`, `/projects`, `/request`, `/terms`, `/use`, `/use/tasks`, `/use/tasks/new`, `/use/tasks/detail`, `/use/agents`, `/use/profile`, `/admin/*` 6 个）
- **导航系统**：3 套独立导航（`CozHeader` 在 Shell.tsx、`BlogHeader`、`use/layout.tsx` 自己的 header）
- **博客**：4 篇硬编码在 `blog.ts`，无 `/blog/[slug]` 页面
- **书籍内容**：`web/content/book/` 下 25 个 markdown 文件（5 卷），有 frontmatter（chapter, title, status, words），但完全没有接入
- **Markdown 管线**：`gray-matter`、`remark`、`remark-gfm`、`remark-html`、`rehype-*` 已安装但未使用
- **CSS**：1443 行 `globals.css`，手写 `.coz-*` 类名 + Tailwind v4，无设计系统
- **品牌残留**：blog 页面有 `normalizeBrand()` 替换 PulseClaw→Cozmio

### 目标状态

```
/                    — 主落地页（浅色，大字，营销）
/desktop             — 桌面节点页（与 / 共享导航）
/use                 — 使用页（浅色双色应用壳，侧边栏 + 底部输入框）
/blog                — 博客文章流（三栏：左导航 + 中文章 + 右信息）
/blog/[slug]         — 博客文章阅读（两栏：左 TOC + 中正文）
/privacy             — 隐私政策（保留）
/terms               — 服务条款（保留）
```

删除：`/about`, `/agents`, `/cases`, `/request`, `/projects`, `/admin/*`, `/use/tasks`, `/use/tasks/new`, `/use/tasks/detail`, `/use/agents`, `/use/profile`

### 技术约束

- 静态导出：`output: "export"` + `trailingSlash: true`
- 博客文章必须在构建时从 markdown 生成静态 HTML（`generateStaticParams`）
- 图片未优化（`images.unoptimized: true`）
- 部署到 Cloudflare Pages

---

## RP-1：博客 Markdown 管线

**目标**：让 25 个 book markdown 文件可通过 `/blog/[slug]` 访问。

**当前真相**：
- `web/content/book/vol{1-5}/ch-{01..18}.md` + `appendix-{a..g}.md`
- 每个文件有 frontmatter：`chapter`, `title`, `status`, `words`
- 正文是标准 markdown，含 h2/h3 层级、blockquote、code block、列表
- `gray-matter` + `remark` + `rehype` 已在 package.json 中，未接入
- 现有 `blog.ts` 的 `BLOG_POSTS` 硬编码 4 篇文章，需替换

**实现形状**：

```
web/src/lib/blog.ts                    ← 重写为 markdown 驱动
  getAllPosts(): BlogPostMeta[]         ← 读 frontmatter + 计算 slug + 阅读时长
  getPostBySlug(slug): BlogPost        ← 读 markdown → remark → HTML
  getPostSlugs(): string[]             ← 用于 generateStaticParams

web/content/book/
  vol1/ch-01.md → slug: "ch-01"
  vol5/appendix-a.md → slug: "appendix-a"
```

**数据流**：

```
构建时：
  fs.readdirSync("content/book/**") → 遍历 .md 文件
    → gray-matter(frontmatter)
    → remark().use(gfm).use(html).process(content) → HTML string
    → 计算阅读时长（中文按 400 字/分钟）
    → 返回 BlogPost { slug, title, html, publishedAt, readingTime, category, tags, headings }

运行时（静态导出）：
  generateStaticParams() → 生成所有 slug 的静态页面
  每个页面：getPostBySlug(params.slug) → 渲染 HTML
```

**关键决策**：
- slug 直接用文件名（`ch-01`, `appendix-a`），不用 frontmatter 中的 chapter 编号
- `publishedAt` 字段：frontmatter 中无此字段，需添加或用文件 mtime。**决策：在 frontmatter 中添加 `date` 字段**，初始值设为章节顺序对应的日期（2026-04-04 起每章 +7 天）
- `category` 字段：frontmatter 中无此字段。**决策：在 frontmatter 中添加 `category` 字段**，按卷分：vol1="Agent Design", vol2="Architecture", vol3="Practice", vol4="Platform", vol5="Reference"
- 现有 4 篇硬编码文章：保留为 `blog.ts` 中的 fallback，book 文章追加在后

**文件变更**：
1. `web/src/lib/blog.ts` — 重写，添加 markdown 读取 + remark 处理
2. `web/content/book/vol*/ch-*.md` — 每个文件 frontmatter 添加 `date` 和 `category` 字段
3. `web/src/app/blog/[slug]/page.tsx` — 新建，文章阅读页（RP-3 实现视觉）

**验证**：
- `pnpm --dir web run build` 通过
- `/blog/ch-01/` 可访问，显示 markdown 渲染后的内容
- h2/h3 可被提取用于 TOC 生成

---

## RP-2：博客文章流页面（`/blog`）

**目标**：三栏布局文章流，替换当前的营销风格博客页。

**当前真相**：
- `web/src/app/blog/page.tsx` — 当前博客页，使用 `BlogHeader`/`BlogFooter`，营销风格大字
- `web/src/components/blog/BlogHeader.tsx` — 专用博客 header
- `web/src/components/blog/BlogFooter.tsx` — 专用博客 footer
- 原型参考：`blog-v2.html` 的"文章流"tab

**实现形状**：

三栏布局：
```
┌──────────┬────────────────────┬──────────┐
│ 左侧导航  │ 文章流              │ 右侧信息  │
│ 220px    │                    │ 240px    │
│          │                    │          │
│ Logo     │ 精选文章（大图+摘要）│ 标签云    │
│ 分类链接  │                    │          │
│  带计数   │ 文章列表            │ 最近文章  │
│          │  编号+标题+摘要      │          │
│ 系列链接  │  分类+日期+阅读时长  │ 关于卡片  │
└──────────┴────────────────────┴──────────┘
```

**文件变更**：
1. `web/src/app/blog/page.tsx` — 重写为三栏布局
2. `web/src/components/blog/BlogSidebar.tsx` — 新建，左侧分类导航
3. `web/src/components/blog/BlogRightPanel.tsx` — 新建，右侧信息栏
4. `web/src/components/blog/BlogFeed.tsx` — 新建，主区域文章流
5. `web/src/components/blog/BlogHeader.tsx` — 删除或合并到页面中（三栏布局不需要独立 header）
6. `web/src/components/blog/BlogFooter.tsx` — 删除（三栏布局不需要 footer）
7. `web/src/app/globals.css` — 添加博客三栏样式

**关键决策**：
- 博客页面不使用 `CozHeader`/`CozFooter`，也不使用 `BlogHeader`/`BlogFooter`。三栏布局自带左侧导航（Logo + 分类），不需要顶部导航
- 左侧分类从文章 frontmatter 的 `category` 字段聚合
- 右侧标签从 frontmatter 的 `tags` 字段聚合（需在 frontmatter 中添加 `tags` 字段）
- 精选文章 = 第一篇文章（或 frontmatter 中标记 `featured: true`）

**验证**：
- `pnpm --dir web run build` 通过
- `/blog/` 显示三栏布局
- 左侧分类链接可点击（客户端筛选或链接到分类页）
- 文章列表正确显示所有 25+ 篇文章

---

## RP-3：博客文章阅读页（`/blog/[slug]`）

**目标**：两栏沉浸式阅读体验。

**当前真相**：
- 不存在 `/blog/[slug]` 页面
- 需要从 markdown 生成 TOC（h2/h3 提取）
- 原型参考：`blog-v2.html` 的"阅读"tab

**实现形状**：

两栏布局：
```
┌──────────┬──────────────────────────────┐
│ 左侧 TOC │ 文章内容                      │
│ 240px    │ max-width: 720px             │
│          │                              │
│ ← 返回   │ 分类                         │
│ TOC      │ 标题 (36px serif)             │
│ 自动生成  │ 副标题                        │
│ from h2/h3│ 作者 + 日期                  │
│          │ ─────────────                │
│ 文章元信息 │ 正文 (16px serif, 1.9 行高)  │
│ 标签     │ ─────────────                │
│          │ 下一篇文章推荐                  │
└──────────┴──────────────────────────────┘
```

**文件变更**：
1. `web/src/app/blog/[slug]/page.tsx` — 新建，文章阅读页
2. `web/src/components/blog/ArticleReader.tsx` — 新建，文章正文渲染
3. `web/src/components/blog/ArticleTOC.tsx` — 新建，左侧 TOC（从 HTML 提取 h2/h3）
4. `web/src/components/blog/ReadingProgress.tsx` — 新建，阅读进度条
5. `web/src/app/globals.css` — 添加文章阅读样式（Noto Serif SC、代码块、blockquote）

**关键路径**：
```
getPostBySlug(slug) → { html, headings[], title, category, date, tags, readingTime }
  → headings[] 生成 TOC（带 id 锚点）
  → html 渲染到 .article-body
  → 下一篇文章 = posts[currentIndex + 1]
```

**视觉规格**（来自原型）：
- 标题：36px Noto Serif SC，font-weight 700
- 正文：16px Noto Serif SC，line-height 1.9，color #3d3630
- max-width：720px
- blockquote：border-left 3px #d4cdc0，italic，color #6b6259
- code：background #f5f2ed，JetBrains Mono，14px
- pre code：background #1a1612，color #e8e2d8
- 阅读进度条：fixed top 44px（或 top 0），2px 黑线

**验证**：
- `pnpm --dir web run build` 通过，生成 25+ 个 `/blog/[slug]/index.html`
- 文章内容正确渲染（h2/h3/blockquote/code/列表）
- TOC 显示 h2/h3 层级，点击可跳转
- 阅读进度条随滚动变化

---

## RP-4：落地页重设计（`/`）

**目标**：替换当前 HomePage 为设计原型中的落地页。

**当前真相**：
- `web/src/app/page.tsx` 渲染 `<HomePage />` from `web/src/components/cozmio/HomePage.tsx`
- `web/src/components/cozmio/Shell.tsx` 包含 `CozHeader`（7 项导航）和 `CozFooter`（3 列链接 + 订阅）
- 原型参考：`design-anchor.html` 的"落地页"tab

**实现形状**：

页面结构（从上到下）：
1. **Header** — 浅色，3 项：Cozmio | 桌面节点 | 开始使用
2. **Hero** — "让 Agent 接住你的工作"，两个 CTA 按钮，桌面节点在线徽章
3. **What 区** — 2 列 grid（文字 + 视觉），解释 Cozmio 核心能力
4. **案例横滚区** — 水平滚动卡片
5. **Agent 卡片区** — 3 列 grid
6. **桌面节点区** — 深色背景 `#1a1612`
7. **Footer** — 精简版

**文件变更**：
1. `web/src/app/page.tsx` — 重写
2. `web/src/components/cozmio/HomePage.tsx` — 重写为新设计
3. `web/src/components/cozmio/Shell.tsx` — 重写 `CozHeader`（精简为 3 项）和 `CozFooter`（精简）
4. `web/src/app/globals.css` — 落地页样式

**关键决策**：
- `CozHeader` 精简后，`/desktop` 和 `/blog` 共享同一套 header
- `/use` 使用独立 layout，不使用 `CozHeader`
- 桌面节点在线状态：当前为静态展示（绿色圆点），不接真实状态
- 案例数据：从现有 `/cases` 页面内容迁移
- Agent 数据：从现有 `/agents` 页面内容迁移

**验证**：
- `pnpm --dir web run build` 通过
- `/` 显示新落地页
- 所有 section 可见
- CTA 按钮链接正确（→`/use`, →下载链接）

---

## RP-5：桌面节点页重设计（`/desktop`）

**目标**：详细介绍桌面节点的独立页面。

**当前真相**：
- `web/src/app/desktop/page.tsx` 存在，需重写
- 与 `/` 共享 `CozHeader`/`CozFooter`

**实现形状**：
- 顶部：与 `/` 相同的 Header
- Hero：桌面节点标题 + 截图
- 功能介绍：3-4 个功能卡片
- 下载区：下载按钮 + 系统要求
- Footer：与 `/` 相同

**文件变更**：
1. `web/src/app/desktop/page.tsx` — 重写

**验证**：
- `pnpm --dir web run build` 通过
- `/desktop/` 显示新设计

---

## RP-6：使用页重设计（`/use`）

**目标**：浅色双色应用壳，侧边栏 + 底部输入框。

**当前真相**：
- `web/src/app/use/page.tsx` — 当前使用页，营销风格
- `web/src/app/use/layout.tsx` — 当前 layout，有 glass-style header 和 "Return to homepage" footer
- `web/src/components/use/Workspace.tsx` — 当前工作台组件
- 子页面：`/use/tasks`, `/use/tasks/new`, `/use/tasks/detail`, `/use/agents`, `/use/profile`
- 原型参考：`design-anchor.html` 的"使用页"tab（**注意：原型是深色，需改为浅色**）

**实现形状**：

```
┌─────────┬──────────────────────────────┐
│ 侧边栏   │ 顶部栏 (48px)               │
│ 260px    │──────────────────────────────│
│ #f7f7f8  │                              │
│          │  Agent 卡片网格 / 任务列表 /  │
│ Logo     │  个人中心 / Agent 详情       │
│ 搜索框    │                              │
│ 浏览Agents│                              │
│ 我的任务  │                              │
│ 个人中心  │                              │
│          │──────────────────────────────│
│ 最近历史  │ 输入框 (textarea)             │
│ 用户头像  │                              │
└─────────┴──────────────────────────────┘
```

- 主色白色，侧边栏 `#f7f7f8`
- 绝不回落地页（无 "返回首页" 链接）
- 底部输入框是核心交互

**文件变更**：
1. `web/src/app/use/layout.tsx` — 重写为应用壳 layout（侧边栏 + 顶部栏，无 footer）
2. `web/src/app/use/page.tsx` — 重写为 Agent 浏览视图
3. `web/src/components/use/Sidebar.tsx` — 新建，侧边栏组件
4. `web/src/components/use/Topbar.tsx` — 新建，顶部栏组件
5. `web/src/components/use/AgentGrid.tsx` — 新建，Agent 卡片网格
6. `web/src/components/use/InputBox.tsx` — 新建，底部输入框
7. `web/src/app/globals.css` — 使用页样式

**关键决策**：
- `/use` 下的所有子页面（tasks, agents, profile）统一使用新 layout
- 删除 `/use/tasks/[id]` 动态路由（已改为 `/use/tasks/detail?id=...`）
- Agent 数据：当前为 mock 数据，保持 mock（后续接入真实 API）
- 输入框：当前为纯 UI，不接后端（后续接入）

**验证**：
- `pnpm --dir web run build` 通过
- `/use/` 显示浅色应用壳
- 侧边栏导航可切换视图
- 底部输入框可见

---

## RP-7：旧页面清理与全局样式统一

**目标**：删除不需要的页面，统一全局样式。

**删除的页面/组件**：
- `web/src/app/about/page.tsx`
- `web/src/app/agents/page.tsx`
- `web/src/app/cases/page.tsx`
- `web/src/app/request/page.tsx`
- `web/src/app/projects/page.tsx`
- `web/src/app/admin/` 整个目录（6 个页面 + layout）
- `web/src/components/blog/BlogHeader.tsx`（合并到页面）
- `web/src/components/blog/BlogFooter.tsx`（合并到页面）

**保留的页面**：
- `/privacy` — 保留，样式可小幅调整
- `/terms` — 保留，样式可小幅调整

**全局样式**：
- `globals.css` — 从 1443 行精简，移除不再使用的 `.coz-*` 类名
- 保留 Tailwind v4 导入和自定义主题变量
- 添加 Noto Serif SC 字体导入（博客正文用）
- 添加 JetBrains Mono 导入（代码块用）

**验证**：
- `pnpm --dir web run build` 通过
- 所有保留页面正常访问
- 删除的页面不再生成

---

## 执行顺序

```
RP-1 (Markdown 管线)  ← 最先，其他都依赖博客数据
  ↓
RP-2 (博客文章流)     ← 依赖 RP-1
  ↓
RP-3 (文章阅读页)     ← 依赖 RP-1
  ↓
RP-4 (落地页)         ← 独立，可与 RP-2/3 并行
  ↓
RP-5 (桌面节点页)     ← 依赖 RP-4（共享 Header）
  ↓
RP-6 (使用页)         ← 独立，可与 RP-4/5 并行
  ↓
RP-7 (清理)           ← 最后
```

## Risk → Detection

| 风险 | 检测方式 |
|------|---------|
| 静态导出不支持动态路由 | `generateStaticParams` 返回所有 slug，build 通过即可 |
| remark 渲染中文 markdown 异常 | 构建后检查 `/blog/ch-01/` 输出 HTML |
| 25 个静态页面导致 build 时间过长 | 计时 `pnpm build`，>60s 需优化 |
| 删除 admin 页面影响其他路由 | build 通过即可确认 |
| globals.css 删错样式导致视觉回退 | 每个 RP 完成后目视检查 |

## 口子词扫描

以下词语在计划中已闭合，不留决策口子：
- "或者" — 已在每个出现处做出唯一选择
- "可以" — 已明确是否执行
- "后续" — 仅用于不阻塞当前 RP 的未来工作（如 API 接入）
- "待定" — 无
