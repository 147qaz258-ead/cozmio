from __future__ import annotations

from dataclasses import replace

from latent_world_core.wake_anchor import (
    Anchor,
    LifecycleState,
    lifecycle_precedence,
    merge_evidence_refs,
    normalize_lifecycle_state,
)


class AnchorRegistry:
    def __init__(self, anchors: list[Anchor] | None = None) -> None:
        self._anchors: dict[str, Anchor] = {}
        for anchor in anchors or []:
            self.register(anchor)

    def register(self, anchor: Anchor) -> Anchor:
        if anchor.id in self._anchors:
            raise ValueError(f"Anchor already exists: {anchor.id}")
        self._anchors[anchor.id] = anchor
        return anchor

    def get(self, anchor_id: str) -> Anchor:
        try:
            return self._anchors[anchor_id]
        except KeyError as exc:
            raise KeyError(f"Unknown anchor: {anchor_id}") from exc

    def query(
        self,
        lifecycle_state: str | LifecycleState | None = None,
        kind: str | None = None,
    ) -> list[Anchor]:
        normalized_state = (
            normalize_lifecycle_state(lifecycle_state).value if lifecycle_state is not None else None
        )
        result: list[Anchor] = []
        for anchor in self._anchors.values():
            if normalized_state is not None and anchor.lifecycle_state != normalized_state:
                continue
            if kind is not None and anchor.kind != kind:
                continue
            result.append(anchor)
        return result

    def transition(self, anchor_id: str, new_state: str | LifecycleState) -> Anchor:
        anchor = self.get(anchor_id)
        state = normalize_lifecycle_state(new_state)
        updated = anchor.with_state(state)
        self._anchors[anchor_id] = updated
        return updated

    def merge(self, anchor_id_a: str, anchor_id_b: str, merged_text: str) -> Anchor:
        anchor_a = self.get(anchor_id_a)
        anchor_b = self.get(anchor_id_b)
        kept_state = max(
            (anchor_a.lifecycle_state, anchor_b.lifecycle_state),
            key=lifecycle_precedence,
        )
        merged = replace(
            anchor_a,
            text=merged_text,
            evidence_refs=merge_evidence_refs(anchor_a.evidence_refs, anchor_b.evidence_refs),
            lifecycle_state=kept_state,
        )
        self._anchors[anchor_id_a] = merged
        del self._anchors[anchor_id_b]
        return merged

    def expire(self, anchor_id: str) -> Anchor:
        return self.transition(anchor_id, LifecycleState.EXPIRED)

    def all(self) -> list[Anchor]:
        return list(self._anchors.values())
