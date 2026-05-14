# Jetson 状态面板设计文档

**日期**：2026-05-14  
**状态**：已批准，待实现  
**产品类型**：传统软件实现型

---

## 1. 目标

在 Jetson Nano / Orin Nano 连接的 HDMI 显示器上，运行一个原生 Rust GUI 程序，实时展示 Cozmio Box Worker 的运行状态。纯展示，只读，无交互。

**成功标准**：Jetson 启动后，屏幕上自动显示状态面板，内容随 Worker 状态实时更新，无需人工操作。

---

## 2. 架构

### 2.1 整体结构

```
Windows 桌面端 (Tauri)
    │
    │  Relay Engine 协议 (已有，V2-V8)
    ▼
Relay Engine (Rust, 已有)
    │
    │  Box Worker 协议 (已有，TCP + protobuf)
    ▼
cozmio-box-worker  ←─── 新增：状态广播层
    │
    │  Unix domain socket  /tmp/cozmio-display.sock
    │  JSON 行协议（每行一个事件）
    ▼
cozmio-box-display  ←─── 新增：独立进程
    └── egui + eframe → HDMI 屏幕
```

### 2.2 两个进程，职责分离

| 进程 | 职责 | 不做什么 |
|------|------|---------|
| `cozmio-box-worker` | 连接 Relay、执行推理、广播状态事件 | 不碰 UI、不渲染 |
| `cozmio-box-display` | 订阅状态事件、渲染 egui 界面 | 不连接 Relay、不做推理 |

分离原因：Worker 是无头服务进程，不应依赖图形环境。Display 是纯展示进程，崩溃不影响推理。

---

## 3. IPC 协议

### 3.1 传输层

Unix domain socket，路径 `/tmp/cozmio-display.sock`。

- Worker 作为 server，监听此 socket
- Display 作为 client，连接后持续读取
- 连接断开后 Display 自动重连（指数退避，最大 10s）

选择 Unix socket 而非 TCP 的原因：本地进程通信，无需端口管理，权限更简单。

### 3.2 消息格式

每条消息是一行 JSON，以 `\n` 结尾：

```json
{"type": "worker_status", "ts": 1716000000, "status": "online", "registration_id": 42}
{"type": "model_status", "ts": 1716000001, "model_name": "qwen3-vl:4b", "runtime_status": "ready"}
{"type": "inference_start", "ts": 1716000010, "request_id": "abc123", "context_preview": "VS Code - main.rs"}
{"type": "inference_done", "ts": 1716000085, "request_id": "abc123", "success": true, "duration_ms": 74200, "output_preview": "CONTINUE: 用户正在编写 Rust 代码..."}
{"type": "inference_error", "ts": 1716000086, "request_id": "abc123", "error": "timeout"}
{"type": "heartbeat", "ts": 1716000120}
```

### 3.3 事件类型

| 事件 | 触发时机 | 关键字段 |
|------|---------|---------|
| `worker_status` | Worker 状态变化时 | `status`: disconnected/connecting/registering/online/error |
| `model_status` | 模型加载状态变化时 | `model_name`, `runtime_status`: uninitialized/loading/ready/busy/error |
| `inference_start` | 收到推理请求时 | `request_id`, `context_preview`（前 60 字符） |
| `inference_done` | 推理完成时 | `request_id`, `success`, `duration_ms`, `output_preview`（前 80 字符） |
| `inference_error` | 推理失败时 | `request_id`, `error` |
| `heartbeat` | 每 30 秒 | 仅时间戳，用于 Display 检测 Worker 存活 |

`context_preview` 和 `output_preview` 只取前 N 字符，避免大字符串通过 IPC 传输。

---

## 4. Worker 侧改动

### 4.1 新增模块：`display_broadcaster.rs`

```
cozmio-box-worker/src/
├── display_broadcaster.rs  ← 新增
├── worker.rs               ← 修改：在关键路径插入广播调用
└── ...
```

`DisplayBroadcaster` 职责：
- 启动时创建并监听 Unix socket
- 维护当前连接的 Display client（最多 1 个）
- 提供 `broadcast(event: DisplayEvent)` 方法
- 发送失败时静默忽略（Display 不在线不影响 Worker）

### 4.2 worker.rs 插入点

| 位置 | 广播事件 |
|------|---------|
| `connect()` 中 `set_status(Online)` 后 | `worker_status` |
| `handle_inference_request()` 开始时 | `inference_start` |
| `handle_inference_request()` 成功返回时 | `inference_done` |
| `handle_inference_request()` 失败时 | `inference_error` |
| 心跳循环中（已有 `heartbeat.rs`） | `heartbeat` |

广播调用是 fire-and-forget，不阻塞推理主路径。

---

## 5. Display 进程

### 5.1 新 crate：`cozmio-box-display`

```
cozmio/
├── cozmio-box-worker/
├── cozmio-box-display/   ← 新增 crate
│   ├── Cargo.toml
│   └── src/
│       ├── main.rs
│       ├── ipc_client.rs   ← Unix socket 客户端，重连逻辑
│       ├── state.rs        ← 共享状态结构体
│       └── ui.rs           ← egui 渲染逻辑
```

### 5.2 状态结构体

```rust
pub struct DisplayState {
    pub worker_status: WorkerStatus,       // online/offline/connecting
    pub model_name: String,                // "qwen3-vl:4b" 或 "未加载"
    pub model_runtime_status: String,      // ready/busy/error
    pub current_request_id: Option<String>,
    pub current_context_preview: String,   // 正在推理的上下文摘要
    pub last_output_preview: String,       // 最近一次输出摘要
    pub last_inference_duration_ms: u64,
    pub last_inference_success: bool,
    pub last_event_ts: i64,                // 最近事件时间戳
    pub display_connected: bool,           // IPC 连接状态
}
```

### 5.3 UI 布局

全屏，深色背景（与 Cozmio 暖色调风格一致但适合长时间展示）。

```
┌─────────────────────────────────────────────────────┐
│  COZMIO BOX                              ● ONLINE   │  ← 标题栏 + 连接状态
├─────────────────────────────────────────────────────┤
│  模型                                               │
│  qwen3-vl:4b                    ● READY             │  ← 模型状态
├─────────────────────────────────────────────────────┤
│  当前任务                                           │
│  ┌─────────────────────────────────────────────┐   │
│  │  正在推理...                                 │   │  ← 推理中时显示动画
│  │  VS Code - main.rs                          │   │
│  └─────────────────────────────────────────────┘   │
├─────────────────────────────────────────────────────┤
│  最近输出                                           │
│  CONTINUE: 用户正在编写 Rust 代码，专注状态...      │  ← 最近一次输出
│  耗时 74.2s  ✓ 成功                                │
├─────────────────────────────────────────────────────┤
│  最近更新: 14:32:05                                 │  ← 底部时间戳
└─────────────────────────────────────────────────────┘
```

状态颜色：
- `●` 绿色 = online/ready/success
- `●` 黄色 = connecting/loading/busy
- `●` 红色 = error/disconnected

### 5.4 渲染循环

- eframe 以 2 FPS 刷新（状态面板不需要高帧率，降低 Jetson CPU 占用）
- IPC 读取在独立线程，通过 `Arc<Mutex<DisplayState>>` 与渲染线程共享状态
- Worker 超过 60 秒无心跳，显示 "连接超时" 警告

---

## 6. 依赖

### cozmio-box-display/Cargo.toml 新增依赖

```toml
[dependencies]
eframe = { version = "0.27", default-features = false, features = ["default_fonts"] }
egui = "0.27"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
log = "0.4"
env_logger = "0.11"
```

egui 选择原因：
- 纯 Rust，ARM64 交叉编译无额外依赖
- 支持 Wayland（Jetson JetPack 6 默认 Wayland）和 X11
- 无需系统 GTK/Qt 库

### cozmio-box-worker/Cargo.toml 新增依赖

```toml
serde_json = "1"   # 已有 serde，补充 serde_json
```

---

## 7. 部署

### 7.1 Jetson 上的进程管理

两个 systemd 服务：

```
cozmio-box-worker.service   ← 已有（或计划中）
cozmio-box-display.service  ← 新增
```

`cozmio-box-display.service` 依赖 `cozmio-box-worker.service`，但 Worker 不依赖 Display（Display 崩溃不影响推理）。

Display 服务需要设置 `DISPLAY` 或 `WAYLAND_DISPLAY` 环境变量，以便 eframe 找到图形输出。

### 7.2 交叉编译

目标三元组：`aarch64-unknown-linux-gnu`

```bash
cargo build --release --target aarch64-unknown-linux-gnu -p cozmio-box-display
cargo build --release --target aarch64-unknown-linux-gnu -p cozmio-box-worker
```

需要安装 `gcc-aarch64-linux-gnu` 交叉编译工具链。

---

## 8. 错误处理

| 场景 | 处理方式 |
|------|---------|
| Display 未启动 | Worker 广播失败静默忽略，不影响推理 |
| Worker 未启动 | Display 显示 "等待连接..." 并持续重连 |
| IPC 连接断开 | Display 自动重连，重连期间显示 "重新连接中..." |
| Worker 心跳超时（>60s） | Display 显示 "连接超时" 警告 |
| egui 渲染错误 | Display 进程崩溃，systemd 自动重启 |

---

## 9. 验证标准

| 验证项 | 方法 |
|--------|------|
| Worker 广播不阻塞推理 | 对比有/无 Display 连接时的推理延迟，差异 < 5ms |
| Display 正确渲染状态 | 截图对比：Worker 状态变化后 Display 在 1s 内更新 |
| 重连机制 | 手动 kill Display 进程，确认自动重启后状态恢复 |
| ARM64 编译 | `cargo build --target aarch64-unknown-linux-gnu` 无错误 |
| 心跳超时检测 | 停止 Worker，确认 Display 在 60s 后显示超时警告 |

---

## 10. 范围边界

**本次实现包含：**
- `display_broadcaster.rs` 模块
- `cozmio-box-display` crate（IPC 客户端 + egui UI）
- Worker 侧广播插入点
- systemd 服务文件模板

**本次不包含：**
- 触摸屏交互（只读展示）
- 历史记录滚动
- 多语言切换
- 远程访问 Display（不通过网络暴露）
