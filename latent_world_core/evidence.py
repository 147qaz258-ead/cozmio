from __future__ import annotations

import json
import logging
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Any

from latent_world_core.signals import ActivitySignal

logger = logging.getLogger(__name__)


@dataclass(frozen=True)
class EvidenceRef:
    source_ref: str
    signal_id: str
    timestamp: str
    file_path: str | None = None
    line: int | None = None
    screenshot_ref: str | None = None

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


def evidence_from_signal(signal: Any) -> EvidenceRef:
    metadata = getattr(signal, "metadata", {}) or {}
    return EvidenceRef(
        source_ref=str(getattr(signal, "source_ref", "")),
        signal_id=str(getattr(signal, "signal_id", "")),
        timestamp=str(getattr(signal, "timestamp", "")),
        file_path=metadata.get("evidence_file"),
        line=metadata.get("evidence_line"),
        screenshot_ref=getattr(signal, "image_ref", None),
    )


class EvidenceStore:
    """Bronze层 append-only 原始内容持久化。存储到 JSONL 文件。"""

    def __init__(self, path: str | Path = "evidence_store.jsonl") -> None:
        self._path = Path(path)

    def write(
        self,
        signal: ActivitySignal,
        raw_content: str,
        screenshot_path: str | None = None,
    ) -> EvidenceRef:
        """持久化一条 evidence 到 JSONL 文件（append-only）。

        参数：
            signal: ActivitySignal 实例
            raw_content: 原始文本内容
            screenshot_path: 可选截图路径
        返回：
            EvidenceRef 引用
        """
        upstream_ref = evidence_from_signal(signal)
        source_ref = f"{upstream_ref.source_ref}#{upstream_ref.signal_id}"
        ref = EvidenceRef(
            source_ref=source_ref,
            signal_id=upstream_ref.signal_id,
            timestamp=upstream_ref.timestamp,
            file_path=upstream_ref.file_path,
            line=upstream_ref.line,
            screenshot_ref=upstream_ref.screenshot_ref,
        )
        record: dict[str, Any] = {
            "source_ref": ref.source_ref,
            "upstream_source_ref": upstream_ref.source_ref,
            "signal_id": ref.signal_id,
            "timestamp": ref.timestamp,
            "raw_content": raw_content,
            "screenshot_path": screenshot_path,
        }
        try:
            with self._path.open("a", encoding="utf-8") as fh:
                fh.write(json.dumps(record, ensure_ascii=False) + "\n")
        except OSError as exc:
            raise IOError(f"Failed to write evidence: {exc}") from exc
        logger.debug("evidence written: source_ref=%s", ref.source_ref)
        return ref

    def read(self, source_ref: str) -> dict[str, Any] | None:
        """读取一条 evidence。返回 dict 或 None（不存在）。"""
        if not self._path.exists():
            return None
        with self._path.open("r", encoding="utf-8") as fh:
            for line in fh:
                line = line.strip()
                if not line:
                    continue
                record = json.loads(line)
                if record.get("source_ref") == source_ref:
                    return record
        return None

    def batch_read(self, source_refs: list[str]) -> list[dict[str, Any]]:
        """批量读取。"""
        wanted = set(source_refs)
        results: list[dict[str, Any]] = []
        if not self._path.exists():
            return results
        with self._path.open("r", encoding="utf-8") as fh:
            for line in fh:
                line = line.strip()
                if not line:
                    continue
                record = json.loads(line)
                if record.get("source_ref") in wanted:
                    results.append(record)
        return results


class CellEvidenceMap:
    """Silver层 Grounding 绑定：维护场细胞与 evidence_ref 的映射。"""

    def __init__(self) -> None:
        self._map: dict[int, list[tuple[str, float]]] = {}

    def attach(self, cell_idx: int, source_ref: str, weight: float) -> None:
        """注入时绑定。weight <= 0 跳过。"""
        if weight <= 0:
            return
        self._map.setdefault(cell_idx, []).append((source_ref, weight))

    def propagate(self, from_idx: int, to_idx: int, transfer_rate: float) -> None:
        """传播时传递 evidence_ref 到相邻细胞。"""
        entries = self._map.get(from_idx)
        if not entries:
            return
        dest = self._map.setdefault(to_idx, [])
        for source_ref, w in entries:
            new_w = w * transfer_rate
            if new_w > 0:
                dest.append((source_ref, new_w))

    def decay(self, cell_idx: int, decay_factor: float) -> None:
        """衰减时清理 weight < 0.01 的 evidence_ref。"""
        entries = self._map.get(cell_idx)
        if not entries:
            return
        decayed = [(ref, w * decay_factor) for ref, w in entries]
        surviving = [(ref, w) for ref, w in decayed if w >= 0.01]
        if surviving:
            self._map[cell_idx] = surviving
        else:
            del self._map[cell_idx]

    def query(self, cell_indices: list[int], top_k: int = 5) -> list[str]:
        """输出时查询，返回 top-K source_ref 列表（按 weight 降序）。"""
        aggregated: dict[str, float] = {}
        for idx in cell_indices:
            for source_ref, w in self._map.get(idx, []):
                aggregated[source_ref] = aggregated.get(source_ref, 0.0) + w
        ranked = sorted(aggregated.items(), key=lambda x: x[1], reverse=True)
        return [ref for ref, _ in ranked[:top_k]]

    def cells(self) -> list[int]:
        return list(self._map.keys())

    def coverage(self, cell_indices: list[int]) -> float:
        if not cell_indices:
            return 0.0
        covered = sum(1 for idx in cell_indices if self._map.get(idx))
        return covered / len(cell_indices)
