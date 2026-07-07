/**
 * AgentDetailPanel — Right-side entity detail panel
 *
 * Extracted from AgentPanel.tsx:429-703.
 * Shows registration, evidence, controls, capabilities,
 * install consent, and install job status.
 */

import type { ReactElement } from "react";
import type { OfficeEntity } from "./AgentPanel";
import { SectionCard, MonitorGrid } from "@/components/shared";
import {
  Play,
  Download,
  StopCircle,
  Camera,
  AlertTriangle,
  ChevronRight,
} from "lucide-react";

const STATUS_LABELS: Record<string, string> = {
  installed: "已连接", available: "可用", running: "运行中",
  standby: "待激活", installable: "可安装", installing: "安装中",
  failed: "失败", disabled: "已禁用", unsupported_platform: "平台不支持",
  unavailable: "不可用", not_found: "未发现",
};

interface ControlResult {
  accepted: boolean;
  detail: string;
  status?: string;
  session_id?: string;
  event_ref?: string;
  process_ref?: string;
  last_event_time?: number;
  job_id?: string;
}

interface InstallConsent {
  adapterId: string;
  openedAt: number;
}

interface AgentDetailPanelProps {
  entity: OfficeEntity;
  controlResult: ControlResult | null;
  onControl: (action: string, adapterId: string) => void;
  installConsent: InstallConsent | null;
  onConfirmInstall: (adapterId: string) => void;
  onCancelInstallConsent: () => void;
  installJob: Record<string, unknown> | null;
  onConfirmInstallJob: (jobId: string) => void;
  onCancelInstallJob: (jobId: string) => void;
  stats: { liveCount: number; catalogCount: number };
}

export function AgentDetailPanel({
  entity: sel,
  controlResult,
  onControl,
  installConsent,
  onConfirmInstall,
  onCancelInstallConsent,
  installJob,
  onConfirmInstallJob,
  onCancelInstallJob,
  stats,
}: AgentDetailPanelProps): ReactElement {
  return (
    <aside className="border-l border-border-soft px-5 py-5">
      <div className="mb-4">
        <div className="text-[10px] font-bold uppercase tracking-widest text-fg-tertiary">
          {sel.live ? "在线工位" : "目录候选"}
        </div>
        <h3 className="mt-1 text-base font-bold text-fg">{sel.name}</h3>
        <p className="text-sm text-fg-secondary">{sel.detail}</p>
      </div>

      <div className="mb-4 flex gap-4">
        <div>
          <span className="text-sm font-bold text-fg">{stats.liveCount}</span>
          <span className="ml-1 text-xs text-fg-secondary">真实工位</span>
        </div>
        <div>
          <span className="text-sm font-bold text-fg">{stats.catalogCount}</span>
          <span className="ml-1 text-xs text-fg-secondary">候补条目</span>
        </div>
      </div>

      <SectionCard title="注册快照" className="mb-3">
        <MonitorGrid columns={1} cells={[
          { label: "来源", value: sel.source || "未返回" },
          { label: "调度层", value: sel.module || "未返回" },
          { label: "状态", value: STATUS_LABELS[sel.status] || sel.statusLabel },
          { label: "版本", value: sel.version || "未返回" },
          { label: "路径", value: sel.path || "未返回" },
        ]} />
      </SectionCard>

      {sel.discoveryEvidence.length > 0 && (
        <SectionCard title="发现证据" className="mb-3">
          <MonitorGrid columns={1} cells={sel.discoveryEvidence.map((e) => ({
            label: e.name, value: e.value || "无",
          }))} />
        </SectionCard>
      )}

      <SectionCard title="控制" className="mb-3">
        <div className="flex flex-wrap gap-2">
          {sel.supportedActions.includes("summon") && (
            <button onClick={() => onControl("summon", sel.id)}
              className="rounded-lg bg-primary px-3 py-1.5 text-xs font-medium text-white hover:bg-primary-hover">
              <Play className="mr-1 h-3 w-3" />召唤
            </button>
          )}
          {sel.supportedActions.includes("install") && (
            <button onClick={() => onControl("install", sel.id)}
              className="rounded-lg border border-border bg-surface px-3 py-1.5 text-xs font-medium text-fg-secondary hover:bg-warm-200">
              <Download className="mr-1 h-3 w-3" />安装
            </button>
          )}
          {sel.supportedActions.includes("cancel") && (
            <button onClick={() => onControl("cancel", sel.id)}
              className="rounded-lg border border-danger/30 bg-danger/10 px-3 py-1.5 text-xs font-medium text-danger hover:bg-danger/20">
              <StopCircle className="mr-1 h-3 w-3" />停止
            </button>
          )}
          {sel.supportedActions.includes("capture_uia") && (
            <button onClick={() => onControl("capture_uia", sel.id)}
              className="rounded-lg border border-border bg-surface px-3 py-1.5 text-xs font-medium text-fg-secondary hover:bg-warm-200">
              <Camera className="mr-1 h-3 w-3" />采集 UIA
            </button>
          )}
          {sel.supportedActions.length === 0 && (
            <div className="text-xs text-fg-muted">无可用控制</div>
          )}
        </div>

        {controlResult && (
          <div className={`mt-2 rounded-md px-3 py-2 text-xs ${
            controlResult.accepted ? "bg-green-50 text-[#2D8A4E]" : "bg-red-50 text-danger"
          }`}>
            <div className="font-medium">{controlResult.status || "unknown"}</div>
            <div>{controlResult.detail}</div>
            {controlResult.session_id && (
              <div className="mt-1 text-[10px] opacity-75">session: {controlResult.session_id}</div>
            )}
            {controlResult.event_ref && (
              <div className="text-[10px] opacity-75">event_ref: {controlResult.event_ref}</div>
            )}
            {controlResult.process_ref && (
              <div className="text-[10px] opacity-75">process_ref: {controlResult.process_ref}</div>
            )}
            {controlResult.job_id && (
              <div className="text-[10px] opacity-75">job: {controlResult.job_id}</div>
            )}
          </div>
        )}
      </SectionCard>

      {sel.capabilityList && sel.capabilityList.length > 0 && (
        <SectionCard title="能力" className="mb-3">
          <div className="space-y-1.5">
            {sel.capabilityList.map((cap) => (
              <div key={cap.name} className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <span className={`h-2 w-2 rounded-full ${cap.available ? "bg-success" : "bg-fg-muted"}`} />
                  <span className="text-xs text-fg">{cap.name}</span>
                </div>
                <span className={`text-[10px] font-medium ${cap.available ? "text-success" : "text-fg-muted"}`}>
                  {cap.available ? "可用" : "不可用"}
                </span>
              </div>
            ))}
          </div>
        </SectionCard>
      )}

      {(sel.eventRef || sel.processRef || sel.session || sel.artifactRef) && (
        <SectionCard title="事件引用" className="mb-3">
          <MonitorGrid columns={1} cells={[
            { label: "event_ref", value: sel.eventRef || "未返回" },
            { label: "process_ref", value: sel.processRef || "未返回" },
            { label: "session_id", value: sel.session || "未返回" },
            { label: "artifact_ref", value: sel.artifactRef || "未返回" },
          ]} />
        </SectionCard>
      )}

      {installConsent && installConsent.adapterId === sel.id && (
        <SectionCard title="安装确认" className="mb-3">
          <div className="flex items-start gap-2 mb-3 rounded-md bg-warning/10 px-3 py-2">
            <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0 text-warning" />
            <div className="text-xs text-fg-secondary">
              点击确认后才会调用安装接口；当前面板本身不会启动下载或安装。
            </div>
          </div>
          <MonitorGrid columns={1} cells={[
            { label: "发布者", value: sel.installManifest?.publisher || "未返回" },
            { label: "许可证", value: sel.installManifest?.license_ref || "未返回" },
            { label: "版本", value: sel.installManifest?.version || sel.version || "未返回" },
            { label: "风险", value: sel.installManifest?.risk || "未返回" },
          ]} />
          <div className="mt-3 flex gap-2">
            <button onClick={() => onConfirmInstall(sel.id)}
              className="rounded-lg bg-primary px-3 py-1.5 text-xs font-medium text-white hover:bg-primary-hover">
              确认安装
            </button>
            <button onClick={onCancelInstallConsent}
              className="rounded-lg border border-border bg-surface px-3 py-1.5 text-xs font-medium text-fg-secondary hover:bg-warm-200">
              取消
            </button>
          </div>
        </SectionCard>
      )}

      {installJob && (() => {
        const jobId = (installJob.job_id || installJob.jobId || installJob.id) as string | undefined;
        const phase = String(installJob.phase || installJob.status || "").toLowerCase();
        const completed = ["completed"].includes(phase);
        const bad = ["failed", "blocked", "policy_blocked", "cancelled"].includes(phase);
        const canConfirm = ["awaiting_user_confirm", "planned"].includes(phase);
        return (
          <SectionCard title="安装任务" className="mb-3">
            <MonitorGrid columns={1} cells={[
              { label: "阶段", value: phase || "未知" },
              { label: "状态", value: (installJob.status || installJob.result_status || "未返回") as string },
            ]} />
            {completed && <div className="mt-2 rounded-md bg-green-50 px-3 py-2 text-xs font-medium text-success">安装已完成</div>}
            {bad && <div className="mt-2 rounded-md bg-danger/10 px-3 py-2 text-xs font-medium text-danger">安装失败或被策略阻止</div>}
            {canConfirm && jobId && (
              <div className="mt-3 flex gap-2">
                <button onClick={() => onConfirmInstallJob(jobId)}
                  className="rounded-lg bg-primary px-3 py-1.5 text-xs font-medium text-white hover:bg-primary-hover">确认执行</button>
                <button onClick={() => onCancelInstallJob(jobId)}
                  className="rounded-lg border border-border bg-surface px-3 py-1.5 text-xs font-medium text-fg-secondary hover:bg-warm-200">取消</button>
              </div>
            )}
            {!completed && !bad && !canConfirm && jobId && (
              <div className="mt-3">
                <button onClick={() => onCancelInstallJob(jobId)}
                  className="rounded-lg border border-border bg-surface px-3 py-1.5 text-xs font-medium text-fg-secondary hover:bg-warm-200">取消</button>
              </div>
            )}
          </SectionCard>
        );
      })()}
    </aside>
  );
}

export function EmptyDetailPanel(): ReactElement {
  return (
    <aside className="border-l border-border-soft px-5 py-5">
      <div className="flex flex-col items-center py-12 text-center">
        <ChevronRight className="mb-3 h-6 w-6 text-fg-muted" />
        <p className="text-sm text-fg-secondary">点击左侧工位或候补条目查看详情</p>
      </div>
    </aside>
  );
}
