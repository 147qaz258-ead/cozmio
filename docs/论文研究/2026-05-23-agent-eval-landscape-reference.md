# Agent / 模型应用评测景观扫描

Date: 2026-05-23
Type: 参考资料（不是计划，不需要执行）
Scope: 业界 agent eval / memory agent benchmark 的现成资源汇总，给 cozmio 的 eval 体系做选型参考

---

## 0. TL;DR — 给 cozmio 看的结论

- 不需要从零造 eval harness。已经有 3 类成熟资源可以借力：**学术 benchmark（含 dataset）** + **业界 OSS eval 框架** + **trajectory-based eval 新范式**
- 跟 cozmio 最对口的 2 个学术 benchmark：**MemoryAgentBench**（ICLR 2026，记忆飞轮）+ **MIRIX/ScreenshotVQA**（屏幕记忆专用）
- 业界框架推荐次序：**DeepEval**（pytest 风格、有 ToolCorrectness metric）> **Promptfoo**（YAML、对外部 agent 框架 adapter 多）> **MLflow Evaluate**（成熟、judge 训练支持好）
- cozmio 已有 `verification/recall_admission_eval/` 框架方向是对的，但工具栈是 PowerShell + ad-hoc Python——可以**保留方法论（6 维 + 7 选 1 decision），换底层为 DeepEval pytest fixture**，省一半工程

---

## 1. 跟 cozmio 直接相关的学术 Benchmark

### 1.1 MemoryAgentBench (ICLR 2026)

[GitHub](https://github.com/HUST-AI-HYZ/MemoryAgentBench) · [Paper](https://arxiv.org/abs/2507.05257) · [HF Dataset](https://huggingface.co/datasets/ai-hyz/MemoryAgentBench) · MIT · 341 stars

**测什么**：LLM agent 的记忆能力，拆成 4 个核心能力：

| 能力 | 简称 | 数据集 | Cozmio 对位 |
|---|---|---|---|
| Accurate Retrieval | AR | event_qa / ruler_qa1 / ruler_qa2 | Recall agent 跨 segment 找历史画面 |
| Test-Time Learning | TTL | ICL_banking / ICL_clinic / ICL_nlu / ICL_trec | Curator 写过的 procedures 下次能用上 |
| Long-Range Understanding | LRU | detectiveQA | 跨天问"上周三我看了什么" |
| Conflict Resolution | CR | fact_mh / fact_sh | Curator supersede 旧记忆，新查询拿不到旧版本 |

**关键设计哲学**：*"inject once, query multiple times"* — 一段长上下文对应多个问题。这跟你"屏幕证据一次写入、多次问"完全同形。

**怎么借力**：直接照抄 4 个能力分类作为 cozmio recall_chat_eval 的 case category。比当前的 `time_anchor_*` / `tool_failure_recovery_*` 更通用、更可比。

复用难度：⭐⭐（dataset 是英文 long-context QA，跟屏幕场景不直接对接；学的是**case 分类法**，不是 dataset 本身）

---

### 1.2 MIRIX / ScreenshotVQA (Multi-Agent Memory System)

[Paper](https://arxiv.org/abs/2507.07957) · [HF Papers](https://huggingface.co/papers/2507.07957)

**测什么**：屏幕记忆专用 benchmark。**ScreenshotVQA** dataset 含近 20000 张高分辨率电脑截图序列，要求模型理解上下文回答问题。MIRIX 比 RAG baseline 高 35%、存储省 99.9%。

**Cozmio 对位**：你做的就是这个东西。屏幕记忆 spec §7.3 demo（5 题人工 verify）跟 ScreenshotVQA 是同形评测，只是 cozmio 的版本是手工 + 5 题，论文版本是 20000 帧 + 自动评分。

**怎么借力**：
- 短期：照搬 ScreenshotVQA 的题型作为 Recall agent 5 工具的固定测试集（屏幕记忆 spec §7.3 已经在做，可扩展）
- 长期：等你积累 50 个 runtime_human_labeled cases 后，把 ScreenshotVQA 的子集导入做 cross-validation

复用难度：⭐⭐⭐（dataset 量大，自动评分需要部署；学的是"屏幕历史 + 多轮 QA"的评测形态）

注意：MIRIX 自己做了 6 类记忆 + 多 agent 系统，**不要照搬架构**——你 spec 已经决定不走那条路。只借评测形态。

---

### 1.3 你已有的两份论文（提醒）

`docs/论文研究/` 下：

- **ProAgentBench** (arxiv 2602.04482) — Proactive assistance；What/When/How to Assist 三轴评分。你已经精读过、并对位到了"5 分钟历史窗口"的设计上
- **EvoMemBench** — 记忆自演化评测；本计划没用到，但跟 Curator 飞轮直接对应，未来 Curator eval 该用

---

### 1.4 其它可能用到的学术资源

| Benchmark | Paper | Fit |
|---|---|---|
| **MemGUI-Bench** | [HF dataset](https://huggingface.co/datasets/lgy0404/memgui-bench-trajs) | 128 mobile GUI tasks，89.8% 跨时空记忆。对位你"屏幕历史 + 跨段问题"形态 |
| **TRAJECT-Bench** | [arxiv 2510.04550](https://arxiv.org/html/2510.04550v1) | Trajectory-aware tool use eval，breadth (parallel) + depth (chain) 两轴 |
| **TRACE / SCOPE** | [arxiv 2510.19186](https://arxiv.org/html/2510.19186v1) | Tool-augmented dialogue 多 facet 评测；自动发现错误模式 |
| **GAIA** | (业界标准) | 大型 agent benchmark；TRACE framework 也用它 |
| **VAKRA** | [IBM 公告](https://www.ibm.com/new/announcements/introducing-vakra-benchmark) | Multi-hop multi-source tool calling for enterprise agents |

---

## 2. 业界 OSS Eval 框架（落地能用的代码库）

### 2.1 DeepEval ⭐ 首推

[GitHub](https://github.com/confident-ai/deepeval) · [Docs](https://docs.confident-ai.com/) · [AI Agent eval guide](https://deepeval.com/guides/guides-ai-agent-evaluation)

**形态**：pytest 风格的 LLM eval 框架。一个 test_case = 一段 LLMTestCase + 若干 metric assertion。

**关键 metric**（直接对应 cozmio 的几个 RP）：

- **ToolCorrectness** ([docs](https://docs.confident-ai.com/docs/metrics-tool-correctness)) — 测 agent 是否调对了工具、参数对不对。直接对应 cozmio RP-2（list_segments parse_failed）+ RP-1（瞎编时间戳 → tool 参数 from_ts/to_ts 错）
- **AnswerRelevancy** — 答案是否回答了用户问题
- **ContextualPrecision/Recall** — RAG 场景下检索的 precision/recall
- **Faithfulness** — 输出是否忠于上下文（防幻觉）

**示例**（业界标准用法，[源](https://www.confident-ai.com/docs/llm-evaluation/unit-testing-cicd)）：

```python
import pytest
from deepeval.test_case import LLMTestCase
from deepeval.metrics import AnswerRelevancyMetric, ToolCorrectnessMetric
from deepeval import assert_test

@pytest.mark.parametrize("test_case", dataset.test_cases)
def test_recall_agent(test_case: LLMTestCase):
    assert_test(test_case, metrics=[
        AnswerRelevancyMetric(threshold=0.7),
        ToolCorrectnessMetric(threshold=0.9),
    ])
```

**Cozmio 适配**：
- 你 6 维评分（task_relevance / evidence_grounding / actionability / interruption_cost / hallucination_risk / stability）→ 大部分能映射到 DeepEval 现成 metric，剩下的写自定义 metric（DeepEval 支持 G-Eval custom rubric）
- pytest 集成意味着 `cargo test` 那种"绿就 ship"心态可以**复用**到 agent 测试（但不是普通软件 e2e，是 case-based 评分）
- 缺点：只在 Python 生态。cozmio 是 Rust+Tauri，要么你写一个 sidecar Python 测试进程，要么用 PyO3 桥接

注：DeepEval 的内容已根据原始文档[改写以符合许可](https://docs.confident-ai.com/)。

复用难度：⭐⭐（要建 Python 测试环境；但学习曲线最低）

---

### 2.2 Promptfoo

[Docs](https://promptfoo.dev/docs/configuration/guide/) · [评估 OpenAI Agents](https://www.promptfoo.dev/docs/guides/evaluate-openai-agents-python/) · [评估 LangGraph](https://www.promptfoo.dev/docs/guides/evaluate-langgraph/)

**形态**：YAML 配置驱动的 prompt / agent eval。每个 prompt 跑一组 test case，case 含输入 + 一组 assertion。

**关键能力**：
- 多 agent framework adapter：OpenAI Agents SDK / Google ADK / LangGraph / CrewAI 都有现成 wrapper
- 内置 OpenTelemetry trace 检查：直接 assert "agent 调用过 X 工具"、"trace 里有 Y span"
- [RAG eval 专题](https://promptfoo.dev/docs/guides/evaluate-rag) 含 context_recall / context_relevance metric

**示例**（YAML 形态，[改写自 Promptfoo 文档](https://promptfoo.dev/docs/configuration/guide/)）：

```yaml
prompts:
  - "Recall Agent system prompt..."
providers:
  - id: cozmio-recall-agent
    config:
      transformResponse: # 拿到 trace 后做断言
        contains_tool_call: list_segments
tests:
  - description: "现在屏幕是什么"
    vars:
      now: 2026-05-23T14:31:43+08:00
      question: 现在屏幕是什么内容
    assert:
      - type: javascript
        value: |
          // ToolCall.from_ts 必须是当前年
          output.tool_calls.every(tc => 
            new Date(tc.arguments.from_ts).getFullYear() >= 2025)
      - type: contains
        value: "[frame_id:"
```

**Cozmio 适配**：
- 比 DeepEval 更适合"声明式"风格的人；YAML 写起来比 pytest 直观
- 自定义 provider 比较灵活：可以写个 Tauri command client，让 promptfoo 通过本地 IPC 跑你的 recall agent
- 缺点：做复杂自定义 metric 不如 DeepEval 顺手

复用难度：⭐⭐

---

### 2.3 MLflow Evaluate

[首页](http://www.mlflow.org/top-5-agent-evaluation-frameworks/)

**形态**：MLOps 平台自带的 agent eval。最大优势：广覆盖 metric + LLM judge + 人工 label 反向训练 judge。

**Cozmio 适配**：
- 你 `verification/recall_admission_eval/` 已经在累积 fixture cases，未来要让人工 label runtime traces 时，MLflow 的 judge-from-feedback 闭环可以直接用
- 缺点：MLflow 是 ML 平台，引入它意味着你项目变成"AI 系统 + ML 平台"两套基础设施。Cozmio 是单机桌面应用，引入比例不对

复用难度：⭐⭐⭐⭐（重，未必值得）

---

### 2.4 Inspect AI / Ragas / Langfuse / Phoenix（速览）

| 工具 | 一句话 | 何时用 |
|---|---|---|
| **Inspect AI** | UK AISI 出的学术派 eval framework，代码漂亮，benchmark 复现首选 | 想跑 MemoryAgentBench / GAIA 等学术 benchmark |
| **Ragas** | RAG 专用 metric 库（context_precision, faithfulness, answer_correctness） | Cozmio 后期想测 Recall agent 的 retrieval 质量 |
| **Langfuse** | 开源 trace observability + eval | 想要 trace 可视化 + 一键打分 |
| **Phoenix** (Arize) | 同上类似定位，Python+JS SDK 全 | 同上 |

---

## 3. 新趋势：Trajectory-Based Evaluation

### 3.1 为什么传统的"测最终答案"不够

引用 [Olson 2026 评测综述](https://www.randalolson.com/2026/03/06/top-tools-to-evaluate-and-benchmark-ai-agent-performance-2026/) 大意：客服 agent 工具调用准确率 100% 也可能违反 policy；研究 agent 调对了 API 也可能给出领域专家拒收的总结。**只看 output 不够，要看 trajectory。**

> 内容已根据许可改写。

### 3.2 业界标准答案：trace 即 testable artifact

[Solo.io 评测综述](https://www.solo.io/blog/agentic-quality-benchmarking-with-agent-evals)：用 evals，把 agent end-to-end workflow 的 trace 抓出来，对它打分。

**这就是 cozmio 已经在做的事情**：
- `recall_agent/traces/<date>/<sid>.jsonl` 已经记录完整 ReAct（SessionStart / UserMessage / ModelStreamEnd / ToolCall / ToolResult / AgentResponse / SessionEnd）
- `memory_curator/consumption.jsonl` 已经记录 Curator 每次跑的事实
- `recall_admission_eval/traces/<case>.json` 已经把 trace 当 testable 单元

你**不缺 trace 数据，缺的是评分器**。这正是 §2 那些框架做的事。

### 3.3 几篇值得看的 trajectory 论文

- **TRAJECT-Bench** ([arxiv 2510.04550](https://arxiv.org/html/2510.04550v1)) — breadth (parallel calls) + depth (interdependent chains) 两轴
- **TRACE/SCOPE** ([arxiv 2510.19186](https://arxiv.org/html/2510.19186v1)) — 自动发现错误模式 + 自动生成评估 rubric
- **Validatable Trajectory** ([arxiv 2510.00415](https://arxiv.org/html/2510.00415v3)) — Validate-by-Reproduce paradigm，trajectory 必须可复现才算合法

---

## 4. Cozmio 该怎么挑 — 选型决策建议

### 4.1 短期（这次 RP-1/2/3 修完）

不动现有 `recall_admission_eval` 工具栈（PowerShell + Python ad-hoc）。
**新建的 `recall_chat_eval/` 直接用 DeepEval pytest 形态**。

理由：
- pytest 能跟 cargo test 工作流并存（不冲突）
- ToolCorrectness metric 直接覆盖 RP-2（parse_failed）和 RP-1（瞎编时间戳的工具参数）
- 自定义 metric 写起来快（几行 Python）
- 不引入 MLflow / Langfuse 这种重平台

具体操作：

```
verification/recall_chat_eval/
├── conftest.py             # pytest fixture：启动 cozmio + 拿 trace
├── test_time_anchor.py     # RP-1 case：3 个 LLMTestCase，断言 ToolCorrectness
├── test_tool_recovery.py   # RP-2 case：3 个，断言 trace 里无 parse_failed
├── test_progress_events.py # RP-3 case：3 个，断言 trace 序列完整
├── metrics/
│   ├── time_anchor.py      # 自定义 G-Eval rubric
│   └── evidence_ref.py
├── datasets/               # LLMTestCase 集合 (YAML or JSON)
└── README.md
```

跑：`pytest verification/recall_chat_eval/`

### 4.2 中期（积累 50+ runtime_human_labeled cases 后）

照 MemoryAgentBench 4 类能力把 cases 重新组织：

```
recall_chat_eval/datasets/
├── accurate_retrieval/      # 20 cases
├── test_time_learning/      # 10 cases  
├── long_range_understanding/# 10 cases
└── conflict_resolution/     # 10 cases
```

这样能让 cozmio 的 eval 结果跟学术 benchmark 直接可比。

### 4.3 长期（cozmio 发布前）

- 引入 ScreenshotVQA 子集（500 帧 / 50 题）做 cross-validation
- 引入 Promptfoo 做"用户视角的 happy-path"测试（YAML 写起来好维护）
- DeepEval + Promptfoo 双轨：DeepEval 跑 component-level（tool / memory / prompt 单独测），Promptfoo 跑 e2e user-flow

### 4.4 不该做什么

- **不要**引入 MLflow / Langfuse / Phoenix 这类重 observability 平台。Cozmio 是单机桌面，不需要团队 dashboard
- **不要**自己造 6 维评分的判分代码。直接用 DeepEval 的 G-Eval custom metric，传 rubric 字符串 + threshold 就行
- **不要**追 SOTA benchmark。MemoryAgentBench 你只学**case 分类法**和**inject-once-query-many 设计哲学**，不照抄 dataset
- **不要**让 eval 跑得太慢挡开发循环。DeepEval 默认每个 metric 都调一次 LLM judge，本地 qwen3-vl:4b 顶不住——judge 用云端 API（开发期），或写规则版本 metric（CI 期）

---

## 5. 资源 quick-link 一览

### 5.1 学术 Benchmark / Dataset

- [MemoryAgentBench (ICLR 2026)](https://github.com/HUST-AI-HYZ/MemoryAgentBench) — MIT，341 stars
- [MIRIX paper](https://arxiv.org/abs/2507.07957) / [ScreenshotVQA](https://huggingface.co/papers?q=ScreenshotVQA) — 屏幕记忆专用
- [MemGUI-Bench dataset](https://huggingface.co/datasets/lgy0404/memgui-bench-trajs) — Mobile GUI agent 记忆
- [LongMemEval](https://github.com/HUST-AI-HYZ/MemoryAgentBench) — 集成在 MemoryAgentBench

### 5.2 OSS Eval 框架

- [DeepEval](https://github.com/confident-ai/deepeval) — pytest 风格 ([Agent guide](https://deepeval.com/guides/guides-ai-agent-evaluation))
- [Promptfoo](https://promptfoo.dev/docs/configuration/guide/) — YAML 风格 ([Agent adapters](https://www.promptfoo.dev/docs/guides/evaluate-openai-agents-python/))
- [MLflow Evaluate](http://www.mlflow.org/top-5-agent-evaluation-frameworks/) — 重 ML 平台
- [openai/evals](https://github.com/openai/evals) — OpenAI 官方
- [Inspect AI](https://github.com/UKGovernmentBEIS/inspect_ai) — UK AISI 出品（学术派）
- [Ragas](https://github.com/explodinggradients/ragas) — RAG 专用 metric
- [Langfuse](https://github.com/langfuse/langfuse) / [Phoenix](https://github.com/Arize-ai/phoenix) — Trace observability

### 5.3 业界综述（背景阅读）

- [Latitude 2026 Agent Eval Tools 对比](https://latitude.so/blog/agent-evaluation-tools-comparison-product-specific-vs-generic-benchmarks)
- [Olson 2026 Top Tools](https://www.randalolson.com/2026/03/06/top-tools-to-evaluate-and-benchmark-ai-agent-performance-2026/)
- [FutureAGI 2026 OSS Stack](https://futureagi.com/blogs/open-source-stack-ai-agents-2025)
- [Solo.io Agentic Evals](https://www.solo.io/blog/agentic-quality-benchmarking-with-agent-evals)

> 部分概述内容已根据原始资料改写以满足许可要求。

### 5.4 Trajectory-Based Eval 论文

- [TRAJECT-Bench](https://arxiv.org/html/2510.04550v1)
- [TRACE / SCOPE](https://arxiv.org/html/2510.19186v1)
- [Validatable Trajectory](https://arxiv.org/abs/2510.00415)
- [Proxy State-Based Eval](https://arxiv.org/html/2602.16246v2)

---

## 6. 给计划文档的指针

如果接手 RP-4 的人想换框架：

- 沿用本计划 §RP-4 的**方法论**（baseline / variant / 6 维 / decision），它来自 `.agents/skills/project-agent-eval/`，跟 DeepEval 的 G-Eval 兼容
- 把工具栈从 PowerShell + ad-hoc Python 换成 **DeepEval pytest**，重写 `score_one_trace.py` → 改成 `metrics/<name>.py`
- 这一切都是兼容改动，不是新方向；本扫描不动 RP-1/2/3 的内容

---

## 7. Glossary

- **Trajectory-based eval**：以 ReAct / 工具调用 / state transitions 的完整 trace 为评测单位，而不是仅看最终 output
- **G-Eval**：DeepEval 的 LLM-as-judge 框架，传 rubric 字符串 + threshold 即生成 metric
- **Inject-once-query-many**：MemoryAgentBench 的设计哲学，一段长上下文配多个问题
- **Validate-by-reproduce**：trajectory 必须能在受控环境复现才算合法（TRACE 框架）
- **Component-level vs e2e**：组件级 = 单测 prompt / tool / memory；e2e = 整个 agent flow（你说"e2e 没用"指的是后者；component-level eval 是有用的）
