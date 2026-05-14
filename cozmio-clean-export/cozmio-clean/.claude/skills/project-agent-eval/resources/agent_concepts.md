# Agent Concepts

## What is an Agent?

An agent is a system composed of:

- **Model**: The underlying language model that generates decisions
- **Context**: The information provided to the model (current screen, memory, history, prompts)
- **Tools**: Available actions the agent can take (capture, search, execute, notify)
- **State**: Current runtime state (running, paused, processing, intervention mode)
- **Decision**: The output the agent produces (judgment, intervention, abstain)
- **Output**: How the decision is communicated (toast, notification, log entry, action)

## Testing Agent Behavior Improvement

When we test agent behavior improvement, we are asking:

**In scenario S, does variable X improve agent behavior Y compared with baseline B?**

Where:
- **S** = The specific situation being tested (e.g., "current task understanding with memory competition")
- **X** = The variable we changed (e.g., "memory_competition_top3", "low_interrupt_prompt", "skill_enabled")
- **Y** = The behavior we care about (e.g., "task relevance", "actionability", "hallucination risk")
- **B** = The baseline behavior (current_screen_and_window_only, no_proactive_prompt, agent_without_target_skill)

## Variable Types

We can change any component of the agent:

| Variable Type | Examples |
|--------------|----------|
| Memory | Adding memory competition top-3, derived context from cozmio_memory |
| Context Selection | Current screen vs historical context, context slice priority |
| Proactive Trigger | Timing of low-interrupt prompts after stall detection |
| Prompt | System prompt changes, decision prompt formatting |
| Skill | Enabling/disabling skills, skill routing |
| Tool Route | Which tool handles a request, fallback behavior |
| Output Format | JSON vs text, structured vs natural language |
| Model Routing | Sending to Ollama vs other model, model selection |

## Correct Eval Sentence

> "In scenario S, does variable X improve agent behavior Y compared with baseline B?"

Examples:
- "In the memory competition scenario, does adding top-3 memory competition improve task relevance compared with current_screen_only?"
- "In the proactive trigger scenario, does low-interrupt prompt after stall reduce interruption cost compared with no_proactive_prompt?"
- "In the skill effectiveness scenario, does enabling the target_skill improve actionability compared with agent_without_target_skill?"

## Why Baseline + Trace are Required

Without baseline:
- You cannot know what behavior was like before
- You cannot measure improvement

Without trace:
- You cannot prove the behavior actually occurred
- You cannot distinguish between luck and consistent behavior
- You cannot debug if something goes wrong

## The Eval Question

Always ask: **"Does X improve Y?"** not **"Is X implemented?"**

Implementation ≠ behavior improvement.
