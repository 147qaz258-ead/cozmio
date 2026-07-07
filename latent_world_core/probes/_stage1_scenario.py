from __future__ import annotations

import torch

from latent_world_core.evidence import EvidenceRef
from latent_world_core.prediction import (
    AttractorDetector,
    ErrorWriteBack,
    LowEnergyPath,
    NextStatePredictor,
    PredictionErrorCompiler,
    TransitionTrace,
)
from latent_world_core.pressure import ActionPressure


def state(active: list[int], *, cells: int = 64, energy: float = 0.5, stability: float = 0.2) -> dict:
    result = {
        "A": torch.zeros(cells, dtype=torch.float32),
        "E": torch.zeros(cells, dtype=torch.float32),
        "P": torch.zeros(cells, dtype=torch.float32),
        "S": torch.full((cells,), stability, dtype=torch.float32),
    }
    for idx in active:
        result["A"][idx] = 1.0
        result["E"][idx] = energy
    return result


def scenario() -> dict:
    trace = TransitionTrace(region_size=2)
    sequence = [[1, 2], [8, 9], [16, 17]]
    for _ in range(6):
        for active in sequence:
            trace.observe_state(state(active, stability=0.7))

    predictor = NextStatePredictor(trace, cell_count=64)
    prediction = predictor.predict(state([1, 2]))
    known_error = PredictionErrorCompiler().compile(prediction, state([8, 9]))
    novel_error = PredictionErrorCompiler().compile(prediction, state([30, 31]))

    error_state = state([30, 31])
    before_energy = float(error_state["E"].sum().item())
    ErrorWriteBack().apply(error_state, novel_error, trace)
    after_energy = float(error_state["E"].sum().item())

    attractor = AttractorDetector(window=4).observe_trajectory(
        [(1, 2), (7, 8), (14, 15), (22, 23), (16, 17), (16, 17), (16, 17), (16, 17)]
    )
    low_path = LowEnergyPath()
    path_first = low_path.reinforce(trace, tuple(tuple(x) for x in sequence))
    path_second = low_path.reinforce(trace, tuple(tuple(x) for x in sequence))
    pressure_state = state([30, 31], stability=0.1)
    pressure_state["P"][30] = 1.0
    pressure = ActionPressure().read(
        pressure_state,
        trace=trace,
        attractor=attractor,
        path=tuple(tuple(x) for x in sequence),
    )

    return {
        "trace": trace,
        "state": pressure_state,
        "prediction": prediction,
        "known_error": known_error,
        "novel_error": novel_error,
        "energy_before_writeback": before_energy,
        "energy_after_writeback": after_energy,
        "attractor": attractor,
        "path_first": path_first,
        "path_second": path_second,
        "pressure": pressure,
        "evidence_refs": [
            EvidenceRef(
                source_ref="scenario:synthetic-mechanical",
                signal_id="scenario-1",
                timestamp="2026-06-11T00:00:00+08:00",
                file_path="latent_world_core/probes/_stage1_scenario.py",
                line=1,
            )
        ],
    }

