type AssistantSlashCommandMode = "local" | "prompt";

interface AssistantSlashCommand {
  readonly name: string;
  readonly aliases?: readonly string[];
  readonly description: string;
  readonly usage: string;
  readonly mode: AssistantSlashCommandMode;
}

interface ParsedAssistantSlashCommand {
  readonly command: AssistantSlashCommand;
  readonly commandName: string;
  readonly args: string;
}

type AssistantSlashResolution =
  | {
      readonly kind: "local";
      readonly parsed: ParsedAssistantSlashCommand;
    }
  | {
      readonly kind: "prompt";
      readonly parsed: ParsedAssistantSlashCommand;
    }
  | {
      readonly kind: "runtime_fallthrough";
      readonly text: string;
    };

const ASSISTANT_SLASH_COMMANDS: readonly AssistantSlashCommand[] = [
  {
    name: "help",
    aliases: ["?"],
    description: "显示助理页可用斜杆指令",
    usage: "/help",
    mode: "local",
  },
  {
    name: "clear",
    description: "清空当前聊天消息",
    usage: "/clear",
    mode: "local",
  },
  {
    name: "new",
    description: "开启一个新的本地聊天会话",
    usage: "/new",
    mode: "local",
  },
  {
    name: "status",
    description: "查看当前助理会话和运行状态",
    usage: "/status",
    mode: "local",
  },
  {
    name: "plan",
    description: "把后续内容作为计划请求发送给助理",
    usage: "/plan <任务>",
    mode: "prompt",
  },
  {
    name: "review",
    description: "把后续内容作为代码审查请求发送给助理",
    usage: "/review <范围或问题>",
    mode: "prompt",
  },
  {
    name: "compact",
    description: "请求助理压缩当前上下文",
    usage: "/compact [重点]",
    mode: "prompt",
  },
] as const;

const UNKNOWN_RUNTIME_SLASH_FIXTURES: readonly string[] = [
  "/agent-bench compare latest",
  "/skill-name with args",
  "/runtime-skill",
] as const;

function commandNames(command: AssistantSlashCommand): readonly string[] {
  return [command.name, ...(command.aliases ?? [])];
}

function parseAssistantSlashCommand(
  input: string,
): ParsedAssistantSlashCommand | null {
  const trimmed = input.trim();
  if (!trimmed.startsWith("/") || trimmed === "/") {
    return null;
  }

  const [rawName, ...rest] = trimmed.slice(1).split(/\s+/);
  const commandName = rawName.toLowerCase();
  const command = ASSISTANT_SLASH_COMMANDS.find((candidate) =>
    commandNames(candidate).some((name) => name.toLowerCase() === commandName),
  );

  if (!command) {
    return null;
  }

  return {
    command,
    commandName,
    args: rest.join(" ").trim(),
  };
}

function resolveAssistantSlashCommand(
  input: string,
): AssistantSlashResolution | null {
  const trimmed = input.trim();
  if (!trimmed.startsWith("/") || trimmed === "/") {
    return null;
  }

  const parsed = parseAssistantSlashCommand(trimmed);
  if (!parsed) {
    return {
      kind: "runtime_fallthrough",
      text: trimmed,
    };
  }

  return {
    kind: parsed.command.mode,
    parsed,
  };
}

function unknownRuntimeSlashBlockCount(
  inputs: readonly string[] = UNKNOWN_RUNTIME_SLASH_FIXTURES,
): number {
  return inputs.filter(
    (input) => resolveAssistantSlashCommand(input)?.kind !== "runtime_fallthrough",
  ).length;
}

function filterAssistantSlashCommands(query: string): readonly AssistantSlashCommand[] {
  const normalized = query.trim().replace(/^\//, "").toLowerCase();
  if (!normalized) {
    return ASSISTANT_SLASH_COMMANDS;
  }

  return ASSISTANT_SLASH_COMMANDS.filter((command) => {
    const haystack = [
      command.name,
      ...(command.aliases ?? []),
      command.description,
      command.usage,
    ]
      .join(" ")
      .toLowerCase();
    return haystack.includes(normalized);
  });
}

function promptForAssistantSlashCommand(
  parsed: ParsedAssistantSlashCommand,
): string {
  const target = parsed.args || "请基于当前上下文继续。";
  switch (parsed.command.name) {
    case "plan":
      return `请先制定一个简洁可执行的计划，暂时不要直接改代码。\n\n任务：${target}`;
    case "review":
      return `请以代码审查视角检查下面的范围或问题，优先指出 bug、风险、回归和缺失验证。\n\n范围：${target}`;
    case "compact":
      return `请压缩当前对话和项目上下文，保留下一步工作必需的信息。\n\n重点：${target}`;
    default:
      return target;
  }
}

function assistantSlashHelpText(): string {
  return ASSISTANT_SLASH_COMMANDS.map(
    (command) => `${command.usage} — ${command.description}`,
  ).join("\n");
}

export {
  ASSISTANT_SLASH_COMMANDS,
  assistantSlashHelpText,
  filterAssistantSlashCommands,
  parseAssistantSlashCommand,
  promptForAssistantSlashCommand,
  resolveAssistantSlashCommand,
  unknownRuntimeSlashBlockCount,
};

export type {
  AssistantSlashCommand,
  AssistantSlashResolution,
  ParsedAssistantSlashCommand,
};
