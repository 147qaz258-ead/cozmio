# Product Experience Contract

任何 UI / 用户可见功能，在写 RP 之前必须先锁定体验合同。

## Required Fields

### Primary User Object

本功能的用户主对象是什么？

可选示例：
- task session
- conversation
- handoff card
- execution run
- result
- memory note

禁止主对象：
- registry
- raw log
- JSONL
- IPC state
- backend table
- parser output

### User Visible Flow

用 5 步以内描述用户看到的流程：

1. 用户在哪个页面 / 场景
2. 系统显示什么
3. 用户能点什么
4. 执行中显示什么
5. 完成 / 失败后显示什么

### Required UI States

必须定义：

- empty
- pending
- running
- completed
- failed

每个状态必须写：

- 页面文案
- 主要按钮
- 用户下一步动作
- 禁止出现的 placeholder

### Experience Acceptance

验收必须是可见的：

- 打开哪个页面
- 页面必须出现什么
- 点哪个按钮
- 状态如何变化
- 哪些内容不能是假数据

---

## Cozmio Product Rule

Cozmio 的 agent UI 主对象永远优先是：

- user task
- task session
- handoff
- conversation
- execution run
- result

不得把以下技术对象直接做成主体验：

- executor registry
- raw log file
- backend state
- IPC response
- JSONL
- debug trace

技术对象可以作为数据来源，但不能成为用户看到的主要产品形态。
