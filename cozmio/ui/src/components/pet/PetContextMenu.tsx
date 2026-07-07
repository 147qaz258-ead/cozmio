import type { PetMenuAction, PetMenuPoint } from "./petMenu";

export function PetContextMenu({
  point,
  actions,
}: {
  readonly point: PetMenuPoint;
  readonly actions: readonly PetMenuAction[];
}) {
  return (
    <div
      className="pet-menu"
      style={{ left: point.x, top: point.y }}
      onClick={(event) => event.stopPropagation()}
      onPointerDown={(event) => event.stopPropagation()}
      role="menu"
    >
      {actions.map((action) => {
        const Icon = action.icon;
        return (
          <button
            key={action.id}
            type="button"
            role="menuitem"
            onClick={() => void action.run()}
          >
            <Icon aria-hidden="true" />
            <span>{action.label}</span>
          </button>
        );
      })}
    </div>
  );
}
