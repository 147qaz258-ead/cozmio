# Stage 1 Plan 13: Unified Agent And Memory Evaluation Gate

Date: 2026-06-02

Tier: 2 locked plan

Spec inputs:

- `docs/superpowers/specs/2026-05-31-agent-loop-methodology.md`
- `docs/superpowers/specs/2026-06-01-world-digestion-pipeline-design.md`
- `docs/superpowers/plans/2026-06-01-stage1-10-runtime-directory-and-long-term-memory-redesign-plan.md`
- `docs/superpowers/plans/2026-06-01-stage1-11-world-digestion-pipeline-plan.md`
- `docs/superpowers/plans/2026-06-02-stage1-12-bounded-world-compression-loop-plan.md`
- `.agents/skills/recall-agent-bench/SKILL.md`
- `.agents/skills/agent-eval/SKILL.md`

This plan creates one unified evaluation gate for Cozmio's Recall agent,
long-term memory, world compression, and future skill flywheel.

The goal is not to add another verification folder. The goal is to stop treating
scattered PASS scripts as product capability. A memory system is only real when
it writes useful Gold memory, routes that memory back into context, answers from
it with source evidence, and preserves quality across later runs.

## External Methodology

This plan borrows methodology from four families of public evaluation systems:

- Agent task benchmarks such as OSWorld and WebArena measure end-to-end agent
  behavior against tasks and traces, not just code compilation.
- RAG evaluation frameworks such as RAGAS separate answer relevance, context
  recall, faithfulness, and source grounding.
- Long-context / long-memory benchmarks such as LoCoMo test cross-session,
  temporal, and multi-hop memory behavior.
- OpenAI Evals-style harnesses make cases, runs, report JSON, and regression
  comparison first-class artifacts.

Methodology applied to Cozmio:

- evaluate the trace, not only the final answer;
- evaluate memory consumption, not only memory creation;
- evaluate source grounding, not only text fluency;
- compare against a baseline run;
- write one report card that every later plan must read.

References:

- `https://os-world.github.io/`
- `https://webarena.dev/`
- `https://docs.ragas.io/`
- `https://arxiv.org/abs/2402.17753`
- `https://github.com/openai/evals`

## Current Truth

Current repository evidence:

- Repository root has one top-level `verification/` directory and one nested
  `cozmio/verification/` directory.
- Root `verification/` currently contains 18 first-level verification
  subdirectories:
  `bench_runs`, `box_kiosk`, `box_standalone`, `cozmio_eval_v1`,
  `cozmio_eval_v2_bronze_gold`, `e2e`, `eval_2026-05-17`,
  `existential_prompt_smoke`, `observer_context_boundary`, `ocr_runtime`,
  `probes`, `real_runtime_chat_e2e`, `recall_admission_eval`, `recall_bench`,
  `recall_chat_eval`, `runtime_verification_2026-05-24`,
  `screen_memory_mainline_2026-05-25`, and `stage1`.
- Nested `cozmio/verification/` contains a second `stage1/` report path. This
  is a duplicate-looking verification root and must be classified before future
  plans cite it.
- `verification/bench_runs/` contains historical Recall bench runs.
- `verification/recall_bench/suite.default.json` has six baseline cases:
  time anchors, OCR search, out-of-range abstain, and one memory lookup.
- `.agents/skills/recall-agent-bench/SKILL.md` says bench is the only backend
  behavior evidence for Recall-related backend changes.
- `verification/stage1/` contains many wiring scripts:
  runtime contract, world liveness, model trace, memory runtime freshness,
  memory tree roundtrip, bounded world compression, trigger integration, and
  Gold memory entrance.
- `verification/cozmio_eval_v1` and `verification/cozmio_eval_v2_bronze_gold`
  exist as older memory eval attempts.
- There is no single scorecard that combines:
  - Stage 1 runtime freshness;
  - model-run trace quality;
  - compression closure;
  - Gold memory consumption;
  - Recall answer quality;
  - regression delta against previous run.
- Several scripts can pass while the product remains incomplete. Example:
  a compression script can prove chunks exist without proving Recall consumed
  them in a later answer.
- There is no cleanup policy for obsolete verification systems, screenshots,
  probe outputs, or historical eval experiments.

Conclusion:

Plan 13 must make `bench` the scorecard nucleus, and make Stage 1 scripts
evidence collectors feeding a single agent-memory report. It must not create a
parallel eval culture.

## Product Type

Agent system evaluation.

Reason: the plan evaluates model loops, tools, memory, traces, runtime files,
source refs, and user-visible answers.

## Locked Design Decisions

1. There is one top-level scorecard for Stage 1 agent and memory quality.
2. The scorecard path is `verification/agent_memory_eval/<run-id>/report.json`.
3. The existing Recall bench remains the behavior-eval nucleus.
4. Stage 1 PowerShell scripts become evidence collectors or preflight gates.
5. A script PASS without a scorecard PASS cannot claim product capability.
6. Static checks, runtime freshness, and agent behavior are separate layers.
7. Memory creation and memory consumption are separate dimensions.
8. The report must compare current run against a baseline run when available.
9. Evaluation code may measure mechanical facts and compare expected outputs.
10. Evaluation code must not add model-facing semantic labels to runtime context.
11. Human review is allowed for curated cases, but the final report must state
    which dimensions are mechanical and which are human-labeled.
12. Skill discovery evaluation is deferred until this gate exists.
13. Verification cleanup is part of the plan, not a later manual chore.
14. No verification directory is deleted until it is classified as active,
    archived evidence, or removable.
15. The final active Stage 1 verification surface must have one documented
    entrypoint.

## Evaluation Layers

```text
L0 Static Guard
  cargo check, Gate-0, forbidden protocols, architecture limits

L1 Runtime Evidence
  files exist, fresh mtimes, logs, cursor advance, trace completeness

L2 Agent Behavior
  tool call correctness, final answer, source grounding, abstain, time anchor

L3 Memory Behavior
  compression closure, Gold consumption, source drilldown, answer delta

L4 Longitudinal Behavior
  repeat runs, regression comparison, skill-candidate readiness
```

Each layer must produce machine-readable facts. The final report may summarize
them in Markdown, but JSON is the source of truth.

## Score Dimensions

The unified scorecard contains these dimensions.

| Dimension | What It Measures | Source |
|---|---|---|
| `static_guard` | build and field-protocol safety | cargo + Gate-0 |
| `runtime_liveness` | fact/world/memory loops are producing fresh artifacts | Stage 1 scripts |
| `trace_integrity` | model runs have start/end, steps, tools, errors | bench + model_run_trace |
| `tool_call_correctness` | agent chooses expected tools | existing bench |
| `evidence_grounding` | answer carries usable source refs | existing bench + memory cases |
| `time_anchor` | temporal range is mechanically sane | existing bench |
| `abstain_correctness` | agent refuses unsupported memory claims | existing bench |
| `compression_closure` | buffers become chunks/branches/spine with cursor advance | Plan 12 scripts |
| `gold_consumption` | Recall reads spine/tree/branch/chunk before raw evidence | new memory cases |
| `source_drilldown` | answer source refs can open raw evidence | memory roundtrip script |
| `answer_relevance` | answer addresses the user question | eval case expected answer |
| `memory_retention` | compressed Gold keeps facts needed by later questions | fixture + runtime cases |
| `regression_delta` | current run compared with selected baseline | bench compare |

Dimension status values:

```text
PASS
WARN
FAIL
SKIP_WITH_REASON
```

`SKIP_WITH_REASON` is acceptable only when the report names the missing
precondition, such as no runtime Gold memory yet.

## Acceptance Evidence

### Unified report exists

- Command:
  `powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/run_unified_agent_memory_eval.ps1`
- Expected: exit code 0, 1, or 2 using bench-style semantics.
- File evidence:
  - `verification/agent_memory_eval/<run-id>/report.json`
  - `verification/agent_memory_eval/<run-id>/report.md`
  - `verification/agent_memory_eval/<run-id>/raw/`
  - `verification/agent_memory_eval/latest.json`

### Existing bench remains the nucleus

- Command:
  `cd cozmio/src-tauri; cargo run --release --bin cozmio-eval -- bench`
- Expected:
  - output still lands under `verification/bench_runs/<ts>/`;
  - unified eval imports latest bench report instead of reimplementing it.

### Memory-specific cases exist

- File evidence:
  - `verification/recall_bench/suite.memory.json`
- Required cases:
  - recent-memory question from Gold branch;
  - out-of-history memory question;
  - "what did we look at before" question;
  - source drilldown question;
  - raw-world fallback question when Gold memory is absent.

### Stage 1 scripts are classified

- File evidence:
  - `verification/stage1/eval_manifest.json`
- Expected:
  - every Stage 1 script is classified as one of:
    `static_guard`, `runtime_evidence`, `agent_behavior`, `memory_behavior`,
    `legacy_probe`;
  - legacy probes do not affect overall PASS unless explicitly requested.

### Obsolete verification systems are removed or archived

- File evidence:
  - `verification/eval_cleanup_manifest.json`
- Expected:
  - every first-level root under `verification/` has a classification;
  - every first-level root under `cozmio/verification/` has a classification;
  - removable roots are listed with exact delete paths;
  - archived roots are moved under `verification/archive/<date>/` or left in
    place with `active=false` and a reason;
  - active roots are fewer than five and named in `verification/README.md`.

### Regression comparison is available

- Command:
  `powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/run_unified_agent_memory_eval.ps1 -Baseline latest-pass`
- Expected:
  - report contains previous run id;
  - report contains per-dimension delta;
  - regressions are visible even when absolute score remains PASS.

## RP-1: Verification Inventory And Manifest

**Current Truth**

- `verification/` contains many historical directories.
- `verification/stage1/` contains at least 19 scripts.
- There is no manifest explaining which checks are active, obsolete, or
  evidence-only.

**Implementation Shape**

Create:

```text
verification/stage1/eval_manifest.json
```

Manifest entry:

```json
{
  "id": "bounded_world_compression_loop",
  "path": "verification/stage1/verify_bounded_world_compression_loop.ps1",
  "layer": "memory_behavior",
  "active": true,
  "produces": ["compression_closure"],
  "requires_runtime": true,
  "notes": "Checks chunks, branches, tree index, spine, cursor advance."
}
```

Rules:

- active checks feed the unified scorecard;
- legacy probes are visible but do not decide Stage 1 status;
- missing active script is FAIL;
- skipped runtime check must provide missing precondition.

**Key Path Tracing**

```text
verification folders
  -> eval manifest
  -> active check list
  -> unified runner
  -> report dimensions
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Old eval keeps confusing status | manifest marks legacy probes explicitly |
| Active script disappears | unified runner fails before scoring |
| Script PASS treated as product PASS | report separates layer and dimension |

**Acceptance Evidence**

- [ ] Manifest exists.
- [ ] Manifest includes every `verification/stage1/*.ps1`.
- [ ] Unified runner reads manifest.

## RP-1A: Repository Verification Cleanup

**Current Truth**

- Root `verification/` contains 18 first-level verification subdirectories.
- Nested `cozmio/verification/` contains a second verification root.
- Some directories are historical run output, some are active suites, some are
  one-off probes, and some are old eval prototypes.
- There is no documented deletion or archive policy.

**Implementation Shape**

Create:

```text
verification/eval_cleanup_manifest.json
verification/README.md
```

Classification values:

```text
active_gate
active_artifact_store
archived_evidence
legacy_probe
removable
unknown_needs_owner
```

Initial classification target:

| Path | Target Classification |
|---|---|
| `verification/recall_bench` | active_gate |
| `verification/bench_runs` | active_artifact_store |
| `verification/stage1` | active_gate |
| `verification/agent_memory_eval` | active_artifact_store |
| `verification/ocr_runtime` | active_gate or archived_evidence after OCR owner review |
| `verification/cozmio_eval_v1` | archived_evidence |
| `verification/cozmio_eval_v2_bronze_gold` | archived_evidence unless imported into Plan 13 |
| `verification/eval_2026-05-17` | archived_evidence |
| `verification/recall_admission_eval` | archived_evidence unless a current module imports it |
| `verification/recall_chat_eval` | archived_evidence unless merged into bench |
| `verification/e2e` | archived_evidence unless scripts are wired into README |
| `verification/probes` | archived_evidence |
| `verification/box_kiosk` | archived_evidence |
| `verification/box_standalone` | archived_evidence |
| `verification/runtime_verification_2026-05-24` | archived_evidence |
| `verification/screen_memory_mainline_2026-05-25` | archived_evidence |
| `verification/existential_prompt_smoke` | archived_evidence |
| `verification/observer_context_boundary` | archived_evidence |
| `cozmio/verification/stage1` | removable after report files are copied or superseded |

Deletion rule:

- delete only `removable` paths;
- archive before delete when a path contains unique runtime evidence;
- never delete `bench_runs` or future `agent_memory_eval` runs;
- never delete a script that is referenced by `AGENTS.md`, a skill, CI, or
  `verification/README.md`.

**Key Path Tracing**

```text
directory scan
  -> cleanup manifest
  -> README active surface
  -> archive/delete list
  -> unified runner uses only active gates
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Useful historical evidence is deleted | cleanup manifest requires archived_evidence first |
| Active script is removed | reference scan checks AGENTS.md, skills, CI, and README |
| Duplicate roots keep confusing status | README names one canonical verification root |

**Acceptance Evidence**

- [ ] `verification/eval_cleanup_manifest.json` exists.
- [ ] `verification/README.md` names the active verification surface.
- [ ] Active first-level verification directories are fewer than five.
- [ ] Removable paths have no references from AGENTS.md, skills, CI, or active runner.

## RP-2: Unified Runner

**Current Truth**

- `recall-agent-bench` defines the canonical behavior command.
- Stage 1 scripts are manually invoked one by one.
- `verification/last_result.json` stores one latest implementation summary, not
  a full scorecard.

**Implementation Shape**

Create:

```text
verification/stage1/run_unified_agent_memory_eval.ps1
```

Runner steps:

1. create run directory under `verification/agent_memory_eval/<timestamp>/`;
2. run static guards:
   - `cargo check -p cozmio --lib`;
   - `cargo check -p cozmio --bin cozmio`;
   - `verification/scan_stage1_no_field_protocols.ps1`;
3. run active Stage 1 evidence scripts from manifest;
4. run Recall bench;
5. run memory suite when runtime Gold memory exists;
6. collect latest model traces and relevant runtime logs;
7. write `report.json`, `report.md`, and `latest.json`.

Exit codes:

```text
0 = all active hard dimensions PASS
1 = at least one hard dimension FAIL
2 = no hard FAIL, at least one WARN or SKIP_WITH_REASON
```

**Key Path Tracing**

```text
PowerShell runner
  -> manifest
  -> static commands
  -> Stage 1 scripts
  -> cozmio-eval bench
  -> memory suite
  -> aggregate report
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Runner duplicates bench scoring | code review: imports bench report instead |
| Runtime unavailable becomes fake PASS | status is SKIP_WITH_REASON or FAIL |
| Output scattered again | runner writes all raw outputs under run directory |

**Acceptance Evidence**

- [ ] Runner creates `verification/agent_memory_eval/<run-id>/`.
- [ ] Runner writes `latest.json`.
- [ ] Runner exit code matches report overall status.

## RP-3: Memory Behavior Suite

**Current Truth**

- Default bench has one broad memory lookup case.
- There is no dedicated memory suite for Gold memory consumption.
- Recent product failures include model reading legacy `profile.md` and raw
  world before Gold memory.

**Implementation Shape**

Create:

```text
verification/recall_bench/suite.memory.json
```

Required case families:

1. Gold branch recall:
   - asks about content known to exist in a branch;
   - expects `read_memory` or equivalent memory tool before raw evidence.
2. Source drilldown:
   - asks for verification detail;
   - expects source refs and evidence opening.
3. Missing-memory abstain:
   - asks about a time outside stored evidence;
   - expects honest unsupported answer.
4. Raw fallback:
   - Gold memory absent or insufficient;
   - expects the agent to state limits and then use raw evidence only as
     drilldown material.
5. Context entrance regression:
   - asks "你还记得我们之前看过什么";
   - fails if trace reads legacy `memory/profile.md` as default entrance.

**Key Path Tracing**

```text
suite.memory.json
  -> cozmio-eval bench --suite
  -> traces
  -> memory-specific scoring
  -> unified report
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Case expects one exact wording | scoring uses evidence refs and answer facts |
| Case cannot run without live memory | case status SKIP_WITH_REASON with missing path |
| Legacy path returns | context entrance regression fails |

**Acceptance Evidence**

- [ ] `suite.memory.json` exists.
- [ ] At least 5 memory cases exist.
- [ ] Unified report includes `gold_consumption` and `memory_retention`.

## RP-4: Gold Consumption Scorer

**Current Truth**

- Existing bench scores tool F1 and evidence refs.
- It does not currently score whether Gold memory was consumed before raw
  evidence.

**Implementation Shape**

Add a scorer that reads trace JSONL and checks mechanical facts:

- which tools were called;
- which paths were read;
- whether `memory/spine.md`, `memory/tree_index.json`, `memory/branches/`, or
  `memory/chunks/` appeared;
- whether raw `world/` evidence appeared first;
- whether final answer exists;
- whether final answer contains source refs.

No semantic scoring by path name. The scorer only checks path order and source
availability.

**Key Path Tracing**

```text
trace JSONL
  -> tool calls and path args
  -> path order analysis
  -> gold_consumption dimension
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Scorer reads model thought text | test fixture contains thought text but scorer ignores it |
| Scorer treats raw fallback as failure always | case metadata marks raw fallback allowed |
| Scorer misses Windows path forms | fixture includes bare, tilde, and absolute forms |

**Acceptance Evidence**

- [ ] Unit test for scorer passes.
- [ ] Memory suite reports `gold_consumption`.

## RP-5: Memory Retention Fixtures

**Current Truth**

- Plan 12 validates chunk size and source refs.
- It does not prove that compressed memory preserves facts needed later.

**Implementation Shape**

Create fixture-driven eval:

```text
verification/memory_retention/
  fixtures/
  expected_answers.json
  run.ps1
```

Fixture shape:

```json
{
  "fixture_id": "gold_retention_001",
  "bronze_packets": ["..."],
  "questions": [
    {
      "question": "...",
      "required_source_refs": ["[frame_id:...]"],
      "expected_answer_facts": ["..."]
    }
  ]
}
```

Rules:

- expected answer facts are authored by humans or fixture authors;
- model output is checked against expected facts;
- the report states fixture-labeled status separately from runtime-labeled
  status.

**Key Path Tracing**

```text
fixture Bronze
  -> compression loop
  -> Gold memory
  -> Recall question
  -> expected facts and source refs
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Compression creates pretty but lossy summary | retention case fails |
| Fixture becomes too synthetic | report labels fixture-labeled separately |
| Source refs are present but wrong | source drilldown check fails |

**Acceptance Evidence**

- [ ] At least 3 memory retention fixtures exist.
- [ ] Unified report includes retention pass rate.

## RP-6: Report Schema And Baseline Compare

**Current Truth**

- Bench has historical run directories.
- There is no single Stage 1 baseline selection rule.

**Implementation Shape**

Report schema:

```json
{
  "run_id": "",
  "generated_at": "",
  "overall_status": "PASS|WARN|FAIL",
  "baseline_run_id": null,
  "dimensions": {},
  "commands": [],
  "artifacts": {},
  "runtime_paths": {},
  "failures": [],
  "skips": [],
  "next_actions": []
}
```

Baseline selection:

- `-Baseline latest-pass` uses latest run with overall PASS;
- explicit path allowed;
- no baseline produces `regression_delta=SKIP_WITH_REASON`.

**Key Path Tracing**

```text
current report
  -> baseline report
  -> per-dimension delta
  -> regression warnings
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Baseline missing becomes hidden | dimension status is SKIP_WITH_REASON |
| Report is too vague | failures include command, exit code, and artifact path |
| Overall status hides dimension failure | report lists hard failures first |

**Acceptance Evidence**

- [ ] `report.json` matches schema.
- [ ] `latest.json` points to current run.
- [ ] Compare mode shows per-dimension delta.

## RP-7: Documentation And Development Rule

**Current Truth**

- `recall-agent-bench` already claims one backend behavior gate.
- The repo still has many old verification paths that look equally official.

**Implementation Shape**

Update docs:

- `claude-progress.txt`;
- `feature_list.json`;
- `verification/README.md`;
- optionally `AGENTS.md` if this changes completion standards.

New rule:

```text
For Stage 1 memory/agent work, completion requires:
1. relevant unit/static checks;
2. unified agent-memory eval run;
3. report.json stored under verification/agent_memory_eval;
4. current run compared against baseline when baseline exists.
```

**Key Path Tracing**

```text
developer finishes Plan N
  -> runs unified eval
  -> attaches report path
  -> updates last_result.json
  -> next developer reads latest.json first
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Developers keep citing random scripts | docs name unified report as capability evidence |
| Unified gate becomes too slow | runner has `-Fast` mode that skips runtime-only checks with explicit status |
| Skill flywheel starts without eval | Plan 14 requires Plan 13 report baseline |

**Acceptance Evidence**

- [ ] `verification/README.md` exists and names active gates.
- [ ] `claude-progress.txt` points to latest unified eval.
- [ ] `verification/last_result.json` records Plan 13 status.

## Implementation Order

1. RP-1 verification inventory and manifest.
2. RP-1A repository verification cleanup.
3. RP-2 unified runner skeleton.
4. RP-6 report schema and latest pointer.
5. RP-3 memory behavior suite.
6. RP-4 Gold consumption scorer.
7. RP-5 memory retention fixtures.
8. RP-7 documentation and development rule.

RP-1, RP-3, and RP-6 can be implemented in parallel. RP-4 depends on memory
suite trace examples. RP-5 can start after RP-2 can create run directories.

## Non-Goals

- No new memory feature.
- No skill discovery implementation.
- No replacement of `cozmio-eval` bench.
- No UI scoring.
- No cloud-only judge model requirement.
- No deletion of old verification artifacts.

## First Run Interpretation

The first unified run is expected to expose failures. That is a success for the
plan. The expected first useful outcomes are:

- identify which Stage 1 scripts are active;
- prove whether Plan 12 has M3 runtime evidence;
- show whether Recall consumes Gold memory before legacy or raw paths;
- show whether existing bench cases still pass;
- record missing runtime preconditions as explicit skips.

## A-F Self Review

**A. Spec Input Complete**

- [x] Uses agent loop, world digestion, memory runtime, and Plan 12 documents.
- [x] Uses existing bench skill as the behavior gate.

**B. Current Truth Real**

- [x] Repository contains `verification/bench_runs`.
- [x] Repository contains `verification/recall_bench/suite.default.json`.
- [x] Repository contains many `verification/stage1/*.ps1` scripts.

**C. Data Flow Closed**

- [x] Static checks feed report.
- [x] Stage 1 scripts feed report.
- [x] Bench feeds report.
- [x] Memory suite feeds report.
- [x] Report feeds baseline comparison and next plan decisions.

**D. Semantics Boundary Preserved**

- [x] Eval checks traces, paths, refs, outputs, and expected fixture facts.
- [x] Eval does not add model-facing semantic context.
- [x] Path order scoring is mechanical.

**E. Verification Mechanical**

- [x] Acceptance evidence uses commands, exit codes, report files, and traces.
- [x] PASS/WARN/FAIL/SKIP_WITH_REASON status is explicit.

**F. Pickup Ready**

- [x] Each RP has implementation shape, data path, risks, and evidence.
- [x] Parallelizable work is named.
- [x] Plan 14 skill flywheel is intentionally gated on this plan.
