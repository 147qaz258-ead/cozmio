import { readFile, stat } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";

const expectedStates = ["idle", "running", "attention", "error", "offline"];
const maxPngBytes = 512 * 1024;
const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const assetDir = path.resolve(scriptDir, "../src/assets/pet/cozmio_pixel_bot");
const manifestPath = path.join(assetDir, "manifest.json");

function fail(message) {
  throw new Error(message);
}

function assertFiniteNumber(value, label) {
  if (!Number.isFinite(value)) {
    fail(`${label} must be a finite number`);
  }
}

function assertInteger(value, label) {
  assertFiniteNumber(value, label);
  if (!Number.isInteger(value)) {
    fail(`${label} must be an integer`);
  }
}

function parsePngHeader(buffer, fileName) {
  const signature = "89504e470d0a1a0a";
  if (buffer.length < 33 || buffer.subarray(0, 8).toString("hex") !== signature) {
    fail(`${fileName} is not a valid PNG`);
  }

  const chunkType = buffer.subarray(12, 16).toString("ascii");
  if (chunkType !== "IHDR") {
    fail(`${fileName} missing IHDR chunk`);
  }

  return {
    width: buffer.readUInt32BE(16),
    height: buffer.readUInt32BE(20),
    bitDepth: buffer.readUInt8(24),
    colorType: buffer.readUInt8(25)
  };
}

function assertCanvasPoint(point, canvas, label) {
  if (!point || typeof point !== "object") {
    fail(`${label} must be an object`);
  }

  assertFiniteNumber(point.x, `${label}.x`);
  assertFiniteNumber(point.y, `${label}.y`);

  if (point.x < 0 || point.y < 0 || point.x > canvas.width || point.y > canvas.height) {
    fail(`${label} must be inside the ${canvas.width}x${canvas.height} canvas`);
  }
}

function assertHitArea(hitArea, canvas) {
  if (!hitArea || typeof hitArea !== "object") {
    fail("hit_area must be an object");
  }

  for (const field of ["x", "y", "width", "height"]) {
    assertFiniteNumber(hitArea[field], `hit_area.${field}`);
  }

  if (hitArea.x < 0 || hitArea.y < 0 || hitArea.width <= 0 || hitArea.height <= 0) {
    fail("hit_area must have a positive size and non-negative origin");
  }

  if (hitArea.x + hitArea.width > canvas.width || hitArea.y + hitArea.height > canvas.height) {
    fail(`hit_area must fit inside the ${canvas.width}x${canvas.height} canvas`);
  }
}

async function main() {
  const manifest = JSON.parse(await readFile(manifestPath, "utf8"));
  const canvas = manifest.canvas;

  if (!canvas || typeof canvas !== "object") {
    fail("manifest.canvas must be an object");
  }

  assertInteger(canvas.width, "canvas.width");
  assertInteger(canvas.height, "canvas.height");

  if (canvas.width <= 0 || canvas.height <= 0) {
    fail("canvas dimensions must be positive");
  }

  assertHitArea(manifest.hit_area, canvas);
  assertCanvasPoint(manifest.bubble_anchor, canvas, "bubble_anchor");

  if (!manifest.states || typeof manifest.states !== "object" || Array.isArray(manifest.states)) {
    fail("manifest.states must be an object");
  }

  const actualStates = Object.keys(manifest.states).sort();
  const sortedExpected = [...expectedStates].sort();
  if (JSON.stringify(actualStates) !== JSON.stringify(sortedExpected)) {
    fail(`manifest.states must contain exactly: ${expectedStates.join(", ")}`);
  }

  const dimensions = [];
  for (const state of expectedStates) {
    const stateConfig = manifest.states[state];
    if (!stateConfig || typeof stateConfig !== "object") {
      fail(`missing manifest state: ${state}`);
    }

    if (path.basename(stateConfig.file) !== `${state}.png`) {
      fail(`${state}.file must point to ${state}.png`);
    }

    const pngPath = path.resolve(assetDir, stateConfig.file);
    const pngStat = await stat(pngPath);
    if (pngStat.size > maxPngBytes) {
      fail(`${state}.png is ${(pngStat.size / 1024).toFixed(1)}KB, above 512KB`);
    }

    const header = parsePngHeader(await readFile(pngPath), `${state}.png`);
    if (header.width !== canvas.width || header.height !== canvas.height) {
      fail(`${state}.png is ${header.width}x${header.height}, expected ${canvas.width}x${canvas.height}`);
    }

    if (header.bitDepth !== 8 || header.colorType !== 6) {
      fail(`${state}.png must be an 8-bit RGBA PNG`);
    }

    dimensions.push(`${state}:${header.width}x${header.height}:${(pngStat.size / 1024).toFixed(1)}KB`);
  }

  console.log(`Verified ${expectedStates.length} Cozmio pixel bot states`);
  console.log(dimensions.join(" "));
  console.log(`Asset directory: ${assetDir}`);
}

main().catch((error) => {
  console.error(error.message);
  process.exitCode = 1;
});
