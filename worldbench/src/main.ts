import "./styles.css";
import {
  loadBakeoffPrediction,
  loadPredictiveRound1Transition,
  loadPredictiveRound1Visual,
  loadRound2ActionTrace,
  loadRound2Dependency,
  loadRound2Transition,
  loadRound2Visual,
  loadTrace,
  loadWorldbenchData,
  subscribeEvents
} from "./api";
import { WorldField, type CellPick } from "./WorldField";
import type {
  ActivityTrace,
  AppData,
  BakeoffErrorSpike,
  BakeoffPredictionDetail,
  FieldMode,
  PredictiveRound1Candidate,
  PredictiveRound1ErrorSpike,
  PredictiveRound1TransitionDetail,
  PredictiveRound1VisualPreview,
  RawActivity,
  Round2ActionTrace,
  Round2Candidate,
  Round2DependencyDetail,
  Round2Finding,
  Round2TransitionDetail,
  Round2VisualPreview,
  TraceSection
} from "./types";

const appRoot = document.querySelector<HTMLDivElement>("#app");
if (!appRoot) {
  throw new Error("Missing #app root");
}
const app = appRoot;

let state: AppData | null = null;
let selectedActivity: RawActivity | null = null;
let selectedTrace: ActivityTrace | null = null;
let selectedMode: FieldMode = "energy";
let selectedView: "replay" | "bakeoff" | "round1" | "round2" | "live" = "replay";
let selectedBakeoffPrediction: BakeoffPredictionDetail | null = null;
let selectedRound1Transition: PredictiveRound1TransitionDetail | null = null;
let selectedRound1Visual: PredictiveRound1VisualPreview | null = null;
let selectedRound1CandidateId: string | null = null;
let selectedRound2Transition: Round2TransitionDetail | null = null;
let selectedRound2Visual: Round2VisualPreview | null = null;
let selectedRound2CandidateId: string | null = null;
let selectedRound2Dependency: Round2DependencyDetail | null = null;
let selectedRound2ActionTrace: Round2ActionTrace | null = null;
let selectedRound2Stratum = "eventful_primary_score";
let currentTick = 0;
let isPlaying = false;
let field: WorldField | null = null;
let unsubscribeEvents: (() => void) | null = null;

const fieldModes: Array<{ mode: FieldMode; label: string }> = [
  { mode: "energy", label: "Energy" },
  { mode: "activation", label: "Activation" },
  { mode: "prediction_error", label: "Prediction Error" },
  { mode: "stability", label: "Stability" },
  { mode: "drift", label: "Drift" },
  { mode: "propagation", label: "Propagation" },
  { mode: "attractor", label: "Attractor" },
  { mode: "crash", label: "Crash" }
];

function textPreview(value: unknown): string {
  if (typeof value === "string") return value;
  try {
    return JSON.stringify(value);
  } catch {
    return String(value);
  }
}

function escapeHtml(value: unknown): string {
  return String(value ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

function renderJsonBlock(value: unknown): string {
  return `<pre>${escapeHtml(JSON.stringify(compactJson(value), null, 2))}</pre>`;
}

function compactJson(value: unknown, depth = 0): unknown {
  if (Array.isArray(value)) {
    if (value.length > 24) {
      return {
        length: value.length,
        first: value.slice(0, 8),
        last: value.slice(-8)
      };
    }
    return value.map((item) => compactJson(item, depth + 1));
  }
  if (value && typeof value === "object") {
    const result: Record<string, unknown> = {};
    for (const [key, child] of Object.entries(value as Record<string, unknown>)) {
      result[key] = depth > 8 ? "[depth-limit]" : compactJson(child, depth + 1);
    }
    return result;
  }
  return value ?? null;
}

function formatMetric(value: unknown): string {
  if (typeof value === "number") {
    return Number.isFinite(value) ? value.toFixed(4) : "n/a";
  }
  if (value === null || value === undefined || value === "") {
    return "n/a";
  }
  if (typeof value === "object") {
    return textPreview(value).slice(0, 80);
  }
  return String(value);
}

function sectionStatus(section: TraceSection): string {
  if (section.status === "present") return "present";
  if (section.status === "failure") return "failure";
  return "missing evidence";
}

function renderLoading(): void {
  app.innerHTML = `
    <main class="boot-screen">
      <div class="boot-mark">Worldbench 3D</div>
      <div class="boot-copy">Loading field artifacts and trace endpoints...</div>
    </main>
  `;
}

async function initialize(): Promise<void> {
  renderLoading();
  state = await loadWorldbenchData();
  selectedActivity = state.rawActivities[0] ?? null;
  selectedTrace = state.trace;
  selectedBakeoffPrediction = state.bakeoff.selectedPrediction ?? null;
  selectedRound1Transition = state.predictiveRound1.selectedTransition ?? null;
  selectedRound1Visual = state.predictiveRound1.selectedVisual ?? null;
  selectedRound1CandidateId =
    selectedRound1Transition?.candidate_id ?? state.predictiveRound1.manifest.candidates[0]?.candidate_id ?? null;
  selectedRound2Transition = state.round2.selectedTransition ?? null;
  selectedRound2Visual = state.round2.selectedVisual ?? null;
  selectedRound2Dependency = state.round2.selectedDependency ?? null;
  selectedRound2ActionTrace = state.round2.selectedActionTrace ?? null;
  selectedRound2CandidateId =
    selectedRound2Transition?.candidate_id ?? state.round2.candidates[0]?.candidate_id ?? state.round2.manifest.candidates[0]?.candidate_id ?? null;
  currentTick = state.fieldSnapshot.tick;
  window.__worldbench = {
    cellCount: state.fieldSnapshot.cells,
    sourceMode: state.sourceMode,
    viewMode: selectedView,
    selectedActivityId: selectedActivity?.activity_id,
    selectedBakeoffTransitionId: selectedBakeoffPrediction?.transition_id,
    selectedRound1TransitionId: selectedRound1Transition?.transition_id,
    selectedRound1CandidateId,
    selectedRound2TransitionId: selectedRound2Transition?.transition_id,
    selectedRound2CandidateId,
    selectedTick: currentTick,
    canvasNonblank: false,
    round1ChartNonempty: false,
    round1VisualPreviewLoaded: false,
    round2VisualPreviewLoaded: Boolean(selectedRound2Visual)
  };
  renderApp();
  unsubscribeEvents = subscribeEvents((event) => {
    const badge = document.querySelector("[data-testid='event-stream-badge']");
    if (badge) {
      badge.textContent = `SSE event ${event.lastEventId || "received"}`;
    }
  });
}

function renderApp(): void {
  if (!state) return;
  const visibleRunId =
    selectedView === "bakeoff"
      ? state.bakeoff.manifest.run_id
      : selectedView === "round1"
        ? state.predictiveRound1.manifest.run_id
        : selectedView === "round2"
          ? state.round2.manifest.run_id
        : state.manifest.run_id;
  app.innerHTML = `
    <main class="worldbench-shell" data-source-mode="${state.sourceMode}">
      <header class="topbar">
        <div class="brand-block">
          <div class="brand-title">Worldbench 3D</div>
          <div class="brand-subtitle">100x100 field · artifact-first replay lab</div>
        </div>
        <label class="run-select">
          <span>Run</span>
          <select id="run-selector" name="run-selector" data-testid="run-selector">
            <option>${escapeHtml(visibleRunId)}</option>
          </select>
        </label>
        <div class="switcher" role="group" aria-label="worldbench mode">
          <button class="switch-button ${selectedView === "replay" ? "active" : ""}" type="button" data-view-mode="replay">Replay</button>
          <button class="switch-button ${selectedView === "bakeoff" ? "active" : ""}" type="button" data-view-mode="bakeoff">Bakeoff</button>
          <button class="switch-button ${selectedView === "round1" ? "active" : ""}" type="button" data-view-mode="round1">Round 1</button>
          <button class="switch-button ${selectedView === "round2" ? "active" : ""}" type="button" data-view-mode="round2">Round 2</button>
          <button class="switch-button ${selectedView === "live" ? "active" : ""}" type="button" data-view-mode="live">Live</button>
        </div>
        <label class="scale-toggle">
          <input id="raw-scale-toggle" name="raw-scale-toggle" data-testid="raw-scale-toggle" type="checkbox" checked />
          <span>raw-scale</span>
        </label>
        <label class="scale-toggle">
          <input id="no-normalize-toggle" name="no-normalize-toggle" data-testid="no-normalize-toggle" type="checkbox" checked />
          <span>no-normalize</span>
        </label>
        <div class="source-badge ${state.sourceMode === "server" ? "server" : "fallback"}">${state.sourceMode}</div>
      </header>

      ${selectedView === "bakeoff" ? renderBakeoffView() : selectedView === "round1" ? renderRound1View() : selectedView === "round2" ? renderRound2View() : selectedView === "live" ? renderLiveView() : renderReplayView()}

      ${selectedView === "bakeoff" ? renderBakeoffFooter() : selectedView === "round1" ? renderRound1Footer() : selectedView === "round2" ? renderRound2Footer() : selectedView === "live" ? renderLiveFooter() : renderReplayFooter()}
    </main>
  `;

  wireInteractions();
  if (selectedView === "replay") {
    mountField();
    markCanvasAfterRender();
  } else if (selectedView === "round1") {
    markRound1Evidence();
  } else if (selectedView === "round2") {
    markRound2Evidence();
  } else if (selectedView === "live") {
    connectLiveSse();
    renderLiveCanvas();
  }
}

function renderReplayView(): string {
  if (!state) return "";
  return `
      <section class="main-grid">
        <aside class="rail" aria-label="Raw Injection Rail">
          <div class="panel-heading">
            <h1>Raw Injection Rail</h1>
            <span>${state.rawActivities.length} rows</span>
          </div>
          <div class="rail-list" data-testid="raw-rail">
            ${state.rawActivities.map(renderRawActivity).join("")}
          </div>
        </aside>

        <section class="field-stage">
          <div class="field-toolbar">
            <div class="tick-readout">
              <span>tick</span>
              <strong data-testid="tick-readout">${currentTick}</strong>
            </div>
            <div class="mode-strip" role="group" aria-label="field mode">
              ${fieldModes.map(renderModeButton).join("")}
            </div>
          </div>
          <div class="field-wrap" data-testid="field-wrap"></div>
          <div class="field-hover" data-testid="cell-hover">Hover a cell for raw numeric readings.</div>
          ${renderFailureOverlay()}
        </section>

        <aside class="inspector" aria-label="Diagnostics Failure Trace Inspector">
          <div class="inspector-tabs">
            <button class="tab active" type="button">Diagnostics</button>
            <button class="tab" type="button">Failure</button>
            <button class="tab" type="button">Trace Inspector</button>
          </div>
          <div data-testid="diagnostics-panel">${renderDiagnostics()}</div>
          <div data-testid="trace-inspector">${renderTraceInspector()}</div>
          <div data-testid="thinker-lab">${renderThinkerLab()}</div>
        </aside>
      </section>
  `;
}

function renderReplayFooter(): string {
  if (!state) return "";
  return `
      <footer class="timeline" aria-label="Replay Timeline">
        <div class="timeline-left">
          <strong class="timeline-label">Replay Timeline</strong>
          <button class="icon-button" type="button" data-testid="play-toggle" title="play pause">${isPlaying ? "Pause" : "Play"}</button>
          <label>
            <span>Speed</span>
            <select id="speed-control" name="speed-control" data-testid="speed-control">
              <option>1x</option>
              <option>2x</option>
              <option>5x</option>
            </select>
          </label>
          <button class="jump-button" type="button" data-testid="jump-disturbance">Jump disturbance</button>
          <button class="jump-button" type="button" data-testid="jump-crash">Jump crash</button>
          <button class="jump-button" type="button" data-testid="jump-recovery">Jump recovery</button>
        </div>
        <input
          data-testid="timeline-slider"
          id="timeline-slider"
          name="timeline-slider"
          class="timeline-slider"
          type="range"
          min="0"
          max="${Math.max(state.manifest.tick_count ?? currentTick, currentTick, 1)}"
          value="${currentTick}"
        />
        <div class="timeline-right">
          <span data-testid="timeline-value">${currentTick}</span>
          <span data-testid="event-stream-badge">SSE waiting</span>
        </div>
      </footer>
  `;
}

let liveSse: EventSource | null = null;
let liveState: { tick: number; active_cells: number; mean_energy: number; total_energy: number; mean_prediction_error: number; history: Array<{ tick: number; active_cells: number; mean_energy: number; mean_prediction_error: number }>; daemon_stopped: boolean; top_energy_cells: Array<{ cell: number; energy: number; activation: number; prediction_error: number }> } | null = null;

function renderLiveView(): string {
  const s = liveState;
  if (!s) {
    return `
      <section class="live-view">
        <h2>Live World</h2>
        <p>Connecting to world daemon...</p>
      </section>
    `;
  }
  const historyRows = s.history.slice(-50).map(h =>
    `<tr><td>${h.tick}</td><td>${h.active_cells}</td><td>${h.mean_energy.toFixed(4)}</td><td>${h.mean_prediction_error.toFixed(4)}</td></tr>`
  ).join("");
  const topRows = s.top_energy_cells.map(c =>
    `<tr><td>${c.cell}</td><td>${c.energy.toFixed(4)}</td><td>${c.activation.toFixed(4)}</td><td>${c.prediction_error.toFixed(4)}</td></tr>`
  ).join("");
  return `
    <section class="live-view">
      ${s.daemon_stopped ? '<div class="daemon-stopped-banner">World daemon stopped after crashes. See crash records.</div>' : ''}
      <div class="live-stats">
        <div class="stat-card"><span class="stat-value">${s.tick}</span><span class="stat-label">Tick</span></div>
        <div class="stat-card"><span class="stat-value">${s.active_cells}</span><span class="stat-label">Active Cells</span></div>
        <div class="stat-card"><span class="stat-value">${s.mean_energy.toFixed(4)}</span><span class="stat-label">Mean Energy</span></div>
        <div class="stat-card"><span class="stat-value">${s.total_energy.toFixed(2)}</span><span class="stat-label">Total Energy</span></div>
        <div class="stat-card"><span class="stat-value">${s.mean_prediction_error.toFixed(4)}</span><span class="stat-label">Mean Pred Error</span></div>
      </div>
      <div class="live-canvas-container">
        <canvas id="live-field-canvas" width="400" height="400"></canvas>
      </div>
      <details open>
        <summary>Top Energy Cells</summary>
        <table class="data-table"><thead><tr><th>Cell</th><th>Energy</th><th>Activation</th><th>Pred Error</th></tr></thead><tbody>${topRows}</tbody></table>
      </details>
      <details>
        <summary>Recent History</summary>
        <table class="data-table"><thead><tr><th>Tick</th><th>Active</th><th>Energy</th><th>Pred Error</th></tr></thead><tbody>${historyRows}</tbody></table>
      </details>
    </section>
  `;
}

function renderLiveFooter(): string {
  return `<footer class="live-footer"><span>Live world view — auto-updating via SSE</span></footer>`;
}

function connectLiveSse(): void {
  if (liveSse) {
    liveSse.close();
  }
  const base = (document.querySelector("base")?.href ?? window.location.origin).replace(/\/$/, "");
  liveSse = new EventSource(`${base}/api/world-live`);
  liveSse.addEventListener("hello", () => {
    console.log("[live] SSE connected");
  });
  liveSse.addEventListener("world-state", (ev) => {
    try {
      const data = JSON.parse(ev.data);
      liveState = {
        tick: data.tick ?? 0,
        active_cells: data.active_cells ?? 0,
        mean_energy: data.mean_energy ?? 0,
        total_energy: data.total_energy ?? 0,
        mean_prediction_error: data.mean_prediction_error ?? 0,
        history: data.history ?? [],
        daemon_stopped: false,
        top_energy_cells: data.top_energy_cells ?? [],
      };
      renderApp();
      renderLiveCanvas();
    } catch { /* ignore parse errors */ }
  });
  liveSse.addEventListener("daemon-stopped", (ev) => {
    if (liveState) {
      liveState.daemon_stopped = true;
      renderApp();
    }
    console.warn("[live] daemon stopped:", ev.data);
  });
  liveSse.onerror = () => {
    console.warn("[live] SSE error, will retry");
  };
}

function renderLiveCanvas(): void {
  const canvas = document.getElementById("live-field-canvas") as HTMLCanvasElement | null;
  if (!canvas || !liveState) return;
  const ctx = canvas.getContext("2d");
  if (!ctx) return;
  const w = canvas.width;
  const h = canvas.height;
  ctx.fillStyle = "#0a0a1a";
  ctx.fillRect(0, 0, w, h);
  const cells = liveState.top_energy_cells;
  if (!cells.length) return;
  const maxEnergy = Math.max(...cells.map(c => c.energy), 0.001);
  const maxCell = Math.max(...cells.map(c => c.cell), 1);
  cells.forEach(c => {
    const x = (c.cell / maxCell) * w;
    const y = h - (c.energy / maxEnergy) * h * 0.9;
    const radius = 3 + (c.activation / (maxEnergy || 1)) * 8;
    const hue = c.prediction_error > 0.01 ? 0 : 200;
    ctx.beginPath();
    ctx.arc(x, y, radius, 0, Math.PI * 2);
    ctx.fillStyle = `hsl(${hue}, 80%, 60%)`;
    ctx.fill();
  });
}

function renderBakeoffView(): string {
  if (!state) return "";
  const bakeoff = state.bakeoff;
  const manifest = bakeoff.manifest;
  const prediction = selectedBakeoffPrediction ?? bakeoff.selectedPrediction;
  const isMissing = manifest.status === "artifact_missing";
  const isFallback = manifest.status === "development_fallback" || bakeoff.sourceMode !== "server";
  return `
    <section class="bakeoff-grid" data-testid="bakeoff-view" data-bakeoff-status="${manifest.status}">
      <aside class="bakeoff-panel">
        <div class="panel-heading">
          <h1>Worldbench Bakeoff</h1>
          <span class="${isFallback ? "fallback-note" : "server-note"}">${escapeHtml(bakeoff.sourceMode)}</span>
        </div>
        ${
          isMissing
            ? `<div class="missing-artifact" data-testid="bakeoff-missing-artifact">
                <strong>Missing bakeoff artifact</strong>
                <span>${escapeHtml(manifest.detail ?? "No bakeoff artifact root was returned by the server.")}</span>
                <span>${escapeHtml(manifest.artifact_root ?? "verification/worldbench/bakeoff/<run_id>")}</span>
              </div>`
            : ""
        }
        ${
          isFallback
            ? `<div class="missing-artifact fallback" data-testid="bakeoff-fallback-state">
                <strong>Development fallback fixture</strong>
                <span>No server bakeoff artifact is being presented as a real result.</span>
              </div>`
            : ""
        }
        <div class="leaderboard" data-testid="bakeoff-leaderboard">
          <div class="leaderboard-head">
            <span>Candidate</span>
            <span>1-step</span>
            <span>5-step</span>
            <span>Status</span>
          </div>
          ${bakeoff.leaderboard.map(renderLeaderboardRow).join("") || `<div class="empty-row">No leaderboard artifact loaded.</div>`}
        </div>
      </aside>

      <section class="bakeoff-panel bakeoff-center">
        <div class="panel-heading">
          <h2>Prediction vs Actual</h2>
          <span>${escapeHtml(prediction?.transition_id ?? "no transition selected")}</span>
        </div>
        ${renderPredictionDetail(prediction)}
      </section>

      <aside class="bakeoff-panel bakeoff-right">
        <div class="artifact-matrix" data-testid="artifact-completeness">
          <h2>Artifact Completeness</h2>
          ${manifest.artifact_completeness.map(renderArtifactCompleteness).join("") || `<div class="empty-row">No artifact matrix returned.</div>`}
        </div>
        <div class="runtime-friction" data-testid="runtime-friction">
          <h2>Runtime Cost / Friction</h2>
          ${bakeoff.candidates.map(renderRuntimeFriction).join("") || `<div class="empty-row">No candidate runtime report loaded.</div>`}
        </div>
        <div class="error-spikes" data-testid="error-spike-list">
          <h2>Prediction Error Spikes</h2>
          ${bakeoff.errorSpikes.map(renderErrorSpike).join("") || `<div class="empty-row">No evaluation trace artifact loaded.</div>`}
        </div>
      </aside>
    </section>
  `;
}

function renderBakeoffFooter(): string {
  if (!state) return "";
  const manifest = state.bakeoff.manifest;
  return `
    <footer class="bakeoff-footer" aria-label="Bakeoff Artifact Status">
      <strong>Bakeoff artifact status</strong>
      <span data-testid="bakeoff-run-id">${escapeHtml(manifest.run_id)}</span>
      <span>${escapeHtml(manifest.status)}</span>
      <span>${escapeHtml(manifest.artifact_root ?? "artifact root missing")}</span>
      <span data-testid="event-stream-badge">SSE waiting</span>
    </footer>
  `;
}

function renderRound1View(): string {
  if (!state) return "";
  const round1 = state.predictiveRound1;
  const manifest = round1.manifest;
  const coverage = round1.sourceCoverage;
  const scores = round1.scores;
  const transition = selectedRound1Transition ?? round1.selectedTransition;
  const visual = selectedRound1Visual ?? round1.selectedVisual;
  const isFallback = manifest.status === "development_fallback" || round1.sourceMode !== "server";
  return `
    <section class="round1-grid" data-testid="round1-view" data-round1-status="${escapeHtml(manifest.status)}">
      <aside class="round1-panel round1-left">
        <div class="panel-heading">
          <h1>Predictive Round 1</h1>
          <span class="${isFallback ? "fallback-note" : "server-note"}">${escapeHtml(round1.sourceMode)}</span>
        </div>
        ${
          isFallback
            ? `<div class="missing-artifact fallback" data-testid="round1-fallback-state">
                <strong>Development fallback fixture</strong>
                <span>Fixture data is marked and not used as a Round 1 result.</span>
              </div>`
            : ""
        }
        <label class="round1-run-select">
          <span>Run selector</span>
          <select id="round1-run-selector" name="round1-run-selector" data-testid="round1-run-selector">
            ${(round1.runs.length ? round1.runs : [{ run_id: manifest.run_id }])
              .map((run) => `<option ${run.run_id === manifest.run_id ? "selected" : ""}>${escapeHtml(run.run_id)}</option>`)
              .join("")}
          </select>
        </label>
        <div class="coverage-matrix" data-testid="round1-source-coverage">
          <h2>Source Coverage</h2>
          ${renderCoverageMetrics(coverage.source_inventory)}
          <div class="matrix-row">
            <span>visual refs</span>
            <span>${escapeHtml(String(coverage.visual_ref_count))}</span>
            <span>${coverage.visual_ref_count > 0 ? "present" : "missing"}</span>
          </div>
          <h3>Projection Freshness</h3>
          ${renderJsonBlock(coverage.projection_freshness)}
        </div>
        <div class="artifact-matrix" data-testid="round1-artifacts">
          <h2>Artifact Matrix</h2>
          ${manifest.artifact_completeness.map(renderArtifactCompleteness).join("") || `<div class="empty-row">No artifact matrix returned.</div>`}
        </div>
      </aside>

      <section class="round1-panel round1-center">
        <div class="round1-diagnostics-band">
          <div class="candidate-table" data-testid="round1-candidate-comparison">
            <h2>Candidate Comparison</h2>
            <div class="round1-table-head">
              <span>Candidate</span>
              <span>1-step</span>
              <span>5-step</span>
              <span>Changed</span>
              <span>Copy</span>
            </div>
            ${manifest.candidates.map(renderRound1Candidate).join("") || `<div class="empty-row">No candidate score artifact loaded.</div>`}
          </div>
          <div class="strata-board" data-testid="round1-strata-leaderboard">
            <h2>Strata Leaderboard</h2>
            ${(manifest.strata_summary.length ? manifest.strata_summary : strataRowsFromScores(scores.strata_scores))
              .map(renderRound1Stratum)
              .join("") || `<div class="empty-row">No strata score artifact loaded.</div>`}
          </div>
        </div>
        <div class="chart-grid">
          <section class="chart-panel" data-testid="round1-error-chart">
            <h2>Error Over Time</h2>
            ${renderErrorChart(scores.error_spikes)}
          </section>
          <section class="chart-panel" data-testid="round1-learning-curve">
            <h2>Learning Curve</h2>
            ${renderLearningCurve(scores.learning_curves)}
          </section>
        </div>
        <section class="round1-inspector" data-testid="round1-transition-inspector">
          <div class="panel-heading compact">
            <h2>Actual vs Predicted Inspector</h2>
            <span>${escapeHtml(transition?.transition_id ?? "no transition selected")}</span>
          </div>
          ${renderRound1Transition(transition)}
        </section>
      </section>

      <aside class="round1-panel round1-right">
        <div class="error-spikes" data-testid="round1-error-spikes">
          <h2>Error Spikes</h2>
          ${scores.error_spikes.map(renderRound1Spike).join("") || `<div class="empty-row">No evaluation trace artifact loaded.</div>`}
        </div>
        <div class="visual-preview" data-testid="round1-visual-preview">
          <h2>Visual Evidence Preview</h2>
          ${renderRound1Visual(visual)}
        </div>
        <div class="failure-findings" data-testid="round1-failure-findings">
          <h2>Failure Findings</h2>
          ${(scores.failure_findings.length ? scores.failure_findings : manifest.failure_findings)
            .map(renderRound1Finding)
            .join("") || `<div class="empty-row">No failure finding artifact loaded.</div>`}
        </div>
        <div class="thinker-lock" data-testid="round1-thinker-lock">
          <h2>Thinker Lock Status</h2>
          <div class="metric-row">
            <span>locked</span>
            <span>${manifest.thinker_gate.locked ? "true" : "false"}</span>
          </div>
          <div class="metric-row">
            <span>reason</span>
            <span>${escapeHtml(manifest.thinker_gate.reason)}</span>
          </div>
        </div>
      </aside>
    </section>
  `;
}

function renderRound1Footer(): string {
  if (!state) return "";
  const manifest = state.predictiveRound1.manifest;
  return `
    <footer class="round1-footer" aria-label="Predictive Round 1 Artifact Status">
      <strong>Predictive Round 1 artifact status</strong>
      <span data-testid="round1-run-id">${escapeHtml(manifest.run_id)}</span>
      <span>${escapeHtml(manifest.status)}</span>
      <span>${escapeHtml(manifest.artifact_root ?? "artifact root missing")}</span>
      <span data-testid="event-stream-badge">SSE waiting</span>
    </footer>
  `;
}

function renderRound2View(): string {
  if (!state) return "";
  const round2 = state.round2;
  const manifest = round2.manifest;
  const coverage = round2.coverage;
  const leaderboard = round2.leaderboard.entries.length ? round2.leaderboard.entries : manifest.leaderboard;
  const transition = selectedRound2Transition ?? round2.selectedTransition;
  const visual = selectedRound2Visual ?? round2.selectedVisual;
  const dependency = selectedRound2Dependency ?? round2.selectedDependency;
  const actionTrace = selectedRound2ActionTrace ?? round2.selectedActionTrace;
  const isFallback = manifest.status === "development_fallback" || manifest.source_mode === "development_fallback";
  return `
    <section class="round2-grid" data-testid="round2-view" data-round2-status="${escapeHtml(manifest.status)}">
      <aside class="round2-panel round2-left">
        <div class="panel-heading">
          <h1>Worldbench Round 2</h1>
          <span class="${isFallback ? "fallback-note" : "server-note"}">${escapeHtml(manifest.source_mode)}</span>
        </div>
        ${
          isFallback
            ? `<div class="missing-artifact fallback" data-testid="round2-fallback-state">
                <strong>development_fallback</strong>
                <span>Fixture data is marked and not presented as real Round 2 evidence.</span>
              </div>`
            : ""
        }
        <div class="round2-overview" data-testid="round2-overview">
          <h2>Round 2 Overview</h2>
          ${renderMetricRow("source_mode", manifest.source_mode)}
          ${renderMetricRow("run_id", manifest.run_id)}
          ${renderMetricRow("generated_at", manifest.generated_at ?? "missing")}
          ${renderMetricRow("verifier_status", manifest.verifier_status)}
          ${renderMetricRow("predictive_gate_status", manifest.predictive_gate_status)}
          ${renderMetricRow("coverage_insufficient", manifest.coverage_insufficient ? "true" : "false")}
        </div>
        <div class="coverage-matrix" data-testid="round2-coverage">
          <h2>Eventful Coverage</h2>
          ${renderCoverageMetrics(coverageMetricsSource(coverage.source_inventory, coverage))}
          ${renderRound2Strata(coverage.eventful_strata_report)}
          <h3>Quota</h3>
          ${renderJsonBlock(coverage.eventful_quota_report)}
        </div>
        <div class="artifact-matrix" data-testid="round2-artifact-refs">
          <h2>artifact refs</h2>
          ${renderArtifactRefs(manifest.artifact_refs)}
        </div>
      </aside>

      <section class="round2-panel round2-center">
        <div class="round2-diagnostics-band">
          ${renderRound2GlobalDiagnostics(manifest.diagnostics)}
          <div class="candidate-table" data-testid="round2-candidate-comparison">
            <h2>Candidate Comparison</h2>
            <div class="round2-table-head">
              <span>Candidate</span>
              <span>eventful_primary_score</span>
              <span>dependency_status</span>
              <span>integrated</span>
            </div>
            ${round2.candidates.map(renderRound2Candidate).join("") || `<div class="empty-row">No Round 2 candidates loaded.</div>`}
          </div>
          <div class="strata-board" data-testid="round2-strata-leaderboard">
            <h2>Strata Leaderboard</h2>
            ${renderRound2StratumFilter()}
            ${leaderboard.map(renderRound2LeaderboardRow).join("") || `<div class="empty-row">No Round 2 leaderboard artifact loaded.</div>`}
          </div>
        </div>
        <section class="round2-inspector" data-testid="round2-transition-inspector">
          <div class="panel-heading compact">
            <h2>Prediction Inspector</h2>
            <span>${escapeHtml(transition?.transition_id ?? "no transition selected")}</span>
          </div>
          ${renderRound2Transition(transition)}
        </section>
      </section>

      <aside class="round2-panel round2-right">
        <div class="visual-preview" data-testid="round2-visual-preview">
          <h2>Visual Evidence Preview</h2>
          ${renderRound2Visual(visual)}
        </div>
        <div class="dependency-inspector" data-testid="round2-dependency-inspector">
          <h2>Dependency Failure Inspector</h2>
          ${renderRound2Dependency(dependency)}
        </div>
        <div class="action-trace" data-testid="round2-action-trace">
          <h2>Read-Only Action Trace</h2>
          ${renderRound2ActionTrace(actionTrace)}
        </div>
        <div class="failure-findings" data-testid="round2-failure-findings">
          <h2>failure_findings</h2>
          ${manifest.failure_findings.map(renderRound2Finding).join("") || `<div class="empty-row">No Round 2 failure findings loaded.</div>`}
        </div>
        <div class="thinker-lock" data-testid="round2-thinker-lock">
          <h2>Thinker Lock Status</h2>
          ${renderMetricRow("Thinker locked", manifest.thinker_gate.locked ? "true" : "false")}
          ${renderMetricRow("llm_calls_made", manifest.llm_calls_made)}
          ${renderMetricRow("reason", manifest.thinker_gate.reason)}
        </div>
      </aside>
    </section>
  `;
}

function renderRound2Footer(): string {
  if (!state) return "";
  const manifest = state.round2.manifest;
  return `
    <footer class="round2-footer" aria-label="Round 2 Artifact Status">
      <strong>Round 2 artifact status</strong>
      <span data-testid="round2-run-id">${escapeHtml(manifest.run_id)}</span>
      <span>${escapeHtml(manifest.status)}</span>
      <span>${escapeHtml(manifest.artifact_root ?? "artifact root missing")}</span>
      <span data-testid="event-stream-badge">SSE waiting</span>
    </footer>
  `;
}

function renderMetricRow(label: string, value: unknown): string {
  return `
    <div class="metric-row">
      <span>${escapeHtml(label)}</span>
      <span>${escapeHtml(formatMetric(value))}</span>
    </div>
  `;
}

function renderRound2Strata(value: unknown): string {
  const rows = strataRowsFromScores(value);
  return `
    <h3>Strata</h3>
    ${rows
      .map(
        (row) => `
          <div class="matrix-row" data-testid="round2-coverage-stratum">
            <span>${escapeHtml(row.stratum ?? row.name ?? "stratum")}</span>
            <span>${escapeHtml(formatMetric(row.sample_count ?? row.count ?? row.n))}</span>
            <span>${escapeHtml(formatMetric(row.status ?? "recorded"))}</span>
          </div>
        `
      )
      .join("") || `<div class="empty-row">No eventful strata report loaded.</div>`}
  `;
}

function renderArtifactRefs(value: Record<string, string | null>): string {
  return (
    Object.entries(value)
      .map(
        ([label, ref]) => `
          <div class="matrix-row">
            <span>${escapeHtml(label)}</span>
            <span>${escapeHtml(ref ?? "missing")}</span>
            <span>${ref ? "ref" : "missing"}</span>
          </div>
        `
      )
      .join("") || `<div class="empty-row">No artifact refs loaded.</div>`
  );
}

function asRecord(value: unknown): Record<string, unknown> {
  return value && typeof value === "object" && !Array.isArray(value) ? (value as Record<string, unknown>) : {};
}

function asRecordArray(value: unknown): Record<string, unknown>[] {
  return Array.isArray(value) ? value.filter((item) => item && typeof item === "object") as Record<string, unknown>[] : [];
}

function renderRound2GlobalDiagnostics(value: unknown): string {
  const diagnostics = asRecord(value);
  const trap = asRecord(diagnostics.persistence_trap);
  const deltaReport = asRecord(asRecord(trap.delta_report).test_state_delta);
  const vectorSchema = asRecord(diagnostics.evaluation_vector_schema);
  const findings = asRecordArray(trap.findings).slice(0, 4);
  return `
    <div class="round2-diagnosis-card" data-testid="round2-persistence-trap">
      <h2>Persistence Trap</h2>
      ${renderMetricRow("diagnostic_status", diagnostics.status ?? "missing")}
      ${renderMetricRow("primary_vector_source", vectorSchema.primary_vector_source ?? "missing")}
      ${renderMetricRow("state_delta_median", deltaReport.median)}
      ${renderMetricRow("state_delta_low_count", deltaReport.low_delta_count)}
      ${renderMetricRow("visual_delta_high_low_state_delta_ratio", asRecord(trap.delta_report).visual_delta_high_low_state_delta_ratio)}
      <div class="finding-stack">
        ${
          findings
            .map(
              (finding) => `
                <div class="finding-row compact" data-testid="round2-persistence-trap-finding">
                  <strong>${escapeHtml(String(finding.finding_id ?? "finding"))}</strong>
                  <span>${escapeHtml(String(finding.detail ?? ""))}</span>
                </div>
              `
            )
            .join("") || `<div class="empty-row">No persistence trap diagnostic artifact loaded.</div>`
        }
      </div>
    </div>
  `;
}

function renderRound2Candidate(candidate: Round2Candidate): string {
  const selected = candidate.candidate_id === selectedRound2CandidateId;
  return `
    <button
      class="round2-table-row ${selected ? "selected" : ""}"
      type="button"
      data-testid="round2-candidate-row"
      data-candidate-id="${escapeHtml(candidate.candidate_id)}"
    >
      <span>${escapeHtml(candidate.display_name)}</span>
      <span>${formatMetric(candidate.eventful_primary_score)}</span>
      <span>${escapeHtml(candidate.dependency_status)}</span>
      <span>${candidate.integrated ? "true" : "false"}</span>
    </button>
  `;
}

function renderRound2StratumFilter(): string {
  const strata = [
    "eventful_primary_score",
    "window_switch",
    "process_change",
    "ocr_text_delta",
    "visual_delta_high",
    "visual_only_empty_ocr",
    "long_gap",
    "resume_after_gap",
    "repeated_mechanical_sequence"
  ];
  return `
    <div class="round2-stratum-filter" data-testid="round2-stratum-filter">
      ${strata
        .map(
          (stratum) => `
            <button
              class="mode-button ${selectedRound2Stratum === stratum ? "active" : ""}"
              type="button"
              data-testid="round2-stratum-button"
              data-round2-stratum="${escapeHtml(stratum)}"
            >${escapeHtml(stratum)}</button>
          `
        )
        .join("")}
    </div>
  `;
}

function renderRound2LeaderboardRow(candidate: Round2Candidate): string {
  return `
    <button
      class="strata-row"
      type="button"
      data-testid="round2-leaderboard-row"
      data-candidate-id="${escapeHtml(candidate.candidate_id)}"
      data-transition-id="${escapeHtml(String(candidate.transition_id ?? selectedRound2Transition?.transition_id ?? ""))}"
    >
      <strong>${escapeHtml(candidate.display_name)}</strong>
      <span>eventful ${escapeHtml(formatMetric(candidate.eventful_primary_score))}</span>
      <span>${escapeHtml(selectedRound2Stratum)} ${escapeHtml(formatMetric(candidate.selected_stratum_score))}</span>
      <span>integrated=${candidate.integrated ? "true" : "false"}</span>
    </button>
  `;
}

function renderRound2Transition(transition: Round2TransitionDetail | undefined | null): string {
  if (!transition) return `<div class="empty-row">No Round 2 transition detail loaded.</div>`;
  return `
    <div class="prediction-detail" data-testid="round2-prediction-detail">
      ${renderRound2TransitionDiagnostics(transition.diagnostics)}
      <h3>Raw Transition</h3>
      ${renderJsonBlock(transition.transition)}
      <h3>Candidate Input</h3>
      ${renderJsonBlock(transition.candidate_input)}
      <h3>Predicted</h3>
      ${renderJsonBlock(transition.prediction ?? transition.predicted_state_t1 ?? transition.predicted_observation_features_t1)}
      <h3>Actual</h3>
      ${renderJsonBlock({ actual_observation_t1: transition.actual_observation_t1, actual_state_t1: transition.actual_state_t1 })}
      <h3>Error Decomposition</h3>
      ${renderJsonBlock(transition.error_decomposition)}
      <h3>artifact refs</h3>
      ${renderArtifactRefs(transition.artifact_refs ?? {})}
    </div>
  `;
}

function renderRound2TransitionDiagnostics(value: unknown): string {
  const diagnostics = asRecord(value);
  const sliceTruth = asRecord(diagnostics.slice_truth);
  const sourceEvidence = asRecord(diagnostics.source_evidence);
  const comparison = asRecord(diagnostics.persistence_comparison);
  const dimensions = asRecordArray(diagnostics.state_dimension_errors).slice(0, 8);
  const artifactChain = asRecord(diagnostics.artifact_chain);
  return `
    <div class="round2-transition-diagnostics" data-testid="round2-transition-diagnostics">
      <h3>Slice Truth</h3>
      <div class="diagnostic-chip-row">
        ${Object.entries(sliceTruth)
          .map(([key, value]) => `<span class="diagnostic-chip">${escapeHtml(key)}=${escapeHtml(formatMetric(value))}</span>`)
          .join("") || `<span class="diagnostic-chip">missing</span>`}
      </div>
      <h3>Persistence Comparison</h3>
      ${renderMetricRow("selected_candidate_error", comparison.selected_candidate_error)}
      ${renderMetricRow("persistence_error", comparison.persistence_error)}
      ${renderMetricRow("selected_beats_persistence", comparison.selected_beats_persistence)}
      <h3>Source Evidence</h3>
      ${renderMetricRow("ocr_char_count", sourceEvidence.ocr_char_count)}
      ${renderMetricRow("ocr_line_count", sourceEvidence.ocr_line_count)}
      ${renderMetricRow("visual_evidence_present", sourceEvidence.visual_evidence_present)}
      ${renderMetricRow("process_name", sourceEvidence.process_name)}
      <h3>Representation Failure</h3>
      <div class="dimension-table" data-testid="round2-state-dimension-errors">
        <div class="dimension-row head"><span>dimension</span><span>t</span><span>pred</span><span>actual</span><span>abs_error</span></div>
        ${dimensions
          .map(
            (row) => `
              <div class="dimension-row">
                <span>${escapeHtml(String(row.dimension ?? ""))}</span>
                <span>${escapeHtml(formatMetric(row.state_t))}</span>
                <span>${escapeHtml(formatMetric(row.predicted_state_t1))}</span>
                <span>${escapeHtml(formatMetric(row.actual_state_t1))}</span>
                <span>${escapeHtml(formatMetric(row.abs_error))}</span>
              </div>
            `
          )
          .join("") || `<div class="empty-row">No state dimension diagnostic loaded.</div>`}
      </div>
      <h3>Artifact Chain</h3>
      <div class="artifact-chain" data-testid="round2-artifact-chain">
        ${Object.entries(artifactChain)
          .map(([key, value]) => {
            const row = asRecord(value);
            return `<div class="matrix-row"><span>${escapeHtml(key)}</span><span>${escapeHtml(String(row.ref ?? "missing"))}</span><span>${row.present ? "present" : "missing"}</span></div>`;
          })
          .join("") || `<div class="empty-row">No artifact chain loaded.</div>`}
      </div>
    </div>
  `;
}

function renderRound2Visual(visual: Round2VisualPreview | undefined | null): string {
  if (!visual) return `<div class="empty-row">No visual ref selected.</div>`;
  return `
    <div>
      ${renderMetricRow("ref", visual.ref)}
      ${renderMetricRow("status", visual.status)}
      ${renderMetricRow("read_guard", visual.read_guard ?? "missing")}
      ${
        visual.data_url
          ? `<img src="${escapeHtml(visual.data_url)}" alt="Round 2 visual evidence" />`
          : `<div class="empty-row">Image bytes unavailable for this ref.</div>`
      }
    </div>
  `;
}

function renderRound2Dependency(dependency: Round2DependencyDetail | undefined | null): string {
  if (!dependency) return `<div class="empty-row">No dependency detail loaded.</div>`;
  return `
    <div>
      ${renderMetricRow("candidate", dependency.candidate_id)}
      ${renderMetricRow("dependency_status", dependency.dependency_status)}
      ${renderMetricRow("integrated", dependency.integrated ? "true" : "false")}
      ${renderArtifactRefs(dependency.artifact_refs ?? {})}
      ${renderJsonBlock(dependency.manifest)}
    </div>
  `;
}

function renderRound2ActionTrace(actionTrace: Round2ActionTrace | undefined | null): string {
  if (!actionTrace) return `<div class="empty-row">No action trace loaded.</div>`;
  return `
    <div>
      ${renderMetricRow("candidate", actionTrace.candidate_id)}
      ${renderMetricRow("transition", actionTrace.transition_id)}
      ${renderMetricRow("read_only", actionTrace.read_only ? "true" : "false")}
      ${renderMetricRow("allowed_action_types", actionTrace.allowed_action_types.join(", "))}
      ${renderJsonBlock(actionTrace.trace)}
    </div>
  `;
}

function renderRound2Finding(finding: Round2Finding): string {
  return `
    <div class="finding-row" data-testid="round2-failure-finding">
      <strong>${escapeHtml(finding.title ?? finding.finding_id ?? "finding")}</strong>
      <span>${escapeHtml(finding.status ?? "recorded")}</span>
      <span>${escapeHtml(finding.detail ?? "")}</span>
    </div>
  `;
}

function renderCoverageMetrics(value: unknown): string {
  const item = value && typeof value === "object" ? (value as Record<string, unknown>) : {};
  const rows = [
    ["screen frames", item.screen_frames ?? item.frames ?? item.frame_rows],
    ["OCR lines", item.ocr_lines],
    ["window events", item.window_events],
    ["segments", item.segments],
    ["visual files", item.visual_files],
    ["mp4 files", item.mp4_files]
  ];
  return rows
    .map(
      ([label, count]) => `
        <div class="matrix-row">
          <span>${escapeHtml(label)}</span>
          <span>${escapeHtml(formatMetric(count))}</span>
          <span>${count === undefined || count === null ? "missing" : "recorded"}</span>
        </div>
      `
    )
    .join("");
}

function coverageMetricsSource(sourceInventory: unknown, fallback: unknown): unknown {
  if (sourceInventory && typeof sourceInventory === "object") {
    const row = sourceInventory as Record<string, unknown>;
    if (row.coverage_report && typeof row.coverage_report === "object") {
      return row.coverage_report;
    }
  }
  return fallback;
}

function strataRowsFromScores(value: unknown): Array<Record<string, unknown>> {
  if (Array.isArray(value)) return value.filter((item): item is Record<string, unknown> => typeof item === "object" && item !== null);
  if (value && typeof value === "object") {
    const row = value as Record<string, unknown>;
    if (Array.isArray(row.rows)) return row.rows.filter((item): item is Record<string, unknown> => typeof item === "object" && item !== null);
    return Object.entries(row)
      .filter(([, child]) => child && typeof child === "object")
      .map(([stratum, child]) => ({ stratum, ...(child as Record<string, unknown>) }));
  }
  return [];
}

function renderRound1Candidate(candidate: PredictiveRound1Candidate): string {
  const selected = candidate.candidate_id === selectedRound1CandidateId;
  return `
    <button
      class="round1-table-row ${selected ? "selected" : ""}"
      type="button"
      data-testid="round1-candidate-row"
      data-candidate-id="${escapeHtml(candidate.candidate_id)}"
    >
      <span>${escapeHtml(candidate.display_name)}</span>
      <span>${formatMetric(candidate.one_step_error)}</span>
      <span>${formatMetric(candidate.five_step_error)}</span>
      <span>${formatMetric(candidate.changed_transition_error)}</span>
      <span>${formatMetric(candidate.copy_rate)}</span>
    </button>
  `;
}

function renderRound1Stratum(row: Record<string, unknown>): string {
  return `
    <div class="strata-row" data-testid="round1-strata-row">
      <strong>${escapeHtml(row.stratum ?? row.name ?? "stratum")}</strong>
      <span>winner ${escapeHtml(row.winner_candidate_id ?? row.winner ?? row.candidate_id ?? "n/a")}</span>
      <span>n ${escapeHtml(formatMetric(row.sample_count ?? row.count ?? row.n))}</span>
      <span>1-step ${escapeHtml(formatMetric(row.one_step_error ?? row.primary_error))}</span>
      <span>uplift ${escapeHtml(formatMetric(row.improvement_vs_persistence ?? row.persistence_adjusted_improvement))}</span>
    </div>
  `;
}

function renderErrorChart(spikes: PredictiveRound1ErrorSpike[]): string {
  const rows = spikes.slice(0, 12);
  const maxError = Math.max(...rows.map((item) => item.error), 0.01);
  return `
    <div class="bar-chart" data-chart-count="${rows.length}">
      ${
        rows
          .map(
            (item) => `
              <button
                class="chart-bar"
                type="button"
                data-testid="round1-error-bar"
                data-transition-id="${escapeHtml(item.transition_id)}"
                data-candidate-id="${escapeHtml(item.candidate_id)}"
                style="--bar-height:${Math.max(8, (item.error / maxError) * 100)}%"
                title="${escapeHtml(item.transition_id)}"
              >
                <span>${escapeHtml(formatMetric(item.error))}</span>
              </button>
            `
          )
          .join("") || `<div class="empty-row">No error trace rows loaded.</div>`
      }
    </div>
  `;
}

function renderLearningCurve(value: unknown): string {
  const rows = learningCurveRows(value).slice(0, 12);
  const errors = rows.map((item) => Number(item.validation_error ?? item.error ?? item.train_loss ?? 0)).filter(Number.isFinite);
  const maxError = Math.max(...errors, 0.01);
  return `
    <div class="line-bars" data-curve-count="${rows.length}">
      ${
        rows
          .map((item, index) => {
            const error = Number(item.validation_error ?? item.error ?? item.train_loss ?? 0);
            return `
              <div class="curve-step" style="--bar-height:${Math.max(8, (error / maxError) * 100)}%">
                <span>${escapeHtml(String(item.update_step ?? index + 1))}</span>
                <strong>${escapeHtml(formatMetric(error))}</strong>
              </div>
            `;
          })
          .join("") || `<div class="empty-row">No learning curve artifact loaded.</div>`
      }
    </div>
  `;
}

function learningCurveRows(value: unknown): Array<Record<string, unknown>> {
  if (Array.isArray(value)) return value.filter((item): item is Record<string, unknown> => typeof item === "object" && item !== null);
  if (value && typeof value === "object") {
    const row = value as Record<string, unknown>;
    for (const child of Object.values(row)) {
      if (Array.isArray(child)) {
        return child.filter((item): item is Record<string, unknown> => typeof item === "object" && item !== null);
      }
    }
  }
  return [];
}

function renderRound1Spike(spike: PredictiveRound1ErrorSpike): string {
  const selected = spike.transition_id === selectedRound1Transition?.transition_id && spike.candidate_id === selectedRound1Transition?.candidate_id;
  return `
    <button
      class="spike-row ${selected ? "selected" : ""}"
      type="button"
      data-testid="round1-error-spike-row"
      data-transition-id="${escapeHtml(spike.transition_id)}"
      data-candidate-id="${escapeHtml(spike.candidate_id)}"
    >
      <span>${escapeHtml(spike.display_name)}</span>
      <strong>${escapeHtml(formatMetric(spike.error))}</strong>
      <span>${escapeHtml(spike.transition_id)}</span>
      <span>${escapeHtml(spike.stratum ?? "stratum missing")}</span>
    </button>
  `;
}

function renderRound1Transition(transition: PredictiveRound1TransitionDetail | undefined | null): string {
  if (!transition) {
    return `<div class="empty-row">No transition detail artifact loaded.</div>`;
  }
  return `
    <div class="round1-detail">
      <div class="detail-summary">
        <strong>${escapeHtml(transition.display_name ?? transition.candidate_id ?? "candidate missing")}</strong>
        <span>${escapeHtml(transition.status)}</span>
        <span>${escapeHtml(transition.transition_id)}</span>
      </div>
      <section>
        <h3>Candidate Input</h3>
        ${renderJsonBlock(transition.candidate_input)}
      </section>
      <section class="comparison-grid">
        <div>
          <h3>Predicted Observation</h3>
          ${renderJsonBlock(transition.predicted_observation_features_t1)}
        </div>
        <div>
          <h3>Actual Observation</h3>
          ${renderJsonBlock(transition.actual_observation_t1)}
        </div>
      </section>
      <section class="comparison-grid">
        <div>
          <h3>Predicted State</h3>
          ${renderJsonBlock(transition.predicted_state_t1)}
        </div>
        <div>
          <h3>Actual State</h3>
          ${renderJsonBlock(transition.actual_state_t1)}
        </div>
      </section>
      <section class="comparison-grid">
        <div>
          <h3>Error Decomposition</h3>
          ${renderJsonBlock(transition.error_decomposition)}
        </div>
        <div>
          <h3>Source Refs</h3>
          ${renderJsonBlock(transition.source_refs)}
        </div>
      </section>
    </div>
  `;
}

function renderRound1Visual(visual: PredictiveRound1VisualPreview | undefined | null): string {
  if (!visual) {
    return `<div class="empty-row">No visual sidecar selected.</div>`;
  }
  return `
    <div class="visual-box">
      <div class="detail-summary">
        <strong>${escapeHtml(visual.ref)}</strong>
        <span>${escapeHtml(visual.status)}</span>
        <span>${escapeHtml(visual.read_guard ?? "guard missing")}</span>
      </div>
      ${
        visual.data_url
          ? `<img src="${escapeHtml(visual.data_url)}" alt="Round 1 visual evidence preview" />`
          : `<div class="visual-placeholder">visual bytes unavailable; sidecar retained</div>`
      }
      ${renderJsonBlock(visual.sidecar)}
    </div>
  `;
}

function renderRound1Finding(finding: Record<string, unknown>): string {
  return `
    <div class="finding-row" data-testid="round1-finding-row">
      <strong>${escapeHtml(finding.title ?? finding.finding_id ?? "finding")}</strong>
      <span>${escapeHtml(finding.severity ?? finding.status ?? "status missing")}</span>
      <span>${escapeHtml(finding.detail ?? finding.reason ?? "detail missing")}</span>
      <span>${escapeHtml(finding.evidence_ref ?? finding.artifact_ref ?? "evidence ref missing")}</span>
    </div>
  `;
}

function renderLeaderboardRow(entry: { candidate_id: string; display_name: string; primary_error?: number | null; rollout_error?: number | null; status: string }): string {
  return `
    <div class="leaderboard-row" data-testid="leaderboard-row" data-candidate-id="${escapeHtml(entry.candidate_id)}">
      <span>${escapeHtml(entry.display_name)}</span>
      <span>${formatMetric(entry.primary_error)}</span>
      <span>${formatMetric(entry.rollout_error)}</span>
      <span>${escapeHtml(entry.status)}</span>
    </div>
  `;
}

function renderArtifactCompleteness(item: { label: string; ref: string; status: string }): string {
  return `
    <div class="matrix-row" data-testid="artifact-row">
      <span>${escapeHtml(item.label)}</span>
      <span>${escapeHtml(item.ref)}</span>
      <span class="${item.status === "present" ? "present" : "missing"}">${escapeHtml(item.status)}</span>
    </div>
  `;
}

function renderRuntimeFriction(candidate: { display_name: string; runtime_cost?: unknown; friction?: unknown; artifact_completeness?: unknown; failure?: unknown }): string {
  return `
    <div class="runtime-row" data-testid="runtime-row">
      <strong>${escapeHtml(candidate.display_name)}</strong>
      <span>cost ${escapeHtml(formatMetric(candidate.runtime_cost))}</span>
      <span>friction ${escapeHtml(formatMetric(candidate.friction))}</span>
      <span>artifacts ${escapeHtml(formatMetric(candidate.artifact_completeness))}</span>
      ${candidate.failure ? `<span class="failure-chip">failure ${escapeHtml(formatMetric(candidate.failure))}</span>` : ""}
    </div>
  `;
}

function renderErrorSpike(spike: BakeoffErrorSpike): string {
  const selected = spike.transition_id === selectedBakeoffPrediction?.transition_id && spike.candidate_id === selectedBakeoffPrediction?.candidate_id;
  return `
    <button
      class="spike-row ${selected ? "selected" : ""}"
      type="button"
      data-testid="error-spike-row"
      data-transition-id="${escapeHtml(spike.transition_id)}"
      data-candidate-id="${escapeHtml(spike.candidate_id)}"
    >
      <span>${escapeHtml(spike.display_name)}</span>
      <strong>${escapeHtml(formatMetric(spike.error))}</strong>
      <span>${escapeHtml(spike.transition_id)}</span>
      <span>${escapeHtml(spike.source_ref ?? "source ref missing")}</span>
    </button>
  `;
}

function renderPredictionDetail(prediction: BakeoffPredictionDetail | undefined | null): string {
  if (!prediction) {
    return `<div class="empty-row" data-testid="prediction-detail">No prediction detail artifact loaded.</div>`;
  }
  return `
    <div class="prediction-detail" data-testid="prediction-detail">
      <div class="detail-summary">
        <strong>${escapeHtml(prediction.display_name)}</strong>
        <span>${escapeHtml(prediction.status)}</span>
        <span>${escapeHtml(prediction.transition_id)}</span>
      </div>
      <section>
        <h3>Raw Activity</h3>
        ${renderJsonBlock(prediction.raw_activity)}
      </section>
      <section>
        <h3>Candidate Input</h3>
        ${renderJsonBlock(prediction.candidate_input)}
      </section>
      <section class="comparison-grid">
        <div>
          <h3>Predicted State</h3>
          ${renderJsonBlock(prediction.predicted_state)}
        </div>
        <div>
          <h3>Actual state_t1</h3>
          ${renderJsonBlock(prediction.actual_state_t1)}
        </div>
      </section>
      <section>
        <h3>Error Decomposition</h3>
        ${renderJsonBlock(prediction.error_decomposition)}
      </section>
      <section class="comparison-grid">
        <div>
          <h3>Source Refs</h3>
          ${renderJsonBlock(prediction.source_refs)}
        </div>
        <div>
          <h3>Candidate Diagnostics</h3>
          ${renderJsonBlock(prediction.candidate_diagnostics)}
        </div>
      </section>
      ${
        prediction.missing_files?.length
          ? `<div class="missing-list">${prediction.missing_files.map((item) => `<span>${escapeHtml(item)}</span>`).join("")}</div>`
          : ""
      }
    </div>
  `;
}

function renderRawActivity(activity: RawActivity): string {
  const selected = activity.activity_id === selectedActivity?.activity_id ? "selected" : "";
  return `
    <button class="raw-row ${selected}" type="button" data-testid="raw-row" data-activity-id="${activity.activity_id}">
      <span class="arrival">#${activity.arrival_order}</span>
      <span class="raw-main">
        <strong>${activity.source_type}</strong>
        <span>${textPreview(activity.raw_payload).slice(0, 96)}</span>
      </span>
      <span class="raw-meta">
        <span>${activity.timestamp}</span>
        <span>${activity.source_ref}</span>
        <span>inject=${activity.injection_status}</span>
        <span>encoder=${activity.encoder_status}</span>
        <span>${activity.disturbance_id ?? "disturbance missing"}</span>
        <span>backlog=${activity.backlog_position ?? 0}</span>
        ${activity.error_marker ? `<span class="failure-chip">${activity.error_marker}</span>` : ""}
      </span>
    </button>
  `;
}

function renderModeButton(item: { mode: FieldMode; label: string }): string {
  return `
    <button
      class="mode-button ${selectedMode === item.mode ? "active" : ""}"
      type="button"
      data-testid="mode-${item.mode}"
      data-field-mode="${item.mode}"
      title="${item.label} mode"
    >${item.label}</button>
  `;
}

function renderFailureOverlay(): string {
  const crash = state?.crash;
  if (!crash) {
    return `
      <div class="failure-overlay quiet" data-testid="failure-overlay">
        <strong>Failure Overlay</strong>
        <span>No crash artifact returned for this run.</span>
      </div>
    `;
  }
  return `
    <div class="failure-overlay" data-testid="failure-overlay">
      <strong>Failure Overlay</strong>
      <span>crash fixture loaded: ${crash.failure_id}</span>
      <span>tick ${crash.tick} · restart count ${crash.restart_count}</span>
      <span>last disturbances ${crash.last_10_disturbances.join(", ")}</span>
      <span>recovery marker ${crash.recovery_marker_id ?? "missing"}</span>
    </div>
  `;
}

function renderDiagnostics(): string {
  if (!state) return "";
  const attractors = state.diagnostics.attractor_candidates;
  const hotspots = state.diagnostics.prediction_error_hotspots;
  const propagation = state.diagnostics.propagation;
  return `
    <section class="diagnostics-stack">
      <div class="diagnostic-band">
        <h2>Attractor Diagnostics</h2>
        ${attractors
          .map(
            (item) => `
              <div class="metric-row" data-testid="attractor-row">
                <span>${item.candidate_id}</span>
                <span>variance ${item.trajectory_variance}</span>
                <span>${item.convergence_window}</span>
                <span>${item.failure_reason ?? "candidate present"}</span>
              </div>
            `
          )
          .join("")}
      </div>
      <div class="diagnostic-band">
        <h2>prediction_error Hotspots</h2>
        ${hotspots
          .map(
            (item) => `
              <div class="metric-row" data-testid="prediction-error-row">
                <span>cell ${item.cell_id}</span>
                <span>tick ${item.tick}</span>
                <span>value ${item.value}</span>
                <span>${item.evidence_ref ?? "evidence missing"}</span>
              </div>
            `
          )
          .join("")}
      </div>
      <div class="diagnostic-band">
        <h2>Propagation</h2>
        ${propagation
          .map(
            (item) => `
              <div class="metric-row" data-testid="propagation-row">
                <span>${item.disturbance_id}</span>
                <span>radius ${item.radius}</span>
                <span>${item.tick_range}</span>
                <span>${item.affected_cells.length} cells</span>
              </div>
            `
          )
          .join("")}
      </div>
      <div class="diagnostic-band">
        <h2>Anti-False-Green Evidence</h2>
        <div class="metric-row">
          <span>Thesis 1</span>
          <span>${state.rawActivities.length > 0 ? "partial evidence" : "missing raw activity"}</span>
        </div>
        <div class="metric-row">
          <span>Thesis 2</span>
          <span>${state.thinkerRuns.length > 0 ? "partial evidence" : "missing thinker run"}</span>
        </div>
        <div class="missing-list" data-testid="missing-evidence">
          ${(state.missingEvidence.length ? state.missingEvidence : ["no missing evidence list returned"])
            .map((item) => `<span>${item}</span>`)
            .join("")}
        </div>
      </div>
    </section>
  `;
}

function renderTraceInspector(): string {
  if (!selectedTrace) return "<section class='trace-stack'>Select raw activity to inspect trace.</section>";
  const sections: TraceSection[] = [
    selectedTrace.raw_activity,
    selectedTrace.activity_signal,
    selectedTrace.encoder_result,
    selectedTrace.projection_fusion_trace,
    selectedTrace.disturbance_vector,
    selectedTrace.world_inject,
    selectedTrace.field_delta,
    selectedTrace.propagation_trace,
    selectedTrace.terrain_snapshot,
    selectedTrace.thinker_impact
  ];
  return `
    <section class="trace-stack">
      <div class="panel-heading compact">
        <h2>Trace Inspector</h2>
        <span>${selectedTrace.activity_id}</span>
      </div>
      ${sections.map(renderTraceSection).join("")}
    </section>
  `;
}

function renderTraceSection(section: TraceSection): string {
  return `
    <details class="trace-section" data-testid="trace-section" open>
      <summary>
        <span>${section.title}</span>
        <span class="trace-status ${section.status}">${sectionStatus(section)}</span>
      </summary>
      <div class="artifact-ref">${section.artifact_ref ?? "artifact ref missing"}</div>
      <pre>${JSON.stringify(section.body, null, 2)}</pre>
    </details>
  `;
}

function renderThinkerLab(): string {
  if (!state) return "";
  const run = state.thinkerRuns[0];
  if (!run) {
    return `
      <section class="thinker-lab">
        <h2>Thinker A/B Lab</h2>
        <div class="metric-row"><span>provider/output</span><span>missing evidence</span></div>
      </section>
    `;
  }
  return `
    <section class="thinker-lab">
      <h2>Thinker A/B Lab</h2>
      <div class="ab-grid">
        <div>
          <h3>Condition A Prompt</h3>
          <pre>${run.condition_a_prompt}</pre>
          <h3>Condition A Raw Output</h3>
          <pre>${run.condition_a_output}</pre>
        </div>
        <div>
          <h3>Condition B Prompt</h3>
          <pre>${run.condition_b_prompt}</pre>
          <h3>Condition B Raw Output</h3>
          <pre>${run.condition_b_output}</pre>
        </div>
      </div>
      <div class="metric-row">
        <span>hypothesis disturbance</span>
        <span>${run.hypothesis_disturbance_id ?? "missing"}</span>
      </div>
      <div class="metric-row">
        <span>write-back field delta</span>
        <span>${textPreview(run.write_back_field_delta ?? "missing")}</span>
      </div>
    </section>
  `;
}

function wireInteractions(): void {
  document.querySelectorAll<HTMLButtonElement>("[data-view-mode]").forEach((button) => {
    button.addEventListener("click", () => {
      selectedView =
        button.dataset.viewMode === "bakeoff"
          ? "bakeoff"
          : button.dataset.viewMode === "round1"
            ? "round1"
            : button.dataset.viewMode === "round2"
              ? "round2"
              : button.dataset.viewMode === "live"
                ? "live"
                : "replay";
      if (window.__worldbench) {
        window.__worldbench.viewMode = selectedView;
      }
      if (selectedView === "bakeoff" || selectedView === "round1" || selectedView === "round2" || selectedView === "live") {
        field?.dispose();
        field = null;
      }
      renderApp();
    });
  });

  const selectRound2 = async (transitionId: string | undefined, candidateId: string | undefined) => {
    if (!state || !candidateId) return;
    const fallbackTransitionId = selectedRound2Transition?.transition_id ?? state.round2.selectedTransition?.transition_id;
    const nextTransitionId = transitionId || fallbackTransitionId || "";
    if (!nextTransitionId) return;
    selectedRound2CandidateId = candidateId;
    selectedRound2Transition = await loadRound2Transition(
      nextTransitionId,
      candidateId,
      state.round2.manifest.run_id,
      state.round2.manifest.status === "artifact_missing" || state.round2.manifest.status === "development_fallback"
    );
    selectedRound2Visual = selectedRound2Transition.visual_ref
      ? await loadRound2Visual(
          selectedRound2Transition.visual_ref,
          state.round2.manifest.run_id,
          state.round2.manifest.status === "artifact_missing" || state.round2.manifest.status === "development_fallback"
        )
      : selectedRound2Visual;
    selectedRound2Dependency = await loadRound2Dependency(
      candidateId,
      state.round2.manifest.run_id,
      state.round2.manifest.status === "artifact_missing" || state.round2.manifest.status === "development_fallback"
    );
    const traceCandidate =
      state.round2.candidates.find((item) => item.candidate_id.includes("action_trace"))?.candidate_id ?? candidateId;
    selectedRound2ActionTrace = await loadRound2ActionTrace(
      traceCandidate,
      nextTransitionId,
      state.round2.manifest.run_id,
      state.round2.manifest.status === "artifact_missing" || state.round2.manifest.status === "development_fallback"
    );
    if (window.__worldbench) {
      window.__worldbench.selectedRound2TransitionId = selectedRound2Transition.transition_id;
      window.__worldbench.selectedRound2CandidateId = selectedRound2CandidateId ?? undefined;
      window.__worldbench.round2VisualPreviewLoaded = Boolean(selectedRound2Visual);
    }
    renderApp();
  };

  document.querySelectorAll<HTMLButtonElement>("[data-testid='round2-candidate-row']").forEach((button) => {
    button.addEventListener("click", () => {
      void selectRound2(selectedRound2Transition?.transition_id, button.dataset.candidateId);
    });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-testid='round2-leaderboard-row']").forEach((button) => {
    button.addEventListener("click", () => {
      void selectRound2(button.dataset.transitionId, button.dataset.candidateId);
    });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-round2-stratum]").forEach((button) => {
    button.addEventListener("click", () => {
      selectedRound2Stratum = button.dataset.round2Stratum ?? "eventful_primary_score";
      renderApp();
    });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-testid='error-spike-row']").forEach((button) => {
    button.addEventListener("click", async () => {
      if (!state) return;
      const transitionId = button.dataset.transitionId;
      const candidateId = button.dataset.candidateId;
      const spike = state.bakeoff.errorSpikes.find(
        (item) => item.transition_id === transitionId && item.candidate_id === candidateId
      );
      if (!spike) return;
      selectedBakeoffPrediction = await loadBakeoffPrediction(
        spike,
        state.bakeoff.manifest.run_id,
        state.bakeoff.manifest.status === "artifact_missing"
      );
      if (window.__worldbench) {
        window.__worldbench.selectedBakeoffTransitionId = selectedBakeoffPrediction.transition_id;
      }
      renderApp();
    });
  });

  const selectRound1Spike = async (transitionId: string | undefined, candidateId: string | undefined) => {
    if (!state || !transitionId || !candidateId) return;
    const spike = state.predictiveRound1.scores.error_spikes.find(
      (item) => item.transition_id === transitionId && item.candidate_id === candidateId
    );
    const fallbackSpike: PredictiveRound1ErrorSpike = spike ?? {
      transition_id: transitionId,
      candidate_id: candidateId,
      display_name: candidateId,
      error: 0
    };
    selectedRound1CandidateId = candidateId;
    selectedRound1Transition = await loadPredictiveRound1Transition(
      fallbackSpike,
      state.predictiveRound1.manifest.run_id,
      state.predictiveRound1.manifest.status === "artifact_missing"
    );
    const visualRef = selectedRound1Transition.visual_ref ?? spike?.visual_ref;
    selectedRound1Visual = visualRef
      ? await loadPredictiveRound1Visual(
          visualRef,
          state.predictiveRound1.manifest.run_id,
          state.predictiveRound1.manifest.status === "artifact_missing"
        )
      : selectedRound1Visual;
    if (window.__worldbench) {
      window.__worldbench.selectedRound1TransitionId = selectedRound1Transition.transition_id;
      window.__worldbench.selectedRound1CandidateId = selectedRound1CandidateId ?? undefined;
      window.__worldbench.round1VisualPreviewLoaded = Boolean(selectedRound1Visual);
    }
    renderApp();
  };

  document.querySelectorAll<HTMLButtonElement>("[data-testid='round1-candidate-row']").forEach((button) => {
    button.addEventListener("click", () => {
      const transitionId =
        selectedRound1Transition?.transition_id ?? state?.predictiveRound1.scores.error_spikes[0]?.transition_id;
      void selectRound1Spike(transitionId, button.dataset.candidateId);
    });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-testid='round1-error-spike-row'], [data-testid='round1-error-bar']").forEach((button) => {
    button.addEventListener("click", () => {
      void selectRound1Spike(button.dataset.transitionId, button.dataset.candidateId);
    });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-activity-id]").forEach((button) => {
    button.addEventListener("click", async () => {
      if (!state) return;
      const id = button.dataset.activityId;
      const activity = state.rawActivities.find((item) => item.activity_id === id);
      if (!activity) return;
      selectedActivity = activity;
      selectedTrace = await loadTrace(activity, state.manifest.run_id);
      window.__worldbench = {
        ...(window.__worldbench ?? {}),
        cellCount: state.fieldSnapshot.cells,
        sourceMode: state.sourceMode,
        viewMode: selectedView,
        selectedActivityId: activity.activity_id,
        selectedBakeoffTransitionId: selectedBakeoffPrediction?.transition_id,
        selectedRound1TransitionId: selectedRound1Transition?.transition_id,
        selectedRound1CandidateId: selectedRound1CandidateId ?? undefined,
        selectedRound2TransitionId: selectedRound2Transition?.transition_id,
        selectedRound2CandidateId: selectedRound2CandidateId ?? undefined,
        round2VisualPreviewLoaded: Boolean(selectedRound2Visual),
        selectedTick: currentTick
      };
      renderApp();
    });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-field-mode]").forEach((button) => {
    button.addEventListener("click", () => {
      selectedMode = button.dataset.fieldMode as FieldMode;
      field?.setMode(selectedMode);
      document.querySelectorAll(".mode-button").forEach((item) => item.classList.remove("active"));
      button.classList.add("active");
    });
  });

  document.querySelector<HTMLInputElement>("[data-testid='timeline-slider']")?.addEventListener("input", (event) => {
    const input = event.currentTarget as HTMLInputElement;
    currentTick = Number(input.value);
    document.querySelector("[data-testid='timeline-value']")!.textContent = String(currentTick);
    document.querySelector("[data-testid='tick-readout']")!.textContent = String(currentTick);
    if (window.__worldbench) window.__worldbench.selectedTick = currentTick;
  });

  document.querySelector<HTMLButtonElement>("[data-testid='play-toggle']")?.addEventListener("click", () => {
    isPlaying = !isPlaying;
    renderApp();
  });

  document.querySelector<HTMLButtonElement>("[data-testid='jump-crash']")?.addEventListener("click", () => {
    if (!state?.crash) return;
    currentTick = state.crash.tick;
    renderApp();
  });

  document.querySelector<HTMLButtonElement>("[data-testid='jump-recovery']")?.addEventListener("click", () => {
    const marker = state?.manifest.recovery_marker_index?.[0];
    if (marker) currentTick = marker.tick;
    renderApp();
  });
}

function mountField(): void {
  if (!state) return;
  field?.dispose();
  const host = document.querySelector<HTMLElement>("[data-testid='field-wrap']");
  if (!host) return;
  field = new WorldField(host, handleCellClick, handleCellHover);
  field.setSnapshot(state.fieldSnapshot);
  field.setMode(selectedMode);
}

function handleCellClick(pick: CellPick): void {
  const traceNode = document.querySelector<HTMLElement>("[data-testid='trace-inspector']");
  if (!traceNode) return;
  traceNode.insertAdjacentHTML(
    "afterbegin",
    `<div class="cell-pick" data-testid="cell-pick">cell ${pick.cellId} · energy ${pick.energy.toFixed(
      3
    )} · prediction_error ${pick.predictionError.toFixed(3)} · refs ${pick.lastDisturbanceRefs.join(", ")}</div>`
  );
}

function handleCellHover(pick: CellPick | null): void {
  const hover = document.querySelector<HTMLElement>("[data-testid='cell-hover']");
  if (!hover) return;
  if (!pick) {
    hover.textContent = "Hover a cell for raw numeric readings.";
    return;
  }
  hover.textContent = `cell ${pick.cellId} · energy=${pick.energy.toFixed(3)} activation=${pick.activation.toFixed(
    3
  )} prediction_error=${pick.predictionError.toFixed(3)} stability=${pick.stability.toFixed(3)} drift=${pick.drift.toFixed(
    3
  )}`;
}

function markCanvasAfterRender(): void {
  let attempts = 0;
  const hasSignal = (pixels: Uint8Array) => {
    let first = -1;
    let varied = false;
    let nonzero = false;
    for (let i = 0; i < pixels.length; i += 4) {
      const value = pixels[i] + pixels[i + 1] + pixels[i + 2];
      if (value > 0) nonzero = true;
      if (first === -1) first = value;
      if (Math.abs(value - first) > 8) varied = true;
      if (nonzero && varied) return true;
    }
    return false;
  };

  const sample = () => {
    const canvas = document.querySelector<HTMLCanvasElement>("[data-testid='worldbench-canvas']");
    if (!canvas || !window.__worldbench) {
      attempts += 1;
      if (attempts < 300) window.setTimeout(sample, 100);
      return;
    }
    const context = canvas.getContext("webgl2") ?? canvas.getContext("webgl");
    if (!context) {
      attempts += 1;
      if (attempts < 300) window.setTimeout(sample, 100);
      return;
    }
    const width = context.drawingBufferWidth;
    const height = context.drawingBufferHeight;
    if (width <= 0 || height <= 0) {
      attempts += 1;
      if (attempts < 300) window.setTimeout(sample, 100);
      return;
    }
    const sampleWidth = Math.min(width, 96);
    const sampleHeight = Math.min(height, 96);
    const samplePoints: Array<[number, number]> = [];
    for (const xRatio of [0, 0.2, 0.4, 0.6, 0.8, 1]) {
      for (const yRatio of [0, 0.2, 0.4, 0.6, 0.8, 1]) {
        samplePoints.push([
          Math.max(0, Math.round((width - sampleWidth) * xRatio)),
          Math.max(0, Math.round((height - sampleHeight) * yRatio))
        ]);
      }
    }
    window.__worldbench.canvasNonblank = samplePoints.some(([x, y]) => {
      const pixels = new Uint8Array(sampleWidth * sampleHeight * 4);
      context.readPixels(x, y, sampleWidth, sampleHeight, context.RGBA, context.UNSIGNED_BYTE, pixels);
      return hasSignal(pixels);
    });
    if (!window.__worldbench.canvasNonblank) {
      attempts += 1;
      if (attempts < 300) window.setTimeout(sample, 100);
    }
  };
  window.setTimeout(sample, 100);
}

function markRound1Evidence(): void {
  window.setTimeout(() => {
    if (!window.__worldbench) return;
    const errorChart = document.querySelector<HTMLElement>("[data-testid='round1-error-chart'] .bar-chart");
    const curve = document.querySelector<HTMLElement>("[data-testid='round1-learning-curve'] .line-bars");
    const errorCount = Number(errorChart?.dataset.chartCount ?? 0);
    const curveCount = Number(curve?.dataset.curveCount ?? 0);
    window.__worldbench.round1ChartNonempty = errorCount > 0 || curveCount > 0;
    window.__worldbench.round1VisualPreviewLoaded = Boolean(document.querySelector("[data-testid='round1-visual-preview']"));
  }, 50);
}

function markRound2Evidence(): void {
  window.setTimeout(() => {
    if (!window.__worldbench) return;
    window.__worldbench.round2VisualPreviewLoaded = Boolean(document.querySelector("[data-testid='round2-visual-preview']"));
  }, 50);
}

window.addEventListener("beforeunload", () => {
  unsubscribeEvents?.();
  field?.dispose();
});

initialize().catch((error) => {
  console.error(error);
  app.innerHTML = `<main class="boot-screen failure"><div class="boot-mark">Worldbench failed to initialize</div><pre>${String(
    error
  )}</pre></main>`;
});
