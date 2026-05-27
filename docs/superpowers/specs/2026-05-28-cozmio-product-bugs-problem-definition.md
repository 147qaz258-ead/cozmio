# Cozmio 产品 Bug 文档(2026-05-28 实测 + 持续维护)

Date: 2026-05-28
Type: Bug 文档(问题定义 + 证据收纳柜,**不是修复方案**)
Status: Drafted, awaiting user accept

## 这份文档是什么

**只记录,不下结论**。它是后面所有 fix plan 的事实底:

1. **问题症状**(用户原话或截图,体感即事实)
2. **现场证据**(日志、trace、文件、字节;可重放、可索引)
3. **类型分类**(bug / 设计错 / 用户网络 / 未确定)
4. **假设根因 + 证实程度**(列候选,不强行收敛)
5. **反馈缺口**(还需要什么证据才能确定根因)
6. **副现象 / 关联观察**(可能跟主症状是同一个根)

## 这份文档不写

- ❌ 修复方案(下次写 fix plan)
- ❌ 改代码
- ❌ 工作量估算
- ❌ 优先级排期(只标严重度,不替用户排时间)

## 维护规则

- 修复某问题 → 在该问题下加 `## Fix` 段:日期 + commit hash + 验证证据
- 发现新问题 → 加 §N
- 发现新证据(原假设被证实/证伪)→ 在原问题下加 `## Update YYYY-MM-DD`
- **不删除旧条目**(留作 archeological record;旧错误判断帮我们诊断未来同类问题)

## 上下文

实测时间:2026-05-27 22:00 起。
配置:本地 ollama qwen3-vl:4b + 云端 gemini provider(provider_type=openai_compatible)。
Plan-C1 已 ship 三个 commit:
- `f6078f88` 工具架构重组
- `272d22c8` system.md Claude Code 11-section 框架
- `6cf3a64b`(估,飞轮 commit)

本文档基于:
- `%LOCALAPPDATA%\cozmio\recall_agent\traces\2026-05-27\01KSN70GQ2TFAARET49RPFJTP6.jsonl`(最新 chat trace,29 events,7459 字节)
- `%LOCALAPPDATA%\cozmio\world\current.md`(派生层最新输出,307 KB,1954 events)
- `%LOCALAPPDATA%\cozmio\world\days\2026-05-28.md`(今日全量)
- `%LOCALAPPDATA%\cozmio\fact_stream\2026-05-28\snapshots.jsonl`(603 snapshots)
- `%LOCALAPPDATA%\cozmio\screen_memory\screen_memory.db`(23 MB)+ `.db-wal`(41 MB)
- `%LOCALAPPDATA%\cozmio\screen_memory\videos\2026-05-28\`(17 segment 文件)
- `%LOCALAPPDATA%\cozmio\cozmio.log`(完整启动 + 运行日志)

---

## §1 — 模型用 `~/.cozmio/...` glob 必败

### 症状
chat trace 显示模型每次第一步调:
```json
{"event":"ToolCall","tool_name":"glob","arguments":{"pattern":"~/.cozmio/world/*"}}
```
服务端返回:
```
http_404: file_not_found: glob prefix C:\Users\29913\AppData\Local\cozmio\~\.cozmio\world: 系统找不到指定的路径
```
**模型按 system prompt 的"~/.cozmio/{world,memory}/"调,glob 必败**。

### 现场证据
- trace 文件(latest):2 处 ToolCall + 2 处 ToolResult 含上述失败
- 已读源码 `agent_query_api/tools/glob/mod.rs:27`:
  ```rust
  let absolute_pattern: PathBuf = if pattern_path.is_absolute() {
      pattern_path.to_path_buf()
  } else {
      ctx.data_dir.join(pattern)  // ← 直接拼字面 ~
  };
  ```
- 已读 `agent_query_api/tools/shared/path_validation.rs:42` 存在 `expand_tilde_to_data_dir`
- read 工具走 `canonicalize_under_roots` → 调 `expand_tilde`(已确认源码)
- grep 工具走 `canonicalize_dir_under_roots` → 调 `expand_tilde`(已确认源码)
- **glob 工具不走 expand_tilde**(已确认源码)

### 类型
**设计错**(不是 bug)。三工具行为不一致,RP-2 设计时给 read/grep 加了 tilde 展开,glob 漏了。

### 假设根因
glob `tool_glob` 函数缺一行 `expand_tilde_to_data_dir`。**证实程度:100%**(代码直接读到)。

### 反馈缺口
**无**。可直接修。

---

## §2 — current.md 1763 个 Frame 段中 99.66% 无 OCR 文本

### 症状
`world/current.md` 含:
- 1954 个 event(共)
- 1763 个 Frame 段
- **6 个 Frame 段含 ```ocr 内容块**(<1%)
- 其余 1757 个 Frame 只有 `frame_id: ULID`,屏幕上写了什么完全看不到

`world/days/2026-05-28.md`(今日全量)同样比例。

### 现场证据
```
==current.md OCR 段统计==
total chars: 307827
Frame 段数: 1763
含 ocr 段数: 6
```
- cozmio.log 大量 `[ocr_daemon stdout] {"frame_id":"...","ok":true,"hits":[{"text":"cpa","score":0.98,...}, ...]}` — daemon 在跑且**有真 OCR 输出**(看到字段如 "cpa"、"图库"、"文件夹"、用户屏幕上确实有的字)
- screen_memory db 主文件 **23 MB**;**WAL 文件 41 MB**(WAL > 主 db,典型 WAL bloat)
- `read_frames_in_range` 实现已读源码,SQL 正确:
  ```sql
  SELECT text FROM ocr_text WHERE frame_id = ?1 ORDER BY bbox_y1 ASC, bbox_x1 ASC
  ```
- writer 实现已读源码,`AppendOcrHits` 路径正确:
  ```sql
  INSERT INTO ocr_text (text, frame_id, bbox_x1, bbox_y1, bbox_x2, bbox_y2, confidence) VALUES (?1,?2,?3,?4,?5,?6,?7)
  ```
- `ocr_runner.rs:1549` `core.writer_tx.send(WriteRequest::AppendOcrHits(hits))` 返回值用 `let _ =` 吞了

### 类型
**重大回归 bug**。用户原话:"这模型我记得不是很稳定的吗之前,只不过有时候会漏帧而已,90 帧会漏 40 多帧" — 历史命中率 ~50%,现在 0.34%,**是回归**,不是新问题。

历史 baseline 来源:**用户记忆**(无文件证据)。本文档**不验证 baseline 是否准确**;但即使 baseline 有偏差,0.34% 命中率本身就是不可接受的产品状态。

### 假设根因(候选 4 个,未证实)

#### 候选 A:WAL 没 checkpoint,reader 读不到最新写入
- 证据:`db-wal=41MB > db=23MB` 极不正常
- 推理:`read_frames_in_range` 用 `SQLITE_OPEN_READ_ONLY`,默认 WAL 模式可读,但若 wal_autocheckpoint 未设置或 checkpoint 跑不完,长时间运行 WAL 会膨胀,**reader 可能 stuck 在旧快照**
- 证实方法:重启 cozmio.exe(关 db 时强制 checkpoint),再看 reader 输出;或 `PRAGMA wal_checkpoint(TRUNCATE)` 后再 query

#### 候选 B:OCR daemon stdout → channel 链路丢消息
- 证据:cozmio.log 看到 daemon 有 hits,但无对应 "AppendOcrHits sent" / "writer flushed N rows" 日志
- 推理:`ocr_runner.rs:1549` `let _ = core.writer_tx.send(...)` —— send 失败时返回 Err 被吞了。channel buffer 满 / writer thread 死 / panic 都看不到
- 证实方法:在 send() 后加 log 计数 + 把 Err 路径明示

#### 候选 C:OCR 写入有 schema 不匹配 / 静默失败
- 证据:writer flush 用单 transaction,任意一行 fail 整批 rollback
- 推理:某条 OCR text 含特殊字符 / 长度超限 / frame_id 外键约束 —— 整批 1000 hits 全丢
- 证实方法:writer flush 失败路径加 log;或 db checkpoint 后查 ocr_text 行数

#### 候选 D:`read_frames_in_range` 时间窗错位
- 证据:reader 用 `timestamp_ms < ?2` 上界,projector 传 `now_ms`
- 推理:OCR 写入是异步,reader 跑时新 frame 已在 frames 表,但 ocr_text 还在 channel 队列;30 分钟窗口累积应该够,**但只有 6 段说明不是单纯延迟问题**
- 证实方法:projector 传更早 to_ts(如 now - 60s),给 OCR 写入 30 秒缓冲

### 反馈缺口
**关键缺口,4 个候选都不能直接排除**。需要至少之一:
1. 直接 query db: `SELECT COUNT(*) FROM ocr_text` 当前值 + `SELECT COUNT(*) FROM frames` + `SELECT COUNT(*) FROM frames WHERE ocr_status='done'`
2. ocr_runner / writer 的运行时计数 log:send 多少 hits、insert 多少 row、有无 send 失败
3. db checkpoint 后再 query

**没这些数据,不能动手修**。

### 关联观察(同一根的可能下游)
- §6 派生层 markdown 看似"工作"(1954 events),但缺 OCR 让 99% 段空壳
- §3 模型不说话可能跟此关联(模型读 current.md 看到 frame_id 列表无内容,无法说"屏幕上写了 X")

---

## §3 — 模型多次 `completion_tokens: 0`,不说话只调工具

### 症状
用户截图 + 原话:"你为什么始终不说话"。

模型连续 3 次 turn `finish_reason: stop completion_tokens: 0`,只在用户**直接质问**后才用中文长答。

### 现场证据
trace 实测 8 个 ModelStreamEnd:
```
step=0 finish=tool_calls completion_tok=42 full_resp_len=0
step=1 finish=stop       completion_tok=0  full_resp_len=0  ← 工具结果回来后 0 token
step=0 finish=tool_calls completion_tok=33 full_resp_len=0
step=1 finish=stop       completion_tok=0  full_resp_len=0  ← 又 0 token
step=0 finish=tool_calls completion_tok=29 full_resp_len=0
step=1 finish=stop       completion_tok=0  full_resp_len=0  ← 第 3 次 0 token
step=0 finish=stop       completion_tok=134 full_resp_len=224  ← 用户质问后答了
step=0 finish=stop       completion_tok=181 full_resp_len=300  ← 一直能答
```

最终模型答的内容(被质问后):
> "抱歉。我之前一直处于工具调用和信息检索阶段,没有直接回答。"

— **模型自己确认**它有意没说,不是吐空。

### 类型
**未确定**。可能是:
- bug(stream sink 吞了 delta — 用户原话怀疑过)
- 设计错(prompt 没让模型工具完后总结)
- 模型问题(本地或云端模型工具调用循环行为差)

### 假设根因(候选 3 个,未证实)

#### 候选 A:reactor / stream sink 把 final delta 吞了
- 用户原话:"我感觉要不是我们程序把它吞了"
- 推理:云端 gemini provider 的 stream end event 是 `finish_reason=stop` 时 delta 是空,但 **HTTP response body 本身可能有 content** — 没看 raw 字节就不知道
- 证实方法:reactor.rs `on_text_delta` 加 raw byte 日志(每 chunk 多大 / 总 byte / 总 char)

#### 候选 B:prompt 没强制"工具调用完总结一句"
- 证据:Claude Code system.md 在 `getOutputEfficiencySection` 明确要求"Before your first tool call, briefly state what you're about to do. While working, give short updates at key moments"
- cozmio system.md(Plan-C1 RP-1 重写)**没有这条**
- 模型自己被质问后说"我之前一直处于工具调用和信息检索阶段,没有直接回答" — **它知道自己没说,且把"工具调用 = 不需说话"当默认**
- 证实方法:加这条到 system.md,再实测;若加完仍 0 token,排除候选 B

#### 候选 C:云端 gemini 的 tool_call → tool_result → finish_reason=stop 是它的正常行为
- 推理:Gemini 在 tool_calls 后允许 `finish_reason=stop` 直接停,等用户下一句
- 证实方法:换 ollama qwen3-vl 测同样 prompt,看 completion_tok 是否 > 0

### 反馈缺口
- **缺**:reactor `on_text_delta` 的 raw chunk 日志
- **缺**:用 ollama 跑同样问题的 trace 对比
- **缺**:HTTP raw body 抓包(候选 A 终极证据)

### 关联观察
- 用户兴奋点:"工具调用完应该说一句"是 Claude Code 行为 — Plan-C1 漏了
- 即使候选 B 是真的(只缺 prompt 一句),也要看候选 A 排除程度(可能两个都坏)

---

## §4 — 命令行窗口固定频率闪 2 下

### 症状
用户原话:"两个命令行突然跳出来闪两下,闪了之后就关闭,每次就固定频率,特别固定的跳出来闪两下,跳出来闪两下,很傻逼"。

### 现场证据
- `screen_memory/videos/2026-05-28/` 今日 17 个 segment 文件
- 平均节奏 ~10 分钟一个 segment 滚动 — 与用户感受的"固定频率"一致
- video_recorder 启 ffmpeg(开新文件)= 闪 1 次;关旧 ffmpeg(优雅关 / kill)= 闪 1 次。闪 2 次/segment = 与症状对齐

### 类型
**设计错**。Windows `std::process::Command` 默认显示 console window;需 `CommandExt::creation_flags(CREATE_NO_WINDOW)`(`0x08000000`)才 silent。

### 假设根因
ffmpeg 子进程未加 `CREATE_NO_WINDOW`。**证实程度:90%**(用户体感 + segment 滚动节奏一致;5% 不确定 = 可能 ffmpeg 自己 spawn console,不是 cozmio 控制的)。

### 反馈缺口
- 95% → 100%:在 `video_recorder.rs` grep `Command::new`,看是否真的没 `creation_flags`

---

## §5 — 云端 gemini IPv6 连不上

### 症状
截图 1:`Post "https://oauth2.googleapis.com/token": dial tcp [2607:f8b0:400e:c1b::5f]:443: connectex: A connection attempt failed`。

### 类型
**用户网络配置**。用户原话:"这个是我的问题,不用管"。

### 处理
**不处理**。

---

## §6 — 派生层是否工作?用户问的"问题"

### 答:**部分工作**

`current.md`:
- 30 分钟内 1954 events
- 170 WindowChange + 1763 Frame + 21 (其他)
- 时间序连贯,frame_id 完整,frontmatter 字段齐
- 文件大小 307 KB
- mtime 实时(2:06:21,我读的那一刻刚写)

`days/2026-05-28.md`:
- 今日全量,持续 append
- 文件大小约同等比例

**派生层骨架完全正常**,问题在:
- §2 拖累 — 99% Frame 段空壳,看起来像有内容但模型搜不到
- §1 拖累 — 模型用 `~/` 路径访问派生层永远失败

派生层本身**没 bug**。但**它的产品价值被 §1 + §2 双重锁死**。

### 关联观察 — 用户的兴奋有道理
"我有一瞬间感觉我的原始世界好像做对了" — 对的:Bronze + Silver 都跑,世界本身存在。死在**消费链路**(§1 工具)+ **OCR 链路**(§2)。

---

## §7 — chat trace 文件(用户问"持续更新的日志"在哪)

### 答

`%LOCALAPPDATA%\cozmio\recall_agent\traces\<date>\<session_id>.jsonl`

每个 chat session 一个文件:
- 格式:JSONL,每行一个 event
- 事件类型:SessionStart / UserMessage / ModelStreamEnd / ToolCall / ToolResult / Error / AgentResponse / SessionEnd
- 已读最新一份(7459 字节,29 events)— 完整记录用户 5 次问 + 模型 2 次答 + 4 次工具调用 + 4 次错误
- append-only,不需 db,**直接 cat 就能用**

### 用户洞见(被本文档吸纳)
"db 格式不利于查 / md 是 sqlit"。**对**。本文档证明:
- 调试 §1 §3:trace.jsonl + cozmio.log 三件套足够,**完全不需要 db**
- 调试 §2:**绕不开 db**(因为 OCR 数据量太大),但**前端展示(模型读)应该走 md,db 退到后端**

→ 这开了一个新设计 framing:`world/days/<date>/ocr/<frame_id>.txt` 的可能性,db 不再被 reader 直接读。**留下次设计讨论,不在本文档结论范围**。

---

## §8 — 关联观察(没成 bug 但记下来)

以下不是问题症状,是观察到的有意义事实,可能后面问题的支线:

### §8.1 17 个 video segment / 当天
今日已生成 17 个 mp4 segment,平均 ~10 分钟/段。这给 §4 ffmpeg 闪窗的频率证据,也给"未来 video segment 怎么进派生层"留了产品决策空间(目前 segment 不进 markdown,只在 db 里有元数据)。

### §8.2 fact_stream snapshots vs frames 数量比
- fact_stream `snapshots.jsonl` 今日 **603 行**
- screen_memory `frames` 今日数千行(估)
- **比例 1:多** — fact_stream 1Hz,screen_memory ~3Hz(每 ~330ms 一帧?)
- 派生层 current.md 1763 Frame 段 = 30 分钟内的 frame,平均 ~1Hz — **跟 fact_stream 一致,不是 screen_memory 的全采样**

**可能的洞见**:`read_frames_in_range` 实际拿的不是全部 frame,可能 join window_event_id 时丢了部分。**留作 §2 候选的下一层探查**。

### §8.3 OCR daemon 用 CPU 而不是 GPU
日志 `runtime_diagnostics ... selected_device: cpu, ocr_init_ok: false ...` —— 说明 GPU init 失败了,fallback 到 CPU。OCR 速度 30-60 秒/帧(从 `total_ms` 字段看),**慢得离谱**。

**可能的洞见**:OCR 太慢导致 backlog,channel 满或 writer 跟不上 — 间接关联 §2 候选 B / C。

### §8.4 旧 session_episode / shadow / decisions 目录还在磁盘
deprecation worker 已 archive 代码模块,但 `%LOCALAPPDATA%\cozmio\` 下:
- `decisions/`(5/24 后没动,1 个文件)
- `recovery/`(5/24 后没动)
- `shadow-mode/`(5/13 后没动)
- `event-log/`(5/6 后没动)
- `memory_protocol/`(5/24 后没动)

**这些是死产物**。本文档不讨论清理(留另一份 spec),只**记录还在那**。

---

## 严重程度排序

| # | 问题 | 严重度 | 类型 | 反馈状态 | 已证实 % |
|---|---|---|---|---|---|
| §1 | glob `~` 展开漏 | 🔴 致命 | 设计错 | 充足 | 100 |
| §2 | 99.66% Frame 无 OCR | 🔴 致命 | 重大回归 bug | **不足** | 0 |
| §3 | 模型不说话 | 🟡 中 | 未确定 | **不足** | 0 |
| §4 | ffmpeg 闪窗 | 🟢 低 | 设计错 | 充足 | 90 |
| §5 | 云端 IPv6 | — | 用户网络 | 不处理 | — |

---

## 已锁定的修复路径(高层)

按 systematic-debugging skill **NO FIXES WITHOUT RELIABLE FEEDBACK LOOP FIRST**:

### Phase 1 — 修可改的 + 造缺反馈
**可立即修**(反馈充足):
- §1 `tool_glob` 加 `expand_tilde`
- §4 ffmpeg 加 `CREATE_NO_WINDOW`

**加诊断 log 但不改产品逻辑**(为 §2 §3 造反馈):
- ocr_runner / writer 加 send/insert 计数 log
- reactor `on_text_delta` 加 raw chunk 日志
- 启动时打印 `db-wal` 大小 + frames/ocr_text 行数

### Phase 2 — 基于 Phase 1 数据修
- §2 OCR 写库链路修复(具体改哪一层基于 Phase 1 反馈)
- §3 模型不说话修复(prompt 还是 sink 基于 raw delta 日志)

### Phase 3 — 加 Claude Code "工具完总结一句"
- system.md 补 Claude Code `getOutputEfficiencySection` 同款"工具调用之间至少说一句"段
- 跟 §3 修复合并验证

**Phase 1+2+3 的实际 fix plan 单独写,不在本文档范围**。

---

## 维护历史(每次更新本文档加一条)

| 日期 | 改动 | 作者 |
|---|---|---|
| 2026-05-28 | 初版,记录 §1-§5 + §6-§8 关联观察 | 主 agent |
