//! Memory System Contract.
//!
//! Generates the memory/README.md file that defines the system-Agent contract.
//! The contract clarifies which files are agent-maintained, user-maintained,
//! or collaboratively maintained.

use std::path::Path;

const MEMORY_CONTRACT: &str = r#"# Memory System Contract

本目录是 Cozmio Agent 的记忆空间。系统与 Agent 的分工边界如下：

## 文件分工

### Agent 自维护
- `identity.md` — Agent 自我认知和角色定义（系统初始创建，Agent 可重写）
- `working.md` — Agent 工作记忆（Agent 自行写入和更新，每条带时间戳）

### 用户维护
- `USER.md` — 用户偏好、习惯、明确拒绝的方向（用户主导，Agent 可参考但不可擅自修改）

### 模型+用户协作
- `workflow.md` — 协作模式和重复流程（模型记录，用户可校正）
- `project.md` — 项目背景信息（模型提取，用户可补充）
- `world.md` — 长期环境笔记（模型记录事实，用户可校正）

## 数据边界

### 允许记录
- 用户明确说的话
- 屏幕上的可见文本（OCR）
- 用户操作路径（world/days/）
- 工具调用结果
- 技术选型、项目结构等可观察事实
- 时间戳、文件路径、ID、计数、分数

### 禁止推断
- 用户"意图"、"重要性"、"紧急性"、"任务阶段"
- 用户"是否专注"、"是否卡住"、"工作节奏"
- 任何未明确表达的语义标签

## 记录格式

工作记忆条目格式：
```
[created: YYYY-MM-DD] 记录内容
[touched: YYYY-MM-DD] 记录内容
```

事实记录不带解释性前缀。模型不确定是否值得记时，宁可不记。

## 维护时机

| 触发 | 执行者 |
|------|--------|
| 用户说"记住 X" | 主 Agent（运行中） |
| 每轮结束后 | 子 Agent（后台） |
| 超预算时 | 系统注入 maintenance-opportunity |
| 会话结束 | 子 Agent |

---

此契约由系统生成，Agent 读取并遵守。用户可修改 USER.md 和校正其他文件，但不应删除 identity.md。
"#;

/// Create memory/README.md if missing.
///
/// The contract file defines system-Agent boundaries and does not
/// change across sessions. User can read it to understand memory structure.
pub fn create_memory_contract(data_dir: &Path) -> Result<(), String> {
    let contract_path = data_dir.join("memory").join("README.md");
    if contract_path.exists() {
        return Ok(());
    }

    if let Some(parent) = contract_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("create parent for memory/README.md failed: {e}"))?;
    }

    atomic_write(&contract_path, MEMORY_CONTRACT.as_bytes())?;
    log::info!(
        "[memory_contract] created memory/README.md at {}",
        contract_path.display()
    );
    Ok(())
}

/// Atomic write: write to a .tmp sibling, then rename.
fn atomic_write(path: &Path, content: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, content)
        .map_err(|e| format!("write tmp {} failed: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path)
        .map_err(|e| format!("rename {} -> {} failed: {e}", tmp.display(), path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_data_dir() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn fresh_dir_creates_memory_contract() {
        let dir = temp_data_dir();
        let data_dir = dir.path();

        create_memory_contract(data_dir).unwrap();

        let contract_path = data_dir.join("memory").join("README.md");
        assert!(contract_path.exists());

        let content = std::fs::read_to_string(&contract_path).unwrap();
        assert!(content.contains("Memory System Contract"));
        assert!(content.contains("Agent 自维护"));
        assert!(content.contains("用户维护"));
        assert!(content.contains("禁止推断"));
    }

    #[test]
    fn existing_contract_is_not_overwritten() {
        let dir = temp_data_dir();
        let data_dir = dir.path();

        // Pre-create a custom contract
        let contract_path = data_dir.join("memory").join("README.md");
        std::fs::create_dir_all(contract_path.parent().unwrap()).unwrap();
        std::fs::write(&contract_path, "# Custom Contract\n\nUser version.\n").unwrap();

        create_memory_contract(data_dir).unwrap();

        let content = std::fs::read_to_string(&contract_path).unwrap();
        assert!(content.contains("Custom Contract"));
        assert!(!content.contains("Memory System Contract"));
    }

    #[test]
    fn contract_lists_forbidden_fields() {
        assert!(MEMORY_CONTRACT.contains("意图"));
        assert!(MEMORY_CONTRACT.contains("重要性"));
        assert!(MEMORY_CONTRACT.contains("紧急性"));
        assert!(MEMORY_CONTRACT.contains("任务阶段"));
    }

    #[test]
    fn contract_lists_allowed_records() {
        assert!(MEMORY_CONTRACT.contains("用户明确说的话"));
        assert!(MEMORY_CONTRACT.contains("屏幕上的可见文本"));
        assert!(MEMORY_CONTRACT.contains("时间戳"));
        assert!(MEMORY_CONTRACT.contains("文件路径"));
    }

    #[test]
    fn bootstrap_is_idempotent() {
        let dir = temp_data_dir();
        let data_dir = dir.path();

        create_memory_contract(data_dir).unwrap();
        create_memory_contract(data_dir).unwrap();

        let contract_path = data_dir.join("memory").join("README.md");
        let content = std::fs::read_to_string(&contract_path).unwrap();
        assert_eq!(content, MEMORY_CONTRACT);
    }
}
