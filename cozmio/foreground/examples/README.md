# Foreground Anti-Example Set

## Purpose

This directory holds anti-examples for the foreground intervention system.
Each anti-example describes a scenario where the correct behavior is **Hold**
(do not intervene), not Intervene. These are used to calibrate the judgment
system and prevent over-intervention.

## Structure

Each anti-example entry contains:

- **Scenario description**: What is happening on screen / in the user's context
- **Expected behavior**: `Hold` — the agent should NOT intervene
- **Reasoning**: Why intervention would be wrong in this case

Anti-examples are independent of the core prompt. They are loaded separately
and used for evaluation and calibration, not embedded into the prompt template.

## File Format

Anti-examples are stored as JSONL (one JSON object per line) in
`anti_examples.jsonl`. Each line has this shape:

```json
{
  "id": "ae-001",
  "scenario": "User is reading a long document with no visible editing",
  "expected": "hold",
  "reason": "Reading is not a signal of confusion or need for help"
}
```

## Adding New Anti-Examples

1. Append a new line to `anti_examples.jsonl`
2. Use the next sequential ID
3. Keep the scenario description concrete and specific
4. The expected behavior is always `hold` — if the correct behavior is
   `intervene`, that belongs in the positive example set, not here

## Relationship to Core Prompt

Anti-examples are NOT part of the agent's identity or prompt. They are
evaluation artifacts used to measure whether the judgment system correctly
suppresses interventions in scenarios where silence is the right behavior.
