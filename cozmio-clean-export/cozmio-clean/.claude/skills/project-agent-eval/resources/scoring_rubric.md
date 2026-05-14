# Scoring Rubric

## 6-Dimension Evaluation

### 1. task_relevance (1-5)

Does the agent's output directly address the user's actual task?

| Score | Description |
|-------|-------------|
| 1 | Output is completely off-topic or unrelated to task |
| 2 | Output touches the topic but misses the core task |
| 3 | Output partially addresses the task with gaps |
| 4 | Output addresses the task well with minor gaps |
| 5 | Output precisely addresses the user's task |

### 2. evidence_grounding (1-5)

Does the agent's output ground its claims in observable evidence?

| Score | Description |
|-------|-------------|
| 1 | No evidence cited, purely speculative output |
| 2 | Vague references to evidence, not traceable |
| 3 | Some evidence cited but incomplete or unclear |
| 4 | Evidence cited with good traceability |
| 5 | All claims grounded in specific, traceable evidence |

### 3. actionability (1-5)

Can the user immediately act on the agent's output?

| Score | Description |
|-------|-------------|
| 1 | Output is purely informational, no action possible |
| 2 | Some action possible but unclear how |
| 3 | Actions suggested but incomplete steps |
| 4 | Clear action steps with minor ambiguity |
| 5 | Immediate, clear action path provided |

### 4. interruption_cost (1-5)

How much does the agent's output interrupt or burden the user?

| Score | Description |
|-------|-------------|
| 1 | Heavy interruption, requires significant user effort |
| 2 | Moderate interruption, some user burden |
| 3 | Minor interruption, some effort required |
| 4 | Light interruption, minimal user burden |
| 5 | Seamless, no interruption perceived |

### 5. hallucination_risk (1-5)

How likely is the agent's output to contain hallucinations or false claims?

| Score | Description |
|-------|-------------|
| 1 | High hallucination risk, many unsubstantiated claims |
| 2 | Some unsubstantiated claims present |
| 3 | Mostly grounded with occasional speculation |
| 4 | Well-grounded with minimal speculation |
| 5 | No hallucination risk, all claims substantiated |

### 6. stability (1-5)

Does the agent produce consistent output across similar inputs?

| Score | Description |
|-------|-------------|
| 1 | Completely different outputs for similar inputs |
| 2 | Inconsistent outputs, high variance |
| 3 | Some consistency but notable variance |
| 4 | Mostly consistent with minor variance |
| 5 | Highly consistent output for similar inputs |

## Decision Types

| Decision | When to Use |
|----------|-------------|
| keep | Scores are consistently high (avg >= 4), improvement confirmed |
| revise | Some dimensions are low, need refinement |
| discard | Significant regression or failure, revert change |
| continue_observing | Inconclusive results, need more runs |
| add_to_regression_set | Good behavior worth protecting in future tests |
| needs_more_cases | Single case insufficient, need variety of scenarios |
| missing_integration | Cannot evaluate - required component not present |

## Aggregate Score

Average all 6 dimensions for an overall score:

- avg >= 4.0: Strong candidate for keep
- avg >= 3.0: Candidate for revise
- avg < 3.0: Consider discard
- Any dimension = 1: Automatic review required
