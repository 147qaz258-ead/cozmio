---
name: systematic-debugging
description: Use when the user reports a product symptom, broken flow, runtime error, wrong state, save failure, hardware integration issue, or says "still not working". First establish a reliable feedback loop from user experience to code evidence, then debug from evidence.
---

# Feedback Loop Debugging

## The Iron Law

```
NO FIXES WITHOUT RELIABLE FEEDBACK LOOP FIRST
```

**用户体感是第一性事实，代码行为是待验证假设。**

用户说"不好用"就是真的不好用。不需要用户知道是哪一层、哪个文件、哪个字段坏了。

修复后，同一用户路径必须产生新的可观察证据，否则修复不成立。

---

## 核心原则

1. **体感即事实** — 用户描述的症状是 ground truth，不是需要被解释的错误
2. **代码是假设** — 在代码里看到什么，是假设，不是证据
3. **证据桥接体感与代码** — 两者之间需要可观察的证据，没有证据就不要动代码
4. **同一路径验证** — 修复后用同一反馈闭环验证，不能用不同的验证路径

---

## Feedback Ladder

从最底层可用的反馈信号开始。

### Level 1: 静态证据

- 源代码 / 类型定义 / schema / 配置
- git diff / 最近提交
- 调用点搜索
- 现有测试

**用于**：确认代码是否存在、版本是否正确、调用关系是否匹配

### Level 2: 运行时证据

- browser console logs
- backend / Tauri logs
- WebSocket 消息
- trace_id / request_id
- 持久化配置（操作前后对比）

**用于**：追踪数据在运行时实际经过的路径

### Level 3: 可重复证据

- 最小复现脚本
- 单元/集成/E2E 测试
- mock provider
- record/replay 场景
- 固定 input/output fixture

**用于**：建立自动化可重复的反馈信号

### Level 4: 人作为传感器

只要求用户提供可观察产物，不要求用户诊断原因。

Good:
- "请点击 Save 一次，贴出控制台错误信息"
- "出现 freeze 后截一张图"
- "按硬件按钮一次，贴出串口日志"

Bad:
- "哪个文件有问题？"
- "哪个字段缺失了？"
- "是前端还是后端坏了？"

**用于**：自动手段无法覆盖的环节

### Level 5: 硬件证据

- 串口日志 / 设备心跳
- 传感器状态 / 摄像头截图
- 硬件 loopback

**用于**：硬件集成场景，每一步定义 physical action → expected device signal → expected app event → expected log line → evidence artifact

---

## Product Flow First

Cozmio 的大部分问题不是孤立文件问题，是产品链路问题。

Debug 完整路径：

```
用户动作
  → UI handler
  → frontend state
  → Tauri command / WebSocket payload
  → backend handler
  → typed schema / persisted config
  → provider or service
  → response event
  → frontend state update
  → visible UI
  → trace / log / screenshot 证据
```

每一层都是边界。修代码不够 — 同一用户可见路径必须在修复后产生新的可观察证据。

---

## Default Debug Loop

```
1. 重述用户可见症状（不要解释，只复述）
2. 确定当前层可用的最短反馈闭环
3. 收集证据后再改逻辑
4. 定位第一个 actual ≠ expected 的边界
5. 在该边界修复，或追踪到源头修复
6. 用同一反馈闭环验证
7. 报告证据，不报告信心
```

**反馈不足时，先造反馈，不要先修代码。**

---

## Boundary Debugging

对于边界问题，检查边界两侧。

常见边界：

| 方向 | 边界 |
|------|------|
| UI | 事件 → frontend state |
| 前端 | frontend → Tauri command |
| 后端 | Tauri command → backend handler |
| 协议 | WebSocket client ↔ server |
| 数据 | 持久化 JSON → typed config |
| 模型 | model/provider → app state |
| 展示 | app state → visible UI |
| 硬件 | 硬件输入 → app event |

对每个边界检查：
- 实际发送的 payload 是什么？
- 接收方的 schema 是什么？
- 旧的持久化数据是否兼容新 schema？
- 所有调用点是否一致？
- 边界前后的 log 是什么？

---

## "Still Not Working" 处理

当用户说"还是不行"，当作新证据处理。

不要为上一轮修复辩护。

重新审视：
- 上一轮修复假设了什么？
- 什么观察与假设矛盾？
- 改动的代码真的被执行了吗？
- 是否有其他调用路径？
- 持久化状态是否还是旧的？
- 验证路径和用户路径是否一致？

然后从证据重新出发。

---

## Completion Report

修完后，用这个格式报告：

```
- Symptom: [用户可见症状]
- Feedback loop used: [用了哪层反馈信号]
- Evidence before fix: [修复前的证据]
- Boundary / Root cause: [哪个边界/哪里断的]
- Fix: [改了什么]
- Evidence after fix: [修复后的证据]
- Original path verified: [用户路径是否重新验证过]
- Remaining risk: [还有什么没覆盖的]
```

---

## 战术工具

在定位边界之后，按需使用：

- **`root-cause-tracing.md`** — 定位边界后，向后追踪数据来源找到源头
- **`defense-in-depth.md`** — 在源头修好后，在各层加防御验证让 bug 结构性不可能
- **`condition-based-waiting.md`** — 当需要等待某个状态时，用条件轮询替代任意 timeout
- **`find-polluter.sh`** — 二分定位测试污染的来源

---

## Related Skills

- **verification-before-completion** — 修完后验证，不跳步骤直接宣称成功
