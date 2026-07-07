"""Shadow Mode runner — observes evidence, produces WakeDecisions, writes logs.

Shadow Mode red lines (enforced by design):
- No real popups / notifications
- No automatic execution of actions
- No semantic errors written to long-term memory
- No UI binding to model output

The runner only writes a shadow log (JSONL) recording what *would* happen.
"""
from __future__ import annotations

import json
import time
from datetime import datetime, timezone
from pathlib import Path
from typing import TextIO, Union

from latent_world_core.wake_evidence import Evidence
from latent_world_core.wake_decision import WakeDecision
from latent_world_core.wake_core import WakeCore
from latent_world_core.anchor_registry import AnchorRegistry
from latent_world_core.evidence_intake import EvidenceIntake
from latent_world_core.ranker import WakeRanker
from latent_world_core.ranker_cross_encoder import CrossEncoderRanker
from latent_world_core.ranker_ltr import LTRRanker
from latent_world_core.retrieval import AnchorRetriever, HybridRetriever
from latent_world_core.wake_observer import build_wake_observation, wake_observer_metrics


class ShadowModeRunner:
    """Processes Evidence through WakeCore and writes shadow logs.

    Shadow Mode never triggers real UI actions.  It only records decisions
    into a JSONL log file for offline inspection and evaluation.
    """

    def __init__(
        self,
        wake_core: WakeCore,
        evidence_intake: EvidenceIntake,
        anchor_registry: AnchorRegistry,
        output_dir: str | Path,
    ) -> None:
        self.wake_core = wake_core
        self.evidence_intake = evidence_intake
        self.anchor_registry = anchor_registry
        self.output_dir = Path(output_dir)
        self.output_dir.mkdir(parents=True, exist_ok=True)
        self._log_path = self.output_dir / "shadow_log.jsonl"
        self._decision_path = self.output_dir / "wake_decisions.jsonl"
        self._rejected_path = self.output_dir / "rejected_evidence.jsonl"
        self._log_file: TextIO | None = None
        self._decision_file: TextIO | None = None
        self._rejected_file: TextIO | None = None

    @classmethod
    def create_with_hybrid(
        cls,
        anchor_registry: AnchorRegistry,
        output_dir: str | Path,
        hybrid_retriever: HybridRetriever | None = None,
        ranker: Union[WakeRanker, CrossEncoderRanker, LTRRanker, None] = None,
        evidence_intake: EvidenceIntake | None = None,
    ) -> "ShadowModeRunner":
        """Create a runner using Plan 2's selected fusion path.

        If *hybrid_retriever* is not provided, a default HybridRetriever is
        constructed (BM25 + Dense, with SPLADE/ColBERT if available).
        If *ranker* is not provided, WakeRanker is used. CrossEncoderRanker
        and LTRRanker remain supported as explicit experimental rankers.

        The anchor registry is indexed into the hybrid retriever on creation.
        """
        if hybrid_retriever is None:
            hybrid_retriever = HybridRetriever()
        if ranker is None:
            ranker = WakeRanker()

        hybrid_retriever.index(anchor_registry.all())
        wake_core = WakeCore(retriever=hybrid_retriever, ranker=ranker)

        return cls(
            wake_core=wake_core,
            evidence_intake=evidence_intake or EvidenceIntake(),
            anchor_registry=anchor_registry,
            output_dir=output_dir,
        )

    # ------------------------------------------------------------------
    # Public API
    # ------------------------------------------------------------------

    def process_evidence(self, evidence: Evidence) -> WakeDecision:
        """Process a single Evidence through WakeCore and write a shadow log.

        Returns the WakeDecision produced by WakeCore.
        """
        started = time.perf_counter()
        decision = self.wake_core.run(
            event=evidence,
            evidence_store=_NullStore(),
            anchor_registry=self.anchor_registry,
            world_model_or_memory_store=_NullStore(),
        )
        latency_ms = (time.perf_counter() - started) * 1000.0
        self.write_shadow_log(decision, evidence, latency_ms=latency_ms)
        self.write_wake_observation(decision, evidence, latency_ms=latency_ms)
        return decision

    def run_continuous(self, evidence_path: str | Path, interval: float = 1.0) -> None:
        """Continuously watch an evidence_events.jsonl file and process new lines.

        Reads existing lines once, then polls for new lines appended to the file.
        Blocks until interrupted (KeyboardInterrupt).
        """
        evidence_path = Path(evidence_path)
        offset = 0

        # Process existing content first
        if evidence_path.exists():
            offset = self._process_existing(evidence_path)

        # Poll for new lines
        while True:
            try:
                if not evidence_path.exists():
                    time.sleep(interval)
                    continue
                with open(evidence_path, "r", encoding="utf-8") as fh:
                    fh.seek(offset)
                    for line in fh:
                        stripped = line.strip()
                        if not stripped:
                            continue
                        try:
                            evidence = self.evidence_intake.from_jsonl_line(stripped)
                            self.process_evidence(evidence)
                        except Exception as exc:
                            self.write_rejected_line(stripped, exc)
                    offset = fh.tell()
                time.sleep(interval)
            except KeyboardInterrupt:
                break

        self._close_log()

    def run_once(self, evidence_path: str | Path) -> int:
        """Process the current contents of an evidence_events.jsonl file once."""
        evidence_path = Path(evidence_path)
        if not evidence_path.exists():
            return 0
        return self._process_existing(evidence_path)

    def write_shadow_log(
        self,
        decision: WakeDecision,
        evidence: Evidence | None = None,
        latency_ms: float | None = None,
    ) -> None:
        """Append one shadow log entry for the given decision.

        If *evidence* is provided, the event_text_snippet is taken from it;
        otherwise the snippet field is left empty.
        """
        snippet = ""
        if evidence is not None:
            snippet = evidence.raw_text[:100]

        entry = {
            "timestamp": datetime.now(timezone.utc).isoformat(),
            "decision_id": decision.id,
            "event_id": decision.event_id,
            "event_text_snippet": snippet,
            "candidates_count": len(decision.ranked_anchor_ids),
            "winner_anchor_id": decision.winner_anchor_id,
            "decision_type": decision.decision_type,
            "ranked_anchor_ids": list(decision.ranked_anchor_ids),
            "null_anchor_position": _null_position(list(decision.ranked_anchor_ids)),
            "reason_text": decision.reason_text,
            "evidence_refs": list(decision.evidence_refs),
        }
        if latency_ms is not None:
            entry["latency_ms"] = round(latency_ms, 3)
        self._ensure_log_open()
        assert self._log_file is not None
        self._log_file.write(json.dumps(entry, ensure_ascii=False) + "\n")
        self._log_file.flush()

    def write_wake_observation(
        self,
        decision: WakeDecision,
        evidence: Evidence,
        latency_ms: float | None = None,
    ) -> None:
        record = build_wake_observation(
            decision=decision,
            evidence=evidence,
            anchor_registry=self.anchor_registry,
            artifact_refs={
                "shadow_log": str(self._log_path),
                "wake_decisions": str(self._decision_path),
                "shadow_metrics": str(self.output_dir / "shadow_metrics.json"),
            },
            latency_ms=latency_ms,
        )
        self._ensure_decision_open()
        assert self._decision_file is not None
        self._decision_file.write(json.dumps(record.to_dict(), ensure_ascii=False) + "\n")
        self._decision_file.flush()

    def write_rejected_line(self, line: str, error: Exception) -> None:
        entry = {
            "timestamp": datetime.now(timezone.utc).isoformat(),
            "error": str(error),
            "line": line[:500],
        }
        self._ensure_rejected_open()
        assert self._rejected_file is not None
        self._rejected_file.write(json.dumps(entry, ensure_ascii=False) + "\n")
        self._rejected_file.flush()

    # ------------------------------------------------------------------
    # Internal helpers
    # ------------------------------------------------------------------

    def _ensure_log_open(self) -> None:
        if self._log_file is None or self._log_file.closed:
            self._log_file = open(self._log_path, "a", encoding="utf-8")

    def _ensure_decision_open(self) -> None:
        if self._decision_file is None or self._decision_file.closed:
            self._decision_file = open(self._decision_path, "a", encoding="utf-8")

    def _ensure_rejected_open(self) -> None:
        if self._rejected_file is None or self._rejected_file.closed:
            self._rejected_file = open(self._rejected_path, "a", encoding="utf-8")

    def _close_log(self) -> None:
        if self._log_file is not None and not self._log_file.closed:
            self._log_file.close()
        if self._decision_file is not None and not self._decision_file.closed:
            self._decision_file.close()
        if self._rejected_file is not None and not self._rejected_file.closed:
            self._rejected_file.close()

    def _process_existing(self, evidence_path: Path) -> int:
        """Process all existing lines in the evidence file. Returns file offset."""
        with open(evidence_path, "r", encoding="utf-8") as fh:
            for line in fh:
                stripped = line.strip()
                if not stripped:
                    continue
                try:
                    evidence = self.evidence_intake.from_jsonl_line(stripped)
                    self.process_evidence(evidence)
                except Exception as exc:
                    self.write_rejected_line(stripped, exc)
            offset = fh.tell()
        self._close_log()
        return offset


class _NullStore:
    """Minimal store that returns empty results — used when no real store is available."""

    def query(self, *args: object, **kwargs: object) -> list[object]:
        return []


def _null_position(ranked_anchor_ids: list[str]) -> int | None:
    for index, anchor_id in enumerate(ranked_anchor_ids, start=1):
        if anchor_id == "NULL":
            return index
    return None
