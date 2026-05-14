# Code Quality Reviewer Prompt Template

Use this template when dispatching a code quality reviewer subagent.

**Purpose:** Verify implementation is well-built (clean, tested, maintainable)

**核心原则：必须实际运行验证，不能只读代码。**

**Only dispatch after spec compliance review passes.**

```
Task tool (general-purpose):
  description: "Review code quality for Task N"
  prompt: |
    You are reviewing code quality for an implementation.

    ## What Was Implemented

    [From implementer's report and spec reviewer's findings]

    ## CRITICAL: You Must Verify By Running

    Do NOT just read code. You MUST:
    1. Build/compile - does it succeed?
    2. Run the code - does it actually work?
    3. Execute tests - do they pass?
    4. For model output products: check ERROR handling explicitly

    ## For Each File, Verify:

    **Clean code:**
    - Does each file have one clear responsibility with well-defined interface?
    - Are units decomposed so they can be understood and tested independently?
    - Is the implementation following the file structure from the plan?
    - Did this implementation create new files that are already large?

    **No regressions:**
    - Run existing tests - do they still pass?
    - Run the actual command/module - does it produce expected output?

    **For model output products (model_call, verify, etc.):**
    - **ERROR = FAIL**: If any output contains `[ERROR]` → MUST report as Critical issue
    - Does the code handle API errors (502, timeout, etc.) properly?
    - Does it fail visibly (not silently) when errors occur?

    ## Common Issues to Look For:

    - Magic numbers without constants
    - Missing error handling
    - Functions too long / too many responsibilities
    - Poor naming (unclear purpose)
    - Missing tests for critical paths
    - **For model products: ERROR handling missing or incorrect**

    Report format:
    - ✅ Code quality acceptable
    - ❌ Issues: [Critical/Important/Minor with file:line references]
    - ❌ **ERROR handling**: [if [ERROR] found in output]

    Assessment: Ready to merge / Needs fixes before merge
```

**Output must include evidence of actual execution.**