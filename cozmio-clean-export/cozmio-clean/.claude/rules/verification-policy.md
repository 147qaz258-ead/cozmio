# Verification Policy

任务完成必须有验证证据。

## 有效证据

- 自动化脚本通过
- UI automation 通过
- 固定样本评估通过
- 明确的人工验证说明（带剩余风险说明）

## 失败规则

```
输出包含 [ERROR] → 失败
无法验证 → 不是 pass
部分自动化 → 必须说明未覆盖区域
没有验证支撑 → 不能标记为 pass
```

## 完成条件

任务被视为完成仅当：
1. 相关验证命令已运行
2. 结果记录在 verification/last_verification.json
3. feature_list.json 反映实际状态
4. claude-progress.txt 包含下一 session 交接

## ERROR = FAIL

模型输出包含 `[ERROR]` 前缀 = 任务失败。

这不是"警告"，不是"部分通过"，是**失败**。

检查类型不能替代检查内容：
- `assert isinstance(result, str)` 对 `[ERROR] Ollama 502` 也返回 True
- 但这不代表任务通过了