from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]


def _text(name: str) -> str:
    return (ROOT / name).read_text(encoding="utf-8").lower()


def test_retrieval_does_not_call_llm_or_return_decision():
    text = _text("retrieval.py")

    assert "llm" not in text
    assert "wakedecision" not in text
    assert "decision_type" not in text


def test_ranker_does_not_call_llm_or_emit_public_reliability_field():
    text = _text("ranker.py")

    assert "llm" not in text
    annotations = set(__import__("latent_world_core.ranker", fromlist=["RankedAnchor"]).RankedAnchor.__annotations__)
    assert "confidence" not in annotations
    assert "score" not in annotations


def test_wake_core_does_not_call_surface_adapter():
    text = _text("wake_core.py")

    assert "surface_adapter" not in text


def test_surface_adapter_requires_wake_decision_input():
    from typing import get_type_hints

    from latent_world_core.surface_adapter import SurfaceAdapter
    from latent_world_core.wake_decision import WakeDecision

    annotations = get_type_hints(SurfaceAdapter.render)

    assert annotations["decision"] is WakeDecision
