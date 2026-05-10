# 真实信息获取 实施方案

> **智能执行体须知**：必需子技能——使用 `superpowers:subagent-driven-development`（推荐）或 `superpowers:executing-plans` 逐任务落地本方案。步骤使用复选框（`- [ ]`）语法进行跟踪。

**目标**：建立 Rust 原生的窗口信息捕获基础设施（截图 + 前台窗口元信息 + 顶层窗口列表）

**架构思路**：xcap 做截图，windows-rs 做 Win32 API 调用，serde 做 JSON 序列化。cozmio_core 封装核心库，cozmio_capture 提供 CLI 入口。

**技术栈**：Rust 1.75+, xcap 0.1, windows 0.58, serde, thiserror, anyhow

---

## 文件结构

```
cozmio/
├── Cargo.toml                    # Workspace 配置
├── cozmio_core/
│   ├── Cargo.toml
│   └── src/
│       ├── lib.rs               # 库入口，导出 public API
│       ├── error.rs             # CaptureError 错误类型
│       ├── monitor.rs           # 显示器信息
│       ├── screenshot.rs        # 截图功能
│       ├── window.rs            # 窗口信息捕获
│       └── types.rs             # 公共类型定义（Rect, WindowInfo 等）
│
└── cozmio_capture/
    ├── Cargo.toml
    └── src/
        └── main.rs              # CLI 入口
```

---

## Task 1：创建项目骨架

**涉及文件**：

- 创建：`cozmio/Cargo.toml`
- 创建：`cozmio/cozmio_core/Cargo.toml`
- 创建：`cozmio/cozmio_core/src/lib.rs`
- 创建：`cozmio/cozmio_capture/Cargo.toml`
- 创建：`cozmio/cozmio_capture/src/main.rs`

- [ ] **步骤1：创建 Workspace 配置**

```toml
# cozmio/Cargo.toml
[workspace]
resolver = "2"
members = ["cozmio_core", "cozmio_capture"]
```

- [ ] **步骤2：创建 cozmio_core 的 Cargo.toml**

```toml
# cozmio/cozmio_core/Cargo.toml
[package]
name = "cozmio_core"
version = "0.1.0"
edition = "2021"

[dependencies]
xcap = "0.1"
windows = { version = "0.58", features = [
    "Win32_Foundation",
    "Win32_UI_WindowsAndMessaging",
    "Win32_Graphics_Gdi",
    "Win32_System_Threading",
] }
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
thiserror = "2.0"
anyhow = "1.0"
```

- [ ] **步骤3：创建 cozmio_core/lib.rs**

```rust
// cozmio/cozmio_core/src/lib.rs
pub mod error;
pub mod monitor;
pub mod screenshot;
pub mod types;
pub mod window;

pub use error::CaptureError;
pub use monitor::MonitorInfo;
pub use screenshot::Screenshot;
pub use types::{Rect, WindowInfo};
pub use window::{get_all_windows, get_foreground_window, get_window_by_hwnd};
```

- [ ] **步骤4：创建 cozmio_capture 的 Cargo.toml**

```toml
# cozmio/cozmio_capture/Cargo.toml
[package]
name = "cozmio_capture"
version = "0.1.0"
edition = "2021"

[dependencies]
cozmio_core = { path = "../cozmio_core" }
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
```

- [ ] **步骤5：创建 cozmio_capture/main.rs**

```rust
// cozmio/cozmio_capture/src/main.rs
fn main() {
    println!("cozmio_capture ready");
}
```

- [ ] **步骤6：验证项目可编译**

执行命令：`cd cozmio && cargo build`
预期结果：编译成功，无错误

- [ ] **步骤7：提交代码**

```bash
cd cozmio && git add Cargo.toml cozmio_core/ cozmio_capture/
git commit -m "feat: create project skeleton with workspace structure"
```

---

## Task 2：定义类型和错误

**涉及文件**：

- 创建：`cozmio/cozmio_core/src/types.rs`
- 创建：`cozmio/cozmio_core/src/error.rs`

- [ ] **步骤1：编写 types.rs**

```rust
// cozmio/cozmio_core/src/types.rs
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct WindowInfo {
    pub hwnd: u64,
    pub title: String,
    pub process_name: String,
    pub process_id: u32,
    pub monitor_index: u32,
    pub rect: Rect,
    pub is_foreground: bool,
    pub is_visible: bool,
    pub z_order: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct MonitorInfo {
    pub index: u32,
    pub width: u32,
    pub height: u32,
    pub x: i32,
    pub y: i32,
    pub name: String,
}
```

- [ ] **步骤2：编写 error.rs**

```rust
// cozmio/cozmio_core/src/error.rs
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CaptureError {
    #[error("截图失败: {0}")]
    ScreenshotFailed(String),

    #[error("窗口获取失败: {0}")]
    WindowFailed(String),

    #[error("显示器 {0} 不存在")]
    MonitorNotFound(u32),

    #[error("Win32 API 调用失败: {0}")]
    Win32Error(String),

    #[error("编码失败: {0}")]
    EncodingError(String),
}
```

- [ ] **步骤3：验证类型定义**

执行命令：`cd cozmio && cargo check -p cozmio_core`
预期结果：编译成功，无错误

- [ ] **步骤4：提交代码**

```bash
cd cozmio && git add cozmio_core/src/types.rs cozmio_core/src/error.rs
git commit -m "feat(cozmio_core): add types and error definitions"
```

---

## Task 3：实现显示器信息获取

**涉及文件**：

- 创建：`cozmio/cozmio_core/src/monitor.rs`

- [ ] **步骤1：编写 monitor.rs**

```rust
// cozmio/cozmio_core/src/monitor.rs
use crate::error::CaptureError;
use crate::types::MonitorInfo;
use xcap::Monitor;

pub fn get_monitors() -> Result<Vec<MonitorInfo>, CaptureError> {
    let monitors = Monitor::all();

    monitors
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let x = m.x();
            let y = m.y();
            let width = m.width() as u32;
            let height = m.height() as u32;

            Ok(MonitorInfo {
                index: i as u32 + 1,
                width,
                height,
                x,
                y,
                name: format!("Monitor {}", i + 1),
            })
        })
        .collect()
}

pub fn get_monitor_by_index(index: u32) -> Result<Monitor, CaptureError> {
    let monitors = Monitor::all();
    let idx = index.saturating_sub(1) as usize;

    monitors
        .get(idx)
        .ok_or(CaptureError::MonitorNotFound(index))
        .map(|m| m.clone())
}
```

- [ ] **步骤2：更新 lib.rs 导出**

```rust
// cozmio/cozmio_core/src/lib.rs 添加
pub use monitor::{get_monitor_by_index, get_monitors};
```

- [ ] **步骤3：验证编译**

执行命令：`cd cozmio && cargo check -p cozmio_core`
预期结果：编译成功，无错误

- [ ] **步骤4：提交代码**

```bash
cd cozmio && git add cozmio_core/src/monitor.rs cozmio_core/src/lib.rs
git commit -m "feat(cozmio_core): add monitor enumeration"
```

---

## Task 4：实现截图功能

**涉及文件**：

- 创建：`cozmio/cozmio_core/src/screenshot.rs`

- [ ] **步骤1：编写 screenshot.rs**

```rust
// cozmio/cozmio_core/src/screenshot.rs
use crate::error::CaptureError;
use base64::{engine::general_purpose::STANDARD, Engine};
use std::io::Cursor;
use xcap::Monitor;

use crate::monitor::get_monitor_by_index;

#[derive(Debug, Clone)]
pub struct Screenshot {
    pub image_base64: String,
    pub monitor_index: u32,
    pub width: u32,
    pub height: u32,
    pub timestamp: i64,
}

impl Screenshot {
    pub fn capture(monitor_index: u32) -> Result<Self, CaptureError> {
        let monitor = get_monitor_by_index(monitor_index)?;

        let image = monitor
            .capture_image()
            .map_err(|e| CaptureError::ScreenshotFailed(e.to_string()))?;

        let mut buffer = Cursor::new(Vec::new());
        image
            .write_to(&mut buffer, ::image::ImageFormat::Png)
            .map_err(|e| CaptureError::EncodingError(e.to_string()))?;

        let image_base64 = STANDARD.encode(buffer.into_inner());
        let width = monitor.width() as u32;
        let height = monitor.height() as u32;
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;

        Ok(Screenshot {
            image_base64,
            monitor_index,
            width,
            height,
            timestamp,
        })
    }
}
```

- [ ] **步骤2：更新 lib.rs 导出**

```rust
// cozmio/cozmio_core/src/lib.rs 添加
pub use screenshot::Screenshot;
```

- [ ] **步骤3：更新 Cargo.toml 添加 base64 和 image**

```toml
# cozmio/cozmio_core/Cargo.toml
[dependencies]
base64 = "0.22"
image = "0.25"
```

- [ ] **步骤4：验证编译**

执行命令：`cd cozmio && cargo check -p cozmio_core`
预期结果：编译成功，无错误

- [ ] **步骤5：提交代码**

```bash
cd cozmio && git add cozmio_core/src/screenshot.rs cozmio_core/Cargo.toml cozmio_core/src/lib.rs
git commit -m "feat(cozmio_core): add screenshot capture with PNG output"
```

---

## Task 5：实现窗口信息获取

**涉及文件**：

- 创建：`cozmio/cozmio_core/src/window.rs`

- [ ] **步骤1：编写 window.rs**

```rust
// cozmio/cozmio_core/src/window.rs
use crate::error::CaptureError;
use crate::monitor::get_monitors;
use crate::types::{Rect, WindowInfo};
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{GetWindowRect, GetWindowRgn, HRGN};
use windows::Win32::System::Threading::{
    GetProcessId, OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetWindowLongPtrW, GetWindowTextW, GetWindowThreadProcessId,
    IsWindowVisible, GWL_STYLE, WS_CHILD, WS_VISIBLE,
};

fn wide_to_string(ptr: &[u16]) -> String {
    if ptr.is_empty() {
        return String::new();
    }
    let len = ptr.iter().position(|&c| c == 0).unwrap_or(ptr.len());
    OsString::from_wide(&ptr[..len])
        .to_string_lossy()
        .into_owned()
}

fn get_window_title(