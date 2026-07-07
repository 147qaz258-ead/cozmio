from __future__ import annotations

from dataclasses import dataclass, field


@dataclass
class TransitionBuffer:
    samples: list[dict[str, list[float]]] = field(default_factory=list)

    def add(self, state_summary_t: list[float], disturbance_z: list[float], state_summary_next: list[float]) -> None:
        self.samples.append(
            {
                "state_summary_t": state_summary_t,
                "disturbance_z": disturbance_z,
                "state_summary_t1": state_summary_next,
            }
        )

