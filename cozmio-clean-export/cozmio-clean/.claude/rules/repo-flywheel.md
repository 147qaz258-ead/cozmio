# Repository Flywheel

仓库是连续性的来源。

Claude 不应只依赖记忆。每个实质性工作 session 应留下：
- 代码变更
- 验证证据
- 功能状态更新
- 下一 session 交接

## 飞轮文件

| 文件 | 用途 |
|------|------|
| `claude-progress.txt` | 当前焦点、剩余问题、下一步 |
| `feature_list.json` | 所有功能的状态（JSON，不可随意重写）|
| `verification/last_verification.json` | 最近验证结果 |

## Session 开始

1. 读 `claude-progress.txt`
2. 读 `feature_list.json`
3. 检查 git history
4. 选一个活跃的 failing/incomplete feature

## Session 结束

1. 运行验证
2. 更新 `feature_list.json`
3. 更新 `claude-progress.txt`
4. 确保仓库处于可解释的干净状态

## 原则

- 一次只做一件主要的事
- 优先小而验证过的增量，不做大而未完成的重构
- 失败状态必须保留，不被话术抹平