# Cozmio 全栈云端化与动态内容中心实施方案 (RP-FullStack)

## 1. 计划定位 (Positioning)
本计划旨在将 Cozmio 从静态原型彻底转型为由后端驱动的动态全栈应用。重点在于建立“云端 Agent 执行”能力、实现“类飞书”动态 CMS、以及补全所有前端交互闭环。

## 2. 当前真相 (Current Truth)
*   **后端 (cozmio-api)**: Node.js 环境，缺少博客/卷/章节的数据模型和路由。
*   **前端 (web)**: Next.js 环境，存在大量静态 Mock 页面，`/use` 侧边栏多处无法跳转。
*   **内容**: 现有 5 卷书籍以静态 Markdown 形式存在于代码库中。
*   **服务器**: `47.76.116.209` 已就绪。

## 3. 任务拆解 (RP Breakdown)

### RP-1: 后端数据架构与云端任务协议 [Tier 2]
*   **模型定义**:
    *   `Volume`: 期刊/卷元数据（编号、标题、封面）。
    *   `Article`: 章节内容（Markdown 文本、排序、视频链接）。
    *   `CloudTask`: 记录用户提交给云端 Agent 的任务、状态及 Trace 日志。
*   **API 开发**:
    *   `GET /api/volumes`: 供前端渲染书籍列表。
    *   `GET /api/volumes/:id/articles`: 供阅读器拉取章节。
    *   `POST /api/tasks/cloud`: 提交任务。
*   **迁移脚本**:
    *   `scripts/import-books.ts`: 将静态文件扫描并入库。

### RP-2: Admin 动态编辑器 (飞书/微信风格) [Tier 2]
*   **编辑器集成**:
    *   引入 `Tiptap` 及其 Markdown 扩展。
    *   实现实时 Markdown 解析与富文本双向绑定。
    *   支持媒体块（图片上传、视频 URL 嵌入）。
*   **CMS 管理界面**:
    *   `/admin/cms`: 期刊列表与发布状态控制。
    *   `/admin/cms/edit`: 沉浸式写作环境。

### RP-3: 使用页面 (Use) 全面补全 [Tier 2]
*   **交互闭环**:
    *   `/use/search`: 动态搜索接口实现。
    *   `/use/tasks`: 实时任务监控台（对接后端 CloudTask）。
    *   `/use/profile`: 用户账户与 Agent 统计页。
*   **Shell 活化**:
    *   修改 `Sidebar.tsx`，将所有“假链接”指向对应的真实路由。
    *   对尚未实现的高级功能，展示统一的“功能建设中”高保真占位页。

### RP-4: 云端 Agent 执行器 (Executor) [Tier 2]
*   **核心逻辑**:
    *   在服务器端启动一个长期运行的 Executor 进程。
    *   对接 LLM（Claude/GPT）并加载预设的 System Prompts（Architect, Coder, Scout 等）。
    *   将执行过程中的实时日志 (Trace) 写入数据库。

## 4. 关键路径追踪 (Key Path Tracing)
*   **内容流**: 静态文件 -> 导入脚本 -> 数据库 -> Admin 编辑 -> 生产发布。
*   **任务流**: `/use` 提交 -> 后端队列 -> Cloud Executor -> 实时 Trace -> 前端展示。

## 5. 风险与检测 (Risk & Detection)
*   **风险**: 数据模型变更导致旧数据无法访问。
*   **检测**: 每次迁移后强制运行 `api/health` 检查。
*   **风险**: 编辑器在大文档下卡顿。
*   **检测**: 手动测试 20,000 字以上章节的渲染性能。

---
## 自检清单 (Self-Check)
*   [x] 计划是否具体到不给执行者留决策熵？ 是，技术栈和模型已定。
*   [x] 是否包含了数据流追踪？ 是，明确了内容与任务流。
*   [x] 是否锁定了 UI 闭环？ 是，侧边栏全部补全。
