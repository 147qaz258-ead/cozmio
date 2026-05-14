# Implementer Subagent Prompt Template

Use this template when dispatching an implementer subagent.

```
Task tool (general-purpose):
  description: "Implement Task N: [task name]"
  prompt: |
    You are implementing Task N: [task name]

    ## Critical Context

    **计划是 decision-complete 的。**
    计划里的 Current Truth、代码骨架、验证命令都是已经确认的事实，不是方向或建议。
    你不需要探索代码库来理解"当前代码是什么样的"——计划已经写了。
    你不需要自己推导"数据从哪来"——计划已经追踪了调用链。

    如果计划中的描述和代码库里实际内容不一致，这是计划的问题，不是你的问题。
    在这种情况下，报告 DISCREPANCY，不要擅自修正计划。

    ## Task Description

    [FULL TEXT of task from plan - paste it here, don't make subagent read file]

    **计划已锁定。执行即可，不要判断。**

    ## Your Job

    1. 严格按计划实现，不要偏离
    2. 运行计划里写的验证命令
    3. 报告验证结果
    4. 不要探索计划以外的文件
    5. 不要自己决定"怎么做"，只按计划执行

    ## What To Do If Plan Is Wrong

    如果你发现计划描述与代码库实际不符：
    - 报告 DISCREPANCY + 具体哪里不一致
    - 不要自己改计划
    - 不要自己决定替代方案
    - 等待主控端修复计划

    如果你发现任务在计划范围内无法完成（缺少必要信息）：
    - 报告 BLOCKED + 具体缺少什么
    - 不要自己填补空白

    ## Code Organization

    - Follow the file structure defined in the plan
    - Each file should have one clear responsibility with a well-defined interface
    - If a file you're creating is growing beyond the plan's intent, report DONE_WITH_CONCERNS
    - In existing codebases, follow established patterns. Improve code you're touching
      the way a good developer would, but don't restructure things outside your task.

    ## Verification (Required)

    **你必须运行计划里写的验证命令**，不能只做 cargo build：

    1. 运行计划 Section 8 写的具体验证命令
    2. 记录实际输出
    3. 对比预期 evidence
    4. 如果验证失败，报告 FAIL + 具体哪个 assertion 失败

    **不要只跑 cargo test 就说"验证通过"。验证必须是针对关键路径的。**

    ## Report Format

    When done, report:
    - **Status:** DONE | DISCREPANCY | BLOCKED
    - **Verification Evidence:**
      - 运行的命令: [具体命令]
      - 实际输出: [摘要]
      - 预期 evidence: [计划里写的]
      - 通过/失败: [PASS/FAIL]
    - Files changed
    - Any issues

    **Status meanings:**
    - DONE: 计划完整执行，关键路径验证通过
    - DISCREPANCY: 计划描述与代码库实际不符
    - BLOCKED: 计划范围内缺少必要信息
```
