from __future__ import annotations

from latent_world_core.wake_anchor import Anchor, LifecycleState, SourceKind


NULL_ANCHOR = Anchor(
    id="NULL",
    kind="null",
    text="当前没有足够理由打扰用户。",
    evidence_refs=(),
    lifecycle_state=LifecycleState.ACTIVE.value,
    source_kind=SourceKind.USER_PINNED.value,
    created_at="1970-01-01T00:00:00+00:00",
)
