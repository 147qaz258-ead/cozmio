import type { ReactElement } from "react";
import { useRef, useEffect, useCallback, useMemo, useState } from "react";
import { SendHorizontal } from "lucide-react";
import { useChatStore, type ChatMessage } from "@/stores";
import {
  ASSISTANT_SLASH_COMMANDS,
  filterAssistantSlashCommands,
  type AssistantSlashCommand,
} from "./assistantSlashCommands";

type SlashCommandOutcome =
  | { readonly kind: "handled" }
  | { readonly kind: "submit"; readonly text: string; readonly displayText?: string };

/**
 * Props for the ChatInput component.
 */
interface ChatInputProps {
  /** Placeholder text when input is empty. */
  readonly placeholder?: string;
  /** Whether the input is disabled (e.g., while streaming). */
  readonly disabled?: boolean;
  /** Called when the user submits a message. */
  readonly onSubmit?: (text: string) => void;
  /** Called before normal submit when the draft starts with a slash. */
  readonly onSlashCommand?: (
    text: string,
  ) => SlashCommandOutcome | Promise<SlashCommandOutcome>;
}

/**
 * Generate a unique ID for a new message.
 * Uses crypto.randomUUID when available, falls back to timestamp-based.
 */
function generateId(): string {
  if (typeof crypto !== "undefined" && crypto.randomUUID) {
    return crypto.randomUUID();
  }
  return `msg-${Date.now()}-${Math.random().toString(36).slice(2, 9)}`;
}

/**
 * ChatInput provides a text input area for composing messages.
 *
 * Features:
 * - Auto-growing textarea that expands up to a max height
 * - Enter to submit (Shift+Enter for newline)
 * - Submit button with send icon
 * - Auto-scroll after submission
 * - Disabled state while streaming
 */
function ChatInput({
  placeholder = "询问你看到的屏幕内容...",
  disabled = false,
  onSubmit,
  onSlashCommand,
}: ChatInputProps): ReactElement {
  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const isStreaming = useChatStore((s) => s.isStreaming);
  const addMessage = useChatStore((s) => s.addMessage);
  const isDisabled = disabled || isStreaming;
  const [draft, setDraft] = useState("");
  const [highlightedIndex, setHighlightedIndex] = useState(0);
  const slashQuery = useMemo(() => {
    if (!draft.startsWith("/")) return null;
    const firstLine = draft.split(/\r?\n/, 1)[0] ?? "";
    if (firstLine.includes(" ")) return null;
    return firstLine.slice(1);
  }, [draft]);
  const slashCommands = useMemo(
    () =>
      slashQuery === null
        ? ASSISTANT_SLASH_COMMANDS
        : filterAssistantSlashCommands(slashQuery),
    [slashQuery],
  );
  const showSlashMenu = slashQuery !== null && !isDisabled;

  /**
   * Auto-resize the textarea to fit content.
   */
  const autoResize = useCallback((): void => {
    const textarea = textareaRef.current;
    if (!textarea) return;

    // Reset height to auto to get the correct scrollHeight
    textarea.style.height = "auto";
    const maxHeight = 200;
    textarea.style.height = `${Math.min(textarea.scrollHeight, maxHeight)}px`;
  }, []);

  const setTextareaDraft = useCallback(
    (value: string): void => {
      setDraft(value);
      const textarea = textareaRef.current;
      if (textarea) {
        textarea.value = value;
      }
      requestAnimationFrame(autoResize);
    },
    [autoResize],
  );

  const clearTextarea = useCallback((): void => {
    setDraft("");
    const textarea = textareaRef.current;
    if (textarea) {
      textarea.value = "";
      textarea.style.height = "auto";
    }
  }, []);

  /**
   * Handle form submission.
   */
  const addUserMessage = useCallback(
    (text: string): void => {
      const userMessage: ChatMessage = {
        id: generateId(),
        role: "user",
        content: [{ type: "text", text }],
        timestamp: Date.now(),
      };

      addMessage(userMessage);
    },
    [addMessage],
  );

  const handleSubmit = useCallback(async (): Promise<void> => {
    const textarea = textareaRef.current;
    if (!textarea) return;

    const text = textarea.value.trim();
    if (!text || isDisabled) return;

    if (text.startsWith("/") && onSlashCommand) {
      const outcome = await onSlashCommand(text);
      if (outcome.kind === "handled") {
        clearTextarea();
        return;
      }
      addUserMessage(outcome.displayText ?? text);
      onSubmit?.(outcome.text);
      clearTextarea();
      return;
    }

    addUserMessage(text);
    onSubmit?.(text);
    clearTextarea();
  }, [addUserMessage, clearTextarea, isDisabled, onSlashCommand, onSubmit]);

  /**
   * Handle keyboard events.
   */
  const handleKeyDown = useCallback(
    (e: React.KeyboardEvent<HTMLTextAreaElement>): void => {
      if (showSlashMenu && slashCommands.length > 0) {
        if (e.key === "ArrowDown") {
          e.preventDefault();
          setHighlightedIndex((index) => (index + 1) % slashCommands.length);
          return;
        }
        if (e.key === "ArrowUp") {
          e.preventDefault();
          setHighlightedIndex(
            (index) => (index - 1 + slashCommands.length) % slashCommands.length,
          );
          return;
        }
        if (e.key === "Tab") {
          e.preventDefault();
          const selected = slashCommands[highlightedIndex] ?? slashCommands[0];
          setTextareaDraft(`/${selected.name} `);
          return;
        }
      }
      if (e.key === "Enter" && !e.shiftKey) {
        e.preventDefault();
        void handleSubmit();
      }
    },
    [
      handleSubmit,
      highlightedIndex,
      setTextareaDraft,
      showSlashMenu,
      slashCommands,
    ],
  );

  const handleInput = useCallback(
    (e: React.FormEvent<HTMLTextAreaElement>): void => {
      setDraft(e.currentTarget.value);
      setHighlightedIndex(0);
      autoResize();
    },
    [autoResize],
  );

  const handleCommandPick = useCallback(
    (command: AssistantSlashCommand): void => {
      setTextareaDraft(`/${command.name} `);
      textareaRef.current?.focus();
    },
    [setTextareaDraft],
  );

  /**
   * Focus the textarea on mount.
   */
  useEffect(() => {
    textareaRef.current?.focus();
  }, []);

  return (
    <div className="relative border-t border-border bg-surface px-4 py-3">
      {showSlashMenu && (
        <div className="absolute right-4 bottom-full left-4 z-20 mb-2 max-h-72 overflow-y-auto rounded-[var(--radius-md)] border border-border bg-surface shadow-lg">
          {slashCommands.length > 0 ? (
            slashCommands.map((command, index) => (
              <button
                key={command.name}
                type="button"
                className={`flex w-full items-center justify-between gap-3 px-3 py-2 text-left text-sm ${
                  index === highlightedIndex
                    ? "bg-primary/10 text-fg"
                    : "text-fg-secondary hover:bg-warm-100"
                }`}
                onMouseDown={(event) => {
                  event.preventDefault();
                  handleCommandPick(command);
                }}
              >
                <span className="min-w-0">
                  <span className="block font-medium text-fg">/{command.name}</span>
                  <span className="block truncate text-xs text-fg-tertiary">
                    {command.description}
                  </span>
                </span>
                <span className="shrink-0 text-[11px] text-fg-muted">
                  {command.mode === "local" ? "本地" : "发送"}
                </span>
              </button>
            ))
          ) : (
            <div className="px-3 py-2 text-sm text-fg-tertiary">
              没有匹配的斜杆指令
            </div>
          )}
        </div>
      )}
      <div className="flex items-end gap-2">
        <textarea
          ref={textareaRef}
          className="flex-1 resize-none rounded-[var(--radius-md)] border border-border bg-surface px-4 py-3 text-sm text-fg placeholder:text-fg-muted focus:border-primary focus:ring-2 focus:ring-primary/20 focus:outline-none disabled:cursor-not-allowed disabled:opacity-50"
          placeholder={placeholder}
          disabled={isDisabled}
          rows={1}
          onInput={handleInput}
          onKeyDown={handleKeyDown}
          aria-label="Chat message input"
        />
        <button
          type="button"
          className="flex h-10 w-10 shrink-0 items-center justify-center rounded-[var(--radius-sm)] bg-primary text-white transition-colors hover:bg-primary-hover disabled:cursor-not-allowed disabled:opacity-50"
          disabled={isDisabled}
          onClick={() => void handleSubmit()}
          aria-label="Send message"
        >
          <SendHorizontal className="h-4 w-4" />
        </button>
      </div>
      <div className="mt-1.5 flex items-center justify-between px-1">
        <span className="text-xs text-fg-tertiary">
          {isStreaming ? "正在思考..." : "Enter 发送，Shift+Enter 换行"}
        </span>
      </div>
    </div>
  );
}

export { ChatInput };
export type { SlashCommandOutcome };
