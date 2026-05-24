# Screen Memory Mainline Fix — Verification Slot

Date: 2026-05-25
Plan: docs/superpowers/plans/2026-05-25-screen-memory-mainline-fix-and-gpu-utilization-plan.md

This directory holds runtime trace evidence for the 2026-05-25 mainline-fix
batch (RP-1 num_ctx + RP-2 OCR grace + RP-3 ffmpeg rotation).

The runtime observation step (RP-4) requires the user to start the desktop
app and chat at least once so we can collect:

- cozmio.log excerpt covering startup → chat round-trip → 30 min idle
- memory_curator/consumption.jsonl snapshot (count + last entry)
- memory/ directory listing (whether 6-class md files appeared)
- nvidia-smi snapshot during inference

Static verification (cargo check default + `legacy_popup_loop` + 3 ps1 scans)
is captured in verification/last_result.json. Runtime trace will be written
into this directory after RP-4 observation.
