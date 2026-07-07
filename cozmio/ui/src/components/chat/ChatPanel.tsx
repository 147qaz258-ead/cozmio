import type { ReactElement } from "react";
import { useCallback, useEffect, useRef } from "react";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
  useChatStore,
  useAgentStateStore,
  useChatSessionStore,
  type AgentState,
} from "@/stores";
import { MessageList } from "./MessageList";
import { ChatInput } from "./ChatInput";
import { RecallRightRail } from "./RecallRightRail";
import { AgentStatus } from "../agent/AgentStatus";
import { useTauriEvent, useRecallSession } from "@/hooks";
import {
  blocksFromRawChunks,
  blocksFromNoProgressTimeout,
  blocksFromUnknownError,
  makeClientId,
  titleFromText,
  type RawChunk,
} from "./chatRuntime";
import {
  assistantSlashHelpText,
  promptForAssistantSlashCommand,
  resolveAssistantSlashCommand,
} from "./assistantSlashCommands";
import type { SlashCommandOutcome } from "./ChatInput";

/**
 * Valid agent state values for Tauri event validation.
 */
const VALID_AGENT_STATES: readonly AgentState[] = [
  "idle",
  "monitoring",
  "analyzing",
  "confirm",
  "executing",
  "done",
  "error",
  "offline",
] as const;

/**
 * Payload for a Tauri event carrying agent state changes.
 */
interface AgentStatePayload {
  readonly state: string;
}

interface RecallProgressPayload {
  readonly kind: string;
  readonly data?: {
    readonly chunks?: readonly RawChunk[];
    readonly layer?: string;
    readonly message?: string;
    readonly reason?: string;
  };
}

const START_SESSION_TIMEOUT_MS = 35_000;
const RECALL_PROGRESS_TIMEOUT_MS = 75_000;

function hasErrorChunk(chunks: readonly RawChunk[]): boolean {
  return chunks.some((chunk) => chunk.kind === "error");
}

function progressErrorRaw(payload: RecallProgressPayload): string {
  const data = payload.data ?? {};
  return [
    `kind=${payload.kind}`,
    data.layer ? `layer=${data.layer}` : null,
    data.reason ? `reason=${data.reason}` : null,
    data.message ? `error=${data.message}` : null,
  ]
    .filter((line): line is string => line !== null)
    .join("\n");
}

function withTimeout<T>(
  promise: Promise<T>,
  timeoutMs: number,
  timeoutKind: string,
): Promise<T> {
  promise.catch(() => undefined);
  return new Promise<T>((resolve, reject) => {
    const timer = window.setTimeout(() => {
      reject(
        new Error(
          [`kind=${timeoutKind}`, `timeout_ms=${timeoutMs}`].join("\n"),
        ),
      );
    }, timeoutMs);
    promise.then(
      (value) => {
        window.clearTimeout(timer);
        resolve(value);
      },
      (error: unknown) => {
        window.clearTimeout(timer);
        reject(error);
      },
    );
  });
}

function withProgressWatchdog<T>(
  promise: Promise<T>,
  getLastProgressAt: () => number,
  timeoutMs: number,
  onTimeout: (elapsedMs: number) => void,
): Promise<T> {
  promise.catch(() => undefined);
  return new Promise<T>((resolve, reject) => {
    let settled = false;
    let interval = 0;
    const finish = (fn: () => void): void => {
      if (settled) return;
      settled = true;
      window.clearInterval(interval);
      fn();
    };
    interval = window.setInterval(() => {
      const elapsedMs = Date.now() - getLastProgressAt();
      if (elapsedMs < timeoutMs) return;
      finish(() => {
        onTimeout(elapsedMs);
        reject(
          new Error(
            [
              "kind=ui_no_progress_timeout",
              `timeout_ms=${timeoutMs}`,
              `elapsed_ms=${elapsedMs}`,
            ].join("\n"),
          ),
        );
      });
    }, 1000);
    promise.then(
      (value) => finish(() => resolve(value)),
      (error: unknown) => finish(() => reject(error)),
    );
  });
}

/**
 * ChatPanel provides the full chat interface for the Recall Agent.
 *
 * Composes MessageList and ChatInput with Tauri event bindings
 * to receive streaming responses and agent state updates.
 *
 * Architecture:
 * - User input -> ChatInput -> addMessage (user role) -> Tauri invoke
 * - Tauri event "recall_progress:<session_id>" -> replace pending assistant content
 * - Tauri event "agent-state-changed" -> setAgentState
 * - MessageList renders all messages with auto-scroll
 */
function ChatPanel(): ReactElement {
  const addMessage = useChatStore((s) => s.addMessage);
  const replaceMessageContent = useChatStore((s) => s.replaceMessageContent);
  const clearMessages = useChatStore((s) => s.clearMessages);
  const setIsStreaming = useChatStore((s) => s.setIsStreaming);
  const messages = useChatStore((s) => s.messages);
  const isStreaming = useChatStore((s) => s.isStreaming);
  const agentState = useAgentStateStore((s) => s.agentState);
  const setAgentState = useAgentStateStore((s) => s.setAgentState);
  const activeSessionId = useChatSessionStore((s) => s.activeSessionId);
  const createSession = useChatSessionStore((s) => s.createSession);
  const ensureActiveSession = useChatSessionStore((s) => s.ensureActiveSession);
  const setBackendSessionId = useChatSessionStore((s) => s.setBackendSessionId);
  const touchSession = useChatSessionStore((s) => s.touchSession);
  const recallSession = useRecallSession();
  const progressUnlistenRef = useRef<UnlistenFn | null>(null);

  useEffect(() => {
    return () => {
      progressUnlistenRef.current?.();
      progressUnlistenRef.current = null;
    };
  }, []);

  useEffect(() => {
    ensureActiveSession();
  }, [ensureActiveSession]);

  /**
   * Handle agent state changes from the Tauri backend.
   * Validates that the incoming state is a recognized AgentState value.
   */
  useTauriEvent<AgentStatePayload>(
    "agent-state-changed",
    useCallback(
      (payload) => {
        const validSet = new Set<string>(VALID_AGENT_STATES);
        if (validSet.has(payload.state)) {
          setAgentState(payload.state as AgentState);
        }
      },
      [setAgentState],
    ),
  );

  /**
   * Send user message to the Tauri backend.
   */
  const handleSubmit = useCallback(
    async (text: string): Promise<void> => {
      const localSessionId = activeSessionId ?? ensureActiveSession();
      const pendingAssistantId = makeClientId("assistant_pending");
      touchSession(localSessionId, titleFromText(text), messages.length + 1);
      setAgentState("analyzing");
      setIsStreaming(true);
      addMessage({
        id: pendingAssistantId,
        role: "assistant",
        content: [{ type: "text", text: "" }],
        timestamp: Date.now(),
      });
      let streamedChunks: RawChunk[] = [];
      let lastProgressAt = Date.now();
      let terminalFromProgress = false;
      try {
        const latestSession = useChatSessionStore
          .getState()
          .sessions.find((session) => session.id === localSessionId);
        const backendSessionId =
          latestSession?.backendSessionId ??
          (await withTimeout(
            recallSession.startSession(),
            START_SESSION_TIMEOUT_MS,
            "start_session_timeout",
          ));

        if (!latestSession?.backendSessionId) {
          setBackendSessionId(localSessionId, backendSessionId);
        }

        progressUnlistenRef.current?.();
        try {
          progressUnlistenRef.current = await listen<RecallProgressPayload>(
            `recall_progress:${backendSessionId}`,
            (event) => {
              lastProgressAt = Date.now();
              const payload = event.payload;
              const chunks = payload.data?.chunks ?? [];
              if (payload.kind === "raw_chunks" && chunks.length > 0) {
                streamedChunks = [...streamedChunks, ...chunks];
                replaceMessageContent(
                  pendingAssistantId,
                  blocksFromRawChunks(streamedChunks),
                );
                if (hasErrorChunk(chunks)) {
                  terminalFromProgress = true;
                  setAgentState("error");
                  setIsStreaming(false);
                }
                return;
              }
              if (payload.kind === "error") {
                terminalFromProgress = true;
                replaceMessageContent(
                  pendingAssistantId,
                  blocksFromUnknownError(progressErrorRaw(payload)),
                );
                setAgentState("error");
                setIsStreaming(false);
              }
            },
          );
        } catch (error: unknown) {
          if (import.meta.env.DEV) {
            console.warn("[ChatPanel] recall progress subscription failed:", error);
          }
        }

        const reply = await withProgressWatchdog(
          recallSession.sendMessage(backendSessionId, text, {
            requestId: makeClientId("req"),
            turnId: makeClientId("turn"),
            runId: makeClientId("run"),
          }),
          () => lastProgressAt,
          RECALL_PROGRESS_TIMEOUT_MS,
          (elapsedMs) => {
            terminalFromProgress = true;
            replaceMessageContent(
              pendingAssistantId,
              blocksFromNoProgressTimeout(RECALL_PROGRESS_TIMEOUT_MS, elapsedMs),
            );
            setAgentState("error");
            setIsStreaming(false);
          },
        );

        replaceMessageContent(pendingAssistantId, blocksFromRawChunks(reply.chunks));
        touchSession(localSessionId, titleFromText(text), messages.length + 2);
        setAgentState(reply.abstained ? "error" : "done");
        setIsStreaming(false);
      } catch (error: unknown) {
        if (!terminalFromProgress) {
          replaceMessageContent(pendingAssistantId, blocksFromUnknownError(error));
        }
        touchSession(localSessionId, titleFromText(text), messages.length + 2);
        setAgentState("error");
        setIsStreaming(false);
        if (import.meta.env.DEV) {
          console.warn("[ChatPanel] recall_send_message failed:", error);
        }
      } finally {
        progressUnlistenRef.current?.();
        progressUnlistenRef.current = null;
      }
    },
    [
      activeSessionId,
      addMessage,
      ensureActiveSession,
      messages.length,
      recallSession,
      replaceMessageContent,
      setAgentState,
      setBackendSessionId,
      setIsStreaming,
      touchSession,
    ],
  );

  const handleExampleSelect = useCallback(
    (text: string): void => {
      if (isStreaming) {
        return;
      }
      addMessage({
        id: makeClientId("user"),
        role: "user",
        content: [{ type: "text", text }],
        timestamp: Date.now(),
      });
      void handleSubmit(text);
    },
    [addMessage, handleSubmit, isStreaming],
  );

  const addSlashAssistantMessage = useCallback(
    (text: string): void => {
      addMessage({
        id: makeClientId("assistant_slash"),
        role: "assistant",
        content: [{ type: "text", text }],
        timestamp: Date.now(),
      });
    },
    [addMessage],
  );

  const handleSlashCommand = useCallback(
    async (text: string): Promise<SlashCommandOutcome> => {
      const slashCommand = resolveAssistantSlashCommand(text);
      if (!slashCommand) {
        return { kind: "submit", text };
      }

      if (slashCommand.kind === "runtime_fallthrough") {
        return { kind: "submit", text: slashCommand.text, displayText: text };
      }

      const { parsed } = slashCommand;
      if (slashCommand.kind === "prompt") {
        return {
          kind: "submit",
          text: promptForAssistantSlashCommand(parsed),
          displayText: text,
        };
      }

      switch (parsed.command.name) {
        case "clear":
          clearMessages();
          addSlashAssistantMessage("已清空当前聊天消息。");
          return { kind: "handled" };
        case "new":
          createSession();
          clearMessages();
          addSlashAssistantMessage("已开启新的本地聊天会话。");
          return { kind: "handled" };
        case "status":
          addSlashAssistantMessage(
            [
              "助理页状态",
              `agent_state: ${agentState}`,
              `streaming: ${isStreaming ? "true" : "false"}`,
              `active_session_id: ${activeSessionId ?? "none"}`,
              `message_count: ${messages.length}`,
            ].join("\n"),
          );
          return { kind: "handled" };
        case "help":
        default:
          addSlashAssistantMessage(assistantSlashHelpText());
          return { kind: "handled" };
      }
    },
    [
      activeSessionId,
      addSlashAssistantMessage,
      agentState,
      clearMessages,
      createSession,
      isStreaming,
      messages.length,
    ],
  );

  return (
    <div className="flex h-full overflow-hidden">
      <div className="flex min-w-0 flex-1 flex-col">
        {/* Header */}
        <div className="border-b border-border px-6 py-4">
          <div className="flex items-center justify-between gap-4">
            <div className="min-w-0">
              <h2 className="text-lg font-semibold text-fg">助理</h2>
              <p className="truncate text-sm text-fg-tertiary">
                询问屏幕历史、搜索信息、执行任务。
              </p>
            </div>
            <AgentStatus />
          </div>
        </div>

        {/* Message List */}
        <MessageList onExampleSelect={handleExampleSelect} />

        {/* Input */}
        <ChatInput onSubmit={handleSubmit} onSlashCommand={handleSlashCommand} />
      </div>

      <RecallRightRail
        agentState={agentState}
        isStreaming={isStreaming}
        messages={messages}
      />
    </div>
  );
}

export { ChatPanel };
