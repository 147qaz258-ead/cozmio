from __future__ import annotations

from dataclasses import dataclass

import torch


@dataclass(frozen=True)
class StateSummary:
    vector: torch.Tensor

    def to_list(self) -> list[float]:
        return self.vector.detach().flatten().tolist()

