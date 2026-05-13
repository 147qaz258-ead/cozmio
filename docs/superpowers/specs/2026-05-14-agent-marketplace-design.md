# P3: Agent Marketplace — Agent 商城 + 云端执行器

Date: 2026-05-14  
Status: Design  
Scope: Agent 目录、云端执行、计费模型、Desktop 节点接入（后续）  
依赖: P1 + P2 完成

---

## 1. 产品目标

Cozmio 的商业模式核心：**用户在网站上找到 Agent，提交任务，Agent 自动执行，按结果付费。**

这是网站"能赚钱"的最小可行路径。不需要用户安装任何东西，不需要本地节点，直接在浏览器里用。

Desktop 节点是高级功能：用户安装了 Cozmio Desktop 后，任务可以在本地执行（更快、更私密、可以访问本地文件），这是付费升级的理由。

---

## 2. 核心概念

### Agent（智能体）
一个有特定能力的 AI 执行单元。有名称、描述、能力标签、定价。

```typescript
type Agent = {
  id: string
  name: string
  description: string
  capabilities: string[]    // ['文本分析', '代码审查', '数据处理']
  executorType: 'cloud' | 'local' | 'both'
  pricing: AgentPricing
  isPublic: boolean
  createdBy: string         // 'cozmio' | userId（用户自建 Agent）
}
```

### AgentPricing（定价）
```typescript
type AgentPricing = {
  model: 'per_task' | 'subscription' | 'free'
  perTaskPrice?: number     // 单位：分（人民币）
  subscriptionPrice?: number // 月费
  freeQuota?: number        // 免费额度（每月任务数）
}
```

### CloudExecutor（云端执行器）
接收任务、调用 AI 模型、写入 Trace、返回结果的服务端组件。

---

## 3. Agent 商城设计

### 3.1 浏览页 /use/agents

```
浏览 Agents

[全部] [文本处理] [代码] [数据分析] [研究] [创作]

┌──────────────────┐ ┌──────────────────┐ ┌──────────────────┐
│ 📝 文章分析师    │ │ 💻 代码审查员    │ │ 📊 数据分析师    │
│                  │ │                  │ │                  │
│ 分析文章逻辑、   │ │ 审查代码质量、   │ │ 分析数据、生成   │
│ 结构和论点       │ │ 发现潜在问题     │ │ 可视化报告       │
│                  │ │                  │ │                  │
│ ✓ 免费 5次/月   │ │ ¥2/次            │ │ ¥5/次            │
│ [使用]           │ │ [使用]           │ │ [使用]           │
└──────────────────┘ └──────────────────┘ └──────────────────┘
```

### 3.2 Agent 详情页 /use/agents/[id]

```
← 返回

📝 文章分析师
由 Cozmio 官方提供

这个 Agent 能帮你分析文章的逻辑结构、论点强度和潜在缺陷。
适合学术写作、商业报告、产品文档的质量检查。

能力：
• 逻辑结构分析
• 论点强度评估
• 语言清晰度检查
• 改进建议生成

定价：
• 免费：每月 5 次
• Pro：¥29/月，无限次

示例任务：
• "分析这篇产品需求文档的逻辑是否自洽"
• "检查这篇论文的论证是否有漏洞"

[立即使用]  [查看示例]
```

### 3.3 任务提交流 — 从 Agent 发起

用户点击"使用"后，进入任务提交页，Agent 已预选：

```
使用：📝 文章分析师

任务标题
┌──────────────────────────────────────────────────────┐
│ 分析我的产品需求文档                                  │
└──────────────────────────────────────────────────────┘

详细描述
┌──────────────────────────────────────────────────────┐
│ 请分析以下文档的逻辑结构，找出论点不清晰的地方：     │
│                                                       │
│ [粘贴内容或上传文件]                                  │
└──────────────────────────────────────────────────────┘

预计费用：免费（剩余 4 次）

[提交任务]
```

---

## 4. 云端执行器设计

### 4.1 架构

```
用户提交任务
    │
    ▼
POST /api/tasks
    │
    ▼
TaskQueue（内存队列，初期）
    │
    ▼
CloudExecutor.run(task)
    ├── 写入 TaskEvent: 'created'
    ├── 调用 AI 模型（Claude/GPT API）
    │   ├── 写入 TaskEvent: 'model_call'
    │   ├── 写入 TaskEvent: 'model_response'
    │   └── 如果需要工具调用：
    │       ├── 写入 TaskEvent: 'tool_call'
    │       └── 写入 TaskEvent: 'tool_result'
    ├── 生成 resultSummary
    ├── 更新 task.status = 'done'
    └── 写入 TaskEvent: 'result_added'
```

### 4.2 执行器接口（Executor Adapter Contract）

这是研究文档中"Executor Adapter Contract"的第一个实现。定义清楚接口，后续 Desktop 节点只需实现同一套接口。

```typescript
interface ExecutorAdapter {
  name: string
  capabilities: string[]
  
  // 开始执行任务
  execute(task: Task, onEvent: (event: TaskEventInput) => Promise<void>): Promise<ExecutionResult>
  
  // 取消执行中的任务
  cancel(taskId: string): Promise<void>
}

type ExecutionResult = {
  status: 'done' | 'failed'
  resultSummary: string
  errorMessage?: string
}

type TaskEventInput = {
  eventType: TaskEventType
  message: string
  metadata?: Record<string, unknown>
}
```

### 4.3 CloudExecutor 实现

```typescript
class CloudExecutor implements ExecutorAdapter {
  name = 'cloud'
  capabilities = ['text_analysis', 'code_review', 'research']
  
  async execute(task: Task, onEvent: OnEvent): Promise<ExecutionResult> {
    await onEvent({ eventType: 'agent_thinking', message: '正在理解任务需求...' })
    
    // 构建 prompt（基于 Agent 配置）
    const prompt = buildPrompt(task.prompt, agent.systemPrompt)
    
    await onEvent({ 
      eventType: 'model_call', 
      message: `调用 ${model}`,
      metadata: { model, promptTokens: estimateTokens(prompt) }
    })
    
    // 调用 AI 模型
    const response = await callModel(model, prompt)
    
    await onEvent({
      eventType: 'model_response',
      message: '模型响应完成',
      metadata: { completionTokens: response.usage.completion_tokens }
    })
    
    return {
      status: 'done',
      resultSummary: response.content
    }
  }
}
```

### 4.4 初期简化：同步执行

初期不需要真正的任务队列。任务提交后，API 直接在后台异步执行：

```typescript
// POST /api/tasks
const task = await db.insert(tasks)...
runCloudTask(task.id).catch(console.error)  // 异步，不等待
return ok({ id: task.id, status: 'submitted' })
```

`runCloudTask` 内部：
1. 更新 task.status = 'processing'
2. 调用 CloudExecutor.execute()
3. 通过 SSE 推送每个 TaskEvent
4. 完成后更新 task.status = 'done'

---

## 5. 计费模型设计

### 5.1 初期：免费额度 + 按次付费

**免费层：**
- 每个用户每月 10 次免费任务（所有 Agent 共享额度）
- 免费任务使用较小的模型（如 claude-haiku）

**付费层：**
- Pro 订阅：¥29/月，100 次任务
- 按次付费：¥2-10/次（根据 Agent 复杂度）

### 5.2 配额追踪

```sql
-- 新增 user_quotas 表
CREATE TABLE user_quotas (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  user_id uuid REFERENCES users(id),
  period text NOT NULL,           -- '2026-05' 格式
  free_tasks_used integer DEFAULT 0,
  free_tasks_limit integer DEFAULT 10,
  created_at timestamp DEFAULT now()
);
```

### 5.3 执行前配额检查

```typescript
// POST /api/tasks 中
const quota = await getUserQuota(userId, currentPeriod)
if (quota.free_tasks_used >= quota.free_tasks_limit && !user.hasPro) {
  return error('QUOTA_EXCEEDED', '免费额度已用完，请升级 Pro', 402)
}
```

---

## 6. Desktop 节点接入（后续阶段）

这是 P3 的后续扩展，不在当前实施范围内，但设计时需要预留接口。

### 6.1 Desktop 节点的价值

- 任务在本地执行，可以访问本地文件
- 使用本地模型，不消耗云端 API 额度
- 数据不离开用户设备（隐私保护）
- 执行速度更快（无网络延迟）

### 6.2 接入方式

Desktop 客户端（Tauri）启动后，通过 WebSocket 连接到服务器，注册为一个 Executor 节点：

```
Desktop Client
    │
    ▼ WebSocket
Server (cozmio-api)
    │
    ├── 注册节点: { userId, capabilities, status }
    ├── 接收任务: { taskId, prompt, agentConfig }
    ├── 推送进度: { taskId, event }
    └── 返回结果: { taskId, result }
```

任务分配逻辑：
- 用户有 Desktop 节点在线 → 优先分配到本地节点
- 没有本地节点 → 分配到云端执行器

### 6.3 节点状态表

```sql
CREATE TABLE executor_nodes (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  user_id uuid REFERENCES users(id),
  node_type text NOT NULL,        -- 'desktop' | 'cloud'
  status text DEFAULT 'offline',  -- 'online' | 'offline' | 'busy'
  capabilities jsonb,
  last_heartbeat timestamp,
  created_at timestamp DEFAULT now()
);
```

---

## 7. Agent 数据库设计

### 7.1 agents 表

```sql
CREATE TABLE agents (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  name text NOT NULL,
  slug text UNIQUE NOT NULL,
  description text,
  system_prompt text NOT NULL,    -- Agent 的系统提示词
  capabilities text[],
  executor_type text DEFAULT 'cloud',
  model text DEFAULT 'claude-3-5-haiku-20241022',
  pricing_model text DEFAULT 'free',
  per_task_price integer DEFAULT 0,  -- 分
  monthly_price integer DEFAULT 0,
  free_quota integer DEFAULT 10,
  is_public boolean DEFAULT true,
  created_by uuid REFERENCES users(id),
  created_at timestamp DEFAULT now(),
  updated_at timestamp DEFAULT now()
);
```

### 7.2 初始 Agent 数据

```sql
INSERT INTO agents (name, slug, description, system_prompt, capabilities, pricing_model, free_quota)
VALUES 
  ('通用助手', 'general', '处理各类文本任务', '你是一个专业的 AI 助手...', 
   ARRAY['文本处理', '问答', '总结'], 'free', 10),
  
  ('文章分析师', 'article-analyst', '分析文章逻辑和结构', '你是一个专业的文章分析师...', 
   ARRAY['逻辑分析', '结构评估', '改进建议'], 'free', 5),
  
  ('代码审查员', 'code-reviewer', '审查代码质量', '你是一个资深的代码审查员...', 
   ARRAY['代码质量', '安全检查', '性能建议'], 'per_task', 200);
```

---

## 8. 成功标准

- [ ] `/use/agents` 显示真实 Agent 列表（从数据库读取）
- [ ] 点击 Agent 可以提交任务
- [ ] 任务提交后真正调用 AI 模型执行（不是 mock）
- [ ] 执行过程有 Trace 记录（至少 3 种 eventType）
- [ ] 免费额度用完后提示升级
- [ ] Executor Adapter 接口定义清晰，Desktop 节点可以实现同一套接口接入

---

## 9. 三个阶段的关系

```
P1: 地基
  仓库整理 + SSR + 前端接真实 API
  → 网站是"活的"

P2: 骨架
  Session Center + Trace Ledger
  → 用户能看到任务在执行

P3: 价值
  Agent 商城 + 云端执行器
  → 用户能用 Agent 做真实的事，网站能赚钱
```

P3 完成后，网站的价值主张变成：
**"来 Cozmio，找到适合你的 Agent，提交任务，等待结果。"**

这是可以向用户解释、可以收费、可以增长的产品形态。
