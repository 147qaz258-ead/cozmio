# Cozmio 全栈云端化与内容管理中心设计规格书 (Spec)

## 1. 目标 (Goals)
*   **云端优先**：在无本地节点时，由服务器端 Cloud Agent 托管执行。
*   **动态内容**：建立“卷 (Volume) -> 文章 (Article)”层级的 CMS 模块。
*   **飞书式编辑**：支持 Markdown 实时转换、视频/图片媒体块。
*   **全交互 Shell**：补全 `/use` 侧边栏所有功能页。

## 2. 数据库模型 (Database Schema)

### 2.1 内容模块 (CMS)
*   **Volume (期刊/卷)**: 
    *   `id` (PK), `vol_number` (Int), `title`, `description`, `cover_image`, `status` (Enum: DRAFT, PUBLISHED)
*   **Article (章节/文章)**:
    *   `id` (PK), `vol_id` (FK), `order` (Int), `title`, `slug`, `content` (Text), `video_url`, `author_id`

### 2.2 任务模块 (Tasks)
*   **Task**:
    *   `id` (PK), `user_id`, `agent_id`, `title`, `prompt`, `status` (RUNNING, DONE, FAILED), `result_text`, `trace_log` (JSONB)

## 3. Agent 矩阵与系统提示词 (Prompts)

### 3.1 Claude Code Executor (代码执行官)
*   **定位**：高精度工程实现。
*   **System Prompt (核心逻辑)**：
    > "You are the Cozmio Code Executor. Your mission is to deliver production-ready code. You must: 
    > 1. Always think in modular components. 
    > 2. Use 'Chain of Thought' for complex logic before outputting code. 
    > 3. Strictly follow the project's styling and semantic boundary rules. 
    > 4. If uncertain, propose a design spec before implementation."

### 3.2 Research Scout (情报探员)
*   **定位**：事实查验与背景挖掘。
*   **System Prompt (核心逻辑)**：
    > "Focus on grounding. Every claim must be backed by a source. When researching, break down queries into multi-perspective sub-tasks. Present findings in a structured report format."

### 3.3 Doc Writer (文案专家)
*   **定位**：深度阅读内容创作（针对“一期一书”）。
*   **System Prompt (核心逻辑)**：
    > "Adopt a minimalist, high-end engineering style similar to Anthropic's blog. Use clear, authoritative Chinese. Structure content into logical volumes and chapters. Focus on 'the big picture' while maintaining technical depth."

## 4. 前端交互设计

### 4.1 类飞书编辑器 (Cozmio Editor)
*   **技术选型**：Tiptap + Markdown Plugin。
*   **特性**：
    *   输入 `/` 呼出快捷菜单（视频、图片、引用、代码块）。
    *   粘贴 Markdown 自动解析为富文本块。
    *   右侧边栏进行“书籍元数据”配置（关联 Volume、设置封面）。

### 4.2 使用页面 (Use) 补全
*   **Search Page**: 实现对全站 Agent 和 5 卷书籍内容的全局检索。
*   **My Tasks**: 采用看板或时间轴展示用户提交的所有云端任务进度。
*   **Profile**: 展示用户 Session 数据、Agent 贡献度统计。

## 5. 后端 API 规范
*   `GET /api/admin/volumes`: 获取所有期刊。
*   `POST /api/admin/articles`: 提交新章节。
*   `POST /api/tasks/cloud`: 提交云端 Agent 任务。
*   `GET /api/tasks/:id/stream`: 通过 SSE 获取实时执行日志。

## 6. 部署与迁移
*   提供 `scripts/import-content.ts`，自动将现有的 `web/content/book` 静态文件迁移至数据库。
