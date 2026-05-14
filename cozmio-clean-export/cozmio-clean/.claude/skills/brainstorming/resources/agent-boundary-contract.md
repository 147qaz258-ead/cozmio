# Agent Boundary Contract

涉及以下内容必须读取本文件：

- agent 行为
- 模型判断
- prompt
- parser
- handoff
- confirmation
- executor dispatch
- execution session
- agent memory
- trace
- agent UI

## 必须先写 Agent Boundary

### Model owns

模型负责什么？

### Code owns

代码负责什么？

### User owns

用户确认什么？

### Executor owns

执行端负责什么？

### UI owns

UI 展示什么，不决定什么？

## 禁止

- 禁止代码重新实现模型语义判断
- 禁止模型决定技术安全 gate
- 禁止 UI 伪造执行结果
- 禁止 prompt 暴露内部字段后让前端死绑
- 禁止没有真实 dispatch 就显示 running
- 禁止没有真实 result 就显示 completed

## Execution Truth

所有执行状态必须来自真实来源：

- relay dispatch result
- executor session id
- executor log source
- explicit error
- process state

没有真实来源，只能显示：

- pending
- unavailable
- unknown
- not connected
