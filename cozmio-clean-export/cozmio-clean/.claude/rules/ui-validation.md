# UI Validation

桌面 UI 验证有四层。

## Layer 1: Build and Launch

应用可以启动，没有构建/运行错误。

**自动化**：是（cargo build + launch check）

---

## Layer 2: DOM or State Check

预期组件、按钮、状态、文本存在。

**自动化**：部分（UI automation 可检查可见元素）

---

## Layer 3: Interaction Check

用户交互能正确改变可见状态。

**自动化**：部分（UI automation 可模拟点击）

---

## Layer 4: Human Experience

动画、时序、感觉、终端风格、真实用户体验。

**自动化**：否（需要人工审查）

---

## 验证脚本

- `verification/verify_ui.ps1` - 覆盖 Layer 1-3
- `verification/desktop_behavior_test.ps1` - 覆盖 Layer 2-3

## 报告要求

明确区分：
- 脚本通过（Layer 1-3 自动化）
- 可见行为通过（Layer 4 人工检查）
- 未覆盖区域（必须说明）