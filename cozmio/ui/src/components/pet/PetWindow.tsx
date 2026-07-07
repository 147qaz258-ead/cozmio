import type { ReactElement } from "react";
import { PetContextMenu } from "./PetContextMenu";
import { usePetWindowRuntime } from "./usePetWindowRuntime";
import "./pet-window.css";

export function PetWindow(): ReactElement {
  const pet = usePetWindowRuntime();

  return (
    <main
      className={[
        "pet-window-shell",
        `pet-window-${pet.visualState}`,
        pet.dragging ? "pet-window-dragging" : "",
      ]
        .filter(Boolean)
        .join(" ")}
      style={pet.shellStyle}
      onClick={() => pet.setMenuPoint(null)}
      onContextMenu={pet.handleContextMenu}
      onDoubleClick={() => {
        void pet.openMainWindow();
      }}
      aria-label={`Cozmio desktop pet ${pet.statusLabel}`}
    >
      <div className="pet-window-glow" aria-hidden="true" />

      {pet.bubble && (
        <div className="pet-bubble" role="status">
          {pet.bubble}
        </div>
      )}

      <button
        type="button"
        className="pet-sprite-button"
        onPointerDown={pet.handleDragStart}
        aria-label="Cozmio Pixel Bot"
      >
        {pet.spriteReady && (
          <img
            className="pet-sprite"
            src={pet.frame.src}
            alt=""
            draggable={false}
            onLoad={() => pet.setSpriteReady(true)}
            onError={() => pet.setSpriteReady(false)}
          />
        )}
        {!pet.spriteReady && (
          <span className="pet-sprite-fallback" aria-hidden="true">
            CO
          </span>
        )}
      </button>

      <div className="pet-status-chip" aria-live="polite">
        <span className="pet-status-dot" aria-hidden="true" />
        <span>{pet.statusLabel}</span>
      </div>

      {pet.menuPoint && (
        <PetContextMenu point={pet.menuPoint} actions={pet.menuActions} />
      )}
    </main>
  );
}
