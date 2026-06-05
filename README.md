# Cozmio

> **本地优先、隐私保障的主动式桌面 AI 智能体 (Agent OS)**

Cozmio 是面向真实任务现场的连续状态层与 Agent 操作系统。与传统的单向对话或简单的录屏检索软件不同，Cozmio 能够以 1Hz 的频率观察用户当前所处的桌面状态，并在推理记忆层中自主合成“用户在做什么、刚才发生了什么”，在您需要帮助时主动伸出援手。

---

[![Rust](https://img.shields.io/badge/Language-Rust-orange.svg?style=flat-square&logo=rust)](https://www.rust-lang.org/)
[![Tauri](https://img.shields.io/badge/Framework-Tauri_v2-blue.svg?style=flat-square&logo=tauri)](https://tauri.app/)
[![Next.js](https://img.shields.io/badge/Web-Next.js-black.svg?style=flat-square&logo=nextdotjs)](https://nextjs.org/)
[![License](https://img.shields.io/badge/License-MIT-green.svg?style=flat-square)](LICENSE)

![Cozmio Desktop Hero](./web/public/images/cozmio/desktop-node-hero.png)

---

## 💡 核心亮点

* 🖥️ **全景屏幕记忆 (Screen Memory)**: 本地 1Hz 屏幕 OCR 与视频帧滚动捕获，使用轻量 PaddleOCR 模型，数据完全离线保存在本地 SQLite 中，绝对隐私安全。
* 🧠 **推理与记忆闭轮 (Recall & Curator)**: 
  * **Recall Agent** 基于 ReAct 框架，通过 4 工具在本地世界（World）与长期记忆（Memory）中进行高精度查证与引用。
  * **Memory Curator** 在后台进行 Sleep-Dream 飞轮式自动消化整理，提炼 lessons 与 procedures，解决模型长上下文过载。
* ⚖️ **本地算力协调器 (Model Call Coordinator)**: 专为本地单卡 Ollama 推理队列优化。自动管理并发 permit 抢占，防止后台记忆消化与前端聊天请求发生资源碰撞。
* 🔌 **软硬一体化拓展 (Pebble Wearable)**: 已打通基于 ESP32-S3 的 **Cozmio Pebble D1** 硬件底座与可穿戴设备。支持离线音频采集、SD 卡持久化及无线 WiFi 自动同步。

---

## 🎨 真实运行截图与硬件

| 智能体对话面板 (Tauri Panel) | 可穿戴设备集成 (Pebble D1) |
| :---: | :---: |
| ![Dialog Panel](./web/public/images/cozmio/desktop-node-panel.png) | ![Pebble Wearable](./web/public/images/pebble_d1_wearable.png) |

| 桌面端实时工作台 (Live Workbench) |
| :---: |
| ![Live Workbench](./verification/cozmio_live_workbench.png) |

---

## 🏗️ 架构与数据元设计

Cozmio 采用规范的**四层系统栈**，确保各层职责自治且数据单向流转：

```mermaid
graph TD
    A[入口层: Tauri Chat Panel / Sessions / Settings] --> B[决策/触发层: Autonomy / Main Loop / Notifications]
    B --> C[推理/记忆层: Recall Agent / Curator / Coordinator]
    C --> D[信息获取层: Fact Stream / Screen Memory / Agent Query API]
    style A fill:#f9f,stroke:#333,stroke-width:2px
    style C fill:#bbf,stroke:#333,stroke-width:2px
    style D fill:#bfb,stroke:#333,stroke-width:2px
```

### Bronze / Silver / Gold 三层数据流
为确保语义解释权属于 Agent，而不是由硬编码的判定规则截断，Cozmio 贯彻了严格的三层数据模型：
1. **Bronze (原始世界)**: append-only 的屏幕 OCR、视频帧、焦点轨。绝不可修改，即便下游崩溃也可完全重构。
2. **Silver (机械派生)**: 从 Bronze 生成的只读视图、索引及关联信息（如 `world/current.md`）。**只允许重排或关联，禁止任何语义过滤**。
3. **Gold (模型消费)**: 工具调用现场由模型进行事实合成，不在本地数据库做多余的语义标签存储，杜绝幻觉。

---

## 🚀 快速开始

### 桌面端客户端 (Windows / macOS)
如果您需要本地编译或以开发模式启动桌面客户端：

1. **进入 src-tauri 文件夹**：
   ```bash
   cd cozmio/src-tauri
   ```
2. **安装 Node 依赖**：
   ```bash
   npm install
   ```
3. **启动开发模式**：
   ```bash
   npm run tauri dev
   ```
4. **编译正式 Release 安装包**：
   ```bash
   npx tauri build
   ```
   *编译成功后，将在 `target/release/bundle/msi/` (Windows) 目录下生成安装程序。*

### 官方网站与后台网站 (Next.js)
官方产品前台及 API 网关：

```bash
cd web
npm install
npm run dev
```

---

## 📄 许可证

本项目基于 [MIT License](LICENSE) 许可开源。