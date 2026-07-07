# Open-Source World Model Bakeoff

This package is an experimental Worldbench lab for comparing world-model
candidates on sealed Cozmio transition data.

Boundary:

- It writes lab artifacts under `verification/worldbench/bakeoff/`.
- It does not connect to Recall, Curator, Tauri startup, desktop actions, or web
  production deployment.
- Bakeoff-only dependencies belong in
  `latent_world_core/worldbench/requirements-experimental.txt`.
- Candidate inputs exclude gold `state_t1` records and future-state artifacts.
- The official evaluator computes scores; candidate-reported metrics are
  diagnostics only.

This package is research infrastructure. A bakeoff result may motivate a later
design, but it does not move any candidate into the production runtime.
