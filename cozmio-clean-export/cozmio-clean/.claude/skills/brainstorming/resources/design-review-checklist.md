# Design Review Checklist

设计文档完成后、自批准前，必须执行以下检查：

## 1. 产品体验锁定检查

- [ ] 是否锁定了 Primary User Object？
- [ ] 是否描述了用户可见流程（5 步以内）？
- [ ] 是否定义了所有 Required UI States（empty/pending/running/completed/failed）？
- [ ] 是否有 Experience Acceptance 可验证标准？

## 2. Agent 边界检查

涉及 agent 行为时：
- [ ] 是否写明了 Model owns / Code owns / User owns / Executor owns / UI owns？
- [ ] 是否有禁止项被违反？

## 3. 技术方案检查

- [ ] 技术方案是否服务于产品体验，而不是反过来？
- [ ] 是否有技术对象冒充用户主对象？
- [ ] 数据流是否清晰（谁调用谁、数据从哪来到哪去）？

## 4. 一致性检查

- [ ] 设计文档与设计 spec 路径一致
- [ ] 没有 TBD/TODO/占位符
- [ ] 范围边界清晰，不会与现有功能冲突

## 5. 计划衔接检查

- [ ] 设计是否可以传递给 `writing-plans` 技能？
- [ ] 是否为计划阶段留下了足够的实现细节？
- [ ] 验证方式是否在设计中明确？

---

## 问题定位

若发现设计上存在问题，在设计文档中用以下格式标记：

```markdown
## Design Issues

| # | 问题描述 | 严重程度 | 建议修复 |
|---|---------|---------|---------|
| 1 | Primary User Object 未定义 | BLOCKER | 定义为 task session |
| 2 | 缺少 failed 状态定义 | NON-BLOCKER | 添加错误展示说明 |
```
