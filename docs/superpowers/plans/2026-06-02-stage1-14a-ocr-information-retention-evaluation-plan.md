# Stage 1 Plan 14A: OCR Information Retention Evaluation

日期：2026-06-02

状态：READY_FOR_IMPLEMENTATION

定位：Plan 14 的执行前置评估补丁。

## 0. 为什么有这个计划

Cozmio 不是聊天 agent。聊天页只是验证入口，用来检查连续状态层 / Agent OS 的世界、记忆、工具、上下文是否真实闭环。

Plan 14 处理运行时上下文压缩与分级加载。它不能被理解成“优化聊天机器人上下文”。正确目标是：

```text
任何入口触发 Cozmio 时，系统都能用低成本恢复现场，
模型看到的是可消费的世界入口，
而不是原始 OCR / raw world / 旧工具结果的线性堆叠。
```

OCR 是 Cozmio 的信息获取基础层。当前不能凭感觉说 OCR 慢、OCR 乱、OCR 需要算法优化。必须先回答四个机械问题：

1. OCR 后端是否可用。
2. OCR 在真实截图上损失多少字符信息。
3. OCR 识别出的文字是否进入 screen_memory / world / Gold memory。
4. Recall 是否能通过工具或 Gold 入口拿回这些信息。

只有这些指标定位到 OCR 层本身，才进入 OCR 算法或模型参数优化。

## 1. 当前仓库真实状态

### 1.1 OCR runtime 已有性能报告，但不是信息损失报告

目录：`verification/ocr_runtime/`

已有文件：

- `bench_current_cpu.json`
- `bench_gpu.json`
- `bench_gpu_736.json`
- `bench_gpu_smoke.json`
- `bench_cpu_matrix.json`
- `fixtures/windows_screenshot_01.png` 到 `windows_screenshot_10.png`

当前事实：

- `bench_current_cpu.json` 显示 CPU safe 后端不可用，失败在 `import_paddleocr`，错误来自 Torch DLL 依赖。
- `bench_gpu.json` 显示 GPU 后端可用，PaddleOCR 初始化成功。
- `bench_gpu_736.json` 显示 `det_limit_side_len=736` 的 GPU 后端可用。
- 这些报告记录 backend、耗时、hit_count、image_count。
- 这些报告没有 ground truth 文本，因此不能计算信息损失百分比。

### 1.2 bench.rs 已有 OCR CER 计算，但依赖 expected_ocr_text

文件：`cozmio/src-tauri/src/bin/bench.rs`

当前事实：

- BenchCase 支持 `expected_ocr_text`。
- `score_ocr_accuracy()` 会调用 `/tools/search_ocr?query=<expected>&limit=5`。
- 使用 best hit 的 `matched_text` 计算 CER。
- 规则：

```text
PASS: CER <= 0.10
WARN: CER <= 0.30
FAIL: CER > 0.30 或无命中
```

缺口：

- Stage 1 unified eval 当前没有把 OCR 信息保留作为 active dimension。
- 现有 OCR fixtures 没有人工标注的 expected snippets。
- 现有 runtime OCR benchmark 与 Recall / world / Gold 消费没有串起来。

### 1.3 verification/README.md 当前只列四个 active surface

文件：`verification/README.md`

当前 active verification surface：

- `recall_bench/`
- `bench_runs/`
- `stage1/`
- `agent_memory_eval/`

缺口：

- `verification/ocr_runtime/` 当前属于事实存在的 OCR runtime evidence，但没有进入 Stage 1 active surface。
- 如果不把 OCR 信息保留纳入统一评估，之后会继续出现“感觉 OCR 有问题但不知道损失在哪”的循环。

## 2. 设计锁

### 2.1 本计划不优化 OCR 算法

本计划只建立评估闭环：

```text
截图 fixture / 真实 runtime frame
  -> OCR raw hit
  -> screen_memory index
  -> world projection
  -> memory runtime Gold
  -> Recall answer / tool trace
```

本计划不改：

- PaddleOCR 模型。
- 图像预处理算法。
- 截图频率。
- GPU/CPU runtime 安装方式。
- OCR 排版重建算法。

### 2.2 信息损失按链路分层计算

不要只给一个总分。每一层都要能单独定位。

```text
L0 fixture/capture coverage
L1 OCR text recognition
L2 screen_memory search reachability
L3 world projection reachability
L4 Gold memory reachability
L5 Recall answer grounding
```

每层输出：

```text
expected_count
observed_count
retention_rate
loss_rate = 1 - retention_rate
evidence_paths
failed_items
```

这些都是机械事实，不包含语义判断。

### 2.3 OCR 原始文本仍属于 Bronze

OCR raw text 不能默认进入模型大上下文。

允许进入模型的默认入口：

- Gold memory spine / branch index。
- handoff。
- world/current 的小型事实窗口。
- 可读路径 / source refs。

模型需要 OCR 原文时，通过工具读取：

- `search_ocr`
- `read_segment`
- `get_neighbors`
- `read` / `grep` 针对 world 或 memory 文件。

### 2.4 “视觉皮层”思想只落为机械处理

从用户粘贴的内容中保留这些方向：

- 时间锚定。
- 坐标和窗口锚定。
- source refs。
- OCR 置信度记录。
- 2D 到 1D 的机械排序或块组织。
- 增量事实写入。

禁止在代码里生成：

- 事件意义。
- 用户目标。
- 任务阶段。
- 任何 `AGENTS.md` 禁用清单中的字段。

## 3. Success Picture

### 路径 A：OCR 后端可用性

运行 OCR eval 后，报告明确显示：

- CPU 后端是否可用。
- GPU 后端是否可用。
- 当前默认后端是哪一个。
- 每张截图 OCR 耗时和 hit_count。
- 后端不可用时，错误层级和依赖路径。

### 路径 B：OCR 字符信息损失

对 10-30 张真实截图，每张有人工标注的 expected snippets。

运行后能得到：

- 每个 snippet 是否被 OCR 命中。
- best matched text。
- CER。
- hit recall。
- loss_rate。

### 路径 C：OCR 到世界/记忆的链路保留

对每个 expected snippet，报告能显示它在哪一层断掉：

```text
OCR raw hit exists
screen_memory search hit exists
world source ref exists
Gold memory source ref exists
Recall trace used evidence
```

### 路径 D：不误伤 Plan 14

Plan 14 执行者看到 14A 后，不再把 Cozmio 当聊天 agent，不再把 OCR 问题写进运行时上下文压缩主计划。

## 4. Acceptance Evidence

### 静态证据

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File verification/scan_stage1_no_field_protocols.ps1
```

期望：exit code 0。

### OCR 信息保留专项

新增命令：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File verification/ocr_runtime/run_information_retention_eval.ps1
```

期望：

- exit code 0/1/2：
  - 0 = hard dimensions PASS。
  - 1 = OCR 后端不可用或 hard retention FAIL。
  - 2 = WARN 或 ground truth 不足。
- 输出：

```text
verification/ocr_runtime/information_retention/<run-id>/report.json
verification/ocr_runtime/information_retention/<run-id>/report.md
verification/ocr_runtime/information_retention/latest.json
```

### 统一评估证据

更新命令：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/run_unified_agent_memory_eval.ps1
```

期望：

- report 中新增 `ocr_information_retention` 维度。
- 若没有 ground truth，维度为 `SKIP_WITH_REASON` 或 `WARN`，不能静默跳过。
- 若 ground truth 存在，输出 retention/loss 数值。

## 5. RP 列表

### RP-1：建立 OCR ground truth 目录和标注格式

**Current Truth**

- `verification/ocr_runtime/fixtures/` 已有 10 张 Windows 截图。
- 没有对应 ground truth。

**Implementation Shape**

新增目录：

```text
verification/ocr_runtime/ground_truth/
verification/ocr_runtime/ground_truth/windows_screenshot_01.json
...
verification/ocr_runtime/ground_truth/windows_screenshot_10.json
```

每个 JSON：

```json
{
  "image": "verification/ocr_runtime/fixtures/windows_screenshot_01.png",
  "labeled_at": "2026-06-02T00:00:00+08:00",
  "items": [
    {
      "id": "gt-001",
      "text": "literal text visible on screen",
      "bbox": null,
      "notes": ""
    }
  ]
}
```

字段说明：

- `text` 是人工可见文本。
- `bbox` 可空；有 bbox 时用于后续区域对齐。
- `notes` 只给标注人员，不进入模型。

**Key Path Tracing**

```text
fixture image
  -> ground_truth json
  -> OCR eval reads expected text
  -> OCR output compared by CER
```

**Risk -> Detection**

| 风险 | 怎么发现 |
|---|---|
| ground truth 写成模型摘要 | verifier 检查 items[].text 必须是可见字面量 |
| 没有足够样本 | report 标 `ground_truth_count`，不足 10 为 WARN |
| bbox 被当语义字段 | bbox 只用于坐标事实，不进入模型默认上下文 |

**Acceptance Evidence**

- 至少 10 张截图存在 ground truth。
- 每张至少 3 条 expected text。
- verifier 能读取并计数。

### RP-2：实现 OCR 信息保留评分脚本

**Current Truth**

- `scripts/ocr_benchmark.py` 能运行 OCR runtime benchmark。
- `bench.rs` 有 CER 算法，但它依赖在线 `/tools/search_ocr`。
- 当前没有离线 fixture -> OCR output -> CER 的专项脚本。

**Implementation Shape**

新增脚本：

```text
verification/ocr_runtime/run_information_retention_eval.ps1
scripts/ocr_information_retention_eval.py
```

`ocr_information_retention_eval.py` 输入：

```text
--fixtures verification/ocr_runtime/fixtures
--ground-truth verification/ocr_runtime/ground_truth
--backend paddle_gpu_736
--output verification/ocr_runtime/information_retention/<run-id>
```

输出 report schema：

```json
{
  "run_id": "...",
  "created_at": "...",
  "backend": "...",
  "backend_usable": true,
  "image_count": 10,
  "ground_truth_item_count": 30,
  "ocr_hit_recall": 0.0,
  "mean_cer": 0.0,
  "p95_cer": 0.0,
  "retention_rate": 0.0,
  "loss_rate": 0.0,
  "cases": []
}
```

Scoring：

- For each expected text, find best OCR hit by lowest CER.
- PASS item if CER <= 0.10。
- WARN item if CER <= 0.30。
- FAIL item if CER > 0.30 或无 OCR hit。
- `ocr_hit_recall = pass_or_warn_items / expected_items`。
- `loss_rate = failed_items / expected_items`。

**Key Path Tracing**

```text
ground_truth item
  -> OCR output candidates
  -> best CER
  -> item status
  -> aggregate retention/loss
```

**Risk -> Detection**

| 风险 | 怎么发现 |
|---|---|
| OCR backend 失败但 report PASS | backend_usable=false 时 hard FAIL |
| 只统计速度不统计文本 | report 必须有 `mean_cer` 和 `loss_rate` |
| 中文字符计算错误 | 使用 Unicode codepoint Levenshtein，与 bench.rs 口径一致 |

**Acceptance Evidence**

- report.json 存在。
- report.md 存在。
- latest.json 指向最新 run。
- 至少一个 case 记录 matched_text / expected_text / CER。

### RP-3：把 OCR 信息保留接入统一评估

**Current Truth**

- `verification/stage1/run_unified_agent_memory_eval.ps1` 是 Stage 1 单入口。
- `verification/README.md` 当前 active surface 不包含 `ocr_runtime/`。

**Implementation Shape**

修改：

```text
verification/stage1/run_unified_agent_memory_eval.ps1
verification/stage1/eval_manifest.json
verification/README.md
verification/eval_cleanup_manifest.json
```

新增维度：

```text
ocr_information_retention
```

维度状态：

- PASS：ground truth >= 10 images，backend usable，loss_rate <= 0.10。
- WARN：ground truth 不足，或 0.10 < loss_rate <= 0.30。
- FAIL：backend unusable，或 loss_rate > 0.30。
- SKIP_WITH_REASON：用户显式 `-SkipOcr`。

**Key Path Tracing**

```text
run_unified_agent_memory_eval.ps1
  -> run_information_retention_eval.ps1
  -> read latest.json
  -> set dimension ocr_information_retention
  -> report.json
```

**Risk -> Detection**

| 风险 | 怎么发现 |
|---|---|
| OCR eval 被静默跳过 | report 中必须出现维度 |
| 旧 verification surface 更乱 | README active surface 明确列出 `ocr_runtime/` |
| 没有 ground truth 导致误 FAIL | ground truth 不足走 WARN，不走 PASS |

**Acceptance Evidence**

- unified report 包含 `ocr_information_retention`。
- README active surface 更新为 5 个目录。

### RP-4：链路保留探针：OCR -> screen_memory -> world -> Gold -> Recall

**Current Truth**

- `bench.rs` 能通过 `/tools/search_ocr` 评估在线 OCR search。
- Plan 12 负责 world compression -> Gold。
- Plan 13 负责 `gold_consumption`。

**Implementation Shape**

新增可选在线探针：

```text
verification/ocr_runtime/probe_runtime_ocr_chain.ps1
```

输入：

```text
-ExpectedText <literal>
-DataDir C:\Users\29913\AppData\Local\cozmio
```

检查层级：

```text
L2 screen_memory: /tools/search_ocr returns hit
L3 world: world/current.md or world/days/*.md has source ref or text excerpt
L4 Gold: memory/chunks or branches has source ref
L5 Recall: latest trace used OCR/search evidence when answering case
```

注意：

- L3/L4 不要求完整 OCR 原文出现。
- 允许 source ref / frame_id / segment_id 作为保留证据。
- raw world 不作为默认上下文成功标准。

**Key Path Tracing**

```text
expected text
  -> search_ocr
  -> frame_id/segment_id
  -> world source ref
  -> Gold source ref
  -> Recall trace tool/result/final answer
```

**Risk -> Detection**

| 风险 | 怎么发现 |
|---|---|
| 强迫 Gold 保存原文导致文件膨胀 | verifier 接受 source ref，不要求 full text |
| 把 raw world 默认塞回模型 | `verify_recall_gold_memory_entrance.ps1` 仍检查 Gold 优先 |
| Recall 没消费但 OCR 正常 | L5 FAIL，定位到 Recall/context，而不是 OCR |

**Acceptance Evidence**

- report 能指出断层在 L2/L3/L4/L5 哪一层。
- 断层原因是文件/path/API 事实，不是模型语义评价。

### RP-5：建立“何时优化 OCR 算法”的决策门

**Current Truth**

- 用户指出 OCR 已多次优化，不能没有证据就说慢。
- 当前报告可证明后端速度/可用性，但不能证明文本损失。

**Implementation Shape**

新增文档：

```text
docs/superpowers/decisions/2026-06-02-ocr-optimization-decision-gate.md
```

决策规则：

```text
backend_usable=false
  -> 修 runtime/依赖/默认后端，不改算法

backend usable + loss_rate <= 0.10
  -> OCR 本身不是当前瓶颈，查 world/Gold/Recall 消费

0.10 < loss_rate <= 0.30
  -> 先查 ground truth、search tolerance、index/query，再决定是否调 OCR 参数

loss_rate > 0.30
  -> OCR 参数/模型/预处理进入优化候选

OCR raw PASS + L3/L4/L5 FAIL
  -> 禁止改 OCR 算法，修 world projection / compression / context consumption
```

**Key Path Tracing**

```text
OCR retention report
  -> decision gate
  -> choose runtime fix / index fix / world fix / memory fix / OCR algorithm work
```

**Risk -> Detection**

| 风险 | 怎么发现 |
|---|---|
| 又凭感觉改 OCR | decision doc 要求引用 report run_id |
| OCR 被无辜背锅 | L2 PASS + L3/L4/L5 FAIL 时 gate 禁止改 OCR |
| 指标变成一次性文件 | unified eval 每次跑出最新 OCR dimension |

**Acceptance Evidence**

- decision doc 存在。
- doc 引用最新 OCR retention report。
- 任何 OCR 算法优化计划必须引用该 decision gate。

### RP-6：同步 Plan 14 执行备注

**Current Truth**

- Plan 14 已派遣。
- Plan 14 文档强调运行时 context compressor，但标题和内容容易被误读为聊天 agent 优化。

**Implementation Shape**

新增短备注文件：

```text
docs/superpowers/plans/2026-06-02-stage1-14-execution-note.md
```

内容只写三条：

1. Cozmio 不是聊天 agent；聊天页是验证入口。
2. Plan 14 的 compressor 服务环境智能中枢的现场恢复，不服务聊天产品本身。
3. OCR 问题先跑 Plan 14A 信息保留评估，不能直接归因到 OCR 算法。

**Key Path Tracing**

```text
Plan 14 implementer
  -> reads execution note
  -> does not expand chat-only behavior
  -> does not add OCR algorithm work to Plan 14
```

**Risk -> Detection**

| 风险 | 怎么发现 |
|---|---|
| 执行者继续按聊天 agent 理解 | note 文件缺失或未被 claude-progress 引用 |
| Plan 14 被塞 OCR 优化 | Plan 14A 明确归口 OCR eval |

**Acceptance Evidence**

- execution note 存在。
- `claude-progress.txt` 下一步交接引用 Plan 14A 和 execution note。

## 6. 验证命令

静态护栏：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File verification/scan_stage1_no_field_protocols.ps1
```

OCR 专项：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File verification/ocr_runtime/run_information_retention_eval.ps1
```

统一评估：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/run_unified_agent_memory_eval.ps1
```

## 7. 完成标准

Plan 14A 完成时，必须能回答：

```text
OCR 后端是否可用？
OCR 字符损失率是多少？
损失发生在 OCR、screen_memory、world、Gold、Recall 哪一层？
当前是否有证据支持改 OCR 算法？
```

没有 ground truth 时，结论必须是：

```text
当前无法计算 OCR 信息损失百分比。
需要先完成 ground truth 标注。
```

不能写：

```text
OCR 估计不是问题。
OCR 需要优化。
```

## 8. A-F 自我审查

**A. 输入完整**

- 已读当前 OCR runtime evidence。
- 已读 `bench.rs` OCR CER 评分逻辑。
- 已读 unified eval active surface。

**B. Current Truth 真实**

- CPU safe 报告当前不可用。
- GPU 报告当前可用。
- 现有 OCR runtime report 没有 ground truth，因此不能计算损失百分比。

**C. 数据流闭环**

- fixture/capture 到 OCR。
- OCR 到 screen_memory。
- screen_memory 到 world。
- world 到 Gold。
- Gold/tool 到 Recall。
- Recall 到 unified eval。

**D. 语义边界**

- OCR eval 只看字面量、CER、source refs、路径、时间、计数。
- 不让代码判断屏幕内容的意义。

**E. 验收可裁决**

- report.json / report.md / latest.json。
- unified report dimension。
- loss_rate 数值。

**F. 口子词扫描**

- 本计划禁止凭感觉决定 OCR 优化。
- 优化动作必须由 report run_id 和 decision gate 触发。
