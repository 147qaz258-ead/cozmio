# Cozmio Web 恢复与使用页重建方案

> 目标：不再零碎修网页，而是把 `web/` 恢复成一套真正可上线、可跳转、可提交、可搜索、可下载、可继续部署的完整体系。

> **Session 2026-05-08 (后半段) 完成情况：**
> - 阶段 3 缺口修复：`/use/tasks/[id]` 动态 404 → `/use/tasks/detail?id=...` query 路由（静态可部署）
> - 旧品牌清理：`demo-data.ts` Pulseclaw→Cozmio，`blog.ts` slug 修正
> - 阶段 3 页面补全：3 个子智能体并行实现 → `/use/tasks/new`、`/use/agents`、`/use/profile` 全部通过 build 验证

## 一、现状判断

当前不是单点 bug，而是三套体系彼此脱节：

1. 官网落地页（`/`, `/agents`, `/cases`, `/desktop`, `/request`）有新的视觉稿，但资源、样式和部分内容丢失。
2. 使用页（`/use`）还是旧的 mock demo 工作台，和官网叙事、真实提交、个人任务历史完全没有闭环。
3. 后端（`cozmio-api/`）已经有 `applications / tasks / auth / downloads / waitlist` 等真实接口，但前端大多没接上，或者还停留在 mock / OTP 演示模式。
4. 仓库里同时存在 `web/`、`cozmio-web-new/`、`cozmio-web-deploy/`、`cozmio-clean-export/`，说明之前有多套前端分叉。恢复时如果不先统一“唯一部署源”，后面会继续出现“本地好了，官网还是旧的”。
5. 当前部署工作流 `.github/workflows/deploy-web.yml` 仍把 `web/out` 发布到 `conto-landing` 这个 Cloudflare Pages 项目，必须核对这是不是正式站点 `cozmio.net` 的真实目标。

## 二、重建目标

重建后形成两层产品面：

### 1. 落地页体系（对外官网）

保持高保真视觉：

- `/`
- `/agents`
- `/cases`
- `/desktop`
- `/request`
- `/blog`
- `/about`
- `/privacy`
- `/terms`

职责：讲清楚 Cozmio 是什么、有什么 Agent、有什么案例、怎么提交任务、怎么下载 Desktop App。

### 2. 使用页体系（真实工作入口）

新增并统一成真实可用的 workspace：

- `/use`：使用页首页
- `/use/agents`：Agent 搜索与筛选
- `/use/tasks/new`：创建任务
- `/use/tasks`：我的任务历史
- `/use/tasks/[id]`：任务详情与状态轨迹
- `/use/profile`：个人资料 / 提交统计 / 常用 Agent

职责：真正让用户开始用，而不是继续停留在 mock demo。

## 三、核心产品决策

### A. `/request` 和 `/use` 的关系

保留 `/request` 作为高保真营销页，但它不再承担最终工作台职责。

改成：

- 官网导航黑色按钮“提交任务”优先进入 `/use/tasks/new`
- `/request` 页面仍保留设计稿视觉和说明，但主按钮也进入 `/use/tasks/new`
- 所有真实提交都汇总到统一的使用页表单和后端流程

这样能解决“官网一个提交页、使用页又一个低质量提交页、两边都不像真实入口”的问题。

### B. 身份策略

默认建议：**浏览免登录，管理任务再登录**。

即：

- 不登录也能浏览 Agent、案例、下载桌面端、填写任务草稿
- 真正提交任务或查看个人历史时，再要求简单账号
- 账号体系采用 **邮箱 + 密码**，**不做邮箱验证码**

如果用户最终选择“完全免登录”，则保留接口设计，但第一版让个人历史只在本机浏览器可见。

### C. Agent 的定义

前端和后端统一用一个结构化 `AgentManifest` 表达“什么叫一个 Agent”。

字段至少包括：

- `id`
- `slug`
- `name`
- `headline`
- `summary`
- `description`
- `categories`
- `tags`
- `status`
- `connectedNode`
- `tools`
- `capabilities`
- `promptSource`
- `manifestSource`
- `deliveryCount`
- `rating`
- `successRate`
- `cases`
- `visibility`

第一版来源先分三类：

1. 官方内置 Agent（curated manifests）
2. Desktop Node / executor 映射出来的 Agent
3. 案例反推出来的可展示 Agent

这样可以先把壳和内容做起来，后面再升级成数据库和向量检索。

### D. Agent 搜索策略

第一版不做假大空的“智能搜索”，而做真实可迭代的混合检索：

1. 结构化筛选：分类、标签、是否连接 Desktop Node、是否在线
2. 文本匹配：名称、描述、能力、工具、案例
3. 排序：推荐 / 最新 / 交付数 / 评分

后续预留升级位：

- embedding 向量检索
- query rewrite
- 用户意图到 Agent capability mapping

第一版先把 `AgentManifest + 搜索 API + 前端筛选体验` 做对。

## 四、实施阶段

## 阶段 1：恢复唯一前端源与设计系统

### 目标

让 `web/` 再次成为唯一可信前端，并恢复完整资源和样式基础。

### 操作

- 恢复 `web/public/images/cozmio/*`
- 以 `web/` 为唯一实现源，`cozmio-web-new/` 与 `cozmio-web-deploy/` 仅作参考，不再继续开发
- 从 `cozmio-clean-export/` 对照恢复缺失文件和文案
- 修复 `globals.css`、`Shell.tsx`、`Primitives.tsx`、`VisualPanels.tsx` 的断层
- 统一 Header / Footer / CTA / Badge / Button / 输入框 / glass card 体系
- 修复 Footer 链接、博客入口、社交链接、订阅框行为

### 完成标准

- 主要页面不再出现“样式消失、默认浏览器字体、按钮失效、资源 404”
- Footer 所有链接可点击
- Blog 在官网导航或 footer 中可进入

## 阶段 2：真实接通公共后端能力

### 目标

把已经存在的公开 API 真正接到官网。

### 操作

- 统一前端 API 基地址配置，移除旧的混合 HTTP 直连思路
- 接通：
  - `POST /api/applications`
  - `POST /api/waitlist`
  - `GET /api/downloads/latest?platform=windows`
- Windows 下载按钮改为真实下载：
  - 优先直接走 GitHub Releases 直链，满足“点击就浏览器下载”
  - 保留 `/api/downloads/latest` 作为后端可配置入口
- Footer 订阅改为真实调用 waitlist
- `/request` 与 `/use/tasks/new` 表单统一调用真实提交逻辑

### 完成标准

- 官网上的“下载 Desktop App”能直接下载或真实跳到安装包
- Footer 订阅可写入后端
- 公开任务提交可进库

## 阶段 3：重做真实使用页体系

### 目标

彻底移除现在那个低质量 mock workspace，换成真正的用户使用页。

### 页面结构

#### `/use`

展示：

- 任务输入框
- 推荐 Agent
- 最近热门能力
- Desktop Node 状态入口
- 最近任务 / 草稿
- 快速入口：提交任务、浏览 Agent、查看案例、下载桌面端

#### `/use/agents`

展示：

- 搜索框
- 分类筛选
- 排序
- Agent 结果列表 / 网格
- Agent 详情抽屉或跳转页

#### `/use/tasks/new`

展示：

- 真实任务创建表单
- 预算 / 项目类型 / Agent 类型 / 时间 / 联系方式
- 可选公开案例开关
- 智能建议文案区

#### `/use/tasks`

展示：

- 我提交的任务
- 状态筛选
- 最新更新时间
- 结果摘要

#### `/use/tasks/[id]`

展示：

- 任务标题
- 原始需求
- 当前状态
- 事件轨迹
- 结果摘要 / 交付说明
- 关联 Agent / Builder

#### `/use/profile`

展示：

- 个人昵称 / 邮箱
- 提交任务总数
- 已完成任务数
- 常用 Agent
- 是否允许公开案例

### 完成标准

- 使用页不再出现“mock / demo / 演示任务”叙事
- 用户能从官网自然跳进真实使用流
- 用户能看到自己的任务列表和详情

## 阶段 4：补齐轻量真实账号体系

### 目标

摆脱 OTP 演示登录，改成简单可用的账号系统。

### 操作

后端新增或改造：

- 用户表增加 `passwordHash`
- 新增：
  - `POST /api/auth/register`
  - `POST /api/auth/login`
  - `POST /api/auth/logout`
  - `GET /api/auth/me`
- 保留 cookie session
- 不做邮箱验证
- 首次提交任务时可引导用户“创建账号以保存任务历史”

前端新增：

- 登录 / 注册弹层或独立页
- `/use` 内登录态守卫
- 未登录时允许浏览；涉及个人任务列表时提示登录

### 完成标准

- 无验证码、无 magic link
- 一个邮箱 + 密码即可进入任务历史和个人页

## 阶段 5：Agent 数据与搜索 API 真正成型

### 目标

让 Agent 页面不再只是前端硬编码卡片，而是一套可扩展的数据模型。

### 操作

第一版优先采用：

- `web/src/content/agents/*.json` 或 `web/src/lib/agents-registry.ts`
- 同步提供后端 `/api/agents`、`/api/agents/:slug` 只读接口

可选第二步：

- 把 AgentManifest 入库（Postgres）
- 接入全文搜索字段
- 为后续 embedding 搜索预留 schema

### 完成标准

- `/agents` 与 `/use/agents` 共用一套 Agent 数据
- 搜索、筛选、排序都基于真实数据结构
- Agent 定义明确，不再是模糊 marketing 卡片

## 阶段 6：博客与品牌统一

### 目标

把博客从“存在但没接进去”变成官网正式资源，同时清理旧品牌残留。

### 操作

- 把 Blog 接到官网 Header 或 Footer
- 修正 `blog` 页面里的 `Pulseclaw / OpenClaw Book` 残留品牌
- 保留文章内容，但把品牌外壳统一为 Cozmio
- 让 blog 成为“产品更新 / Agent 网络思考 / Desktop Node 记录”的官方栏目

### 完成标准

- 官网上能清楚进入 Blog
- Blog 页面不再冒出旧品牌名

## 阶段 7：部署源与正式站点纠偏

### 目标

解决“本地改了，官网没变”的根因。

### 操作

- 审核 `.github/workflows/deploy-web.yml`
- 确认 Cloudflare Pages 项目 `conto-landing` 是否就是 `cozmio.net` 的正式项目
- 如果不是，改成正确项目名
- 明确：仅部署 `web/out`
- 记录生产环境变量：
  - `NEXT_PUBLIC_API_BASE_URL`
  - `NEXT_PUBLIC_SITE_URL`
  - `NEXT_PUBLIC_WINDOWS_DOWNLOAD_URL`
- 验证后端反向代理或同源 API 路径

### 完成标准

- 本地 `web/` 的变更能稳定反映到正式官网
- 不再依赖多套前端目录猜测哪套在生产

## 五、实现顺序

### 第 1 批（先救火）

1. 恢复共享样式、图片、导航、footer、blog 入口
2. 修正下载按钮和 waitlist 订阅
3. 统一 `/request` 的真实提交逻辑
4. 修正部署工作流目标

### 第 2 批（开始真正可用）

1. 重做 `/use`
2. 重做 `/use/tasks/new`
3. 接通任务提交与个人任务列表
4. 去掉 mock demo 文案和旧流程

### 第 3 批（补用户体系与 Agent 搜索）

1. 简单邮箱+密码账号
2. `/use/profile`
3. Agent registry + API + 搜索
4. `/agents` 与 `/use/agents` 数据统一

## 六、关键约束

- 继续以 `web/` 为唯一实现源
- 继续保留当前截图级视觉方向，不退回普通 SaaS 模板
- 先做真实可用，再做复杂“智能推荐 / 向量搜索”
- 不再保留旧 demo 工作台作为主体验
- 能接真实后端的必须接真实后端
- 当前没有必要做邮箱验证码

## 七、交付结果

完成后应达到：

1. 官网视觉恢复并且所有关键按钮可用
2. Blog 正式接入官网
3. Windows 下载为真实下载
4. 提交任务进入真实后端
5. `/use` 成为真正工作入口，不再是 mock demo
6. 用户可以查看个人任务历史与详情
7. `/agents` 与 `/use/agents` 拥有统一的 Agent 数据和搜索能力
8. 正式站点部署目标被纠正，不再“改了却没上线”
