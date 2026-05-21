# 屏幕记忆 (Screen Memory) - Phase 1 Design

Date: 2026-05-21
Status: Design
Type: Agent 系统型（Agent 自主探索的历史环境层；模块对外暴露 5 个工具，agent 通过 ReAct 多轮调用回答用户问题）
Scope: 桌面端 `cozmio/src-tauri/` 新增 `screen_memory` 模块；与 5 月 21 日事实流 spec 合并升级；前端不在本 spec 范围

---

## 0. 不可妥协原则（贯穿全文，每个模块设计前必须过审）

> **写入时只存事实；语义判断只在 agent 调用工具回答时由模型完成。**

具体含义：
- 采集层、存储层、索引层**永远不允许**调用模型、不允许产生标签、不允许做"用户在做什么"的判断
- 只有当 agent（Claude Code / 本地 qwen 等）通过工具调用、拿到原始证据后，**模型层**才能合成语义
- 写入时丢失的内容，未来任何检索都无法恢复——所以采集层默认**多记**，索引层默认**全记**
- 任何带"importance"、"intent"、"topic"、"task"、"workspace_hint" 字眼的字段，都属于禁用清单（CI 静态检查）

**论文支撑**：
- *Storage Is Not Memory* (2026)：写入时抽语义是错误原语；True Memory 是 retrieval-centered
- *ScreenTrack*：屏幕历史本身就有记忆价值，不需要先证明"系统理解你"
- *ReAct*：Agent 边推理边调工具，不一次性吃上下文
- *OSWorld-MCP*：工具集要极简，一上来太多模型用不好
- *MIRIX*：屏幕记忆方向成立，但第一版不照搬其多 Agent / 多记忆类型架构

---

## 1. 范围

### 1.1 在范围内

- 屏幕画面 24/7 录制（视频 + OCR + 窗口元数据 + 可选 URL）
- 本地存储与三类索引（时间、OCR 全文、segment 元数据）
- 5 个工具的 HTTP 接口（agent 调用入口）
- 与 5 月 21 日事实流 spec 的整合（窗口元数据通道并入屏幕记忆）

### 1.2 不在范围内（明确划线）

| 事项 | 处理方式 |
|---|---|
| 前端对话框 / 时间线 UI / 回看播放器 | 独立 spec，本 spec 仅保证后端可被对话框消费 |
| 主动提醒 / 变化通知 / 重要性评分 | 永远不做（违反原则 0）；任何"重要"判断由 agent 在被问时合成 |
| 项目记忆 / 任务推断 / 用户画像 | 独立 spec，不在 Phase 1 |
| 多源采集（Git / IDE / 终端 / 浏览器扩展） | 独立 spec；本 spec 仅消费屏幕这一个源 |
| MCP server 包装 | 留路由分层，独立 spec 实现；本期 HTTP API 即可 |
| 视觉 VLM 直接消费视频帧 | 工具 `get_screenshot` 返回单帧，agent 自行决定要不要丢给 VLM；本 spec 不内置 VLM 调用 |
| 跨设备同步 / 云端备份 | 不做；纯本地 |
| `memory_consolidation` / `memory_compaction` / `memory_layers` / `memory_protocol` 4 个旧记忆模块 | 本 spec 不动；它们与"屏幕记忆"是不同层（旧模块是 agent 输出的记忆，新模块是用户屏幕的记忆）；后续独立 spec 决定旧模块去留 |

### 1.3 与 5 月 21 日事实流 spec 的关系

老 spec (`2026-05-21-information-acquisition-fact-stream-design.md`) 及其实现（`fact_stream/` + `agent_query_api/`）**保留不动**，作为本 spec 的底层窗口元数据通道。

已实现的内容：
- `fact_stream::schema` → `WindowSnapshot` / `TriggerReason` / `VisualRef` enum（完全符合今天上午锁定的 schema）
- `fact_stream::sampler` / `writer` / `reader` / `storage` → 事实采集、写入、读取管道
- `agent_query_api` → `/timeline` / `/timeline/visual/<id>` / `/timeline/cursor` 三个 HTTP 端点

Screen Memory 模块是建在已有实现**之上**的新层：

| 层 | 内容 | 状态 |
|---|---|---|
| Layer 1（已实现）| `fact_stream` + `agent_query_api` 3 个端点 | 已有代码，不动 |
| Layer 2（本 spec）| `screen_memory` + 5 个工具端点（视频/OCR/segments/索引）| 待实现 |

Layer 2 可以通过调用 `fact_stream::reader` 获取窗口元数据，与视频帧时间对齐。

**不需要删除或修改任何已有代码。**

老 spec 的 `VisualRef` enum 已经预留了 `VideoSegment` 和 `OcrText` 两个变体——这正是 Screen Memory Layer 2 要填充的扩展槽，schema 完全兼容。

---

## 2. 总体架构

```
┌─────────────────────────────────────────────────────────────────┐
│                       桌面端 (Rust / Tauri)                     │
│                                                                 │
│  ┌─────────────────────────────────────────────────────────┐   │
│  │  screen_memory::capture (采集层 — 只产生事实)            │   │
│  │                                                         │   │
│  │  ┌──────────────┐  ┌──────────────┐  ┌──────────────┐  │   │
│  │  │ video_recorder│  │ ocr_runner   │  │ window_meta  │  │   │
│  │  │ (1fps H.264) │  │ (Tesseract / │  │ (从老 spec   │  │   │
│  │  │              │  │  PaddleOCR)  │  │  迁移过来)   │  │   │
│  │  └──────┬───────┘  └──────┬───────┘  └──────┬───────┘  │   │
│  │         │                 │                 │           │   │
│  └─────────┼─────────────────┼─────────────────┼───────────┘   │
│            ▼                 ▼                 ▼               │
│  ┌─────────────────────────────────────────────────────────┐   │
│  │  screen_memory::storage (存储层)                         │   │
│  │                                                         │   │
│  │   videos/        SQLite (db.sqlite)                     │   │
│  │     YYYY-MM-DD/    ├─ frames           (frame_id 主键)  │   │
│  │       0001.mp4     ├─ segments         (segment_id)     │   │
│  │       0002.mp4     ├─ window_events    (来自老 spec)    │   │
│  │       ...          ├─ ocr_text         (FTS5 虚拟表)    │   │
│  │                    └─ url_visits       (浏览器拿到时)   │   │
│  └─────────────────────────────────────────────────────────┘   │
│            ▲                                                    │
│            │                                                    │
│  ┌─────────┴───────────────────────────────────────────────┐   │
│  │  screen_memory::tools (工具层 — 严格读，不写)            │   │
│  │                                                         │   │
│  │   search_ocr   list_segments   read_segment             │   │
│  │   get_screenshot   get_neighbors                        │   │
│  └─────────────────────────────────────────────────────────┘   │
│            ▲                                                    │
│            │                                                    │
│  ┌─────────┴───────────────────────────────────────────────┐   │
│  │  screen_memory::http_api (HTTP 端点 — 5 个工具的载体)    │   │
│  │  127.0.0.1:9876, token 鉴权                             │   │
│  └─────────────────────────────────────────────────────────┘   │
│            ▲                                                    │
└────────────┼───────────────────────────────────────────────────┘
             │ HTTP + Bearer token
             ▼
   ┌──────────────────────────────────────────┐
   │  Agent 层 (本进程内 Tauri command 或      │
   │   外部 Claude Code / Cursor 等)           │
   │                                           │
   │  收到用户问题 → ReAct 多轮调工具 → 回答   │
   │  (回答必须引用 frame_id / segment_id)     │
   └──────────────────────────────────────────┘
```

**严格的层间约束**：
- capture 层只写，不读；不调任何模型
- storage 层只接受写入，对外只通过 tools 层读取
- tools 层只读，不写；不调任何模型
- 所有模型调用发生在**HTTP 边界之外**（agent 端）

---

## 3. Module 1: 数据采集

### 3.1 三个并行子工程

| 子工程 | 频率 | 输出 | 不允许做的事 |
|---|---|---|---|
| video_recorder | 1fps，H.264，5 分钟一段 | mp4 文件 + frames 表元数据 | 关键帧识别、场景分割、运动检测 |
| ocr_runner | 每秒 1 帧（与视频帧对齐） | ocr_text 表 + 命中区域坐标 | 主题分类、关键词加权、敏感词过滤 |
| window_meta | 1 秒轻量轮询 + 30 秒心跳（沿用老 spec） | window_events 表 | rapid_switch / stay_duration 等任何派生指标 |

### 3.2 video_recorder

- 用 ffmpeg 子进程录主显示器（多显示器 Phase 1 只录主屏）
- 编码：`-c:v libx264 -preset veryfast -crf 28 -r 1`（1fps，CRF 28 平衡画质/体积）
- 分段：每 5 分钟一个 mp4，命名 `YYYY-MM-DD/HHMM.mp4`
- 启动时校验 ffmpeg 存在；不存在则降级到"截图序列"模式（每秒一张 JPEG），并向 health 端点暴露降级状态
- 每段 mp4 写完后向 frames 表批量插入：每帧一行，含 `frame_id`（ULID）、`timestamp_ms`、`video_path`、`offset_ms`（在 mp4 内的偏移）
- **不做**：基于运动检测跳过静止帧、基于场景识别选关键帧——这些都是语义判断

### 3.3 ocr_runner

- 用 PaddleOCR（**锁定**：中文准确率显著高于 Tesseract；Rust 通过 paddle-ocr-rs 或子进程调用 paddleocr CLI；CPU 推理约 200ms/帧）
  - 备选评估：Tesseract（中文不稳定，仅在 PaddleOCR 部署阻塞时作为回退）
  - 不评估：调云端 OCR（违反"纯本地"原则）
- 对每秒一帧的视频帧跑 OCR，结果直接入 ocr_text 表（FTS5 虚拟表）
- 每条 OCR 命中含：`frame_id`、`text`、`bbox`（左上右下像素坐标）、`confidence`（OCR 引擎自带，是事实不是语义）
- 失败处理：单帧 OCR 失败不影响整体——只记录一行 `frame_id + ocr_status='failed'`，不丢帧
- **不做**：关键词加权、敏感信息屏蔽、文本归类、语言识别（这些都不是写入时该做的）

### 3.4 window_meta（沿用老 spec，整合进新存储）

- 老 spec 的采集逻辑全部保留（30s 心跳 + 字符串相等比较 + trigger_reason）
- 输出从 JSONL 改为写入 SQLite 的 `window_events` 表
- 增加一个字段 `nearest_frame_id`：写入窗口事件时找到时间最接近的视频帧 id，建立元数据↔视频的桥
- 浏览器 URL 通过 macOS Accessibility / Windows UIA 拿；拿不到就 `None`，**绝不**用规则猜（如从窗口标题里 regex 提取 URL——那是僭越）

### 3.5 段（segment）的边界

`segments` 表是**采集层在"事实层面"做的最小聚合**，不是语义层面。规则：

> **同一段定义**：连续的 frames 属于"同一 process_name 主导"且时间间隔 ≤ 60 秒。
>
> 切段触发：process_name 变化（事实）或时间断裂（事实，比如电脑睡眠了）。

- 这个聚合**只做事实统计**：起止 timestamp、主 process_name、出现过的 window_titles 列表、frame_count、ocr_text 全长
- **不做**：段的"主题"、"重要性"、"是否完成"等任何语义标签
- 段的目的是给 agent 提供一个比 frame 粗、比"今天"细的检索粒度（论文里 ScreenTrack 也用类似的 visual session 概念）

### 3.6 采集层禁用字段（CI 静态检查）

```rust
const FORBIDDEN_FIELDS: &[&str] = &[
    // 来自老 spec
    "stay_duration", "rapid_switch", "switches_in_last_minute",
    "foreground_changed_within", "is_oscillating", "stuck",
    // 屏幕记忆新增
    "importance_score", "topic", "task_inference", "user_intent",
    "workspace_hint", "scene_label", "activity_type",
    "is_focused", "engagement_score", "main_topic",
];
```

构建期扫描 `screen_memory::storage` 的所有 struct 字段名，匹配上述模式即编译失败。

---

## 4. Module 2: 数据存储与索引

### 4.1 选型

- **数据库**：SQLite + FTS5（带全文搜索的轻量数据库；零运维；Phase 1 单机够用）
- **不选 Tantivy**：性能更好但额外引入 Rust 全文搜索引擎依赖；YAGNI，等 SQLite FTS5 真的不够用再换
- **视频文件**：直接落盘，不放 DB（DB 只存 frames 表的元数据 + offset_ms）

### 4.2 表结构

```sql
-- 视频帧（1 秒 1 帧）
CREATE TABLE frames (
    frame_id TEXT PRIMARY KEY,           -- ULID
    timestamp_ms INTEGER NOT NULL,       -- 毫秒
    video_path TEXT NOT NULL,            -- 相对路径，如 "2026-05-21/1432.mp4"
    offset_ms INTEGER NOT NULL,          -- 在 mp4 内的偏移
    segment_id TEXT NOT NULL,            -- 外键 segments
    window_event_id TEXT,                -- 外键 window_events，nullable
    ocr_status TEXT NOT NULL DEFAULT 'pending'  -- 'pending'|'done'|'failed'
);
CREATE INDEX idx_frames_ts ON frames(timestamp_ms);
CREATE INDEX idx_frames_segment ON frames(segment_id);

-- 段（采集层做的最小事实聚合）
CREATE TABLE segments (
    segment_id TEXT PRIMARY KEY,
    started_at_ms INTEGER NOT NULL,
    ended_at_ms INTEGER NOT NULL,
    main_process_name TEXT,              -- 段内主导进程（按帧数统计，事实）
    window_titles_json TEXT NOT NULL,    -- ["title1","title2",...] 段内出现过的标题列表
    frame_count INTEGER NOT NULL
);
CREATE INDEX idx_segments_ts ON segments(started_at_ms);

-- 窗口事件（老 spec 的 window_events，整合进来）
CREATE TABLE window_events (
    event_id TEXT PRIMARY KEY,
    timestamp_ms INTEGER NOT NULL,
    trigger_reason TEXT NOT NULL,        -- 'WindowChange'|'Heartbeat'|'Bootstrap'
    window_title TEXT,
    process_name TEXT,
    pid INTEGER,
    cwd TEXT,
    nearest_frame_id TEXT
);
CREATE INDEX idx_window_events_ts ON window_events(timestamp_ms);

-- OCR 文本（FTS5 虚拟表，全文搜索）
CREATE VIRTUAL TABLE ocr_text USING fts5(
    text,
    frame_id UNINDEXED,
    bbox_x1 UNINDEXED, bbox_y1 UNINDEXED,
    bbox_x2 UNINDEXED, bbox_y2 UNINDEXED,
    confidence UNINDEXED,
    tokenize = 'porter unicode61 remove_diacritics 1'
);

-- URL 访问（浏览器能拿到时记）
CREATE TABLE url_visits (
    visit_id TEXT PRIMARY KEY,
    timestamp_ms INTEGER NOT NULL,
    url TEXT NOT NULL,
    nearest_frame_id TEXT
);
CREATE INDEX idx_url_visits_ts ON url_visits(timestamp_ms);
```

### 4.3 写入路径（仅一个写者）

- `screen_memory::storage::Writer` 是单 writer 持有 `Connection`
- 三个采集子工程通过 mpsc channel 把待写记录发给 Writer
- Writer 在事务里批量写入（每 1 秒 commit 一次），降低 fsync 压力
- 视频文件先写 `.mp4.tmp` 再 rename（避免半截视频被读到）

### 4.4 读取路径（多读者，无锁）

- SQLite 配置 WAL 模式，多读者并发安全
- tools 层每个工具调用打开一个只读 `Connection`，调用完关闭
- 读取永远不影响写入

### 4.5 数据保留

- Phase 1 不主动清理（YAGNI）
- 但暴露 `/health` 接口让用户/agent 看到 `disk_used_mb` / `oldest_day` / `frames_total`
- 用户想清理时通过未来的 spec 加 `delete_range(from_ts, to_ts)` 工具——本期不做

---

## 5. Module 3: 5 个工具的 schema

**全部以 HTTP GET 暴露**（除 `delete_range` 这种未来才加的写工具，本期没有写工具）。

每个工具的"约束"小节，是为了避免 agent 误用导致系统过载。

### 5.1 search_ocr

```
GET /tools/search_ocr?query=<text>&from_ts=<ms>&to_ts=<ms>&limit=<n>
```

- `query`：必需，**自然语言关键词或短语**（agent 端按用户意图传，cozmio 端做 FTS5 转义）
  - cozmio 内部把 `query` 转成 FTS5 安全语法：词与词之间隐式 AND，特殊字符 escape；agent 不需要懂 FTS5
  - 支持引号包裹精确短语：`query="7B 量化"` → FTS5 `"7B 量化"`
  - 不支持 OR / NOT 等高级语法（Phase 1 YAGNI；agent 想"或"就调两次）
- `from_ts` / `to_ts`：可选，毫秒；不传表示全时间
- `limit`：可选，默认 50，最大 200

**返回**：

```json
{
  "hits": [
    {
      "frame_id": "01HX...",
      "segment_id": "01HX...",
      "timestamp_ms": 1716287400123,
      "matched_text": "RK3588 NPU 6 TOPS",
      "bbox": [340, 220, 980, 260],
      "confidence": 0.92,
      "context_window_title": "RDK X5 - 地瓜机器人"
    }
  ],
  "count": 12,
  "truncated": false
}
```

**约束**：单次 `limit ≤ 200`；超过返回 `truncated: true`。

### 5.2 list_segments

```
GET /tools/list_segments?from_ts=<ms>&to_ts=<ms>&limit=<n>
```

- 必需：`from_ts`、`to_ts`（强制时间窗，避免 agent 一次拉太多）
- `limit`：默认 100，最大 500
- `to_ts - from_ts ≤ 7 天`（Phase 1 强约束；想看更长由 agent 多次调用）

**返回**：

```json
{
  "segments": [
    {
      "segment_id": "01HX...",
      "started_at_ms": 1716287100000,
      "ended_at_ms": 1716287400000,
      "duration_ms": 300000,
      "main_process_name": "chrome.exe",
      "window_titles": ["RDK X5 - 地瓜机器人", "知乎 - RK3588 评测"],
      "frame_count": 297,
      "thumbnail_frame_id": "01HX..."   // 段中间一帧的 id，供 UI/agent 取缩略图
    }
  ]
}
```

**约束**：返回不含 OCR 全文（避免一次性吞海量数据）；agent 想看具体内容必须 `read_segment`。

### 5.3 read_segment

```
GET /tools/read_segment?segment_id=<id>
```

**返回**：

```json
{
  "segment_id": "01HX...",
  "started_at_ms": ...,
  "ended_at_ms": ...,
  "main_process_name": "chrome.exe",
  "window_events": [
    {"timestamp_ms": ..., "window_title": "...", "trigger_reason": "WindowChange"},
    ...
  ],
  "url_visits": [
    {"timestamp_ms": ..., "url": "https://..."}
  ],
  "ocr_text_full": "段内全部 OCR 文本拼接（按时间序）...",
  "key_frame_ids": ["01HX...", "01HX...", ...]   // 段内每 30 秒选一帧（事实切片，不是关键帧识别）
}
```

**约束**：单段最长输出 OCR 文本 100KB；超过截断并标 `truncated: true`，agent 可以分段调用 `search_ocr` 拿细节。

### 5.4 get_screenshot

```
GET /tools/get_screenshot?frame_id=<id>
```

- 在线从 mp4 解出该帧 PNG 返回（用 ffmpeg `-ss <offset_ms> -frames:v 1`）
- 缓存最近 100 帧的解码结果（LRU），避免重复解视频
- Content-Type: `image/png`

**约束**：单次返回最多一帧；不支持批量。

### 5.5 get_neighbors

```
GET /tools/get_neighbors?frame_id=<id>&before=<n>&after=<n>
```

- `before` / `after`：默认 5，最大各 30（前后共最多 60 帧）
- 返回帧元数据列表（**不**返回截图本体，agent 想看哪一帧再调 `get_screenshot`）

**返回**：

```json
{
  "anchor_frame_id": "01HX...",
  "neighbors": [
    {
      "frame_id": "01HX...",
      "timestamp_ms": ...,
      "offset_from_anchor_ms": -3000,
      "window_title": "...",
      "process_name": "...",
      "ocr_text_excerpt": "前 200 字符..."
    },
    ...
  ]
}
```

### 5.6 工具集对所有 agent 一视同仁

- 不区分"内部 main_loop 调用"还是"外部 Claude Code 调用"——都走 HTTP + token
- 这是 dogfooding：你自己用得不顺手的接口，外部 agent 也用不顺手

### 5.7 禁用工具（永远不做）

| 想做 | 为什么禁 |
|---|---|
| `summarize_today()` | 系统替模型总结 = 系统在创造语义 |
| `find_important_moments(date)` | "重要" 是语义 |
| `infer_task(time_range)` | 任务推断属模型层 |
| `auto_tag_segments` | 自动打标 = 写入时创造语义 |

agent 想要这些行为，**自己用 5 个工具组合多轮调用就能做到**——这才是 ReAct 范式。

---

## 6. Module 4: agent 接入与回答契约

### 6.1 接入协议

- HTTP API 是唯一接口（127.0.0.1:9876，token 鉴权）
- token 文件 `~/.cozmio/api_token`，权限 0600，cozmio 启动时生成
- agent 启动时读 token；不存在或鉴权失败返回 401

### 6.2 回答契约（agent 自我约束）

**Cozmio 不强制 agent 输出格式**——格式约束发生在 agent 那一端的 system prompt 里。

但本 spec 推荐（也是 demo 验证标准）所有"屏幕记忆问答"agent 都遵守这个回答结构：

```
判断：<一句话结论>
证据：
  1. <frame_id 或 segment_id> @ <timestamp> — <从证据里抽出的事实>
  2. ...
置信度：<0.0~1.0>
不确定点：<你 abstain 的地方>
可回看时间点：<frame_id 列表，用户点击可看截图>
```

这个格式的目的：**让用户能 verify 模型每一句话**。如果用户点 frame_id 看到的截图和模型描述对不上——那就是 hallucination，不是模型在工作。

### 6.3 ReAct 步数预算

agent 调工具有上限——参考 OSWorld-MCP 论文：

- Phase 1 推荐：单次问答最多 **15 轮工具调用**
- 超过 15 轮 agent 必须 abstain："信息不足以回答，建议你缩小问题范围"
- 这个 budget 由 agent 端的 prompt 控制，cozmio 不强制

### 6.4 abstain 条件（推荐写进 agent prompt，不是 cozmio 端）

agent 应该在以下情况明确说"我不知道"：

- `search_ocr` 返回 0 命中且 agent 已尝试 ≥3 个不同关键词
- `list_segments` 返回的段内全是 ocr_status='failed' 帧
- 用户问的时间范围之外（比如问"昨天的"，但数据库 oldest_day 是今天）

---

## 7. Module 5: 错误处理 / 隐私 / 测试

### 7.1 采集失败

| 失败 | 行为 |
|---|---|
| ffmpeg 启动失败 | health 暴露 `video_recorder=down`；自动降级到 JPEG 截图序列 |
| 单帧 OCR 失败 | `frames.ocr_status='failed'`，下游 search_ocr 不命中即可，不影响其它帧 |
| 磁盘满 | sampler 暂停采集；health 暴露 `disk_full=true`；用户清理后自动恢复（不需要重启） |
| SQLite WAL 损坏 | 启动时自动 checkpoint 修复；修复失败则保留旧 db.sqlite，新建一个，并 health 暴露 `db_recovery_required` |

### 7.2 隐私边界（Phase 1 最小集）

- **本地优先**：视频、OCR、SQLite 全部在 `~/.cozmio/screen_memory/`，零出网
- **可暂停**：托盘菜单加"暂停记录"按钮，按下后所有采集子工程停止；恢复时不补录中间时段
- **可全删**：托盘菜单加"清空所有屏幕记忆"按钮，一次性删除整个 `screen_memory/` 目录
- **不做**敏感词过滤、不做窗口黑名单、不做应用排除——这些都是写入时的语义判断，违反原则 0

> 用户想"不要记录我打开 KeePass 时的屏幕"——本期答案是：**用户自己点暂停**。下一个 spec 才考虑加规则黑名单（且要明确：黑名单触发时是停止采集，而不是采集后过滤——后者会僭越）。

### 7.3 测试

**单元测试**：
- 采集层：mock ffmpeg/OCR，断言写入的 SQL 行无禁用字段
- 存储层：写 1000 帧，验证 segments 切分边界正确（process_name 变化或 60s 间隔）
- 工具层：每个工具的参数边界（limit 上限、时间窗约束、404 处理）

**集成测试（demo 验证 spec）**：

跑一个 30 分钟的浏览 session：打开 5 个浏览器标签（包含明确的 OCR 关键词如 "7B 量化" / "RK3588" / "299元"），中间切到 IDE 写 5 分钟代码，再切回浏览器。

然后通过对话框问以下 5 个问题，agent 用 5 个工具回答；**人工 verify 每个 frame_id 的截图与模型描述一致**：

1. "我刚才在哪里看到 7B 量化？" — 期望 agent 调 `search_ocr("7B 量化")` 一次得到答案
2. "我这 30 分钟看了哪些网页？" — 期望 agent 调 `list_segments` + 多次 `read_segment`
3. "我什么时候从浏览器切到 IDE 的？" — 期望 agent 调 `list_segments` 找 main_process_name 切换点
4. "我刚才看到的 RK3588 价格是多少？" — 期望 agent 调 `search_ocr("RK3588")` + `get_neighbors` + 可能 `get_screenshot` 让 VLM 看
5. "我今天主要在干什么？" — 期望 agent 调 `list_segments(today)` + 多次 `read_segment`，归纳出几条事实，但**绝不**有"重要"、"主要任务"这种系统造的标签

**判定通过**：
- 5 题中至少 4 题，agent 给出的 frame_id 截图与回答描述一致（人工 verify）
- 任一题 agent 的回答中有 hallucination（无证据的描述）→ 整体不通过

---

## 8. Module 6: Future Extension Slots

未来 spec 接入时**不需要破坏 schema、不需要数据迁移**。

### 8.1 视觉 VLM 直接消费视频段

- 增加工具 `vlm_describe(frame_id)` 或 `vlm_describe_segment(segment_id, prompt)`
- 内部调本地 qwen3-vl 或外部 GPT-4V
- **关键约束**：VLM 的输出只在 agent 调用时产生，不入存储——保持原则 0

### 8.2 多源信号

- 浏览器扩展通道（直接写 url_visits 表，不通过 OCR 推 URL）
- IDE LSP 通道（新表 `ide_events`）
- 终端历史通道（新表 `shell_events`）
- 表 schema 解耦，每加一类源是 ADD COLUMN/ADD TABLE，不动旧表

### 8.3 变化检测（弱主动的种子）

- 后台任务定期跑 `frame_diff` / `ocr_diff`，结果写到独立表 `change_events`（与 frames 表关联）
- **关键约束**：change_events 只记录"diff 像素百分比"、"OCR 编辑距离"这类**事实数值**，不打"重要变化"标签
- 弱主动提醒（"我注意到你过去 1 小时在看 N 个开发板页面"）由 agent 在被问"我刚才在干什么"时**自己**用 list_segments + 数数得出，不是 cozmio 推送

### 8.4 MCP 包装

- 新增 `mcp_server` 模块，实现成 HTTP API 的客户端
- 工具映射：MCP tool `search_ocr` → 内部 `GET /tools/search_ocr`
- 这一步上线后 Claude Code / Cursor 装一次就永久能用

### 8.5 项目记忆

- 用户给某段时间打"项目标签"（agent 在被问时由模型生成 + 用户确认存盘）
- 标签是用户产生的（事实），不是系统推断的
- 新表 `user_tags`，不影响 frames/segments

---

## 9. 落地顺序（供编写计划阶段参考）

依赖顺序（不展开任务粒度）：

1. `screen_memory::storage` — SQLite schema（新增 frames / segments / window_meta_link / ocr_text / url_visits 表；与已有 fact_stream 的 JSONL 并行，不替换）
2. `screen_memory::capture::video_recorder` — ffmpeg 集成、1fps 录制、5 分钟分段、frames 表写入
3. `screen_memory::capture::ocr_runner` — PaddleOCR 集成、ocr_text FTS5 写入
4. `screen_memory::capture::window_meta_linker` — 读取 `fact_stream::reader` 已有窗口事件，建立与 frames 的时间对齐索引
5. segments 切分逻辑（基于 frames 表，按 process_name 变化或 60s 断裂切段）
6. 5 个工具的 HTTP 端点（新路由 `/tools/`，与已有 `/timeline` 路由共存）
7. token 鉴权复用已有 `agent_query_api::auth` 模块（不重写）
8. CI 静态检查（`screen_memory` crate 的 FORBIDDEN_FIELDS 扩展，包含屏幕记忆新增禁用字段）
9. 集成测试（§7.3 demo 流程）

---

## 10. 成功标准

完成时下列每一条都应可观测验证：

1. 启动 cozmio，连续 30 分钟浏览，`~/.cozmio/screen_memory/videos/<today>/` 至少 6 个 mp4 文件
2. SQLite 中 `frames` 表至少 1500 行（30 分钟 × 60 秒）；`ocr_text` FTS5 表非空
3. `GET /tools/search_ocr?query=<可见关键词>` 返回 ≥ 1 hit，且 hit 的 frame_id 通过 `get_screenshot` 取到的截图肉眼可见该关键词
4. §7.3 集成测试 5 题中至少 4 题通过（人工 verify）
5. CI 静态扫描：`FORBIDDEN_FIELDS` 列表中所有字段名在 `screen_memory` crate 内零匹配
6. `fact_stream` 和 `agent_query_api` 现有代码无修改（验证方式：`git diff cozmio/src-tauri/src/fact_stream/ cozmio/src-tauri/src/agent_query_api/` 输出为空）；5 个新工具端点在 `/tools/` 路径下可访问，与老端点共存

---

## 11. 与 5 月 21 日事实流 spec 的迁移说明

老 spec 的状态变更：从"独立子规格"变为"屏幕记忆模块的窗口元数据通道（已合并）"。

具体动作：

- 老 spec 文件**保留**，但顶部加一行 `Status: Superseded by 2026-05-21-screen-memory-design.md`
- 老 spec 第 §10 "成功标准" 第 4-6 条作废
- 实现层：老 spec 的 `fact_stream` 模块实现工作不启动；老 HTTP 端点不实现；直接进入屏幕记忆 spec 的实现

---

## 12. Glossary

- **Screen Memory（屏幕记忆）**：本地的视频 + OCR + 窗口元数据 + URL 访问的合集，作为 agent 可探索的历史环境
- **frame**：1 秒一帧的视频画面，含 frame_id、timestamp、video_path、offset_ms、可选 ocr_text
- **segment**：连续同一 process_name 的 frames 聚合，事实层面的最小聚合单位（不带语义标签）
- **window_event**：窗口标题/进程变化或 30 秒心跳记录（沿用老 spec）
- **5 工具**：search_ocr / list_segments / read_segment / get_screenshot / get_neighbors
- **ReAct 预算**：单次问答 agent 最多调工具 15 轮（推荐值，由 agent prompt 强制）
- **回答契约**：agent 必须按"判断 / 证据 / 置信度 / 不确定点 / 可回看时间点"格式输出（推荐值，由 agent prompt 强制）
- **原则 0**：写入时只存事实；语义判断只在 agent 调用工具回答时由模型完成
