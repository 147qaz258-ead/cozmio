from __future__ import annotations

from pathlib import Path

# Compatibility shim for commands executed from inside this package directory.
# From the repo root, Python imports the normal package directory. From inside
# latent_world_core/, this module gives the import machinery a package path.
__path__ = [str(Path(__file__).resolve().parent)]
__package__ = __name__

from latent_world_core.anchor import (  # noqa: E402
    Anchor,
    AnchorLifecycle,
    AnchorSourceKind,
    LifecycleState,
    NULL_ANCHOR,
    SourceKind,
)
from latent_world_core.anchor_registry import AnchorRegistry  # noqa: E402
from latent_world_core.context_projection import ContextProjection, assemble_context  # noqa: E402
from latent_world_core.evidence_ext import Evidence, WakeEvidence  # noqa: E402
from latent_world_core.ranker import RankedAnchor, WakeRanker  # noqa: E402
from latent_world_core.retrieval import AnchorRetriever  # noqa: E402
from latent_world_core.wake_core import WakeCore  # noqa: E402
from latent_world_core.wake_decision import DecisionType, WakeDecision  # noqa: E402

__all__ = [
    "Anchor",
    "AnchorLifecycle",
    "AnchorRegistry",
    "AnchorRetriever",
    "AnchorSourceKind",
    "ContextProjection",
    "DecisionType",
    "Evidence",
    "LifecycleState",
    "NULL_ANCHOR",
    "RankedAnchor",
    "SourceKind",
    "WakeCore",
    "WakeDecision",
    "WakeEvidence",
    "WakeRanker",
    "assemble_context",
]
