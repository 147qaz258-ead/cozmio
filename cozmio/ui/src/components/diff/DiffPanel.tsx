import type { ReactElement } from "react";

/**
 * DiffPanel - Placeholder for code diff view.
 *
 * Will be implemented with:
 * - Side-by-side or unified diff rendering
 * - Syntax highlighting
 * - File change navigation
 * - Accept/reject actions for proposed changes
 */

function DiffPanel(): ReactElement {
  return (
    <div className="flex h-full flex-col">
      <div className="border-b border-border-soft px-6 py-4">
        <h2 className="text-lg font-semibold text-fg">Diff</h2>
        <p className="text-sm text-fg-tertiary">
          Review proposed code changes.
        </p>
      </div>
      <div className="flex flex-1 items-center justify-center">
        <p className="text-fg-muted">
          Code diff view will be implemented here.
        </p>
      </div>
    </div>
  );
}

export { DiffPanel };
