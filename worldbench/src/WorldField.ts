import * as THREE from "three";
import type { FieldMode, FieldSnapshot } from "./types";

const GRID_SIZE = 100;
const CELL_SPACING = 0.18;
const HEIGHT_SCALE = 0.08;

export interface CellPick {
  cellId: number;
  energy: number;
  activation: number;
  predictionError: number;
  stability: number;
  drift: number;
  lastDisturbanceRefs: string[];
}

export class WorldField {
  private readonly renderer: THREE.WebGLRenderer;
  private readonly scene = new THREE.Scene();
  private readonly camera: THREE.PerspectiveCamera;
  private readonly raycaster = new THREE.Raycaster();
  private readonly pointer = new THREE.Vector2();
  private readonly mesh: THREE.InstancedMesh;
  private readonly dummy = new THREE.Object3D();
  private readonly color = new THREE.Color();
  private readonly pointGeometry = new THREE.BufferGeometry();
  private readonly pointPositions = new Float32Array(GRID_SIZE * GRID_SIZE * 3);
  private readonly pointColors = new Float32Array(GRID_SIZE * GRID_SIZE * 3);
  private readonly pointCloud: THREE.Points;
  private readonly resizeObserver: ResizeObserver;
  private snapshot: FieldSnapshot | null = null;
  private mode: FieldMode = "energy";
  private frameId = 0;

  constructor(
    private readonly container: HTMLElement,
    private readonly onCellClick: (pick: CellPick) => void,
    private readonly onCellHover: (pick: CellPick | null) => void
  ) {
    this.renderer = new THREE.WebGLRenderer({ antialias: true, alpha: false, preserveDrawingBuffer: true });
    this.renderer.setClearColor(0x081015, 1);
    this.renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
    this.renderer.domElement.setAttribute("data-testid", "worldbench-canvas");
    this.renderer.domElement.setAttribute("aria-label", "100x100 Worldbench field");
    this.container.appendChild(this.renderer.domElement);

    this.camera = new THREE.PerspectiveCamera(42, 1, 0.1, 200);
    this.camera.position.set(8, 15, 20);
    this.camera.lookAt(0, 0, 0);

    const ambient = new THREE.AmbientLight(0xd6f5ff, 1.25);
    const directional = new THREE.DirectionalLight(0xffffff, 2.2);
    directional.position.set(4, 12, 6);
    this.scene.add(ambient, directional);

    const geometry = new THREE.BoxGeometry(0.12, 1, 0.12);
    const material = new THREE.MeshBasicMaterial({
      vertexColors: true
    });
    this.mesh = new THREE.InstancedMesh(geometry, material, GRID_SIZE * GRID_SIZE);
    this.mesh.instanceMatrix.setUsage(THREE.DynamicDrawUsage);
    this.pointGeometry.setAttribute(
      "position",
      new THREE.BufferAttribute(this.pointPositions, 3).setUsage(THREE.DynamicDrawUsage)
    );
    this.pointGeometry.setAttribute(
      "color",
      new THREE.BufferAttribute(this.pointColors, 3).setUsage(THREE.DynamicDrawUsage)
    );
    const pointMaterial = new THREE.PointsMaterial({
      vertexColors: true,
      size: 0.08,
      sizeAttenuation: true
    });
    this.pointCloud = new THREE.Points(this.pointGeometry, pointMaterial);
    this.scene.add(this.mesh, this.pointCloud);

    this.renderer.domElement.addEventListener("pointermove", this.handlePointerMove);
    this.renderer.domElement.addEventListener("pointerleave", () => this.onCellHover(null));
    this.renderer.domElement.addEventListener("click", this.handleClick);
    this.renderer.domElement.addEventListener("webglcontextlost", this.handleContextLost);
    this.renderer.domElement.addEventListener("webglcontextrestored", this.handleContextRestored);

    this.resizeObserver = new ResizeObserver(() => this.resize());
    this.resizeObserver.observe(this.container);
    this.resize();
    this.renderLoop();
  }

  setSnapshot(snapshot: FieldSnapshot): void {
    this.snapshot = snapshot;
    this.updateInstances();
  }

  setMode(mode: FieldMode): void {
    this.mode = mode;
    this.updateInstances();
  }

  dispose(): void {
    cancelAnimationFrame(this.frameId);
    this.resizeObserver.disconnect();
    this.renderer.domElement.removeEventListener("pointermove", this.handlePointerMove);
    this.renderer.domElement.removeEventListener("click", this.handleClick);
    this.renderer.domElement.removeEventListener("webglcontextlost", this.handleContextLost);
    this.renderer.domElement.removeEventListener("webglcontextrestored", this.handleContextRestored);
    this.renderer.dispose();
  }

  private readonly handleContextLost = (event: Event): void => {
    event.preventDefault();
  };

  private readonly handleContextRestored = (): void => {
    this.resize();
    this.updateInstances();
    this.renderer.render(this.scene, this.camera);
  };

  private readonly handlePointerMove = (event: PointerEvent): void => {
    const pick = this.pickCell(event);
    this.onCellHover(pick);
  };

  private readonly handleClick = (event: PointerEvent): void => {
    const pick = this.pickCell(event);
    if (pick) {
      this.onCellClick(pick);
    }
  };

  private pickCell(event: PointerEvent): CellPick | null {
    if (!this.snapshot) return null;
    const rect = this.renderer.domElement.getBoundingClientRect();
    this.pointer.x = ((event.clientX - rect.left) / rect.width) * 2 - 1;
    this.pointer.y = -((event.clientY - rect.top) / rect.height) * 2 + 1;
    this.raycaster.setFromCamera(this.pointer, this.camera);
    const hit = this.raycaster.intersectObject(this.mesh)[0];
    if (!hit || typeof hit.instanceId !== "number") return null;
    return this.pickFromId(hit.instanceId);
  }

  private pickFromId(cellId: number): CellPick | null {
    if (!this.snapshot) return null;
    return {
      cellId,
      energy: this.snapshot.energy[cellId] ?? 0,
      activation: this.snapshot.activation[cellId] ?? 0,
      predictionError: this.snapshot.prediction_error[cellId] ?? 0,
      stability: this.snapshot.stability[cellId] ?? 0,
      drift: this.snapshot.drift[cellId] ?? 0,
      lastDisturbanceRefs: this.snapshot.last_disturbance_refs ?? []
    };
  }

  private updateInstances(): void {
    if (!this.snapshot) return;
    const { energy, activation, prediction_error, stability, drift, propagation, attractor_candidate_cells, crash_marker_cells } =
      this.snapshot;
    const attractorCells = new Set(attractor_candidate_cells ?? []);
    const crashCells = new Set(crash_marker_cells ?? []);

    for (let i = 0; i < GRID_SIZE * GRID_SIZE; i += 1) {
      const x = i % GRID_SIZE;
      const z = Math.floor(i / GRID_SIZE);
      const energyValue = energy[i] ?? 0;
      const activationValue = activation[i] ?? 0;
      const errorValue = prediction_error[i] ?? 0;
      const stabilityValue = stability[i] ?? 0;
      const driftValue = drift[i] ?? 0;
      const propagationValue = propagation?.[i] ?? 0;
      const height = Math.max(0.03, energyValue * HEIGHT_SCALE);
      const cellColor = this.colorForCell({
        energy: energyValue,
        activation: activationValue,
        predictionError: errorValue,
        stability: stabilityValue,
        drift: driftValue,
        propagation: propagationValue,
        isAttractorCandidate: attractorCells.has(i),
        isCrashMarker: crashCells.has(i)
      });

      this.dummy.position.set(
        (x - GRID_SIZE / 2) * CELL_SPACING,
        height / 2,
        (z - GRID_SIZE / 2) * CELL_SPACING
      );
      this.dummy.scale.set(1, height, 1);
      this.dummy.updateMatrix();
      this.mesh.setMatrixAt(i, this.dummy.matrix);
      this.mesh.setColorAt(i, cellColor);

      const offset = i * 3;
      this.pointPositions[offset] = (x - GRID_SIZE / 2) * CELL_SPACING;
      this.pointPositions[offset + 1] = height + 0.08;
      this.pointPositions[offset + 2] = (z - GRID_SIZE / 2) * CELL_SPACING;
      this.pointColors[offset] = cellColor.r;
      this.pointColors[offset + 1] = cellColor.g;
      this.pointColors[offset + 2] = cellColor.b;
    }

    this.mesh.instanceMatrix.needsUpdate = true;
    if (this.mesh.instanceColor) this.mesh.instanceColor.needsUpdate = true;
    this.pointGeometry.attributes.position.needsUpdate = true;
    this.pointGeometry.attributes.color.needsUpdate = true;
    this.pointGeometry.computeBoundingSphere();
  }

  private colorForCell(cell: {
    energy: number;
    activation: number;
    predictionError: number;
    stability: number;
    drift: number;
    propagation: number;
    isAttractorCandidate: boolean;
    isCrashMarker: boolean;
  }): THREE.Color {
    if (this.mode === "crash" && cell.isCrashMarker) return this.color.setRGB(1, 0.1, 0.05);
    if (this.mode === "attractor" && cell.isAttractorCandidate) return this.color.setRGB(0.2, 1, 0.85);
    if (this.mode === "prediction_error") return this.color.setRGB(cell.predictionError * 0.14, 0.12, 0.9);
    if (this.mode === "activation") return this.color.setRGB(0.1, cell.activation * 0.85, 0.9);
    if (this.mode === "stability") return this.color.setRGB(0.1, cell.stability * 0.72, 0.35);
    if (this.mode === "drift") return this.color.setRGB(cell.drift * 0.28, 0.32, 0.95);
    if (this.mode === "propagation") return this.color.setRGB(cell.propagation * 0.22, 0.8, 0.25);
    const red = cell.predictionError * 0.1;
    const green = cell.activation * 0.72;
    const blue = 0.18 + cell.energy * 0.035;
    return this.color.setRGB(red, green, blue);
  }

  private resize(): void {
    const width = this.container.clientWidth || 1;
    const height = this.container.clientHeight || 1;
    this.renderer.setSize(width, height, false);
    this.camera.aspect = width / height;
    this.camera.updateProjectionMatrix();
  }

  private renderLoop = (): void => {
    this.frameId = requestAnimationFrame(this.renderLoop);
    this.scene.rotation.y += 0.0008;
    this.renderer.render(this.scene, this.camera);
  };
}
