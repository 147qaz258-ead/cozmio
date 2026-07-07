from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from latent_world_core.evidence_ext import WakeEvidence, from_jsonl_line  # noqa: E402


class EvidenceViewer:
    def show_evidence(self, evidence: WakeEvidence) -> str:
        return json.dumps(evidence.to_dict(), ensure_ascii=False, indent=2)

    def show_ocr_with_bbox(self, evidence: WakeEvidence, screenshot_path: str) -> str:
        location = evidence.location or {}
        return f"screenshot={screenshot_path} bbox={location.get('bbox')}"

    def show_recent(self, evidence_store: Any, limit: int = 20) -> list[str]:
        query = getattr(evidence_store, "query", None)
        if query is None:
            return []
        return [self.show_evidence(item) for item in query(limit=limit)]


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--jsonl-line", default=None)
    args = parser.parse_args()
    if args.jsonl_line:
        print(EvidenceViewer().show_evidence(from_jsonl_line(args.jsonl_line)))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
