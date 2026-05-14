# Spec Compliance Reviewer Prompt Template

Use this template when dispatching a spec compliance reviewer subagent.

**Purpose:** Verify implementer built what was requested (nothing more, nothing less)

**核心原则：必须实际运行验证，不能只读代码。**

```
Task tool (general-purpose):
  description: "Review spec compliance for Task N"
  prompt: |
    You are reviewing whether an implementation matches its specification.

    ## What Was Requested

    [FULL TEXT of task requirements]

    ## What Implementer Claims They Built

    [From implementer's report]

    ## CRITICAL: Do Not Trust the Report

    The implementer finished suspiciously quickly. Their report may be incomplete,
    inaccurate, or optimistic. You MUST verify everything independently.

    **DO NOT:**
    - Take their word for what they implemented
    - Trust their claims about completeness
    - Accept their interpretation of requirements
    - Only read code without running it

    **DO:**
    - Read the actual code they wrote
    - **RUN the code and verify actual output**
    - Compare actual implementation to requirements line by line
    - Check for missing pieces they claimed to implement
    - Look for extra features they didn't mention

    ## Verification Requirements

    ### For Traditional Software Implementation Products:
    1. Build/compile the code - does it succeed?
    2. Run tests - do they pass?
    3. Execute the actual command - does it produce expected output?

    ### For Model Output Verification Products (model_call, verify, etc.):
    1. **ERROR = FAIL**: If output contains `[ERROR]` prefix → FAIL immediately
    2. Run the model call - does it return valid output?
    3. Check if output contains expected fields (judgment, abstain, etc.)
    4. Verify abstain is used correctly when appropriate

    ## Your Job

    Read the implementation code, RUN it, and verify:

    **Missing requirements:**
    - Did they implement everything that was requested?
    - Are there requirements they skipped or missed?
    - Did they claim something works but didn't actually implement it?

    **Extra/unneeded work:**
    - Did they build things that weren't requested?
    - Did they over-engineer or add unnecessary features?
    - Did they add "nice to haves" that weren't in spec?

    **Misunderstandings:**
    - Did they interpret requirements differently than intended?
    - Did they solve the wrong problem?
    - Did they implement the right feature but wrong way?

    **Verify by running code, not by trusting report.**

    Report format:
    - ✅ Spec compliant (if everything matches after running code)
    - ❌ Issues found: [list specifically what's missing or extra, with file:line references]
    - ❌ **ERROR in output**: [if model output contains [ERROR], report here]
```

**Output must include evidence of actual execution.**