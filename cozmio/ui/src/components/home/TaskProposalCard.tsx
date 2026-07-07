/**
 * TaskProposalCard — 任务提案卡片
 *
 * 显示提案标题、下一步、缺失问题。
 * 支持加入/编辑后加入/忽略/稍后处理操作。
 */

import { useState, useEffect } from "react";
import { useHomeStore, type TaskProposal } from "@/stores/homeStore";
import { useTauriInvoke } from "@/hooks/useTauriEvents";

interface TaskProposalCardProps {
  proposal: TaskProposal;
}

export function TaskProposalCard({ proposal }: TaskProposalCardProps) {
  const invoke = useTauriInvoke();
  const proposalEditActive = useHomeStore((s) => s.proposalEditActive);
  const proposalFeedback = useHomeStore((s) => s.proposalFeedback);

  const [editText, setEditText] = useState("");
  const isEditing = proposalEditActive === proposal.proposal_id;
  const feedback = proposalFeedback?.[proposal.proposal_id] || null;

  // 清理反馈（1200ms 后自动移除提案）
  useEffect(() => {
    if (!feedback) return;
    const timer = setTimeout(() => {
      useHomeStore.getState().removeProposal(proposal.proposal_id);
      useHomeStore.getState().clearProposalFeedback(proposal.proposal_id);
    }, 1200);
    return () => clearTimeout(timer);
  }, [feedback, proposal.proposal_id]);

  async function handleAccept() {
    try {
      await invoke("accept_task_proposal", {
        taskId: proposal.task_id,
        proposalId: proposal.proposal_id,
        confirmedBy: "user",
      });
    } catch {
      // DEV 模式
    }
    useHomeStore
      .getState()
      .setProposalFeedback(proposal.proposal_id, {
        type: "success",
        message: "已加入当前任务",
      });
  }

  async function handleEditAccept() {
    try {
      await invoke("edit_accept_task_proposal", {
        taskId: proposal.task_id,
        proposalId: proposal.proposal_id,
        userEdit: editText,
        confirmedBy: "user",
      });
    } catch {
      // DEV 模式
    }
    useHomeStore
      .getState()
      .setProposalFeedback(proposal.proposal_id, {
        type: "success",
        message: "已编辑并加入",
      });
    useHomeStore.getState().setProposalEditActive(null);
  }

  async function handleReject() {
    try {
      await invoke("reject_task_proposal", {
        taskId: proposal.task_id,
        proposalId: proposal.proposal_id,
      });
    } catch {
      // DEV 模式
    }
    useHomeStore
      .getState()
      .setProposalFeedback(proposal.proposal_id, {
        type: "info",
        message: "已忽略",
      });
  }

  async function handleDefer() {
    try {
      await invoke("defer_task_proposal", {
        taskId: proposal.task_id,
        proposalId: proposal.proposal_id,
      });
    } catch {
      // DEV 模式
    }
    useHomeStore
      .getState()
      .setProposalFeedback(proposal.proposal_id, {
        type: "info",
        message: "已保存为材料",
      });
  }

  return (
    <div className="overflow-hidden rounded-xl border border-border bg-surface">
      {/* 头部 */}
      <div className="flex items-center justify-between border-b border-border-soft px-4 py-3">
        <span className="text-xs font-bold uppercase tracking-wider text-fg-tertiary">
          Task Proposal
        </span>
        {proposal.source_refs.length > 0 && (
          <div className="flex gap-1">
            {proposal.source_refs.slice(0, 3).map((ref, i) => (
              <span
                key={i}
                className="rounded-full bg-warm-100 px-2 py-0.5 text-[10px] text-warm-600"
              >
                {ref.length > 20 ? ref.slice(0, 20) + "…" : ref}
              </span>
            ))}
          </div>
        )}
      </div>

      {/* 正文 */}
      <div className="space-y-2 px-4 py-3">
        <div className="text-sm font-medium text-fg">
          {proposal.proposed_title}
        </div>
        {proposal.proposed_next_step && (
          <div className="text-sm text-fg-secondary">
            {proposal.proposed_next_step}
          </div>
        )}
        {proposal.missing_questions.length > 0 && (
          <div>
            <span className="text-xs font-medium text-fg-tertiary">
              需确认:
            </span>
            <ul className="mt-1 list-inside list-disc space-y-0.5">
              {proposal.missing_questions.map((q, i) => (
                <li key={i} className="text-xs text-fg-secondary">
                  {q}
                </li>
              ))}
            </ul>
          </div>
        )}
      </div>

      {/* 反馈横幅 */}
      {feedback && (
        <div
          className={[
            "px-4 py-2 text-xs font-medium",
            feedback.type === "success"
              ? "bg-green-50 text-green-700"
              : "bg-blue-50 text-blue-700",
          ].join(" ")}
        >
          {feedback.message}
        </div>
      )}

      {/* 编辑区域 */}
      {isEditing && !feedback && (
        <div className="border-t border-border-soft bg-warm-50 px-4 py-3">
          <textarea
            value={editText}
            onChange={(e) => setEditText(e.target.value)}
            placeholder="编辑提案内容..."
            className="w-full rounded-lg border border-border bg-white px-3 py-2 text-sm text-fg placeholder:text-fg-muted focus:border-primary focus:outline-none"
            rows={3}
          />
          <div className="mt-2 flex gap-2">
            <button
              onClick={handleEditAccept}
              className="rounded-lg bg-primary px-3 py-1.5 text-xs font-medium text-white hover:bg-primary-hover"
            >
              确认加入
            </button>
            <button
              onClick={() =>
                useHomeStore.getState().setProposalEditActive(null)
              }
              className="rounded-lg border border-border bg-white px-3 py-1.5 text-xs font-medium text-fg-secondary hover:bg-warm-100"
            >
              取消
            </button>
          </div>
        </div>
      )}

      {/* 操作按钮 */}
      {!isEditing && !feedback && (
        <div className="flex gap-2 border-t border-border-soft bg-warm-50 px-4 py-3">
          <button
            onClick={handleAccept}
            className="rounded-lg bg-primary px-3 py-1.5 text-xs font-medium text-white hover:bg-primary-hover"
          >
            加入当前任务
          </button>
          <button
            onClick={() => {
              setEditText(proposal.proposed_next_step || "");
              useHomeStore
                .getState()
                .setProposalEditActive(proposal.proposal_id);
            }}
            className="rounded-lg border border-border bg-white px-3 py-1.5 text-xs font-medium text-fg-secondary hover:bg-warm-100"
          >
            编辑后加入
          </button>
          <button
            onClick={handleReject}
            className="rounded-lg border border-border bg-white px-3 py-1.5 text-xs font-medium text-fg-tertiary hover:bg-warm-100"
          >
            忽略
          </button>
          <button
            onClick={handleDefer}
            className="rounded-lg border border-border bg-white px-3 py-1.5 text-xs font-medium text-fg-tertiary hover:bg-warm-100"
          >
            稍后处理
          </button>
        </div>
      )}
    </div>
  );
}
