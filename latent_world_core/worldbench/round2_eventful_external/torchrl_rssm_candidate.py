from __future__ import annotations

from typing import Any, Iterable

from .baselines import BaseCandidate, make_failure, make_manifest, make_prediction, stable_hash, state_from_sample, state_like, state_vector, text_features
from .torchrl_rssm_probe import run_probe


class TorchRLRSSMCandidate(BaseCandidate):
    candidate_id = "torchrl_rssm"
    candidate_kind = "external_world_model"
    transition_model_family = "torchrl_rssm"

    def __init__(self, config: dict[str, Any] | None = None) -> None:
        super().__init__(config)
        self.rp0_integrated = bool(self.config.get("rp0_integrated"))
        self.available = False
        self.metadata_extra: dict[str, Any] = {}
        self._prior: Any = None
        self._posterior: Any = None
        self._belief: Any = None
        self._state: Any = None
        self._action: Any = None
        self._init_error = ""
        if self.rp0_integrated:
            self._init_model()

    def _init_model(self) -> None:
        try:
            import torch
            import torchrl
            from torchrl.modules.models.model_based_v3 import RSSMPosteriorV3, RSSMPriorV3

            torch.manual_seed(23)
            self._torch = torch
            self._num_categoricals = 4
            self._num_classes = 4
            self._obs_embed_dim = 8
            self._action_dim = 1
            self._prior = RSSMPriorV3(
                hidden_dim=32,
                rnn_hidden_dim=16,
                num_categoricals=self._num_categoricals,
                num_classes=self._num_classes,
                action_dim=self._action_dim,
            )
            self._posterior = RSSMPosteriorV3(
                hidden_dim=32,
                rnn_hidden_dim=16,
                obs_embed_dim=self._obs_embed_dim,
                num_categoricals=self._num_categoricals,
                num_classes=self._num_classes,
            )
            self._belief = torch.zeros(16, dtype=torch.float32)
            self._state = torch.zeros(self._num_categoricals * self._num_classes, dtype=torch.float32)
            self._action = torch.zeros(self._action_dim, dtype=torch.float32)
            self.metadata_extra = {
                "torch_version": getattr(torch, "__version__", ""),
                "torchrl_version": getattr(torchrl, "__version__", ""),
                "rssm_modules": ["RSSMPriorV3", "RSSMPosteriorV3"],
                "action_contract": "non_semantic_zero_action_no_reward_no_episode",
            }
            self.available = True
        except Exception as exc:
            self._init_error = f"{type(exc).__name__}: {exc}"
            self.available = False

    def _obs_embedding(self, sample: dict[str, Any]) -> Any:
        features = text_features(sample, width=self._obs_embed_dim)
        return self._torch.tensor(features, dtype=self._torch.float32)

    def fit_offline(self, train: Iterable[dict[str, Any]], validation: Iterable[dict[str, Any]] | None = None) -> dict[str, Any]:
        del validation
        self.train_rows_seen = sum(1 for _ in train)
        return self.metadata()

    def predict_before_update(self, sample: dict[str, Any]) -> dict[str, Any]:
        if not self.available:
            raise RuntimeError("torchrl_rssm is only enabled after RP-0 reports integrated=true and model init succeeds")
        prior_logits, prior_state, belief = self._prior(self._state, self._belief, self._action)
        posterior_logits, posterior_state = self._posterior(belief, self._obs_embedding(sample))
        self._belief = belief.detach()
        self._state = posterior_state.detach()
        current = state_vector(state_from_sample(sample))
        rssm_values = prior_state.detach().tolist()
        width = max(len(current), len(rssm_values))
        predicted = []
        for index in range(width):
            base = current[index] if index < len(current) else 0.0
            rssm = float(rssm_values[index % len(rssm_values)])
            predicted.append(base + (rssm - 0.5) * 0.01)
        return make_prediction(
            self.candidate_id,
            sample,
            state_like(state_from_sample(sample), predicted),
            diagnostics={
                "method": "torchrl_rssm_v3_prior_posterior_forward",
                "uses_future_data": False,
                "non_semantic_action": "zero_action_adapter",
                "prior_logits_shape": list(prior_logits.shape),
                "posterior_logits_shape": list(posterior_logits.shape),
                "recurrent_state_hash": stable_hash(self._belief.tolist()),
            },
        )

    def failure(self) -> dict[str, Any] | None:
        if self.available:
            return None
        reason = "RP-0 did not establish a usable TorchRL RSSM adapter"
        if self.rp0_integrated and self._init_error:
            reason = f"RP-0 passed but TorchRL RSSM init failed: {self._init_error}"
        return make_failure(self.candidate_id, reason, status="interface_mismatch", integrated=False)

    def metadata(self) -> dict[str, Any]:
        return make_manifest(
            self.candidate_id,
            candidate_kind=self.candidate_kind,
            transition_model_family=self.transition_model_family,
            status="available" if self.available else "blocked_by_rp0",
            integrated=self.available,
            external_project="torchrl",
            extra={
                "probe_entrypoint": f"{run_probe.__module__}.{run_probe.__name__}",
                "train_rows_seen": self.train_rows_seen,
                "rp0_integrated": self.rp0_integrated,
                "init_error": self._init_error,
                **self.metadata_extra,
            },
        )
