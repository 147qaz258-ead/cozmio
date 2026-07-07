import type { ReactElement } from "react";
import { AlertTriangle, ServerCrash } from "lucide-react";
import type { ApiErrorBlock } from "@/stores";

interface ChatApiErrorBlockProps {
  readonly block: ApiErrorBlock;
}

const ERROR_LABELS: Readonly<Record<string, string>> = {
  http_status: "API 请求失败",
  http_transport: "模型接口连接失败",
  stream_heartbeat: "模型响应超时",
  stream_read_failed: "模型响应中断",
  context_overflow: "上下文超过模型限制",
  aborted_by_user: "已停止生成",
  invoke_error: "桌面调用失败",
  ui_no_progress_timeout: "响应长时间无进展",
  unknown: "模型调用异常",
};

function ChatApiErrorBlock({ block }: ChatApiErrorBlockProps): ReactElement {
  const title = ERROR_LABELS[block.errorKind] ?? ERROR_LABELS.unknown;
  const statusLabel = block.statusCode ? `HTTP ${block.statusCode}` : block.errorKind;
  const details: Array<[string, string]> = [];
  if (block.endpoint) details.push(["端点", block.endpoint]);
  if (block.model) details.push(["模型", block.model]);
  if (block.body) details.push(["响应", block.body]);

  return (
    <div className="rounded-[var(--radius-sm)] border border-danger/30 bg-danger/10 px-3 py-3 text-sm">
      <div className="flex items-start gap-2">
        <ServerCrash className="mt-0.5 h-4 w-4 shrink-0 text-danger" />
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <span className="font-semibold text-danger">{title}</span>
            <span className="rounded-[var(--radius-xs)] border border-danger/30 px-1.5 py-0.5 font-mono text-[11px] text-danger">
              {statusLabel}
            </span>
          </div>
          {details.length > 0 && (
            <dl className="mt-2 space-y-1">
              {details.map(([label, value]) => (
                <div key={label} className="grid grid-cols-[3.5rem_minmax(0,1fr)] gap-2">
                  <dt className="text-xs text-fg-tertiary">{label}</dt>
                  <dd className="min-w-0 break-words font-mono text-xs leading-5 text-fg-secondary">
                    {value}
                  </dd>
                </div>
              ))}
            </dl>
          )}
          <details className="mt-2">
            <summary className="flex cursor-pointer items-center gap-1 text-xs font-medium text-fg-secondary">
              <AlertTriangle className="h-3.5 w-3.5 text-danger" />
              原始错误
            </summary>
            <pre className="mt-2 max-h-44 overflow-auto whitespace-pre-wrap break-words rounded-[var(--radius-xs)] bg-bg px-2 py-2 font-mono text-[11px] leading-5 text-fg-secondary">
              {block.raw}
            </pre>
          </details>
        </div>
      </div>
    </div>
  );
}

export { ChatApiErrorBlock };
