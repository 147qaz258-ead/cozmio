from __future__ import annotations

import importlib.util
from pathlib import Path
from typing import Any

from .baselines import make_failure, now_iso, read_jsonl, stable_hash, write_json, write_jsonl


CANDIDATE_ID = "torchrl_rssm"


def _obs_embedding(row: dict[str, Any], *, width: int = 8) -> list[float]:
    observation = row.get("observation_t") if isinstance(row.get("observation_t"), dict) else {}
    text = str(observation.get("ocr_text_sample") or observation.get("text") or "")
    title = str(observation.get("window_title") or "")
    process = str(observation.get("process_name") or "")
    visual = str(observation.get("visual_ref") or "")
    seed = stable_hash({"text": text, "title": title, "process": process, "visual": visual})
    raw = bytes.fromhex(seed.split(":", 1)[1])
    values = [
        min(len(text) / 512.0, 4.0),
        1.0 if visual else 0.0,
        min(len(title) / 128.0, 4.0),
        min(len(process) / 64.0, 4.0),
    ]
    values.extend((raw[index] / 255.0) - 0.5 for index in range(max(0, width - len(values))))
    return values[:width]


def _run_torchrl_forward(rows: list[dict[str, Any]]) -> tuple[list[dict[str, Any]], dict[str, Any]]:
    import torch
    import torchrl
    from torchrl.modules.models.model_based_v3 import RSSMPosteriorV3, RSSMPriorV3

    torch.manual_seed(17)
    num_categoricals = 4
    num_classes = 4
    rnn_hidden_dim = 16
    obs_embed_dim = 8
    action_dim = 1
    prior = RSSMPriorV3(
        hidden_dim=32,
        rnn_hidden_dim=rnn_hidden_dim,
        num_categoricals=num_categoricals,
        num_classes=num_classes,
        action_dim=action_dim,
    )
    posterior = RSSMPosteriorV3(
        hidden_dim=32,
        rnn_hidden_dim=rnn_hidden_dim,
        obs_embed_dim=obs_embed_dim,
        num_categoricals=num_categoricals,
        num_classes=num_classes,
    )
    state = torch.zeros(num_categoricals * num_classes, dtype=torch.float32)
    belief = torch.zeros(rnn_hidden_dim, dtype=torch.float32)
    action = torch.zeros(action_dim, dtype=torch.float32)
    outputs: list[dict[str, Any]] = []
    for row in rows[:5]:
        obs_embedding = torch.tensor(_obs_embedding(row, width=obs_embed_dim), dtype=torch.float32)
        prior_logits, prior_state, belief = prior(state, belief, action)
        posterior_logits, posterior_state = posterior(belief, obs_embedding)
        state = posterior_state.detach()
        outputs.append(
            {
                "candidate_id": CANDIDATE_ID,
                "record_type": "probe_prediction",
                "transition_id": row.get("transition_id"),
                "sealed_input_hash": stable_hash(row),
                "status": "usable_external_probe",
                "integrated": True,
                "predicts": ["rssm_prior_logits", "rssm_posterior_state", "recurrent_state_hash"],
                "uses_future_data": False,
                "non_semantic_action": "zero_action_adapter",
                "prior_logits_shape": list(prior_logits.shape),
                "posterior_logits_shape": list(posterior_logits.shape),
                "predicted_state_t1": {
                    "schema_version": "cozmio_round2_torchrl_rssm_probe_state_v1",
                    "values": {f"rssm_state_{index:02d}": round(float(value), 6) for index, value in enumerate(prior_state.detach().tolist())},
                    "state_hash": stable_hash(prior_state.detach().tolist()),
                },
                "recurrent_state_hash": stable_hash(belief.detach().tolist()),
            }
        )
    metadata = {
        "torch_version": getattr(torch, "__version__", ""),
        "torchrl_version": getattr(torchrl, "__version__", ""),
        "rssm_modules": ["RSSMPriorV3", "RSSMPosteriorV3"],
        "obs_embed_dim": obs_embed_dim,
        "action_dim": action_dim,
        "action_contract": "non_semantic_zero_action_no_reward_no_episode",
    }
    return outputs, metadata


def run_probe(sealed_inputs_path: Path, out_dir: Path) -> dict[str, Any]:
    rows = read_jsonl(sealed_inputs_path)
    torch_spec = importlib.util.find_spec("torch")
    torchrl_spec = importlib.util.find_spec("torchrl")
    output_path = out_dir / "probe_outputs" / f"{CANDIDATE_ID}.jsonl"
    result_path = out_dir / "probe_results" / f"{CANDIDATE_ID}.json"
    log_path = out_dir / "probe_logs" / f"{CANDIDATE_ID}.log"
    dependency_status = {
        "torch_imported": torch_spec is not None,
        "torch_origin": str(torch_spec.origin) if torch_spec and torch_spec.origin else "",
        "torchrl_imported": torchrl_spec is not None,
        "torchrl_origin": str(torchrl_spec.origin) if torchrl_spec and torchrl_spec.origin else "",
    }
    metadata: dict[str, Any] = {}
    failure_record: dict[str, Any] | None = None
    if torch_spec is None or torchrl_spec is None:
        status = "failed_dependency"
        reason = "torch or torchrl is not importable"
        outputs = [
            {
                "candidate_id": CANDIDATE_ID,
                "record_type": "probe_failure",
                "transition_id": row.get("transition_id"),
                "sealed_input_hash": stable_hash(row),
                "status": status,
                "integrated": False,
                "reason": reason,
            }
            for row in rows[:3]
        ]
        failure_record = make_failure(CANDIDATE_ID, reason, status=status, integrated=False)
    else:
        try:
            outputs, metadata = _run_torchrl_forward(rows)
            status = "usable_external_probe"
            reason = "TorchRL RSSMPriorV3/RSSMPosteriorV3 instantiated and ran on sealed Cozmio probe inputs"
        except Exception as exc:
            status = "interface_mismatch"
            reason = f"{type(exc).__name__}: {exc}"
            outputs = [
                {
                    "candidate_id": CANDIDATE_ID,
                    "record_type": "probe_failure",
                    "transition_id": row.get("transition_id"),
                    "sealed_input_hash": stable_hash(row),
                    "status": status,
                    "integrated": False,
                    "reason": reason,
                }
                for row in rows[:3]
            ]
            failure_record = make_failure(CANDIDATE_ID, reason, status=status, integrated=False)
    write_jsonl(output_path, outputs)
    log_path.parent.mkdir(parents=True, exist_ok=True)
    log_path.write_text(reason + "\n", encoding="utf-8")
    result = {
        "candidate_id": CANDIDATE_ID,
        "probe_kind": "external_availability",
        "status": status,
        "integrated": status == "usable_external_probe",
        "imported": bool(torch_spec is not None and torchrl_spec is not None),
        "sealed_input_consumed": bool(rows),
        "artifact_path": str(output_path),
        "result_path": str(result_path),
        "log_path": str(log_path),
        "created_at": now_iso(),
        "reason": reason,
        "dependency_status": dependency_status,
        "metadata": metadata,
    }
    if failure_record is not None:
        result["failure_record"] = failure_record
    write_json(result_path, result)
    return result
