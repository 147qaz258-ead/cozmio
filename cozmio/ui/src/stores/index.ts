import { create } from "zustand";

/**
 * Navigation panel identifiers.
 * Mirrors the sidebar navigation from the existing HTML app.
 */
type PanelId =
  | "home"
  | "recall"
  | "office"
  | "market"
  | "device"
  | "wake"
  | "runtime"
  | "settings";

/**
 * Agent execution state.
 * Derived from the existing StatusPanel state machine.
 */
type AgentState =
  | "idle"
  | "monitoring"
  | "analyzing"
  | "confirm"
  | "executing"
  | "done"
  | "error"
  | "offline";

interface NavigationState {
  readonly activePanel: PanelId;
  readonly setActivePanel: (panel: PanelId) => void;
}

interface AgentStateStore {
  readonly agentState: AgentState;
  readonly setAgentState: (state: AgentState) => void;
}

interface ChatSessionSummary {
  readonly id: string;
  readonly backendSessionId: string | null;
  readonly title: string;
  readonly projectPath: string | null;
  readonly createdAt: number;
  readonly updatedAt: number;
  readonly messageCount: number;
}

interface ChatSessionStore {
  readonly activeSessionId: string | null;
  readonly sessions: readonly ChatSessionSummary[];
  readonly createSession: () => string;
  readonly setActiveSession: (sessionId: string) => void;
  readonly ensureActiveSession: () => string;
  readonly setBackendSessionId: (sessionId: string, backendSessionId: string) => void;
  readonly touchSession: (sessionId: string, title: string, messageCount: number) => void;
}

// ─── Chat Message Types ─────────────────────────────────────────────

/**
 * Discriminator for content blocks within a message.
 * Mirrors the Anthropic API content block types, simplified for Cozmio.
 */
type ContentBlockType = "text" | "tool_use" | "tool_result" | "thinking" | "api_error";

/**
 * A text content block — plain text from user or assistant.
 */
interface TextBlock {
  readonly type: "text";
  readonly text: string;
}

/**
 * A tool use content block — the assistant requesting a tool invocation.
 */
interface ToolUseBlock {
  readonly type: "tool_use";
  readonly id: string;
  readonly name: string;
  readonly input: Record<string, unknown>;
}

/**
 * A tool result content block — the output of a tool invocation.
 */
interface ToolResultBlock {
  readonly type: "tool_result";
  readonly toolUseId: string;
  readonly content: string;
  readonly isError: boolean;
}

/**
 * A thinking content block — extended thinking from the model.
 */
interface ThinkingBlock {
  readonly type: "thinking";
  readonly text: string;
}

/**
 * A model/API error block — transport/status/timeout evidence from provider
 * or Tauri invoke boundaries.
 */
interface ApiErrorBlock {
  readonly type: "api_error";
  readonly errorKind: string;
  readonly raw: string;
  readonly statusCode?: number;
  readonly endpoint?: string;
  readonly model?: string;
  readonly body?: string;
}

/**
 * Union of all content block types.
 */
type ContentBlock =
  | TextBlock
  | ToolUseBlock
  | ToolResultBlock
  | ThinkingBlock
  | ApiErrorBlock;

/**
 * Message role in the conversation.
 */
type MessageRole = "user" | "assistant" | "system";

/**
 * A single chat message containing one or more content blocks.
 * This replaces the flat `content: string` with structured content blocks
 * that can represent text, tool calls, tool results, and thinking.
 */
interface ChatMessage {
  readonly id: string;
  readonly role: MessageRole;
  readonly content: readonly ContentBlock[];
  readonly timestamp: number;
}

// ─── Chat State ─────────────────────────────────────────────────────

interface ChatState {
  readonly isStreaming: boolean;
  readonly setIsStreaming: (streaming: boolean) => void;
  readonly messages: readonly ChatMessage[];
  readonly messagesBySession: Readonly<Record<string, readonly ChatMessage[]>>;
  readonly addMessage: (message: ChatMessage) => void;
  readonly appendContentBlock: (messageId: string, block: ContentBlock) => void;
  readonly replaceMessageContent: (
    messageId: string,
    content: readonly ContentBlock[],
  ) => void;
  readonly loadSessionMessages: (sessionId: string) => void;
  readonly clearMessages: () => void;
}

/**
 * Global navigation store.
 */
const useNavigationStore = create<NavigationState>()((set) => ({
  activePanel: "home",
  setActivePanel: (panel) => set({ activePanel: panel }),
}));

/**
 * Agent state store.
 * Reflects the current execution state of the Recall agent.
 */
const useAgentStateStore = create<AgentStateStore>()((set) => ({
  agentState: "idle",
  setAgentState: (state) => set({ agentState: state }),
}));

function createLocalSessionSummary(): ChatSessionSummary {
  const now = Date.now();
  const activeProjectPath = useProjectStore.getState().activeProjectPath;
  return {
    id: `local-${now}-${Math.random().toString(36).slice(2, 8)}`,
    backendSessionId: null,
    title: "新任务",
    projectPath: activeProjectPath,
    createdAt: now,
    updatedAt: now,
    messageCount: 0,
  };
}

const useChatSessionStore = create<ChatSessionStore>()((set, get) => ({
  activeSessionId: null,
  sessions: [],
  createSession: () => {
    const session = createLocalSessionSummary();
    set((state) => ({
      activeSessionId: session.id,
      sessions: [session, ...state.sessions],
    }));
    return session.id;
  },
  setActiveSession: (sessionId) => {
    set((state) => ({
      activeSessionId: state.sessions.some((session) => session.id === sessionId)
        ? sessionId
        : state.activeSessionId,
    }));
  },
  ensureActiveSession: () => {
    const state = get();
    if (state.activeSessionId) {
      return state.activeSessionId;
    }
    return state.createSession();
  },
  setBackendSessionId: (sessionId, backendSessionId) => {
    set((state) => ({
      sessions: state.sessions.map((session) =>
        session.id === sessionId ? { ...session, backendSessionId } : session,
      ),
    }));
  },
  touchSession: (sessionId, title, messageCount) => {
    set((state) => ({
      sessions: state.sessions.map((session) =>
        session.id === sessionId
          ? { ...session, title, messageCount, updatedAt: Date.now() }
          : session,
      ),
    }));
  },
}));

/**
 * Chat conversation store.
 */
const useChatStore = create<ChatState>()((set) => ({
  isStreaming: false,
  setIsStreaming: (streaming) => set({ isStreaming: streaming }),
  messages: [],
  messagesBySession: {},
  addMessage: (message) =>
    set((state) => {
      const nextMessages = [...state.messages, message];
      const activeSessionId = useChatSessionStore.getState().activeSessionId;
      if (!activeSessionId) {
        return { messages: nextMessages };
      }
      return {
        messages: nextMessages,
        messagesBySession: {
          ...state.messagesBySession,
          [activeSessionId]: nextMessages,
        },
      };
    }),
  appendContentBlock: (messageId, block) =>
    set((state) => {
      const nextMessages = state.messages.map((msg) =>
        msg.id === messageId ? { ...msg, content: [...msg.content, block] } : msg,
      );
      const activeSessionId = useChatSessionStore.getState().activeSessionId;
      if (!activeSessionId) {
        return { messages: nextMessages };
      }
      return {
        messages: nextMessages,
        messagesBySession: {
          ...state.messagesBySession,
          [activeSessionId]: nextMessages,
        },
      };
    }),
  replaceMessageContent: (messageId, content) =>
    set((state) => {
      const nextMessages = state.messages.map((msg) =>
        msg.id === messageId ? { ...msg, content, timestamp: Date.now() } : msg,
      );
      const activeSessionId = useChatSessionStore.getState().activeSessionId;
      if (!activeSessionId) {
        return { messages: nextMessages };
      }
      return {
        messages: nextMessages,
        messagesBySession: {
          ...state.messagesBySession,
          [activeSessionId]: nextMessages,
        },
      };
    }),
  loadSessionMessages: (sessionId) =>
    set((state) => ({ messages: state.messagesBySession[sessionId] ?? [] })),
  clearMessages: () =>
    set((state) => {
      const activeSessionId = useChatSessionStore.getState().activeSessionId;
      if (!activeSessionId) {
        return { messages: [] };
      }
      return {
        messages: [],
        messagesBySession: {
          ...state.messagesBySession,
          [activeSessionId]: [],
        },
      };
    }),
}));

// ─── Project Types ──────────────────────────────────────────────────

interface Project {
  readonly path: string;
  readonly name: string;
  readonly lastOpenedAt: number;
  readonly isAccessible: boolean;
}

// ─── Project Store ──────────────────────────────────────────────────

interface ProjectState {
  readonly projects: ReadonlyMap<string, Project>;
  readonly activeProjectPath: string | null;
  readonly isLoading: boolean;
  readonly setProjects: (projects: readonly Project[]) => void;
  readonly setActiveProjectPath: (path: string | null) => void;
  readonly loadProjects: () => Promise<void>;
  readonly createProject: (path: string) => Promise<void>;
  readonly deleteProject: (path: string) => void;
  readonly setActiveProject: (path: string | null) => Promise<void>;
}

const useProjectStore = create<ProjectState>()((set, get) => ({
  projects: new Map(),
  activeProjectPath: null,
  isLoading: false,

  setProjects: (projects) => {
    const map = new Map<string, Project>();
    for (const p of projects) {
      map.set(p.path, p);
    }
    set({ projects: map });
  },

  setActiveProjectPath: (path) => {
    set({ activeProjectPath: path });
  },

  loadProjects: async () => {
    set({ isLoading: true });
    try {
      const { invoke } = await import("@tauri-apps/api/core");
      const list: Project[] = await invoke("list_projects");
      get().setProjects(list);
      const active: Project | null = await invoke("get_active_project");
      set({ activeProjectPath: active?.path ?? null, isLoading: false });
    } catch {
      // Backend not available — stay in free mode
      set({ isLoading: false });
    }
  },

  createProject: async (path) => {
    try {
      const { invoke } = await import("@tauri-apps/api/core");
      const entry: Project = await invoke("create_project", { path });
      const current = get().projects;
      const updated = new Map(current);
      updated.set(entry.path, entry);
      set({ projects: updated, activeProjectPath: entry.path });
    } catch (e) {
      console.error("Failed to create project:", e);
    }
  },

  deleteProject: (path) => {
    const current = get().projects;
    const updated = new Map(current);
    updated.delete(path);
    const isActive = get().activeProjectPath === path;
    set({
      projects: updated,
      activeProjectPath: isActive ? null : get().activeProjectPath,
    });
    // Fire-and-forget backend delete
    import("@tauri-apps/api/core").then(({ invoke }) => {
      invoke("delete_project", { path }).catch(() => {});
    });
  },

  setActiveProject: async (path) => {
    if (path === null) {
      set({ activeProjectPath: null });
      return;
    }
    try {
      const { invoke } = await import("@tauri-apps/api/core");
      const entry: Project = await invoke("set_active_project", { path });
      const current = get().projects;
      const updated = new Map(current);
      updated.set(entry.path, entry);
      set({ projects: updated, activeProjectPath: entry.path });
    } catch (e) {
      console.error("Failed to set active project:", e);
    }
  },
}));

export {
  useNavigationStore,
  useAgentStateStore,
  useChatStore,
  useChatSessionStore,
  useProjectStore,
};

export { useHomeStore } from "./homeStore";
export type {
  HomeState,
  HomeActions,
  WindowInfo,
  RuntimeSignal,
  PendingConfirmation,
  CurrentTask,
  RelayExecution,
  LastJudgment,
  RunGuide,
  MemoryDebug,
  TaskProposal,
  ProposalFeedback,
} from "./homeStore";

export type {
  PanelId,
  AgentState,
  ChatMessage,
  ContentBlock,
  ContentBlockType,
  MessageRole,
  NavigationState,
  AgentStateStore,
  ChatSessionSummary,
  ChatSessionStore,
  ChatState,
  TextBlock,
  ToolUseBlock,
  ToolResultBlock,
  ThinkingBlock,
  ApiErrorBlock,
  Project,
  ProjectState,
};
