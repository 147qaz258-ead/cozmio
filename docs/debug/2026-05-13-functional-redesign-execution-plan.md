# Cozmio 功能重排与执行计划

日期：2026-05-13
状态：approved-for-execution

## 核心原则

1. 代码只提供事实、来源、时间、执行结果；模型负责语义。
2. 长期链路的目标是压缩，而不是堆积。
3. 先做可见、可调试、可验证的功能，再做复杂调度。
4. 不做语义过滤；只做来源通道分离与事实透传。

## Phase 1：先做可见调试能力

### 功能 1：Prompt Debug 面板
目标：在桌面端当前页面直接看到这一轮到底给模型发了什么。

必须显示的内容：
- 【当前屏幕】：window title、process name、screenshot/OCR facts、process context facts
- 【长期运行指南】：human_context.md 正文、文件路径、最后更新时间
- 【近期运行指南】：run_guide、compact_run_guide
- 【记忆召回】：召回内容、来源、时间、id、score
- 【系统日志注入】：进入 prompt 的 action log tail 原文
- 【最终发送 Prompt】：完整 prompt、模型名、timeout、source

验收标准：
- 用户可直接在 UI 中看到完整 prompt
- 用户可区分当前页面报错与历史日志报错
- 不需要依赖口述推断上下文来源

### 功能 2：上下文来源透传，不做语义过滤
目标：不是删除错误，而是区分错误从哪里来。

来源类型：
- current_screen
- model_output_history
- system_diagnostic
- recalled_memory

验收标准：
- 任何进入 prompt 的错误文本都可追溯来源
- 系统内部诊断不再伪装成当前现场

### 功能 3：长期记忆工作状态可视化
目标：让用户一句话看出来长期记忆是否真的在工作。

必须显示：
- human_context.md 长度、更新时间、最近变更来源
- 最近 memory candidate
- 最近召回 memory
- 最近一次 compaction / consolidation 成功或失败
- 失败链路与原因

### 功能 4：观察指标清洗
目标：只保留真实事实，不给模型和用户喂伪统计。

保留：当前窗口标题、进程名、当前时间戳、最近前台切换时间
重算：连续驻留时长、最近一分钟有效前台切换数
先删/隐藏：当前不可靠的 5 秒内变化、5 秒内快速切换次数等伪统计

## Phase 2：收口设计边界

### 功能 5：human_context.md 重定义为热稳定运行指南
- 自然语言正文自由写
- 不强制 JSON 正文格式
- 只允许 consolidation / proposal 链更新
- 不再作为滚动观察摘要

### 功能 6：记忆压缩链路重构
三层：
1. 事实层：结构化事实
2. 候选记忆层：自然语言 memory candidate
3. 热运行指南层：进入 human_context.md 的稳定内容

### 功能 7：统一模型配置
- 默认统一使用用户配置模型
- 统一模型名、base url、timeout、retry policy
- 禁止代码偷偷 fallback 到其他模型

### 功能 8：通知系统只保留产品主路线
- 默认右下角 toast/card，非阻塞
- native dialog 只保留给极少数高风险确认

## Phase 3：再碰复杂链路

### 功能 9：请求队列 / 优先级
在可见性与设计边界稳定后，再做并发排序、聊天与观察共存、自我迭代闭环验证。

## 执行顺序
1. Prompt Debug 面板
2. 上下文来源透传
3. 长期记忆工作状态面板
4. 观察指标清洗
5. human_context.md 职责重定
6. 记忆压缩链路重构
7. 统一模型配置
8. 通知系统收口
9. 请求队列 / 优先级

## 完成标准
每一项都必须满足：
1. 有 UI/日志证据能看到真实行为
2. 有验证脚本或确定性检查
3. verification/last_verification.json 有记录
4. feature_list.json 状态同步
5. claude-progress.txt 有下一步交接
