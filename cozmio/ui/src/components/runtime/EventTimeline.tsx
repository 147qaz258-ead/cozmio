import type { ReactElement } from "react";
import { useState } from "react";
import type { RuntimeSessionDetail, RuntimeEvent } from "@/contracts/runtime";
import { useRuntimeEvents } from "@/hooks";

interface EventTimelineProps {
  detail: RuntimeSessionDetail | null;
  loading: boolean;
}

function kindBadgeColor(kind: string): string {
  if (kind === "run_start" || kind === "run_end") return "bg-fg-tertiary/20 text-fg-tertiary";
  if (kind.startsWith("model_call")) return "bg-primary/20 text-primary";
  if (kind.startsWith("tool_")) return "bg-warning/20 text-warning";
  if (kind === "final_answer") return "bg-success/20 text-success";
  if (kind === "error") return "bg-danger/20 text-danger";
  return "bg-fg-tertiary/10 text-fg-tertiary";
}

function EventRow({ event }: { event: RuntimeEvent }): ReactElement {
  return (
    <div className="flex items-center gap-2 border-b border-border/50 py-1.5 text-xs">
      <span className="w-8 shrink-0 text-fg-tertiary">{event.seq}</span>
      <span className={`shrink-0 rounded-px px-1.5 py-0.5 font-medium ${kindBadgeColor(event.kind)}`}>
        {event.kind}
      </span>
      <span className="shrink-0 text-fg-tertiary">{event.actor}</span>
      <span className="shrink-0 text-fg-tertiary">{event.status}</span>
      <span className="ml-auto shrink-0 text-fg-tertiary">
        {event.timestamp_ms > 0
          ? new Date(event.timestamp_ms).toLocaleTimeString()
          : ""}
      </span>
    </div>
  );
}

function RunEventList({
  sessionId,
  runId,
}: {
  sessionId: string;
  runId: string;
}): ReactElement {
  const { events, loading, error, truncated, loadMore, reload } =
    useRuntimeEvents();
  const [expanded, setExpanded] = useState(false);

  if (!expanded) {
    return (
      <button
        type="button"
        className="text-xs text-primary hover:underline"
        onClick={() => {
          void reload(sessionId, runId);
          setExpanded(true);
        }}
      >
        Show events
      </button>
    );
  }

  return (
    <div className="mt-2">
      {loading && events.length === 0 && (
        <div className="text-xs text-fg-tertiary">Loading events...</div>
      )}
      {error && (
        <div className="text-xs text-danger">{error}</div>
      )}
      {events.map((event) => (
        <EventRow key={`${event.run_id}:${event.seq}`} event={event} />
      ))}
      {truncated && (
        <button
          type="button"
          className="mt-1 text-xs text-primary hover:underline"
          onClick={() => void loadMore()}
        >
          Load more
        </button>
      )}
      <button
        type="button"
        className="mt-1 text-xs text-fg-tertiary hover:underline"
        onClick={() => setExpanded(false)}
      >
        Collapse
      </button>
    </div>
  );
}

export function EventTimeline({
  detail,
  loading,
}: EventTimelineProps): ReactElement {
  if (loading) {
    return <div className="text-sm text-fg-tertiary">Loading session...</div>;
  }

  if (!detail) {
    return (
      <div className="rounded-radius-sm border border-dashed border-border px-4 py-4 text-sm text-fg-tertiary">
        Select a runtime session to inspect its runs.
      </div>
    );
  }

  return (
    <div className="space-y-3">
      <div>
        <h2 className="text-lg font-semibold text-fg">{detail.summary.title}</h2>
        <p className="text-sm text-fg-tertiary">
          {detail.summary.capability_id} · {detail.summary.status}
        </p>
      </div>
      <div className="space-y-2">
        {detail.runs.length === 0 ? (
          <div className="rounded-radius-sm border border-dashed border-border px-4 py-4 text-sm text-fg-tertiary">
            No run records in this session.
          </div>
        ) : (
          detail.runs.map((run) => (
            <div
              key={run.run_id}
              className="rounded-radius-sm border border-border bg-surface px-4 py-3"
            >
              <div className="flex items-center justify-between gap-3">
                <span className="truncate text-sm font-medium text-fg">
                  {run.run_id}
                </span>
                <span className="shrink-0 text-xs text-fg-tertiary">
                  {run.terminal_status ?? "open"}
                </span>
              </div>
              <div className="mt-1 text-xs text-fg-tertiary">
                {run.event_count} events · {run.artifact_count} artifacts
              </div>
              <RunEventList
                sessionId={detail.summary.session_id}
                runId={run.run_id}
              />
            </div>
          ))
        )}
      </div>
    </div>
  );
}
