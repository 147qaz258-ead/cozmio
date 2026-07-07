from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True)
class ReplayMetrics:
    run_ticks: int
    energy_max: float
    energy_final: float
    noise_before: float
    noise_after: float
    stable_context_before: float
    stable_context_after: float
    path_depth_before: float
    path_depth_after: float
    novel_error_before: float
    novel_error_after: float

    def to_report(self) -> dict[str, float | int | bool]:
        return {
            "run_ticks": self.run_ticks,
            "energy_not_exploded": self.energy_max < 10_000.0 and self.energy_final < 5_000.0,
            "noise_decayed": self.noise_after < self.noise_before,
            "stable_context_retained": self.stable_context_after >= self.stable_context_before * 0.5,
            "repeated_path_deepened": self.path_depth_after > self.path_depth_before,
            "novel_event_error_spike": self.novel_error_after > self.novel_error_before,
            "energy_max": self.energy_max,
            "energy_final": self.energy_final,
            "noise_before": self.noise_before,
            "noise_after": self.noise_after,
            "stable_context_before": self.stable_context_before,
            "stable_context_after": self.stable_context_after,
            "path_depth_before": self.path_depth_before,
            "path_depth_after": self.path_depth_after,
            "novel_error_before": self.novel_error_before,
            "novel_error_after": self.novel_error_after,
        }

