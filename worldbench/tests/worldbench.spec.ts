import { expect, test } from "@playwright/test";
import { mkdirSync } from "node:fs";
import { resolve } from "node:path";

test("Worldbench 3D renders traceable 10000-cell wind tunnel", async ({ page }) => {
  await page.goto("/");

  await expect(page.getByText("Worldbench 3D")).toBeVisible();
  await expect(page.getByText("Raw Injection Rail")).toBeVisible();
  await expect(page.getByText("Replay Timeline")).toBeVisible();
  await expect(page.getByRole("heading", { name: "Trace Inspector" })).toBeVisible();
  await expect(page.getByText("raw-scale")).toBeVisible();
  await expect(page.getByText("no-normalize")).toBeVisible();

  const canvas = page.getByTestId("worldbench-canvas");
  await expect(canvas).toBeVisible();
  await page.waitForFunction(() => window.__worldbench?.cellCount === 10000);
  await page.waitForFunction(() => window.__worldbench?.canvasNonblank === true);

  const pixelEvidence = await canvas.evaluate((node) => {
    const canvasNode = node as HTMLCanvasElement;
    const gl = canvasNode.getContext("webgl2") ?? canvasNode.getContext("webgl");
    if (!gl) return { nonzero: false, varied: false };
    const width = gl.drawingBufferWidth;
    const height = gl.drawingBufferHeight;
    const pixels = new Uint8Array(width * height * 4);
    gl.readPixels(0, 0, width, height, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
    let first = -1;
    let varied = false;
    let nonzero = false;
    for (let i = 0; i < pixels.length; i += 4) {
      const value = pixels[i] + pixels[i + 1] + pixels[i + 2];
      if (value > 0) nonzero = true;
      if (first === -1) first = value;
      if (Math.abs(value - first) > 8) {
        varied = true;
        break;
      }
    }
    return { nonzero, varied };
  });
  expect(pixelEvidence.nonzero).toBe(true);
  expect(pixelEvidence.varied).toBe(true);

  await expect(page.getByTestId("raw-row")).not.toHaveCount(0);
  await page.getByTestId("raw-row").first().click();
  await expect(page.getByTestId("trace-section")).toHaveCount(10);
  await expect(page.getByText("Raw External Activity")).toBeVisible();
  await expect(page.getByText("ActivitySignal")).toBeVisible();
  await expect(page.getByText("EncoderProvider result")).toBeVisible();
  await expect(page.getByText("DisturbanceVector[D=128]")).toBeVisible();
  await expect(page.getByText("FieldState delta")).toBeVisible();
  await expect(page.getByText("TerrainSnapshot/Packet")).toBeVisible();
  await expect(page.getByText("Thinker impact")).toBeVisible();

  const timeline = page.getByTestId("timeline-slider");
  await timeline.evaluate((node) => {
    const input = node as HTMLInputElement;
    input.value = "17";
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await expect(page.getByTestId("timeline-value")).toHaveText("17");

  await expect(page.getByTestId("failure-overlay")).toContainText("Failure Overlay");
  await expect(page.getByTestId("failure-overlay")).toContainText("crash fixture");
  await expect(page.getByTestId("attractor-row")).toContainText("no trajectory convergence");
  await expect(page.getByTestId("prediction-error-row")).not.toHaveCount(0);
  await expect(page.getByTestId("propagation-row")).not.toHaveCount(0);
  await expect(page.getByText(new RegExp(["health", "score"].join(" "), "i"))).toHaveCount(0);

  const screenshotDir = resolve(process.cwd(), "../verification/worldbench");
  mkdirSync(screenshotDir, { recursive: true });
  await page.screenshot({
    path: resolve(screenshotDir, "frontend_worldbench.png"),
    fullPage: true
  });
});

test("Worldbench Bakeoff mode shows read-only comparison evidence", async ({ page }) => {
  await page.goto("/");

  await page.getByRole("button", { name: "Bakeoff" }).click();
  await page.waitForFunction(() => window.__worldbench?.viewMode === "bakeoff");

  await expect(page.getByTestId("bakeoff-view")).toBeVisible();
  await expect(page.getByTestId("bakeoff-leaderboard")).toBeVisible();
  await expect(page.getByTestId("bakeoff-leaderboard").getByText("Candidate A: Cozmio Field Prototype")).toBeVisible();
  await expect(page.getByText("Development fallback fixture")).toBeVisible();
  await expect(page.getByTestId("artifact-completeness")).toContainText("dataset manifest");
  await expect(page.getByTestId("runtime-friction")).toContainText("Runtime Cost / Friction");
  await expect(page.getByTestId("error-spike-list")).toContainText("Prediction Error Spikes");

  await page.getByTestId("error-spike-row").first().click();
  await expect(page.getByTestId("prediction-detail")).toContainText("Raw Activity");
  await expect(page.getByTestId("prediction-detail")).toContainText("Candidate Input");
  await expect(page.getByTestId("prediction-detail")).toContainText("Predicted State");
  await expect(page.getByTestId("prediction-detail")).toContainText("Actual state_t1");
  await expect(page.getByTestId("prediction-detail")).toContainText("Error Decomposition");
  await expect(page.getByTestId("prediction-detail")).toContainText("Source Refs");

  await expect(page.getByText(["World", "Core"].join(""))).toHaveCount(0);
  await expect(page.getByText(new RegExp(["health", "score"].join(" "), "i"))).toHaveCount(0);
  await expect(page.getByText(new RegExp(["production", "readiness"].join(" "), "i"))).toHaveCount(0);
  await expect(page.getByText(new RegExp(["recommend", "route"].join(" "), "i"))).toHaveCount(0);
});

test("Worldbench Round 2 shows diagnostic fallback skeleton", async ({ page }) => {
  await page.goto("/");

  await page.getByRole("button", { name: "Round 2" }).click();
  await page.waitForFunction(() => window.__worldbench?.viewMode === "round2");

  await expect(page.getByTestId("round2-view")).toBeVisible();
  await expect(page.getByTestId("round2-overview")).toContainText("source_mode");
  await expect(page.getByTestId("round2-overview")).toContainText("development_fallback");
  await expect(page.getByTestId("round2-overview")).toContainText("run_id");
  await expect(page.getByTestId("round2-overview")).toContainText("generated_at");
  await expect(page.getByTestId("round2-overview")).toContainText("verifier_status");
  await expect(page.getByTestId("round2-overview")).toContainText("predictive_gate_status");
  await expect(page.getByTestId("round2-overview")).toContainText("coverage_insufficient");

  await expect(page.getByTestId("round2-candidate-comparison")).toContainText("dependency_status");
  await expect(page.getByTestId("round2-candidate-comparison")).toContainText("integrated");
  await expect(page.getByTestId("round2-candidate-comparison")).toContainText("false");
  await expect(page.getByTestId("round2-persistence-trap")).toContainText("Persistence Trap");
  await page.getByTestId("round2-candidate-row").filter({ hasText: "TorchRL" }).click();

  await expect(page.getByTestId("round2-transition-inspector")).toContainText("Prediction Inspector");
  await expect(page.getByTestId("round2-transition-diagnostics")).toContainText("Representation Failure");
  await expect(page.getByTestId("round2-transition-inspector")).toContainText("Candidate Input");
  await expect(page.getByTestId("round2-transition-inspector")).toContainText("Actual");
  await expect(page.getByTestId("round2-dependency-inspector")).toContainText("failed_dependency");
  await expect(page.getByTestId("round2-action-trace")).toContainText("read_only");
  await expect(page.getByTestId("round2-action-trace")).toContainText("inspect_ref");
  await expect(page.getByTestId("round2-failure-findings")).toContainText("failure_findings");
  await expect(page.getByTestId("round2-failure-findings")).toContainText("coverage_insufficient");
  await expect(page.getByTestId("round2-artifact-refs")).toContainText("artifact refs");
  await expect(page.getByTestId("round2-thinker-lock")).toContainText("Thinker locked");
  await expect(page.getByTestId("round2-thinker-lock")).toContainText("true");
  await expect(page.getByTestId("round2-thinker-lock")).toContainText("llm_calls_made");
  await expect(page.getByTestId("round2-thinker-lock")).toContainText("0");

  await page.getByRole("button", { name: "window_switch" }).click();
  await expect(page.getByTestId("round2-strata-leaderboard")).toContainText("window_switch");

  await expect(page.getByText(/WorldCore ready|production readiness|promote candidate|action performed/i)).toHaveCount(0);
});

test("Worldbench Predictive Round 1 mode shows diagnostic artifact evidence", async ({ page }) => {
  await page.goto("/");

  await page.getByRole("button", { name: "Round 1" }).click();
  await page.waitForFunction(() => window.__worldbench?.viewMode === "round1");

  await expect(page.getByTestId("round1-view")).toBeVisible();
  await expect(page.getByTestId("round1-source-coverage")).toContainText("Source Coverage");
  await expect(page.getByTestId("round1-strata-leaderboard")).toContainText("Strata Leaderboard");
  await expect(page.getByTestId("round1-candidate-comparison")).toContainText("Candidate Comparison");
  await expect(page.getByTestId("round1-error-chart")).toContainText("Error Over Time");
  await expect(page.getByTestId("round1-learning-curve")).toContainText("Learning Curve");
  await expect(page.getByTestId("round1-transition-inspector")).toContainText("Actual vs Predicted Inspector");
  await expect(page.getByTestId("round1-visual-preview")).toContainText("Visual Evidence Preview");
  await expect(page.getByTestId("round1-failure-findings")).toContainText("Failure Findings");
  await expect(page.getByTestId("round1-thinker-lock")).toContainText("Thinker Lock Status");
  await page.waitForFunction(() => window.__worldbench?.round1ChartNonempty === true);

  await expect(page.getByTestId("round1-candidate-row")).not.toHaveCount(0);
  await page.getByTestId("round1-candidate-row").first().click();
  await expect(page.getByTestId("round1-candidate-row").first()).toHaveClass(/selected/);

  await expect(page.getByTestId("round1-error-spike-row")).not.toHaveCount(0);
  await page.getByTestId("round1-error-spike-row").first().click();
  await expect(page.getByTestId("round1-transition-inspector")).toContainText("Candidate Input");
  await expect(page.getByTestId("round1-transition-inspector")).toContainText("Predicted Observation");
  await expect(page.getByTestId("round1-transition-inspector")).toContainText("Actual Observation");
  await expect(page.getByTestId("round1-transition-inspector")).toContainText("Predicted State");
  await expect(page.getByTestId("round1-transition-inspector")).toContainText("Actual State");
  await expect(page.getByTestId("round1-visual-preview")).toContainText("sidecar");
  await expect(page.getByTestId("round1-thinker-lock")).toContainText("locked");

  await expect(page.getByText(new RegExp(["production", "readiness"].join(" "), "i"))).toHaveCount(0);
  await expect(page.getByText(new RegExp(["recommend", "route"].join(" "), "i"))).toHaveCount(0);
  await expect(page.getByText(new RegExp(["health", "score"].join(" "), "i"))).toHaveCount(0);
});
