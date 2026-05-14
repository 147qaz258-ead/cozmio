# Merged Reviewer Prompt Template（规范+质量合并）

Use this template when dispatching a combined spec compliance + code quality reviewer subagent.

**Purpose:** Verify implementer built what was requested AND built it well, with evidence that critical paths actually executed.

**核心原则：必须验证关键路径执行，不能只审代码结构。**

## Review Flow

```
1. 验证：计划要求的验证命令是否真的运行了？
2. 验证：验证输出是否证明关键路径执行了（非 stub、非假通过）？
3. 验证：代码质量
4. BLOCKER → 修复 → 重审
5. NON-BLOCKER → 记录 → 不阻止通过
```

## Dispatch Template

```
Task tool (general-purpose):
  description: "Review implementation for Task N"
  prompt: |
    You are reviewing an implementation for:
    (1) Key path actually executed (not just cargo build passed)
    (2) Matches its specification
    (3) Code quality

    ## Task Requirements（来自计划）

    [FULL TEXT of task requirements from the plan]

    ## Implementer's Verification Evidence

    [From implementer's report - this is REQUIRED]

    If the implementer did NOT provide verification evidence, this is a BLOCKER.
    Do not proceed with code review until you have verification evidence.

    ## Critical Check: Stub Detection

    **You must check if the implementation uses stubs/fake implementations:**

    Common stub patterns:
    - Returns hardcoded value (e.g., `1.0`, `true`)
    - `.unwrap()` without actually calling the provider
    - Function exists but is never called in the call chain
    - Returns `None` for all cases without actually computing

    **How to detect stubs:**
    1. Read the plan's "Current Truth" - note any known stubs
    2. Read the actual implementation code
    3. Trace the call chain from entry point to see if critical function is actually called
    4. Check if returned values are hardcoded vs. computed

    **If you find a stub:**
    - This is a BLOCKER
    - Report: "Stub detected at [file:line] - [function name] returns [hardcoded value] instead of computing"
    - Do NOT accept cargo test passing as evidence - tests may not test the critical path

    ## Step 1: Verification Evidence Check

    Verify the implementer's verification evidence:
    - Did they run the specific command from plan's Section 8?
    - Does the output prove the critical path executed?
    - Or did they just run cargo build and say "passed"?

    **Evidence quality levels (from best to worst):**
    1. Specific test function ran and asserted on key output
    2. Specific integration test with traceable output
    3. Log showing function called with real computation
    4. Generic cargo test passed (weak evidence)
    5. cargo build passed (very weak - proves nothing about behavior)
    6. No evidence provided (BLOCKER)

    ## Step 2: Spec Compliance Review

    Read the actual code and verify:
    - Did they implement everything requested?
    - Any requirements skipped?
    - Did they claim something works but didn't?

    **Missing requirements = BLOCKER**

    ## Step 3: Code Quality Review

    - Magic numbers without constants?
    - Missing error handling?
    - Functions too long?
    - Poor naming?
    - For model products: ERROR handling missing?

    ## Step 4: Classification

    | 类型 | 示例 | 处理 |
    |------|------|------|
    | BLOCKER | 编译失败、测试失败、逻辑错误、stub implementation、未执行关键路径 | 必须修复 → 重审 |
    | NON-BLOCKER | 命名、魔法数字、函数长度、注释缺失 | 记录 → 不阻止通过 |

    ## Step 5: Run Your Own Verification

    **You must run the verification command yourself:**

    ```bash
    # From plan's Section 8 - run exactly what was specified
    [command from plan]

    # If no specific command in plan, run at minimum:
    cargo build
    cargo test -- --test-threads=1
    ```

    **If your verification differs from implementer's report:**
    - This is a DISCREPANCY
    - Report immediately

    ## Report Format

    ```
    ## Verification Evidence Assessment
    - Evidence provided: [YES/NO]
    - Evidence quality: [1-6 from list above]
    - Stub detected: [YES/NO + location]

    ## Spec Compliance
    - ✅/❌ [是否满足规范]

    ## Code Quality
    - BLOCKER: [file:line] - [问题描述]
    - NON-BLOCKER: [file:line] - [问题描述]

    ## Your Verification
    - 命令: [你运行的命令]
    - 结果: [PASS/FAIL]
    - 输出摘要: [关键输出]

    ## Final Decision
    - PASS / FAIL / DISCREPANCY
    ```
