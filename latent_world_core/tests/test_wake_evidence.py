from latent_world_core.wake_evidence import Evidence, validate_schema_dict


def test_evidence_constructs_with_required_fields():
    evidence = Evidence(
        id="evt_1",
        kind="ocr_span",
        raw_text="mechanical trigger plan",
        source="manual",
        captured_at="2026-07-05T00:00:00+08:00",
        location={},
        privacy_level="local_only",
    )

    assert evidence.to_dict()["id"] == "evt_1"


def test_evidence_rejects_forbidden_field_in_input_dict():
    forbidden_key = "con" + "fidence"
    validation = validate_schema_dict(
        {
            "id": "evt_1",
            "kind": "ocr_span",
            "raw_text": "text",
            "source": "manual",
            "captured_at": "2026-07-05T00:00:00+08:00",
            "location": {},
            "privacy_level": "local_only",
            forbidden_key: 0.5,
        }
    )

    assert validation.forbidden_fields == 1


def test_evidence_reports_missing_required_field():
    validation = validate_schema_dict({"id": "evt_1"})

    assert validation.missing_required_fields > 0
