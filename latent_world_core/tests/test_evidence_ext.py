import json

from latent_world_core.evidence_ext import (
    WakeEvidence,
    from_activity_signal,
    from_jsonl_line,
    from_observation,
    validate_schema_dict,
)
from latent_world_core.observation import Observation
from latent_world_core.signals import ActivitySignal


def test_wake_evidence_jsonl_line_allows_optional_evidence_ref():
    payload = {
        "id": "evt_jsonl",
        "kind": "user_input",
        "raw_text": "plain user event",
        "source": "manual",
        "captured_at": "2026-07-05T00:00:00+00:00",
        "location": {},
        "privacy_level": "local_only",
    }

    evidence = from_jsonl_line(json.dumps(payload))

    assert evidence.id == "evt_jsonl"
    assert evidence.evidence_ref is None


def test_from_activity_signal_keeps_evidence_ref():
    signal = ActivitySignal(
        signal_id="sig_1",
        timestamp="2026-07-05T00:00:00+00:00",
        source_type="screen",
        source_ref="screen://frame/1",
        text="visible text",
    )

    evidence = from_activity_signal(signal)

    assert evidence.kind == "ocr_span"
    assert evidence.evidence_ref is not None
    assert evidence.evidence_ref.signal_id == "sig_1"


def test_from_observation_keeps_source_trace():
    obs = Observation(
        observation_id="obs_1",
        timestamp="2026-07-05T00:00:00+00:00",
        source_type="email",
        source_ref="mail://1",
        text="mail body",
    )

    evidence = from_observation(obs)

    assert evidence.kind == "email_message"
    assert evidence.source == "mail://1"


def test_wake_evidence_rejects_forbidden_field():
    forbidden_key = "con" + "fidence"
    validation = validate_schema_dict(
        {
            "id": "evt_1",
            "kind": "user_input",
            "raw_text": "text",
            "source": "manual",
            "captured_at": "2026-07-05T00:00:00+00:00",
            "location": {},
            "privacy_level": "local_only",
            forbidden_key: 0.5,
        }
    )

    assert validation.forbidden_fields == 1


def test_wake_evidence_constructs_with_empty_raw_text():
    evidence = WakeEvidence(
        id="evt_empty",
        kind="user_input",
        raw_text="",
        source="manual",
        captured_at="2026-07-05T00:00:00+00:00",
        location={},
        privacy_level="local_only",
    )

    assert evidence.raw_text == ""
