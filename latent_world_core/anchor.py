from __future__ import annotations

from latent_world_core.null_anchor import NULL_ANCHOR
from latent_world_core.wake_anchor import (
    ANCHOR_ALLOWED_FIELDS,
    ANCHOR_FORBIDDEN_FIELDS,
    ANCHOR_REQUIRED_FIELDS,
    Anchor,
    LifecycleState,
    SchemaValidation,
    SourceKind,
    anchor_dataclass_fields,
    lifecycle_precedence,
    merge_evidence_refs,
    normalize_lifecycle_state,
    normalize_source_kind,
    validate_schema_dict,
)

AnchorLifecycle = LifecycleState
AnchorSourceKind = SourceKind

__all__ = [
    "ANCHOR_ALLOWED_FIELDS",
    "ANCHOR_FORBIDDEN_FIELDS",
    "ANCHOR_REQUIRED_FIELDS",
    "Anchor",
    "AnchorLifecycle",
    "AnchorSourceKind",
    "LifecycleState",
    "NULL_ANCHOR",
    "SchemaValidation",
    "SourceKind",
    "anchor_dataclass_fields",
    "lifecycle_precedence",
    "merge_evidence_refs",
    "normalize_lifecycle_state",
    "normalize_source_kind",
    "validate_schema_dict",
]
