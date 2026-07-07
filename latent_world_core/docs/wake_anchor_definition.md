# Wake Anchor Definition

Anchor is the semantic reason a model may attach to if it later surfaces.
It is not an action, task template, UI type, or trigger rule.

Allowed fields:

| Field | Source |
|---|---|
| `id` | Registry identity |
| `kind` | Anchor category |
| `text` | Semantic anchor text, downstream of `FocusItem.topic` |
| `evidence_refs` | Source evidence ids, downstream of `FocusItem.evidence_refs` |
| `lifecycle_state` | `proposed`, `active`, `dormant`, or `expired` |
| `source_kind` | `user_pinned`, `conversation_derived`, `document_derived`, or `repeated_hypothesis` |
| `created_at` | Creation timestamp |

`proposed` anchors are semantic candidates. Only active/proposed anchors may be
retrieved, and only ranking can decide whether any anchor beats `NULL`.

Forbidden fields: `confidence`, `ttl`, `status`, `description`,
`activation_count`, `last_activated_at`.
