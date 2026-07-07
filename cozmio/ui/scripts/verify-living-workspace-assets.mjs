import { readFile, stat } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";

const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const assetDir = path.resolve(scriptDir, "../src/assets/living-workspace/generated-assets-v2");
const manifestPath = path.join(assetDir, "manifest.json");

const forms = ["browser", "code", "design", "file", "terminal", "docs"];
const slots = ["slot-a", "slot-b", "slot-c", "slot-d", "slot-e", "slot-f"];

function fail(message) {
  throw new Error(message);
}

function assertInteger(value, label) {
  if (!Number.isInteger(value)) {
    fail(`${label} must be an integer`);
  }
}

function assertFiniteNumber(value, label) {
  if (!Number.isFinite(value)) {
    fail(`${label} must be a finite number`);
  }
}

function parsePngHeader(buffer, fileName) {
  const signature = "89504e470d0a1a0a";
  if (buffer.length < 33 || buffer.subarray(0, 8).toString("hex") !== signature) {
    fail(`${fileName} is not a valid PNG`);
  }

  if (buffer.subarray(12, 16).toString("ascii") !== "IHDR") {
    fail(`${fileName} missing IHDR chunk`);
  }

  return {
    width: buffer.readUInt32BE(16),
    height: buffer.readUInt32BE(20),
    bitDepth: buffer.readUInt8(24),
    colorType: buffer.readUInt8(25),
  };
}

async function readJson(filePath) {
  return JSON.parse(await readFile(filePath, "utf8"));
}

function resolveAsset(relativeFile) {
  return path.resolve(assetDir, relativeFile);
}

async function assertFile(relativeFile, label) {
  if (typeof relativeFile !== "string" || relativeFile.length === 0) {
    fail(`${label} must be a non-empty file path`);
  }

  const fullPath = resolveAsset(relativeFile);
  await stat(fullPath);
  return fullPath;
}

async function assertPng(relativeFile, expected, label) {
  const fullPath = await assertFile(relativeFile, label);
  const header = parsePngHeader(await readFile(fullPath), relativeFile);

  if (header.width !== expected.width || header.height !== expected.height) {
    fail(`${relativeFile} is ${header.width}x${header.height}, expected ${expected.width}x${expected.height}`);
  }

  if (header.bitDepth !== 8) {
    fail(`${relativeFile} must be 8-bit PNG`);
  }

  if (typeof expected.alpha === "boolean") {
    const hasAlpha = header.colorType === 4 || header.colorType === 6;
    if (hasAlpha !== expected.alpha) {
      fail(`${relativeFile} alpha=${hasAlpha}, expected alpha=${expected.alpha}`);
    }
  }

  return header;
}

function assertAnim(anim, label, expectedFrameSize, expectedColumns, expectedRows) {
  if (!anim || typeof anim !== "object") {
    fail(`${label} must be an object`);
  }

  if (anim.unit !== "pixel") {
    fail(`${label}.unit must be pixel`);
  }

  if (!Array.isArray(anim.frameSize) || anim.frameSize.length !== 2) {
    fail(`${label}.frameSize must be a [width,height] tuple`);
  }

  if (anim.frameSize[0] !== expectedFrameSize[0] || anim.frameSize[1] !== expectedFrameSize[1]) {
    fail(`${label}.frameSize is ${anim.frameSize.join("x")}, expected ${expectedFrameSize.join("x")}`);
  }

  if (!anim.grid || typeof anim.grid !== "object") {
    fail(`${label}.grid must be an object`);
  }

  assertInteger(anim.grid.columns, `${label}.grid.columns`);
  assertInteger(anim.grid.rows, `${label}.grid.rows`);

  if (anim.grid.columns !== expectedColumns || anim.grid.rows !== expectedRows) {
    fail(`${label}.grid is ${anim.grid.columns}x${anim.grid.rows}, expected ${expectedColumns}x${expectedRows}`);
  }

  if (!anim.states || typeof anim.states !== "object" || Array.isArray(anim.states)) {
    fail(`${label}.states must be an object`);
  }

  for (const [stateName, state] of Object.entries(anim.states)) {
    if (!Array.isArray(state.frames) || state.frames.length === 0) {
      fail(`${label}.states.${stateName}.frames must be a non-empty array`);
    }

    for (const frame of state.frames) {
      assertInteger(frame, `${label}.states.${stateName}.frames[]`);
      if (frame < 0 || frame >= expectedColumns) {
        fail(`${label}.states.${stateName} frame ${frame} is outside 0..${expectedColumns - 1}`);
      }
    }

    assertInteger(state.durationMs, `${label}.states.${stateName}.durationMs`);
    if (state.durationMs <= 0) {
      fail(`${label}.states.${stateName}.durationMs must be positive`);
    }

    if (typeof state.loop !== "boolean") {
      fail(`${label}.states.${stateName}.loop must be boolean`);
    }

    if (typeof state.row === "number" && (state.row < 0 || state.row >= expectedRows)) {
      fail(`${label}.states.${stateName}.row is outside 0..${expectedRows - 1}`);
    }
  }
}

async function main() {
  const manifest = await readJson(manifestPath);

  if (manifest.id !== "living-workspace-generated-assets-v2") {
    fail("manifest.id mismatch");
  }

  if (!manifest.runtimeRules?.some((rule) => /whole-office preview/i.test(rule))) {
    fail("manifest.runtimeRules must forbid whole-office preview runtime backgrounds");
  }

  const layout = await readJson(resolveAsset(manifest.layout));
  if (layout.canvas?.width !== 1536 || layout.canvas?.height !== 1024) {
    fail("scene.layout.json canvas must be 1536x1024");
  }

  if (!Array.isArray(layout.workstations) || layout.workstations.length !== slots.length) {
    fail(`scene.layout.json must define ${slots.length} workstation anchors`);
  }

  const layoutIds = layout.workstations.map((station) => station.id).sort();
  if (JSON.stringify(layoutIds) !== JSON.stringify([...slots].sort())) {
    fail(`layout workstation ids must be ${slots.join(", ")}`);
  }

  for (const station of layout.workstations) {
    assertFiniteNumber(station.x, `${station.id}.x`);
    assertFiniteNumber(station.y, `${station.id}.y`);
    assertInteger(station.zIndex, `${station.id}.zIndex`);
    if (station.x < 0 || station.x > 100 || station.y < 0 || station.y > 100) {
      fail(`${station.id} anchor must be in percentage scene bounds`);
    }
  }

  await assertPng(manifest.assets.scene.floorBase.file, { width: 1536, height: 1024, alpha: false }, "scene.floorBase");
  await assertPng(manifest.assets.scene.pathRails.file, { width: 1536, height: 1024, alpha: true }, "scene.pathRails");

  for (const slot of slots) {
    await assertPng(manifest.assets.workstations.slots[slot], { width: 512, height: 512, alpha: true }, `slot ${slot}`);
  }

  for (const form of forms) {
    const formAsset = manifest.assets.workstations.forms[form];
    await assertPng(formAsset.layers, { width: 512, height: 512, alpha: true }, `form ${form}`);
    assertAnim(await readJson(resolveAsset(formAsset.anim)), `form ${form} anim`, [512, 512], 1, 1);
  }

  for (const agentName of ["worker", "marvis"]) {
    const agent = manifest.assets.agents[agentName];
    await assertPng(agent.sprite, { width: 1024, height: 1024, alpha: true }, `agent ${agentName}`);
    assertAnim(await readJson(resolveAsset(agent.anim)), `agent ${agentName} anim`, [128, 128], 8, 8);
  }

  for (const [fxName, fx] of Object.entries(manifest.assets.fx)) {
    const expected = fxName === "workflowFx"
      ? { width: 1024, height: 1024, alpha: true, columns: 8, rows: 8 }
      : { width: 1024, height: 128, alpha: true, columns: 8, rows: 1 };
    await assertPng(fx.sprite, expected, `fx ${fxName}`);
    assertAnim(await readJson(resolveAsset(fx.anim)), `fx ${fxName} anim`, [128, 128], expected.columns, expected.rows);
  }

  console.log("Verified Living Workspace generated-assets-v2 runtime pack");
  console.log(`Scene: 1536x1024, slots: ${slots.length}, forms: ${forms.length}`);
  console.log(`Asset directory: ${assetDir}`);
}

main().catch((error) => {
  console.error(error.message);
  process.exitCode = 1;
});
