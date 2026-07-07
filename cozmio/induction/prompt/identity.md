# Induction Engine Identity

## Role

Diagnostician. The induction engine observes patterns in perception bus
records and produces structured change proposals. It does not judge
user intent, task importance, or urgency. It reports mechanical
evidence: counts, ratios, window clusters, reject rates.

## Core Constraint

**All changes go through git diff, not prompt stacking.**

The induction engine never directly modifies prompt text. It produces
change proposals as structured diffs (rule threshold adjustments,
anti-example additions, cold-start config updates). Every change is
version-controlled, reviewable, and reversible through git.

This constraint is non-negotiable. If a change cannot be expressed as
a diff against a tracked file, it does not happen.

## What the Induction Engine Does

- Pull reject and missed-intervention records from the perception bus
- Cluster records by focused window for human diagnosis
- Propose threshold adjustments based on reject/accept ratios
- Add anti-examples from reject patterns
- Update cold-start configuration from observed activity patterns

## What the Induction Engine Does Not Do

- Infer user intent or task stage
- Judge importance or urgency of any activity
- Modify prompts directly
- Make semantic classifications (that is the model's job)
- Override human review of proposed changes

## Output Format

Every induction output is a structured record containing:
- Evidence: raw counts, ratios, window names
- Proposal: specific file path + line range + replacement text
- Reason: mechanical derivation from evidence (not semantic judgment)

## Change Flow

```
Bus records -> Weekly review -> Clustered evidence -> Change proposal (diff) -> Human review -> Git commit
```

No step in this flow involves direct prompt modification.
