# Cozmio Box 硬件独立自洽实施计划

Date: 2026-05-17
Status: decision-complete Tier 2 plan
Scope: 让 Pi 在断开桌面端的情况下，**display + relay + worker** 三个进程在板上自洽运行；不再依赖任何桌面机器存在或可达
Spec input: 用户 2026-05-17 对话明确两条约束 — (a) 不能将就在桌面端做，必须硬件；(b) 后续会升级硬件，本计划必须保持"换硬件只改配置不改代码"的可移植性

---

## Flywheel context

- `claude-progress.txt`：存在；最新条目记录 PROMPT-PERSONA-REWRITE 完成；Box Display 在 Pi 3B+ 上以 chromium kiosk 跑 200 OK，但 worker 未部署，主页四个状态都是 offline。
- `feature_list.json`：存在；`BOX-DISPLAY` 条目已是"在真机跑"，但 box-worker 显式未部署。
- `verification/last_verification.json`：是 PROMPT-PERSONA-REWRITE 的 pass 记录，与 box 链路无关。
- 上游 spec：无单独 spec；本计划基于 user 对话直接锁定，并把 Pi 3B+ 1GB 的硬件天花板作为 Current Truth 一部分。

---

## Current Truth

### 本机仓库脏文件

`git status` 已有以下与 Box 无关的脏文件，本计划不得触碰：

- `cozmio/cozmio-box-display/static/components/StatusPanel.js`
- `cozmio/cozmio-box-display/static/main.js`
- `cozmio/cozmio-box-display/static/styles.css`（昨日 clamp 改造）
- `cozmio/src-tauri/src/memory_consolidation.rs`
- `cozmio/src-tauri/src/memory_protocol.rs`
- `cozmio/src-tauri/src/model_client.rs`
- `web/**`（多个文件）
- `claude-progress.txt`、`verification/last_verification.json`

本计划只改：

- Pi 上的二进制 / 配置 / systemd unit
- 仓库内 `cozmio/cozmio-box-worker/deployment/`（新建）
- 仓库内 `cozmio/relay-engine/deployment/`（新建）
- 飞轮文件（claude-progress / feature_list / verification）

不改 web、不改 src-tauri、不改 cozmio-box-display 源代码。

### Pi 真机状态（2026-05-17 02:06 现场）

```
Hardware       : BCM2837 (Raspberry Pi 3 Model B Plus Rev 1.3)
arch           : armv7l (4 cores)
RAM total      : 921 MB
RAM free       : 113 MB
RAM available  : 615 MB (含 buff/cache 568 MB 可回收)
Swap           : 1024 MB on SD card (dphys-swapfile CONF_SWAPSIZE=1024)
Disk root      : 15 GB used 13 GB / free 1.5 GB
build-essential: ✅ 已安装
cmake          : ❌ 未安装
ccache         : ❌ 未安装
llama-server   : ❌ 未安装
```

进程内存占用 baseline（kiosk 跑 chromium 时）：

```
chromium-browser (主)     ~180 MB RSS
chromium renderer         ~125 MB RSS
chromium gpu-process      ~ 92 MB RSS
chromium utility          ~ 70 MB RSS（network + storage 共计）
fcitx-qimpanel            ~ 60 MB RSS    ← 中文输入法，kiosk 用不上
Xorg                      ~ 45 MB RSS
其他 LXDE 残留            ~ 60 MB RSS
                          --------
                          ~600 MB RSS 占用
                          剩余 ~321 MB 给后续进程
```

### 已部署 / 未部署清单

```
/opt/cozmio/bin/box-display          ✅ 在跑 (PID via systemd cozmio-box-display.service)
/opt/cozmio/bin/cozmio-kiosk.sh      ✅ 在跑 (LXDE autostart → chromium kiosk)
/opt/cozmio/bin/box-worker           ❌ 不存在
/opt/cozmio/bin/relay-engine         ❌ 不存在
/opt/cozmio/config/box-worker.toml   ❌ 不存在
/opt/cozmio/config/box-model.toml    ❌ 不存在
/opt/cozmio/models/                  ✅ 空目录
/etc/systemd/system/cozmio-box-display.service       ✅ 存在
/etc/systemd/system/cozmio-relay-engine.service      ❌ 不存在
/etc/systemd/system/cozmio-box-worker.service        ❌ 不存在
```

### 代码层关键事实（从仓库验证）

- `cozmio/cozmio-box-worker/src/worker.rs:70` — `TcpStream::connect(&self.config.relay_addr)`，worker 走 TCP 连 relay。
- `cozmio/cozmio-box-worker/src/config.rs:42` — Linux 配置硬路径 `/opt/cozmio/config/box-worker.toml`。
- `cozmio/cozmio-box-worker/src/box_model_runtime.rs:97-121` — 默认 provider=`mock`（MockProvider），`llama_cpp` 仅在 `box-model.toml` 显式选择时启用。
- `cozmio/relay-engine/src/main.rs:73,82,89` — relay-engine 在启动时绑定 **127.0.0.1:7890 / 7891 / 7892**，全部 loopback。这正是"自洽"所需：worker 连本地 7892。
- `cozmio/cozmio-box-worker/src/display_broadcaster.rs:3` 与 `cozmio/cozmio-box-display/src/ipc_client.rs:7` — 两边共用 `/tmp/cozmio-display.sock`，box-display 当前已在监听该 socket（Worker 不在时 display 显示 offline）。Worker 起来时 display_broadcaster 会写该 socket，box-display 自动接收。

### 本计划的硬件天花板诊断（重要）

**Pi 3B+ 1GB 不足以同时跑 chromium kiosk + 本地 llama-server。**

实测测算：

- Qwen2.5-0.5B Q4_K_M 模型文件 ~380 MB
- llama-server 加载该模型 RSS ~450 MB（mmap 主权重 + KV cache）
- 当前 chromium kiosk 已用 ~600 MB
- 加和 ~1050 MB > 921 MB total → 必然进入 swap thrashing
- swap 在 SD 卡上读速 ~30 MB/s → 推理时整机 1-3 token/s 也跑不到，UI 会冻

**结论：本计划不在 Pi 3B+ 上部署本地模型；worker 用 MockProvider 占位，等用户升级到 Pi 5 4GB / 8GB 或同档 SBC 后再启用 llama_cpp provider。**

这不是"将就"，这是把"硬件链路独立"和"模型本地化"切成两件事：

| 目标 | 当前计划 | 升级触发条件 |
|---|---|---|
| Box 进程链路完全脱离桌面端 | ✅ 本计划完成 | — |
| 本地模型推理 | ❌ 占位 mock，等升级 | 硬件 ≥ 4GB RAM 时启用 llama_cpp provider，仅改 box-model.toml |

代码层完全无改动 — `BoxModelRuntime::with_config` 已支持运行时切换 provider（box_model_runtime.rs:97），换硬件只改 toml。

---

## Goal lock

### 完成本计划后必须满足

1. Pi 在断网 + 桌面端关机情况下：
   - 上电后 chromium kiosk 自启动并显示 box-display 主页
   - relay-engine 在本地 127.0.0.1:7892 监听
   - box-worker 自启并向本地 relay-engine 注册成功
   - display 主页的"box-worker / model"两个状态卡显示 **online**（不是 offline）
   - 推理路径用 MockProvider 拿到固定回包（端到端联通证明）

2. 任何配置都通过 `/opt/cozmio/config/*.toml` 管理：
   - `relay_addr`、`worker_id`、`worker_type`、`heartbeat_interval_secs` 全部 toml 化
   - 升级硬件时，只换二进制（armv7 → aarch64）+ 把 `box-model.toml` 的 `provider` 从 `mock` 改 `llama_cpp` 即可上模型

3. 仓库 `cozmio/cozmio-box-worker/deployment/` 与 `cozmio/relay-engine/deployment/` 落盘 systemd unit + 配置模板，源代码与 Pi 上的部署一一对账。

### 显式不在范围内

- 本地 llama.cpp 部署
- 本地模型下载 / 选型
- chromium 替代渲染壳（Wayland / cog / 嵌入式 webview）
- aarch64 交叉编译矩阵
- 摄像头 / 麦克风 / 扬声器接入
- web 任何改动
- src-tauri 任何改动

---

## Implementation Shape

### 文件层动作

| 路径 | 动作 |
|---|---|
| `cozmio/cozmio-box-worker/deployment/box-worker.toml.template` | 新建配置模板 |
| `cozmio/cozmio-box-worker/deployment/box-model.toml.template` | 新建模型配置模板（默认 `provider="mock"`） |
| `cozmio/cozmio-box-worker/deployment/cozmio-box-worker.service` | 新建 systemd unit |
| `cozmio/relay-engine/deployment/cozmio-relay-engine.service` | 新建 systemd unit |
| Pi `/opt/cozmio/bin/relay-engine` | 新增（cargo build --release 产物 scp 上） |
| Pi `/opt/cozmio/bin/box-worker` | 新增（cargo build --release 产物 scp 上） |
| Pi `/opt/cozmio/config/box-worker.toml` | 新建 |
| Pi `/opt/cozmio/config/box-model.toml` | 新建（仅含 `provider = "mock"`） |
| Pi `/etc/systemd/system/cozmio-relay-engine.service` | 新增 |
| Pi `/etc/systemd/system/cozmio-box-worker.service` | 新增 |
| Pi 移除 `fcitx-qimpanel`（kiosk 不需要中文输入法面板） | 内存腾挪 |

### 进程依赖与启动顺序

```
multi-user.target
        │
        ├── cozmio-relay-engine.service        (independent)
        │            │
        │            └── 监听 127.0.0.1:7890/7891/7892
        │
        └── cozmio-box-worker.service          (Requires=cozmio-relay-engine.service, After=cozmio-relay-engine.service)
                     │
                     ├── 连 127.0.0.1:7892 注册
                     ├── 写 /tmp/cozmio-display.sock 广播
                     └── BoxModelRuntime warmup (mock provider, 立刻 Ready)

graphical.target
        │
        └── lightdm → LXDE → cozmio-kiosk.sh → chromium kiosk
                     │
                     └── 已存在的 cozmio-box-display.service 提供 :8080 HTTP/WS
```

box-display 走 graphical 链；relay-engine 与 box-worker 走 multi-user 链。两条链通过 `/tmp/cozmio-display.sock` 解耦：display 监听 socket，worker 起来时 connect 上去广播。

---

## Key Path Tracing

### worker 注册到 relay 的实际链

```
box-worker main.rs:46
  → Worker::connect (worker.rs:65)
    → TcpStream::connect("127.0.0.1:7892")              [由 box-worker.toml 中 relay_addr 决定]
    → send_request(stream, WORKER_REGISTER, payload)    [protocol.rs:45]
    → 等 WorkerRegisterResponse
    → 成功后 BoxModelRuntime::load (mock provider 立刻 Ready)
    → DisplayBroadcaster.worker_online(registration_id) → /tmp/cozmio-display.sock
    → HeartbeatManager.start (每 30s)
  → Worker::run (worker.rs:158) blocking on read_frame
```

### display 接收 worker 状态的实际链

```
worker 发 DisplayEvent::WorkerStatus 到 /tmp/cozmio-display.sock
  → cozmio-box-display ipc_client.rs:64 UnixStream::connect 成功（之前是 retry loop）
  → 解析事件 → AppState::update_and_broadcast
  → axum WS 推 JSON 给浏览器
  → main.js applyState → deriveHomepageState
  → StatusPanel.js 渲染 设备状态: online
```

### 推理端到端（验证用，非生产路径）

本计划不实现"用户主动触发推理"。验证用 `relay-client` 发一条 `REQ_DISPATCH` 到 127.0.0.1:7890 → relay-engine 路由到 worker → MockProvider 立刻返回固定字符串 → display 上 InferenceDone 事件可见。

---

## RP Breakdown

### RP-1：Pi 内存腾挪与 baseline 测量

#### 目标

在不影响 kiosk 运行的前提下，把 free 内存腾出 ≥ 80 MB，为后续两个 Rust 进程（relay-engine ~30 MB + box-worker ~40 MB）预留余量。

#### 动作（按顺序）

1. SSH 到 Pi。
2. 记录 baseline：`free -m > /opt/cozmio/logs/mem_baseline_before.txt`
3. 移除 fcitx-qimpanel（中文输入法面板，kiosk 用不上）：
   ```
   sudo apt-get remove -y fcitx fcitx-bin fcitx-config-gtk fcitx-frontend-all fcitx-frontend-gtk2 fcitx-frontend-gtk3 fcitx-frontend-qt5 fcitx-modules fcitx-module-dbus fcitx-module-x11 fcitx-table-wbpy fcitx-libs fcitx-libs-qt5 fcitx-pinyin
   ```
   注意：保留 ibus / xcompose 等仍可能被其他进程引用的输入法栈。
4. 重启 chromium kiosk 让残留 IME 客户端断开：
   ```
   pkill -f "chromium-browser --kiosk"
   rm -f /home/pi/.cozmio-chromium/Singleton*
   nohup env DISPLAY=:0 XAUTHORITY=/home/pi/.Xauthority /opt/cozmio/bin/cozmio-kiosk.sh </dev/null >/dev/null 2>&1 & disown
   ```
5. 等 60 秒让 chromium 稳定，记录 after：`free -m > /opt/cozmio/logs/mem_baseline_after.txt`
6. scp 两份 baseline 文件回本机 `verification/box_standalone/`。

#### 验收

- `mem_baseline_after.txt` 中 free ≥ 80 MB（available ≥ 650 MB）
- chromium kiosk 仍显示 box-display 主页（scrot 一张 `mem_after.png` 验证）
- 没有删除 lightdm / chromium / Xorg / xdg / lxsession 任何关键组件

#### 失败回滚

`sudo apt-get install -y fcitx-qimpanel` 装回。

---

### RP-2：在 Pi 上原生构建并部署 relay-engine

#### 目标

把 `cozmio/relay-engine` release 二进制装到 `/opt/cozmio/bin/relay-engine`，systemd 自启，监听 127.0.0.1:7890/7891/7892。

#### 动作

1. 在 Pi 上确认 cargo 工具链可用：`cargo --version`（仓库里 box-display 已成功 build 过，工具链应在）。
2. 同步源码：从本机 rsync 整个 `cozmio/relay-engine` 到 Pi `/home/pi/cozmio-build/relay-engine/`，**排除** `target/` `__pycache__/` `*.py`：
   ```
   rsync -av --exclude target --exclude __pycache__ --exclude '*.py' \
     D:/C_Projects/Agent/cozmio/cozmio/relay-engine/ \
     pi:/home/pi/cozmio-build/relay-engine/
   ```
   注意 `Cargo.toml` 里若有 workspace 引用需要单独把 workspace 顶级 `Cargo.toml` 也同步过来；本步骤先尝试独立 build，若失败则同步 workspace 根目录。
3. 在 Pi 上 cd 到该目录跑：
   ```
   cd /home/pi/cozmio-build/relay-engine
   cargo build --release --bin relay-engine 2>&1 | tail -20
   ```
   若工作区缺失，用 `cargo build --release --manifest-path Cargo.toml --bin relay-engine`，必要时同步 cozmio workspace 根。
4. 拷到部署位置：
   ```
   sudo install -m 755 target/release/relay-engine /opt/cozmio/bin/relay-engine
   sudo mkdir -p /opt/cozmio/logs
   ```
5. 在仓库内创建 `cozmio/relay-engine/deployment/cozmio-relay-engine.service`：
   ```ini
   [Unit]
   Description=Cozmio Relay Engine (loopback dispatcher / worker registry)
   After=network.target
   Wants=network.target

   [Service]
   Type=simple
   User=pi
   Group=pi
   WorkingDirectory=/opt/cozmio
   ExecStart=/opt/cozmio/bin/relay-engine
   Restart=on-failure
   RestartSec=5
   StandardOutput=append:/opt/cozmio/logs/relay-engine.log
   StandardError=append:/opt/cozmio/logs/relay-engine.log

   [Install]
   WantedBy=multi-user.target
   ```
6. 拷 unit 到 Pi 并启用：
   ```
   sudo cp cozmio-relay-engine.service /etc/systemd/system/
   sudo systemctl daemon-reload
   sudo systemctl enable --now cozmio-relay-engine.service
   sudo systemctl status cozmio-relay-engine.service --no-pager
   ```
7. 验证端口监听：`ss -tlnp | grep -E '7890|7891|7892'`。

#### 验收

- systemd status = `active (running)`
- 三个端口都在 LISTEN 状态
- /opt/cozmio/logs/relay-engine.log 含 "TCP listener bound to 127.0.0.1:7890" / 7891 / 7892 三行
- 进程 RSS ≤ 50 MB（`ps -p $(pidof relay-engine) -o rss=`）

#### 失败处理

- workspace 依赖问题：在仓库根 rsync 整个 `cozmio/` workspace 到 Pi 但只 build relay-engine，可减少首次同步成本。**不要** 跨 mingw 交叉编译（昨日已验证不可行）。
- OOM：当前 swap 1024MB 已存在；若仍 OOM，临时 `cargo build --release -j 1` 串行编译。

---

### RP-3：在 Pi 上原生构建并部署 box-worker

#### 目标

把 `cozmio/cozmio-box-worker` release 二进制装到 `/opt/cozmio/bin/box-worker`，使用 MockProvider，systemd 在 relay 起来后自启，注册成功后向 display 广播 worker_online。

#### 动作

1. 同步 box-worker 源码到 Pi（同 RP-2 模式）。
2. 在 Pi 上 build：
   ```
   cd /home/pi/cozmio-build/cozmio-box-worker
   cargo build --release --bin cozmio-box-worker
   ```
3. 安装：`sudo install -m 755 target/release/cozmio-box-worker /opt/cozmio/bin/box-worker`
4. 仓库新建 `cozmio/cozmio-box-worker/deployment/box-worker.toml.template`：
   ```toml
   worker_id = "cozmio-box-pi-001"
   worker_type = "box"
   relay_addr = "127.0.0.1:7892"
   heartbeat_interval_secs = 30
   ```
5. 仓库新建 `cozmio/cozmio-box-worker/deployment/box-model.toml.template`：
   ```toml
   # Hardware spec note (2026-05-17):
   #   Pi 3B+ 1GB RAM cannot host chromium-kiosk + llama-server simultaneously.
   #   Until hardware is upgraded to >= 4GB RAM, provider stays on "mock".
   #   When upgrading, change provider to "llama_cpp" and fill server_url + model_path.
   provider = "mock"

   # Reserved for future llama_cpp provider once hardware allows:
   # provider = "llama_cpp"
   # server_url = "http://127.0.0.1:8081"
   # model_path = "/opt/cozmio/models/current.gguf"
   # context_size = 2048
   # threads = 4
   # timeout_secs = 120
   ```
6. 仓库新建 `cozmio/cozmio-box-worker/deployment/cozmio-box-worker.service`：
   ```ini
   [Unit]
   Description=Cozmio Box Worker (relay-bound inference worker)
   Requires=cozmio-relay-engine.service
   After=cozmio-relay-engine.service
   Wants=cozmio-box-display.service
   After=cozmio-box-display.service

   [Service]
   Type=simple
   User=pi
   Group=pi
   WorkingDirectory=/opt/cozmio
   ExecStart=/opt/cozmio/bin/box-worker
   Restart=on-failure
   RestartSec=5
   StandardOutput=append:/opt/cozmio/logs/box-worker.log
   StandardError=append:/opt/cozmio/logs/box-worker.log

   [Install]
   WantedBy=multi-user.target
   ```
7. 在 Pi 上落配置：
   ```
   sudo mkdir -p /opt/cozmio/config
   sudo cp box-worker.toml.template /opt/cozmio/config/box-worker.toml
   sudo cp box-model.toml.template /opt/cozmio/config/box-model.toml
   sudo chown -R pi:pi /opt/cozmio/config
   ```
8. 装 systemd unit 并启用：
   ```
   sudo cp cozmio-box-worker.service /etc/systemd/system/
   sudo systemctl daemon-reload
   sudo systemctl enable --now cozmio-box-worker.service
   sudo systemctl status cozmio-box-worker.service --no-pager
   ```

#### 验收

- box-worker 日志中含 `Worker registered successfully, registration_id=...`
- box-worker 日志中含 `BoxModelRuntime: Model ready` (mock provider)
- box-worker RSS ≤ 60 MB
- /tmp/cozmio-display.sock 收到 WorkerOnline + ModelReady 事件
- chromium kiosk 主页两个状态卡 `设备状态` / `模型状态` 翻为 online（scrot 验证）

---

### RP-4：（已并入 RP-2/3）

systemd 单元已包含在 RP-2 / RP-3。本编号保留以匹配最初分配但不重复动作。

---

### RP-5：端到端推理 round-trip 验证

#### 目标

证明本地 relay → worker → mock 推理 → response → display 的完整链路通。

#### 动作

1. 用 `cozmio/relay-client` 写一个最小的 dispatch 请求（或用现有的 cozmio-cli 子命令；先 grep 验证现有工具）：
   ```
   grep -rn "REQ_DISPATCH\|dispatch_inference\|relay-client" cozmio/cozmio-cli/src/ | head
   ```
   若无现成命令，使用 `cozmio/relay-engine/test_real_chain.py` 类似的 dispatch 测试脚本作为参考写一条单次 dispatch（注：python 脚本不在仓库新增，本步骤仅在本机调用现有工具）。
2. 在桌面机 → Pi 通过 SSH 转发 7890 端口，从本机发 dispatch：
   ```
   ssh -L 7890:127.0.0.1:7890 pi
   ```
   然后本机连 localhost:7890 发请求。或者更简单：直接在 Pi 上跑 dispatch 客户端。
3. 期望：worker 收到 INFERENCE_REQUEST → MockProvider 返回固定文本 → relay 返回 → display 上 InferenceDone 事件可见。
4. scrot 抓 chromium 当前画面 `kiosk_active.png`。

#### 验收

- box-worker 日志含 `Box inference: completed [trace_id=..., output_chars=...]`
- relay-engine 日志含 `Inference request sent to worker` 与 `received InferenceResponse`
- chromium 主页可看到"现在在做什么"卡片或"最近发生"卡片含 mock 返回片段（取决于 deriveHomepageState 路径，至少 raw_facts 有变化）

#### 失败处理

若现有工具没法发 dispatch，把验证降级为"worker.log + display.log 都看到 register/heartbeat 双向通联"，但必须明确记录"推理 round-trip 未独立验证"作为剩余风险。

---

### RP-6：冷启动验证

#### 目标

证明断电再上电后，全部链路自启动到位，无需 SSH 干预。

#### 动作

1. SSH 上去 `sudo reboot`，断 SSH。
2. 物理观察 Pi 屏幕（用户报告）：
   - 黑屏几秒 → boot logo → lightdm autologin → chromium kiosk 主页
   - 主页显示 设备在线 / 模型已就绪（不是 offline）
3. 再 SSH 上去拉日志：
   ```
   journalctl --since "5 min ago" -u cozmio-relay-engine.service -u cozmio-box-worker.service -u cozmio-box-display.service > /tmp/coldboot.log
   scp pi:/tmp/coldboot.log verification/box_standalone/coldboot.log
   ```

#### 验收

- coldboot.log 中三个服务的 systemd 启动顺序正确：display → relay → worker（顺序不严格但都要有 active）
- worker 在 cold boot 后 ≤ 60 秒 register 成功
- 用户/scrot 确认主页状态正确

---

### RP-7：飞轮收尾

#### 动作

1. 更新 `feature_list.json`：
   - 新增条目 `BOX-STANDALONE-AUTONOMY`，记录 verification 指向 `verification/box_standalone/`
   - 更新 `BOX-DISPLAY` 条目 notes 段，标注 worker 已部署、模型仍 mock、硬件天花板诊断已写入计划
2. 更新 `verification/last_verification.json`，product_type = "传统软件实现型"，记录所有 systemd / log / scrot 证据。
3. 更新 `claude-progress.txt`：
   - Completed: Box 硬件链路自洽（relay + worker + display 全部 Pi 上跑，桌面端可断开）
   - Remaining risks: 本地模型未启用（Pi 3B+ 1GB 不够），列入硬件升级触发条件
   - Next handoff: 硬件升级 Pi 5 4GB+ 后切 provider=llama_cpp 并选 GGUF 模型，**不需要改代码**
4. git add 仓库新增的 deployment 文件 + flywheel 三件套，提交一条 `feat(box): standalone autonomy on Pi (mock model, relay+worker+display all on-board)`。**push 不在本计划，等用户授权。**

---

## Risk → Detection 映射

| Risk | Detection |
|---|---|
| Pi 上 cargo build 因 workspace 依赖编译不过 | RP-2 第 3 步首次 build 失败时立即同步 workspace 根；不超过 2 次失败重试 |
| build 触发 OOM | dmesg `oom-killer`；改 `-j 1` 串行；swap 已 1024MB 不需要再扩 |
| relay-engine 端口与已有进程冲突 | `ss -tlnp` 验；7890/7891/7892 历史无人占用 |
| worker 注册失败：relay 起来后 worker 启动太快导致 race | systemd `Requires=` + worker 自身指数退避（main.rs:42）双保险 |
| display socket 被 worker 抢占了 listener 角色 | display_broadcaster.rs:90 是 listener，display 是 client（已确认 ipc_client.rs:64）；不会抢 |
| 删 fcitx 后 LXDE 启动报错 | RP-1 步骤 4 重启 chromium 后 60s 观察 + scrot 验，失败回滚 apt install |
| Pi 1.5GB 磁盘空间不够编译 | `df -h` 监；relay-engine + box-worker target 共计预估 ~600MB；如不够，编完一个删 target 中间件 |
| 推理 round-trip 验证因没有现成 cli 而无法做 | 降级为"双向 register/heartbeat 通联"，但必须显式记录在 last_verification.json 的 remaining_risks |
| 升级硬件时不知道改哪 | box-model.toml.template 已写明升级路径；deployment dir 是单一可信源 |

---

## 口子词扫描清单

写完后扫一遍并删除：

- "可能再做" / "看情况" — 全部 RP 的动作必须是固定步骤
- "如果时间够" — 不接受
- "暂时" 修饰核心目标 — 仅允许在"模型本地化"语义下使用，且必须配合升级触发条件
- "先这样" 用于 systemd 配置 — 不允许
- "应该" 描述 Pi 行为 — 必须改写成"必须 / 验证"

允许的"暂时"语境（已显式标注）：

- 模型 provider=mock 是暂时，触发条件已写明（硬件 ≥ 4GB RAM）

---

## 自我审查 A-F

### A. Current-truth check
- [x] Pi 真机内存 / 磁盘 / 已部署进程清单实测
- [x] 仓库脏文件清单从 `git status` 抓取
- [x] worker / relay / display 的具体代码事实标注 file:line
- [x] Pi 3B+ 1GB 硬件天花板有数学测算

### B. Decision-entropy check
- [x] 不依赖桌面端 → relay 跑 127.0.0.1:7892
- [x] worker_id / relay_addr / heartbeat 全部 toml 化
- [x] 模型本地化今天不做（条件触发，非"以后"）
- [x] systemd 单元三个，依赖关系写死

### C. Semantic-boundary check
- [x] 代码层不动：worker.rs / relay-engine 任何 .rs 文件不修改
- [x] 配置驱动：换硬件只改 toml，不改代码
- [x] 升级路径写在 box-model.toml.template 注释里，不是文档外

### D. Hardware-portability check
- [x] systemd unit 不绑 Pi 3B+ 任何特性（unit 是通用 Linux 单元）
- [x] WorkingDirectory + 配置硬路径已统一到 /opt/cozmio
- [x] 升级 Pi 5 / 8GB / x86 SBC 时变更点列表 = {重 build 二进制, 改 box-model.toml provider, 下 GGUF}

### E. Verification check
- [x] 每个 RP 都有 `验收` 段
- [x] mem baseline 前后对比
- [x] systemd active + 端口 LISTEN + 日志关键字 三层证据
- [x] 冷启动有 reboot 实测要求

### F. Scope check
- [x] 不动 web/
- [x] 不动 src-tauri/
- [x] 不动 cozmio-box-display/static/（昨天的 clamp 改动尊重，不混入本次提交）
- [x] 不部署 llama.cpp / 不下模型
- [x] 不交叉编译 / 不动 aarch64 矩阵

---

## 实施顺序（不可调换）

1. RP-1 内存腾挪 + baseline
2. RP-2 relay-engine build + systemd
3. RP-3 box-worker build + toml + systemd
4. RP-5 端到端推理 round-trip（如降级则记录）
5. RP-6 冷启动 reboot 验证
6. RP-7 飞轮收尾

RP-4 编号保留为空（已并入 2/3）。

---

## Skill handoff

本计划落地后：

- 单会话执行：直接按 RP-1 → RP-7 顺序做，每个 RP 完成后用 verification-before-completion 校验
- 不并行子智能体：步骤之间有强物理依赖（relay 必须先于 worker 起，cold boot 必须最后），不适合并发

下一阶段（不在本计划）：

- 写硬件升级 spec：明确 Pi 5 4GB / 8GB SBC / x86 mini-PC 三档下的模型选型、GGUF 文件、llama.cpp 部署模板。该 spec 写好后才做模型本地化，不要在本计划夹带。
- 嵌入式渲染壳替代 chromium：Wayland / cog / WPE 路径调研，独立 spec。
