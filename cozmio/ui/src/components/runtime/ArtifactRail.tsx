import type { ReactElement } from "react";
import type { RuntimeArtifactSummary } from "@/contracts/runtime";

interface ArtifactRailProps {
  artifacts: RuntimeArtifactSummary[];
  loading: boolean;
  error: string | null;
}

export function ArtifactRail({
  artifacts,
  loading,
  error,
}: ArtifactRailProps): ReactElement {
  return (
    <aside className="w-[320px] shrink-0 border-l border-border bg-warm-100">
      <div className="border-b border-border px-4 py-3 text-sm font-semibold text-fg">
        Artifacts
      </div>
      <div className="h-full overflow-y-auto p-3">
        {loading && <div className="text-sm text-fg-tertiary">Loading artifacts...</div>}
        {error && <div className="text-sm text-danger">{error}</div>}
        {!loading && !error && artifacts.length === 0 && (
          <div className="rounded-radius-sm border border-dashed border-border px-3 py-3 text-sm text-fg-tertiary">
            No artifacts for this runtime scope.
          </div>
        )}
        <div className="space-y-2">
          {artifacts.map((artifact) => (
            <div
              key={artifact.artifact_id}
              className="rounded-radius-sm border border-border bg-surface px-3 py-2"
            >
              <div className="truncate text-sm font-medium text-fg">
                {artifact.title}
              </div>
              <div className="mt-1 text-xs text-fg-tertiary">
                {artifact.kind} · {artifact.size_bytes} bytes
              </div>
            </div>
          ))}
        </div>
      </div>
    </aside>
  );
}
