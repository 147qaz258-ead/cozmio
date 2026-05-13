# P2: Session Center — 任务会话中心

Date: 2026-05-14  
Status: Design  
Scope: 任务提交、状态追踪、实时进度、执行记录（Trace）  
依赖: P1 完成（SSR + 真实 API 接通）

---

## 1. 产品目标

用户打开 cozmio.net，登录后能看到一个真实的"工作台"：

- 提交任务给 Agent
- 实时看到任务在执行（不是刷新页面才更新）
- 任务完成后看到结果和执行过程
- 历史任务可以回溯，知道 Agent 做了什么

这是网站"体现价值"的最小可见单元。没有这个，网站只是一个宣传页。

---

## 2. 核心概念定义

### Task（任务）
用户提交的一个工作单元。有标题、描述、状态、结果。

```
submitted → queued → processing → done
                              ↘ failed
                              ↘ needs_review
```

### TaskEvent（任务事件）
任务执行过程中产生的每一条记录。这是 Trace Ledger 的基础单元。

```typescript
type TaskEvent = {
  id: string
  taskId: string
  eventType: 'created' | 'status_change' | 'agent_thinking' | 
             'tool_call' | 'tool_result' | 'note_added' | 
             'result_added' | 'error'
  message: string
  metadata: Record<string, unknown>  // 结构化数据，按 eventType 不同
  createdAt: string
}
```

### Session（会话）
一次 Agent 执行的完整生命周期。一个 Task 对应一个 Session。Session 包含所有 TaskEvent。

---

## 3. 用户界面设计

### 3.1 侧边栏 — 会话历史

```
┌─────────────────────┐
│ Cozmio          [+] │
├─────────────────────┤
│ 🔍 搜索...          │
├─────────────────────┤
│ 导航                │
│ ⊞ 浏览 Agents       │
│ ☰ 我的任务          │
│ ○ 个人中心          │
├─────────────────────┤
│ 最近                │
│ · 帮我分析这篇文章  │  ← 点击跳转 /use/tasks/[id]
│ · 研究 Next.js 变更 │
│ · 重构 Auth 模块    │
│ · [执行中] 写博客   │  ← 执行中的任务有状态指示
└─────────────────────┘
```

历史项点击后跳转到任务详情页，不是打开新对话框。

### 3.2 任务列表页 /use/tasks

```
我的任务                              [搜索] [新建任务]

┌──────────────────────────────────────────────────────┐
│ ✓ 帮我分析这篇文章的逻辑缺陷          已完成  5分钟前 │
├──────────────────────────────────────────────────────┤
│ ⟳ 研究 Next.js 16 的核心变更         执行中  刚刚    │
├──────────────────────────────────────────────────────┤
│ ✗ 重构 Auth 模块的鉴权逻辑            失败    昨天    │
└──────────────────────────────────────────────────────┘
```

### 3.3 任务详情页 /use/tasks/[id]

这是 Session Center 的核心页面。分三个区域：

```
┌─────────────────────────────────────────────────────────┐
│ ← 返回    帮我分析这篇文章的逻辑缺陷        [执行中 ⟳] │
├──────────────────┬──────────────────────────────────────┤
│                  │                                       │
│  执行过程        │  结果                                 │
│  (Trace)         │                                       │
│                  │  Agent 正在分析文章结构...            │
│  10:00 任务创建  │                                       │
│  10:00 开始分析  │  [结果完成后显示在这里]               │
│  10:01 调用模型  │                                       │
│  10:02 生成结果  │                                       │
│                  │                                       │
└──────────────────┴──────────────────────────────────────┘
```

**执行过程（Trace 面板）：**
- 按时间顺序显示所有 TaskEvent
- 不同 eventType 有不同的视觉样式
- 实时更新（SSE 推送）

**结果面板：**
- 任务完成后显示 `resultSummary`
- 支持 Markdown 渲染

### 3.4 新建任务 /use/tasks/new

```
┌─────────────────────────────────────────────────────────┐
│ 告诉 Agent 你想做什么                                    │
│                                                          │
│ ┌──────────────────────────────────────────────────┐    │
│ │ 任务标题（简短描述）                              │    │
│ └──────────────────────────────────────────────────┘    │
│                                                          │
│ ┌──────────────────────────────────────────────────┐    │
│ │                                                   │    │
│ │ 详细描述你的需求...                               │    │
│ │                                                   │    │
│ └──────────────────────────────────────────────────┘    │
│                                                          │
│ 选择 Agent：[通用助手 ▼]                                │
│                                                          │
│                              [提交任务]                  │
└─────────────────────────────────────────────────────────┘
```

---

## 4. 实时更新机制

### 4.1 为什么需要实时更新

任务执行可能需要 10-60 秒。用户不能只看一个"执行中"的 spinner，需要看到进度。

### 4.2 方案选择

**方案 A：轮询（Polling）**
- 前端每 2 秒请求 `/api/tasks/[id]`
- 优点：实现简单，无需服务端改动
- 缺点：浪费请求，延迟 2 秒

**方案 B：Server-Sent Events（SSE）**
- 服务端推送事件流，前端监听
- 优点：实时，单向推送，比 WebSocket 简单
- 缺点：需要服务端支持长连接

**方案 C：WebSocket**
- 双向实时通信
- 优点：最实时
- 缺点：实现复杂，当前场景不需要双向

**选择：方案 B（SSE）**

任务执行是单向的（服务端 → 客户端），SSE 完全够用，实现比 WebSocket 简单。

### 4.3 SSE 接口设计

```
GET /api/tasks/:id/stream
Content-Type: text/event-stream

data: {"type":"status","status":"processing","message":"Agent 开始分析"}

data: {"type":"event","eventType":"agent_thinking","message":"正在理解任务需求..."}

data: {"type":"event","eventType":"tool_call","message":"调用文本分析工具","metadata":{"tool":"text_analysis"}}

data: {"type":"event","eventType":"tool_result","message":"分析完成","metadata":{"wordCount":1200}}

data: {"type":"complete","status":"done","resultSummary":"文章存在三处逻辑缺陷：..."}
```

### 4.4 前端 SSE 消费

```typescript
// 任务详情页
useEffect(() => {
  const eventSource = new EventSource(`/api/tasks/${id}/stream`)
  
  eventSource.onmessage = (e) => {
    const data = JSON.parse(e.data)
    if (data.type === 'event') {
      setEvents(prev => [...prev, data])
    }
    if (data.type === 'complete') {
      setTask(prev => ({ ...prev, status: 'done', resultSummary: data.resultSummary }))
      eventSource.close()
    }
  }
  
  return () => eventSource.close()
}, [id])
```

---

## 5. Trace Ledger 设计

### 5.1 什么是 Trace

Trace 是任务执行过程的完整记录。每个 TaskEvent 是 Trace 的一条记录。

Trace 的价值：
- 用户能看到 Agent 做了什么，建立信任
- 失败时能定位原因
- 后续可以用于 eval（评估 Agent 行为是否正确）

### 5.2 TaskEvent 类型扩展

当前 schema 只有 5 种 eventType，需要扩展：

```sql
-- 新增 eventType 枚举值
'agent_thinking'   -- Agent 在思考/规划
'tool_call'        -- Agent 调用了工具
'tool_result'      -- 工具返回了结果
'model_call'       -- 调用了 AI 模型
'model_response'   -- 模型返回了响应
'user_action'      -- 用户操作（确认/取消/反馈）
'error'            -- 执行出错
```

### 5.3 metadata 结构规范

不同 eventType 的 metadata 有不同结构：

```typescript
// tool_call
metadata: {
  tool: string          // 工具名称
  input: unknown        // 工具输入（可能很大，截断显示）
  callId: string        // 用于匹配 tool_result
}

// tool_result
metadata: {
  callId: string        // 对应的 tool_call
  success: boolean
  outputPreview: string // 输出预览（前 200 字符）
}

// model_call
metadata: {
  model: string         // 使用的模型
  promptTokens: number
  inputPreview: string  // prompt 预览
}

// model_response
metadata: {
  completionTokens: number
  outputPreview: string
}

// error
metadata: {
  errorCode: string
  errorMessage: string
  recoverable: boolean
}
```

### 5.4 Trace 在 UI 中的呈现

每种 eventType 有不同的视觉样式：

```
10:00:01  ○ 任务创建
10:00:02  ▶ 开始执行
10:00:03  💭 Agent 思考中...
10:00:05  🔧 调用工具: text_analysis
10:00:07  ✓  工具返回: 分析了 1200 字
10:00:08  🤖 调用模型: claude-3-5-sonnet
10:00:15  ✓  模型响应: 生成了 450 字
10:00:16  ✓  任务完成
```

---

## 6. 数据库 Schema 变更

### 6.1 tasks 表新增字段

```sql
ALTER TABLE tasks ADD COLUMN agent_id uuid REFERENCES agents(id);
ALTER TABLE tasks ADD COLUMN executor_type text DEFAULT 'cloud';
ALTER TABLE tasks ADD COLUMN trace_id uuid;  -- 关联 trace 记录
ALTER TABLE tasks ADD COLUMN started_at timestamp;
ALTER TABLE tasks ADD COLUMN completed_at timestamp;
```

### 6.2 task_events 表扩展

```sql
-- 扩展 eventType 枚举
ALTER TYPE task_event_type ADD VALUE 'agent_thinking';
ALTER TYPE task_event_type ADD VALUE 'tool_call';
ALTER TYPE task_event_type ADD VALUE 'tool_result';
ALTER TYPE task_event_type ADD VALUE 'model_call';
ALTER TYPE task_event_type ADD VALUE 'model_response';
ALTER TYPE task_event_type ADD VALUE 'user_action';
ALTER TYPE task_event_type ADD VALUE 'error';
```

---

## 7. API 接口设计

### 7.1 新增接口

```
GET  /api/tasks/:id/stream     SSE 实时事件流
POST /api/tasks/:id/cancel     取消执行中的任务
POST /api/tasks/:id/feedback   用户对任务结果的反馈
```

### 7.2 反馈接口

```typescript
// POST /api/tasks/:id/feedback
body: {
  rating: 'good' | 'bad'
  comment?: string
}
```

反馈写入 TaskEvent（eventType: 'user_action'），用于后续 eval。

---

## 8. 成功标准

- [ ] 提交任务后，页面实时显示执行进度（不需要刷新）
- [ ] 任务详情页显示完整 Trace（每个步骤都有记录）
- [ ] 任务失败时，Trace 中有明确的错误信息
- [ ] 侧边栏历史显示真实任务，点击跳转到详情页
- [ ] 用户可以对任务结果点赞/踩
- [ ] 执行中的任务可以取消
