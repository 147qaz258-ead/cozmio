import type { ReactElement } from "react";
import type { RuntimeSessionSummary } from "@/contracts/runtime";

interface SessionRailProps {
  sessions: RuntimeSessionSummary[];
  activeSessionId: string | null;
  onSelect: (sessionId: string) => void;
}

export function SessionRail({
  sessions,
  activeSessionId,
  onSelect,
}: SessionRailProps): ReactElement {
  return (
    <aside className="w-[280px] shrink-0 border-r border-border bg-warm-100">
      <div className="border-b border-border px-4 py-3 text-sm font-semibold text-fg">
        Sessions
      </div>
      <div className="h-full overflow-y-auto p-2">
        {sessions.length === 0 ? (
          <div className="rounded-radius-sm border border-dashed border-border px-3 py-3 text-sm text-fg-tertiary">
            No runtime sessions yet.
          </div>
        ) : (
          <div className="space-y-1">
            {sessions.map((session) => {
              const active = session.session_id === activeSessionId;
              return (
                <button
                  key={session.session_id}
                  type="button"
                  className={`w-full rounded-radius-sm px-3 py-2 text-left transition-colors ${
                    active
                      ? "bg-warm-300 text-fg"
                      : "text-fg-secondary hover:bg-warm-200 hover:text-fg"
                  }`}
                  onClick={() => onSelect(session.session_id)}
                >
                  <span className="block truncate text-sm font-medium">
                    {session.title}
                  </span>
                  <span className="mt-0.5 block text-xs text-fg-tertiary">
                    {session.provider} · {session.event_count} events ·{" "}
                    {session.artifact_count} artifacts
                  </span>
                </button>
              );
            })}
          </div>
        )}
      </div>
    </aside>
  );
}
