# Cozmio 智能体网络市场与 Pebble D1 硬件众筹设计规格说明书

日期：2026-06-04

本文档定义了 Cozmio 去中心化 Agent 应用网络商城（网页端）与 Pebble D1 硬件众筹互动页面的详细规格设计，用于指导接下来的开发。

---

## 1. 核心判断

* **定位**：Cozmio 网页端（cozmio.net）是“Cozmio 节点网络的公网门户与协作分发中继 (Hub)”。
* **去中心化应用商城定位**：网页端为无状态客户端（Stateless Local-First），不存储任何隐私数据。节点连通通过本地 WebView 零配桥接或本地 CORS 端口探针实现，协作通过已有的 `relay-client`/`relay-engine` 将任务派发给网络上的外部高算力节点（Remote Worker Nodes），并在本地工作树落地 Git Diff。
* **硬件众筹定位**：提供高水准的画报级 Pebble D1 展示，并通过“Pebble 硬件虚拟交互沙箱”让用户亲身体验物理实体标记与本地桌面 Agent 协同的完整闭环，通过 waitlist API 进行真实的订阅预定。

---

## 2. 反偏航结论

1. **去中心化免除语义硬编码**：网页端和外部 Agent 通信仅暴露 Capability Roots 范围（world/、memory/、workspace/、skills/）和底层的 `read`/`grep`/`glob`/`write` 工具。代码不做多余的语义过滤。
2. **本地发现与WebView桥接**：规避了用户需要手动生成并粘贴 API Token 的繁琐交互，避免因配置门槛高导致功能流于摆设。在桌面端内使用 WebView 自动连通，在外部浏览器使用局域网自动端口探针。
3. **真实的任务派发与 Diff 落地**：保证了连接之后能产生真正的“生产力价值”（如将复杂的代码重构委派给高配 Agent 节点计算并返回 Diff 写入本地工作树），而不是空洞的 UI 状态显示。

---

## 3. 推荐形状

* **网页端架构**：静态导出（`output: "export"`）的 React 前端，搭配轻量的 API 路由（用于众筹的 waitlist 预定）。
* **协作形状**：P2P 协作模型。本地 Node 作为发起端，外部 Verified Agent 作为任务承接端，网页作为发现界面和交互媒介。

---

## 4. 上下文入口

* **本地桥接**：桌面端 WebView 自动向网页端注入本地 Endpoint 和 Token。
* **技能同步路径**：网页端市场一键“下载/同步”技能 Markdown 文件，写入到本地 Node 的 `memory/skills/` 目录下。

---

## 5. 工具边界

外界 Agent（如 `claudecode`）通过本市场生成的桥接配置，能够安全受限地调用本地 Node 的四大核心工具：
* `read`：读取 ocr 帧、窗口焦点轨迹。
* `grep`：检索特定文本事实。
* `glob`：检索特定文件集。
* `write`：本地工作树中执行代码修改。

---

## 6. 模型自维护方式

* 用户在市场中可下载 YAML 属性规范定义的 Markdown 技能包。
* 桌面端 Recall Agent 和 Curator 能够自动扫描并加载本地 `memory/skills/` 下同步进来的新技能，实现技能集的自维护。

---

## 7. 验证场景

### 场景 A：无缝自动发现联调
* **输入**：用户打开桌面端并在 App 内点击“Agent 市场”。
* **合格**：
  - 网页接收到 WebView 注入，或前端静默 fetch `localhost:3001` 成功。
  - 右上角指示灯瞬间变绿，显示 `Connected to Desktop Node` 并展现 CPU/RAM 负荷。

### 场景 B：外部节点重构任务派发与 Git 落地
* **输入**：用户雇用市场的重构 Agent，并指派重构本机的某个文件。
* **合格**：
  - 本地 Node 桥接发送代码，远程节点处理后回传 Diff。
  - 用户本地 Git 树侦测到修改，产生合规的 Diff。

---

## 8. 不做什么

* **不托管用户隐私**：不存储用户的 Screen Memory 和 Gold Memory 副本在云端。
* **不替模型做语义判断**：商城不对 Skill 的实际语义合理性在代码层做过滤，全凭模型加载后自行解释执行。
* **不搞区块链代币**：去中心化指物理节点分布式计算和 P2P 数据流转，不涉及任何 Web3 代币或链上交易。

---

## 9. 需要用户确认的问题

* **演示用大模型 API Token**：在线体验沙箱 (Playground) 是否直接调用云端后端的共享 OpenAI/Gemini 接口（用我们的开发 key）？（确认：是的，无需用户配置）。

---

## 10. Success Picture (成功画面)

### 主路径：Agent 市场一键安装与协作
1. 用户在 Cozmio 桌面端内置浏览器中打开 **“Agent 市场”** 标签页。
2. 页面右上角瞬间亮起绿色闪烁光环，显示 `My Desktop Node 已连通`，并列出本地 `tree_index` 节点数和 5 个挂载工具。
3. 用户在市场中选择一个 `Rust Expert Agent`，点击 **“安装到我的 Desktop Node”**。
4. 网页向 `localhost:3001` 发出 POST 请求，本地 `memory/skills/` 瞬间生成了 `rust-expert.md` 技能文件。桌面端 Agent 自动掌握了该技能。

### 边界场景：Pebble 硬件虚拟交互沙箱
1. 用户访问 `/hardware` 众筹页面，页面展现 Pebble D1 圆角鹅卵石 3D 高清效果。
2. 用户在“虚拟 Pebble D1 体验区”双击虚拟主按键。
3. 网页前端联动本地 Node 并即时弹起 Timeline 事件：`19:05:32 [Pebble 双击] - 触发开始标记`。
4. 用户输入 Email 点击“参与众筹预定”，系统录入云端数据库，页面显示“您已成功预订 Pebble D1”。

---

## 11. Reframing 讨论记录

* **放弃的 framing 1**：静态 Prompts 卡片展示集市（太简陋，无实际价值，无法体现 OS 质感）。
* **放弃的 framing 2**：繁重的中央托管多 Agent 协作中心（涉及庞大的云端鉴权与用户数据上传，破坏隐私且不易维护）。
* **最终选定的 framing**：**无状态本地优先网关 (Stateless Local-First Gateway)**。网页端作为中介与技能同步分发点，协同工作由本地 Node 与外部 Verified Node 之间 P2P 直连完成，硬件众筹提供虚拟 Pebble 沙箱互动。

---

## 12. 硬件概念图资源

以下为本次众筹页面预订冻结的 Pebble D1 概念设计渲染图：

### 12.1 Pebble D1 圆角鹅卵石单体特写
![Pebble D1 Single Close Up](/images/pebble_d1_single.png)
*注：展示滑动物理隐私拨键、圆形主交互键及琥珀色呼吸灯。*

### 12.2 佩戴与 lifestyle 场景图
![Pebble D1 Wearable Lifestyle](/images/pebble_d1_wearable.png)
*注：磁吸或夹在深色 techwear 领口，体现低存在感与时尚随身事实记录属性。*

### 12.3 磁吸充电底座场景图
![Pebble D1 Charging Dock](/images/pebble_d1_dock.png)
*注：在整洁桌面上 slots 进底座，体现扩展触点的实用性。*

---

## 13. 现代 Web 平台技术设计契约 (Modern Web Platform Design)

本页面（包含硬件众筹与 Agent 市场）将严格遵循现代 Web 平台最佳实践，规避冗余的 JS 逻辑，并采用原生现代 API 实现顺滑、可访问和高性能的表现：

### 13.1 动画与入场过渡 (Entry & Exit Transitions)
* **技术实现**：使用 CSS `@starting-style` 和 `transition-behavior: allow-discrete`。
* **应用场景**：在硬件众筹的虚拟 Timeline 中，新增的事件节点（例如 `[Pebble 双击] - 事实采集开启`）在插入 DOM 时，将触发纯 CSS 控制的平滑入场渐显和位移，不再依赖任何第三方重型动画库。
* **示例代码**：
  ```css
  .timeline-item {
    transition: opacity 0.4s ease, transform 0.4s cubic-bezier(0.34, 1.56, 0.64, 1);
    opacity: 1;
    transform: translateY(0);
  }
  @starting-style {
    .timeline-item {
      opacity: 0;
      transform: translateY(12px);
    }
  }
  ```

### 13.2 交互友好与表单响应 (Forms & Validation)
* **表单反馈延迟**：采用 `:user-invalid` 伪类，确保众筹邮箱输入框仅在用户开始交互并“失焦”后才呈现报错红色边框，防止一加载即产生报错提示的挫败感。
* **自适应字段**：使用 `field-sizing: content` 属性用于众筹详情建议输入框，使其高度自动配合内容无缝收展。

### 13.3 颜色空间与视觉层次 (Color Schemes)
* **色彩声明**：众筹页面全局标记 `color-scheme: dark` 告知浏览器渲染深色默认滚动条，并结合 `scrollbar-color` 自定义滚动条风格。
* **精准色彩**：主视觉和高光流边采用 `oklch()` 现代色彩空间配置，实现高纯度的呼吸高光效果，视觉质感更加饱满。

### 13.4 容器响应式适配 (Container Queries)
* **内部适配**：Agent 卡片和硬件虚拟面板均在内部使用 `@container (min-width: ...)` 容器查询，而非视口 `@media` 查询。这保证了在 Cozmio 桌面端小面板、侧边栏嵌入或宽屏下都能呈现无懈可击的完美排版。
