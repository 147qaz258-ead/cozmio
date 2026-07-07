"""TerrainBuilder — Gold layer terrain packet construction."""
from __future__ import annotations

import json
from dataclasses import asdict, dataclass, field
from datetime import datetime, timezone
from typing import Any

import torch

from latent_world_core.evidence import CellEvidenceMap, EvidenceStore
from latent_world_core.field import FieldState


@dataclass(frozen=True)
class TerrainPacketV2:
    current_focus: list[dict[str, Any]]
    detected_patterns: list[dict[str, Any]]
    predictions_errors: list[dict[str, Any]]
    field_tick: int
    evidence_coverage: float
    generated_at: str = field(default_factory=lambda: datetime.now(timezone.utc).isoformat())
    semantic_clustering: str = "disabled"

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)

    def layer_counts(self) -> dict[str, int]:
        return {
            "current_focus": len(self.current_focus),
            "detected_patterns": len(self.detected_patterns),
            "predictions_errors": len(self.predictions_errors),
        }

    def layers_complete(self) -> bool:
        counts = self.layer_counts()
        return all(count > 0 for count in counts.values())

    def to_llm_text(self, max_bytes: int = 4096) -> str:
        """Convert to text for LLM context, ensuring size constraint."""
        # Simple JSON serialization for now, but ordered to allow truncation
        
        # Build base content without predictions if size is tight
        content = {
            "focus": self.current_focus,
            "patterns": self.detected_patterns,
            "predictions": self.predictions_errors
        }
        
        text = json.dumps(content, ensure_ascii=False)
        
        if len(text.encode("utf-8")) <= max_bytes:
            return text
            
        # Truncation strategy: iteratively remove lowest energy items
        # from patterns, then focus. This is a simplified version.
        
        # 1. Try removing predictions
        content["predictions"] = []
        text = json.dumps(content, ensure_ascii=False)
        if len(text.encode("utf-8")) <= max_bytes:
            return text
            
        # 2. Try truncating patterns
        content["patterns"] = content["patterns"][:1]
        text = json.dumps(content, ensure_ascii=False)
        if len(text.encode("utf-8")) <= max_bytes:
            return text
            
        # 3. Try truncating focus
        content["focus"] = content["focus"][:1]
        text = json.dumps(content, ensure_ascii=False)
        if len(text.encode("utf-8")) <= max_bytes:
            return text
            
        # 4. Drastic fallback
        return json.dumps({"focus": []}, ensure_ascii=False)


class TerrainBuilder:
    """Builds Gold layer terrain packets."""
    
    def __init__(self) -> None:
        pass
        
    def build(
        self, 
        field_state: FieldState, 
        cell_evidence_map: CellEvidenceMap | None = None, 
        evidence_store: EvidenceStore | None = None,
        attractors: list[Any] | None = None,
        low_friction_paths: list[Any] | None = None,
        prediction_errors: list[Any] | None = None,
    ) -> TerrainPacketV2:
        
        focus_list = []
        patterns_list = []
        preds_list = []
        
        cem = cell_evidence_map or getattr(field_state, "cell_evidence_map", None)
        
        # 1. Current Focus (Top Active Cells)
        if hasattr(field_state, 'A') and hasattr(field_state, 'E'):
            score = field_state.A * field_state.E
            if score.numel() > 0:
                top_k = min(5, int((score > 0).sum().item()))
                if top_k > 0:
                    top_vals, top_indices = torch.topk(score, top_k)
                    
                    for i in range(top_k):
                        idx = int(top_indices[i].item())
                        val = float(top_vals[i].item())
                        
                        evidence_samples = []
                        if cem and evidence_store:
                            refs = cem.query([idx], top_k=3)
                            records = evidence_store.batch_read(refs)
                            evidence_samples = [rec.get("raw_content", "") for rec in records if rec]
                            
                        focus_list.append({
                            "cells": [idx],
                            "energy": val,
                            "evidence_samples": evidence_samples
                        })
                        
        # 2. Detected Patterns
        if attractors:
            for attr in attractors:
                evidence_samples = []
                if cem and evidence_store and hasattr(attr, "basin_region"):
                    refs = cem.query(list(attr.basin_region), top_k=3)
                    records = evidence_store.batch_read(refs)
                    evidence_samples = [rec.get("raw_content", "") for rec in records if rec]
                
                patterns_list.append({
                    "type": "attractor",
                    "cells": list(getattr(attr, "basin_region", [])),
                    "evidence_samples": evidence_samples
                })
        else:
            patterns_list = self._derive_patterns_from_field(field_state, cem, evidence_store)
                
        # 3. Predictions & Errors
        if prediction_errors:
             for pe in prediction_errors:
                 evidence_samples = []
                 if cem and evidence_store and hasattr(pe, "actual_region"):
                     refs = cem.query(list(pe.actual_region), top_k=3)
                     records = evidence_store.batch_read(refs)
                     evidence_samples = [rec.get("raw_content", "") for rec in records if rec]
                     
                 preds_list.append({
                     "type": "prediction_error",
                     "global_score": float(getattr(pe, "global_error_score", 0.0)),
                     "evidence_samples": evidence_samples
                 })
        else:
            preds_list = self._derive_prediction_errors_from_field(field_state, cem, evidence_store)
                 
        return TerrainPacketV2(
            current_focus=focus_list,
            detected_patterns=patterns_list,
            predictions_errors=preds_list,
            field_tick=field_state.t if hasattr(field_state, 't') else getattr(field_state, 'tick_count', 0),
            evidence_coverage=self._evidence_coverage(field_state, cem),
            semantic_clustering="disabled"
        )

    def _read_samples(
        self,
        cells: list[int],
        cem: CellEvidenceMap | None,
        evidence_store: EvidenceStore | None,
        top_k: int = 3,
    ) -> list[str]:
        if not cem or not evidence_store:
            return []
        refs = cem.query(cells, top_k=top_k)
        records = evidence_store.batch_read(refs)
        samples: list[str] = []
        seen: set[str] = set()
        for record in records:
            text = str(record.get("raw_content", "")).strip()
            if text and text not in seen:
                samples.append(text)
                seen.add(text)
        return samples

    def _derive_patterns_from_field(
        self,
        field_state: FieldState,
        cem: CellEvidenceMap | None,
        evidence_store: EvidenceStore | None,
    ) -> list[dict[str, Any]]:
        if not hasattr(field_state, "A") or not hasattr(field_state, "E"):
            return []
        score = field_state.A * field_state.E
        active = torch.nonzero(score > 0, as_tuple=False).flatten()
        if active.numel() < 2:
            return []
        top_k = min(12, int(active.numel()))
        _, top_indices = torch.topk(score, top_k)
        ordered = sorted(int(idx.item()) for idx in top_indices)
        clusters: list[list[int]] = []
        for idx in ordered:
            if not clusters or idx - clusters[-1][-1] > 2:
                clusters.append([idx])
            else:
                clusters[-1].append(idx)
        packets: list[dict[str, Any]] = []
        for cells in clusters[:3]:
            samples = self._read_samples(cells, cem, evidence_store, top_k=3)
            if not samples:
                continue
            energy = float(score[torch.tensor(cells, device=score.device)].sum().item())
            packets.append({
                "type": "cell_cluster",
                "cells": cells,
                "energy": energy,
                "evidence_samples": samples,
            })
        return packets

    def _derive_prediction_errors_from_field(
        self,
        field_state: FieldState,
        cem: CellEvidenceMap | None,
        evidence_store: EvidenceStore | None,
    ) -> list[dict[str, Any]]:
        if not hasattr(field_state, "P"):
            return []
        residual = field_state.P
        if residual.numel() == 0:
            return []
        positive = torch.nonzero(residual > 0, as_tuple=False).flatten()
        if positive.numel() == 0:
            return []
        top_k = min(3, int(positive.numel()))
        top_vals, top_indices = torch.topk(residual, top_k)
        rows: list[dict[str, Any]] = []
        for val, idx_tensor in zip(top_vals, top_indices):
            idx = int(idx_tensor.item())
            samples = self._read_samples([idx], cem, evidence_store, top_k=3)
            rows.append({
                "type": "residual_prediction_error",
                "cells": [idx],
                "score": float(val.item()),
                "evidence_samples": samples,
            })
        return rows

    def _evidence_coverage(self, field_state: FieldState, cem: CellEvidenceMap | None) -> float:
        if not cem or not hasattr(field_state, "A"):
            return 0.0
        active = torch.nonzero(field_state.A > 0, as_tuple=False).flatten().tolist()
        cells = [int(cell) for cell in active]
        if hasattr(cem, "coverage"):
            return float(cem.coverage(cells))
        if not cells:
            return 0.0
        covered = sum(1 for cell in cells if cem.query([cell], top_k=1))
        return covered / len(cells)
