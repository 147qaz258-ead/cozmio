/**
 * SettingsPanel — 设置页面
 *
 * 从 Settings.js 完整翻译：
 * 4 Tab(通用/模型/记忆/显示) + 品牌Hero + 更新管理 + 模型配置(Ollama/云端) +
 * Screenpipe配置 + 显示模式选择 + 保存/重置 + Tauri集成
 */

import { useState, useEffect, useCallback, useRef } from "react";
import { useTauriInvoke } from "@/hooks/useTauriEvents";
import { BrandMark } from "@/components/shared";
import { DesktopPetTab } from "./DesktopPetTab";
import {
  applyDesktopPetToRuntimeConfig,
  defaultDesktopPetSettings,
  settingsFromDesktopPetConfig,
  type DesktopPetSettings,
} from "./desktopPetSettings";
import {
  Save,
  RotateCcw,
  RefreshCw,
  ChevronDown,
  CheckCircle2,
  AlertTriangle,
  Info,
} from "lucide-react";

// ── 类型定义 ─────────────────────────────────────────────────

interface SettingsState {
  provider_type: string;
  ollama_url: string;
  model_name: string;
  model_timeout_secs: number;
  cloud_endpoint: string;
  cloud_api_key_env: string;
  cloud_model: string;
  text_model_timeout_secs: number;
  poll_interval_secs: number;
  memory_flywheel_enabled: boolean;
  memory_maintenance_mode: string;
  consolidation_model_name: string | null;
  screenpipe_enabled: boolean;
  screenpipe_base_url: string;
  screenpipe_content_type: string;
  screenpipe_import_limit: number;
  update_channel: string;
  thinking_display_mode: string;
  chat_display_mode: string;
  desktop_pet: DesktopPetSettings;
  last_check_at: string | null;
}

type SettingsTab = "general" | "model" | "memory" | "display" | "pet";
type SaveNotice = {
  tone: "success" | "warning" | "error";
  title: string;
  detail?: string;
} | null;

// ── 默认配置 ─────────────────────────────────────────────────

function defaultSettings(): SettingsState {
  return {
    provider_type: "ollama",
    ollama_url: "http://127.0.0.1:11434",
    model_name: "qwen3-vl:4b",
    model_timeout_secs: 600,
    cloud_endpoint: "",
    cloud_api_key_env: "",
    cloud_model: "",
    text_model_timeout_secs: 60,
    poll_interval_secs: 3,
    memory_flywheel_enabled: true,
    memory_maintenance_mode: "local",
    consolidation_model_name: null,
    screenpipe_enabled: true,
    screenpipe_base_url: "http://localhost:3030",
    screenpipe_content_type: "all",
    screenpipe_import_limit: 20,
    update_channel: "stable",
    thinking_display_mode: localStorage.getItem("cozmio_thinking_display_mode") || "dim",
    chat_display_mode: localStorage.getItem("cozmio_chat_display_mode") || "quiet",
    desktop_pet: defaultDesktopPetSettings(),
    last_check_at: null,
  };
}

// ── 组件 ─────────────────────────────────────────────────────

export function SettingsPanel() {
  const invoke = useTauriInvoke();
  const [activeTab, setActiveTab] = useState<SettingsTab>("general");
  const [settings, setSettings] = useState<SettingsState>(defaultSettings());
  const [appVersion, setAppVersion] = useState("v-");
  const [updateState, setUpdateState] = useState<{
    title: string;
    detail: string;
  } | null>(null);
  const [discoverStatus, setDiscoverStatus] = useState("");
  const [modelList, setModelList] = useState<string[]>([]);
  const [routeSnapshots, setRouteSnapshots] = useState<{
    recall: { status: string; detail: string };
    curator: { status: string; detail: string };
  }>({
    recall: { status: "pending", detail: "正在读取 route snapshot" },
    curator: { status: "pending", detail: "正在读取 route snapshot" },
  });
  const [configStatus, setConfigStatus] = useState("load: pending / save: pending");
  const [saving, setSaving] = useState(false);
  const [resettingPetPosition, setResettingPetPosition] = useState(false);
  const [saveNotice, setSaveNotice] = useState<SaveNotice>(null);
  const saveNoticeTimer = useRef<number | null>(null);

  const showSaveNotice = useCallback((notice: Exclude<SaveNotice, null>) => {
    if (saveNoticeTimer.current !== null) {
      window.clearTimeout(saveNoticeTimer.current);
    }
    setSaveNotice(notice);
    saveNoticeTimer.current = window.setTimeout(() => {
      setSaveNotice(null);
      saveNoticeTimer.current = null;
    }, notice.tone === "error" ? 6400 : 4200);
  }, []);

  useEffect(() => {
    return () => {
      if (saveNoticeTimer.current !== null) {
        window.clearTimeout(saveNoticeTimer.current);
      }
    };
  }, []);

  // 加载设置
  const loadSettings = useCallback(async () => {
    try {
      const rootConfig = await invoke<Record<string, unknown>, Record<string, unknown>>(
        "get_runtime_config",
        {}
      );
      const parsed = settingsFromRuntimeConfig(rootConfig);
      setSettings(parsed);

      try {
        const version = await invoke<string, Record<string, unknown>>("get_app_version", {});
        setAppVersion(`v${version}`);
      } catch { /* ignore */ }

      try {
        const updateState = await invoke<unknown, Record<string, unknown>>("get_update_state", {});
        setUpdateState(describeUpdateState(updateState));
      } catch { /* ignore */ }

      try {
        const [recall, curator] = await Promise.all([
          invoke<Record<string, unknown>, Record<string, unknown>>(
            "get_agent_route_snapshot",
            { agentKey: "recall_agent" }
          ),
          invoke<Record<string, unknown>, Record<string, unknown>>(
            "get_agent_route_snapshot",
            { agentKey: "memory_curator" }
          ),
        ]);
        setRouteSnapshots({
          recall: renderRouteSnapshot(recall),
          curator: renderRouteSnapshot(curator),
        });
      } catch { /* ignore */ }

      setConfigStatus("load: loaded / save: pending");
    } catch {
      setConfigStatus("load: error / save: pending");
    }
  }, [invoke]);

  useEffect(() => {
    loadSettings();
  }, [loadSettings]);

  // 保存设置
  async function saveSettings() {
    setSaving(true);
    try {
      const rootConfig = await invoke<Record<string, unknown>, Record<string, unknown>>(
        "get_runtime_config",
        {}
      );
      const runtimeConfig = applySettingsToRuntimeConfig(rootConfig, settings);
      await invoke("save_runtime_config", { config: runtimeConfig });
      localStorage.setItem("cozmio_thinking_display_mode", settings.thinking_display_mode);
      localStorage.setItem("cozmio_chat_display_mode", settings.chat_display_mode);
      try {
        await invoke("desktop_pet_sync_from_config", {});
      } catch (err) {
        setConfigStatus("load: loaded / save: saved / pet: sync error");
        showSaveNotice({
          tone: "warning",
          title: "设置已保存",
          detail: `桌宠同步失败：${err}`,
        });
        return;
      }
      setConfigStatus("load: loaded / save: saved");
      showSaveNotice({
        tone: "success",
        title: "设置已保存",
        detail: "已写入 cozmio.json，并刷新运行时配置。",
      });
    } catch (err) {
      setConfigStatus("load: loaded / save: error");
      showSaveNotice({
        tone: "error",
        title: "设置保存失败",
        detail: String(err),
      });
    } finally {
      setSaving(false);
    }
  }

  // 发现模型
  async function discoverModels() {
    setDiscoverStatus("正在刷新模型列表...");
    try {
      const models = await invoke<string[], Record<string, unknown>>("list_models", {});
      if (models && models.length > 0) {
        setModelList(models);
        setDiscoverStatus(`找到 ${models.length} 个模型`);
        if (!settings.model_name && models[0]) {
          updateField("model_name", models[0]);
        }
      } else {
        setDiscoverStatus("未找到模型");
      }
    } catch (err) {
      setDiscoverStatus(`刷新失败：${err}`);
    }
  }

  function updateField<K extends keyof SettingsState>(
    key: K,
    value: SettingsState[K]
  ) {
    setSettings((prev) => ({ ...prev, [key]: value }));
  }

  async function resetDesktopPetPosition() {
    setResettingPetPosition(true);
    try {
      await invoke("desktop_pet_reset_position", {});
      setConfigStatus("load: loaded / save: pet position reset");
    } catch (err) {
      showSaveNotice({
        tone: "error",
        title: "桌宠位置重置失败",
        detail: String(err),
      });
    } finally {
      setResettingPetPosition(false);
    }
  }

  // ── Tab 定义 ─────────────────────────────────────────────

  const TABS: { key: SettingsTab; label: string }[] = [
    { key: "general", label: "通用" },
    { key: "model", label: "模型" },
    { key: "memory", label: "记忆" },
    { key: "display", label: "显示" },
    { key: "pet", label: "桌宠" },
  ];

  function SettingsActions() {
    return (
      <div className="flex shrink-0 justify-end gap-2">
        <button
          onClick={loadSettings}
          className="flex items-center gap-1.5 rounded-lg border border-border bg-surface px-3 py-1.5 text-xs font-medium text-fg-secondary hover:bg-warm-200"
        >
          <RotateCcw className="h-4 w-4" />
          重置
        </button>
        <button
          onClick={saveSettings}
          disabled={saving}
          className="flex items-center gap-1.5 rounded-lg bg-primary px-3 py-1.5 text-xs font-medium text-white hover:bg-primary-hover disabled:opacity-50"
        >
          <Save className="h-4 w-4" />
          保存
        </button>
      </div>
    );
  }

  return (
    <div className="flex h-full flex-col overflow-hidden">
      {/* 头部 */}
      <div className="flex items-start justify-between gap-4 border-b border-border-soft px-6 py-4">
        <div className="min-w-0">
          <h2 className="text-lg font-semibold text-fg">设置</h2>
          <p className="text-xs text-fg-muted">{configStatus}</p>
        </div>
        <SettingsActions />
      </div>

      {/* Tab 导航 */}
      <div className="border-b border-border-soft px-6">
        <div className="flex gap-1">
          {TABS.map((tab) => (
            <button
              key={tab.key}
              onClick={() => setActiveTab(tab.key)}
              className={`border-b-2 px-4 py-2.5 text-sm font-medium transition-colors ${
                activeTab === tab.key
                  ? "border-primary text-primary"
                  : "border-transparent text-fg-secondary hover:text-fg"
              }`}
            >
              {tab.label}
            </button>
          ))}
        </div>
      </div>

      {/* 内容 */}
      <div className="min-h-0 flex-1 overflow-y-auto px-6 py-5">
        {activeTab === "general" && <GeneralTab />}
        {activeTab === "model" && <ModelTab />}
        {activeTab === "memory" && <MemoryTab />}
        {activeTab === "display" && <DisplayTab />}
        {activeTab === "pet" && (
          <DesktopPetTab
            value={settings.desktop_pet}
            onChange={(desktopPet) => updateField("desktop_pet", desktopPet)}
            onResetPosition={resetDesktopPetPosition}
            resetDisabled={resettingPetPosition}
          />
        )}
      </div>

      {/* 保存/重置按钮 */}
      <div className="border-t border-border-soft px-6 py-3">
        <SettingsActions />
      </div>
      <SettingsSaveToast notice={saveNotice} />
    </div>
  );

  // ── 通用 Tab ─────────────────────────────────────────────

  function GeneralTab() {
    return (
      <div className="space-y-6">
        {/* 品牌 Hero */}
        <div className="flex items-start gap-5 rounded-xl border border-border bg-surface p-5">
          <div className="flex h-20 w-20 items-center justify-center rounded-xl bg-warm-50">
            <BrandMark size={64} />
          </div>
          <div>
            <div className="text-[10px] font-bold uppercase tracking-widest text-fg-tertiary">
              桌面应用标识
            </div>
            <div className="mt-1 text-lg font-bold text-fg">Cozmio</div>
            <p className="text-sm text-fg-secondary">
              主动智能体桌面端 · 观察 / 记忆 / 执行 / 分发
            </p>
            <div className="mt-2 flex gap-3 text-xs text-fg-muted">
              <span>图标预览</span>
              <span>设置页品牌区</span>
              <span>{appVersion}</span>
            </div>
          </div>
        </div>

        {/* 更新状态 */}
        <div className="grid gap-3 sm:grid-cols-2">
          {[
            { title: "更新状态", value: updateState?.title || "正在读取...", detail: updateState?.detail || "等待更新状态同步" },
            { title: "更新通道", value: settings.update_channel, detail: "未接入 root config，当前只读" },
            { title: "当前版本", value: appVersion, detail: "来自应用内置版本号" },
            { title: "最近检查", value: settings.last_check_at || "未检查", detail: "记录在本地配置里" },
          ].map((card) => (
            <div key={card.title} className="rounded-xl border border-border bg-surface p-4">
              <div className="text-xs font-semibold text-warm-700">{card.title}</div>
              <div className="mt-1 text-sm font-medium text-fg">{card.value}</div>
              <div className="text-[11px] text-fg-tertiary">{card.detail}</div>
            </div>
          ))}
        </div>

        {/* 更新操作 */}
        <div className="flex gap-2">
          <button
            onClick={async () => {
              try {
                const hasUpdate = await invoke<unknown, Record<string, unknown>>("check_for_updates", {});
                setUpdateState(
                  hasUpdate
                    ? { title: "已触发更新安装流程", detail: "安装完成后会进入待重启状态" }
                    : { title: "当前已是最新版本", detail: "未发现可安装更新" }
                );
                loadSettings();
              } catch (err) {
                setUpdateState({ title: "更新检查失败", detail: String(err) });
              }
            }}
            className="rounded-lg bg-primary px-3 py-1.5 text-xs font-medium text-white hover:bg-primary-hover"
          >
            检查更新
          </button>
          <button
            onClick={async () => {
              try { await invoke("restart_application", {}); } catch (err) { alert(`重启失败：${err}`); }
            }}
            className="rounded-lg border border-border bg-surface px-3 py-1.5 text-xs font-medium text-fg-secondary hover:bg-warm-200"
          >
            重启安装
          </button>
          <button
            onClick={async () => {
              try { await invoke("dismiss_update_reminder", {}); loadSettings(); } catch { /* ignore */ }
            }}
            className="rounded-lg border border-border bg-surface px-3 py-1.5 text-xs font-medium text-fg-secondary hover:bg-warm-200"
          >
            稍后
          </button>
        </div>

        {/* 观察间隔 */}
        <div>
          <label className="mb-1 block text-xs font-medium text-fg">
            观察间隔
          </label>
          <div className="flex items-center gap-2">
            <input
              type="number"
              min={1}
              max={60}
              value={settings.poll_interval_secs}
              onChange={(e) => updateField("poll_interval_secs", Number(e.target.value))}
              className="w-24 rounded-lg border border-border bg-surface px-3 py-1.5 text-sm text-fg outline-none focus:border-primary"
            />
            <span className="text-xs text-fg-tertiary">秒</span>
          </div>
        </div>
      </div>
    );
  }

  // ── 模型 Tab ─────────────────────────────────────────────

  function ModelTab() {
    const modelWarnings = getModelConfigWarnings(settings);

    return (
      <div className="mx-auto max-w-5xl space-y-6">
        {/* 模型来源 */}
        <div>
          <label className="mb-1 block text-xs font-medium text-fg">
            模型来源
          </label>
          <select
            value={settings.provider_type}
            onChange={(e) => updateField("provider_type", e.target.value)}
            className="w-full rounded-lg border border-border bg-surface px-3 py-1.5 text-sm text-fg outline-none focus:border-primary"
          >
            <option value="ollama">本地 Ollama</option>
            <option value="openai_compatible">云端 API</option>
          </select>
        </div>

        {/* Ollama 配置 */}
        {settings.provider_type === "ollama" && (
          <div className="space-y-4">
            <div>
              <label className="mb-1 block text-xs font-medium text-fg">Ollama 地址</label>
              <input
                type="text"
                value={settings.ollama_url}
                onChange={(e) => updateField("ollama_url", e.target.value)}
                placeholder="http://localhost:11434"
                className="w-full rounded-lg border border-border bg-surface px-3 py-1.5 text-sm text-fg outline-none focus:border-primary"
              />
            </div>
            <div>
              <label className="mb-1 block text-xs font-medium text-fg">模型名称</label>
              <div className="flex gap-2">
                <select
                  value={settings.model_name}
                  onChange={(e) => updateField("model_name", e.target.value)}
                  className="flex-1 rounded-lg border border-border bg-surface px-3 py-1.5 text-sm text-fg outline-none focus:border-primary"
                >
                  <option value="">选择模型</option>
                  {modelList.map((m) => (
                    <option key={m} value={m}>{m}</option>
                  ))}
                  {!modelList.includes(settings.model_name) && settings.model_name && (
                    <option value={settings.model_name}>{settings.model_name}（已保存）</option>
                  )}
                </select>
                <button
                  onClick={discoverModels}
                  className="rounded-lg border border-border bg-surface px-3 py-1.5 text-xs font-medium text-fg-secondary hover:bg-warm-200"
                >
                  <RefreshCw className="mr-1 h-3 w-3" />
                  刷新
                </button>
              </div>
              {discoverStatus && (
                <div className="mt-1 text-[11px] text-fg-muted">{discoverStatus}</div>
              )}
            </div>
            <div>
              <label className="mb-1 block text-xs font-medium text-fg">超时（秒）</label>
              <input
                type="number"
                min={10}
                max={1800}
                value={settings.model_timeout_secs}
                onChange={(e) => updateField("model_timeout_secs", Number(e.target.value))}
                className="w-full rounded-lg border border-border bg-surface px-3 py-1.5 text-sm text-fg outline-none focus:border-primary"
              />
            </div>
          </div>
        )}

        {/* 云端 API 配置 */}
        {settings.provider_type === "openai_compatible" && (
          <div className="space-y-4">
            <div>
              <label className="mb-1 block text-xs font-medium text-fg">API 地址</label>
              <input
                type="text"
                value={settings.cloud_endpoint}
                onChange={(e) => updateField("cloud_endpoint", e.target.value)}
                placeholder="https://api.openai.com"
                className="w-full rounded-lg border border-border bg-surface px-3 py-1.5 text-sm text-fg outline-none focus:border-primary"
              />
            </div>
            <div>
              <label className="mb-1 block text-xs font-medium text-fg">API Key 环境变量</label>
              <input
                type="text"
                value={settings.cloud_api_key_env}
                onChange={(e) => updateField("cloud_api_key_env", e.target.value)}
                placeholder="OPENAI_API_KEY，本地反代可留空"
                className="w-full rounded-lg border border-border bg-surface px-3 py-1.5 text-sm text-fg outline-none focus:border-primary"
              />
              <p className="mt-1 text-[11px] text-fg-muted">
                远端服务填写环境变量名；本地反代无鉴权时可留空，不保存密钥明文。
              </p>
            </div>
            {modelWarnings.length > 0 && (
              <div className="rounded-lg border border-warning/35 bg-warning/10 px-3 py-2">
                <div className="flex items-center gap-2 text-xs font-semibold text-warm-800">
                  <AlertTriangle className="h-3.5 w-3.5 text-warning" />
                  配置检查
                </div>
                <div className="mt-1 space-y-1 text-[11px] leading-5 text-fg-secondary">
                  {modelWarnings.map((warning) => (
                    <div key={warning}>{warning}</div>
                  ))}
                </div>
              </div>
            )}
            <div>
              <label className="mb-1 block text-xs font-medium text-fg">模型名称</label>
              <input
                type="text"
                value={settings.cloud_model}
                onChange={(e) => updateField("cloud_model", e.target.value)}
                placeholder="gpt-4o"
                className="w-full rounded-lg border border-border bg-surface px-3 py-1.5 text-sm text-fg outline-none focus:border-primary"
              />
            </div>
            <div>
              <label className="mb-1 block text-xs font-medium text-fg">超时（秒）</label>
              <input
                type="number"
                min={10}
                max={600}
                value={settings.text_model_timeout_secs}
                onChange={(e) => updateField("text_model_timeout_secs", Number(e.target.value))}
                className="w-full rounded-lg border border-border bg-surface px-3 py-1.5 text-sm text-fg outline-none focus:border-primary"
              />
            </div>
          </div>
        )}

        {/* Route Snapshot */}
        <details className="rounded-lg border border-border-soft bg-warm-50/60 px-4 py-3">
          <summary className="flex cursor-pointer list-none items-center gap-2 text-xs font-medium text-fg-secondary">
            <ChevronDown className="h-3.5 w-3.5" />
            运行路由诊断
          </summary>
          <div className="mt-3 grid gap-3 sm:grid-cols-2">
            {[
              { title: "Recall", ...routeSnapshots.recall },
              { title: "Memory Curator", ...routeSnapshots.curator },
            ].map((card) => (
              <div key={card.title} className="rounded-lg border border-border bg-surface p-3">
                <div className="text-xs font-semibold text-warm-700">{card.title}</div>
                <div className="mt-1 break-words text-sm font-medium text-fg">{card.status}</div>
                <div className="break-words text-[11px] text-fg-tertiary">{card.detail}</div>
              </div>
            ))}
          </div>
        </details>
      </div>
    );
  }

  // ── 记忆 Tab ─────────────────────────────────────────────

  function MemoryTab() {
    return (
      <div className="space-y-6">
        <div>
          <div className="text-sm font-semibold text-fg">记忆飞轮摘要</div>
          <p className="text-xs text-fg-tertiary">
            这里展示记忆相关的当前开关，详细管理仍在记忆页。
          </p>
        </div>

        <div className="grid gap-3 sm:grid-cols-3">
          {[
            {
              title: "飞轮状态",
              value: settings.memory_flywheel_enabled ? "已开启" : "已关闭",
              detail: "长期记忆整理是否启用",
            },
            {
              title: "维护模式",
              value: settings.memory_maintenance_mode,
              detail: "本地 / 云端 / 执行器",
            },
            {
              title: "Screenpipe",
              value: settings.screenpipe_enabled ? "已开启" : "已关闭",
              detail: "可选事实源接入状态",
            },
          ].map((card) => (
            <div key={card.title} className="rounded-xl border border-border bg-surface p-4">
              <div className="text-xs font-semibold text-warm-700">{card.title}</div>
              <div className="mt-1 text-sm font-medium text-fg">{card.value}</div>
              <div className="text-[11px] text-fg-tertiary">{card.detail}</div>
            </div>
          ))}
        </div>

        <label className="flex items-center gap-2">
          <input
            type="checkbox"
            checked={settings.screenpipe_enabled}
            onChange={(e) => updateField("screenpipe_enabled", e.target.checked)}
            className="h-4 w-4 rounded border-border text-primary focus:ring-primary"
          />
          <span className="text-sm text-fg">启用 Screenpipe 事实源</span>
        </label>

        <div>
          <label className="mb-1 block text-xs font-medium text-fg">Screenpipe 地址</label>
          <input
            type="text"
            value={settings.screenpipe_base_url}
            onChange={(e) => updateField("screenpipe_base_url", e.target.value)}
            placeholder="http://localhost:3030"
            className="w-full rounded-lg border border-border bg-surface px-3 py-1.5 text-sm text-fg outline-none focus:border-primary"
          />
        </div>

        <div>
          <label className="mb-1 block text-xs font-medium text-fg">内容类型</label>
          <select
            value={settings.screenpipe_content_type}
            onChange={(e) => updateField("screenpipe_content_type", e.target.value)}
            className="w-full rounded-lg border border-border bg-surface px-3 py-1.5 text-sm text-fg outline-none focus:border-primary"
          >
            <option value="all">all</option>
            <option value="ocr">ocr</option>
            <option value="audio">audio</option>
          </select>
        </div>

        <div>
          <label className="mb-1 block text-xs font-medium text-fg">导入上限</label>
          <input
            type="number"
            min={1}
            max={200}
            value={settings.screenpipe_import_limit}
            onChange={(e) => updateField("screenpipe_import_limit", Number(e.target.value))}
            className="w-full rounded-lg border border-border bg-surface px-3 py-1.5 text-sm text-fg outline-none focus:border-primary"
          />
        </div>
      </div>
    );
  }

  // ── 显示 Tab ─────────────────────────────────────────────

  function DisplayTab() {
    return (
      <div className="space-y-6">
        <div>
          <label className="mb-1 block text-xs font-medium text-fg">思考显示模式</label>
          <select
            value={settings.thinking_display_mode}
            onChange={(e) => updateField("thinking_display_mode", e.target.value)}
            className="w-full rounded-lg border border-border bg-surface px-3 py-1.5 text-sm text-fg outline-none focus:border-primary"
          >
            <option value="dim">视觉弱化（推荐）</option>
            <option value="fold">折叠</option>
            <option value="hide">隐藏</option>
            <option value="normal">正常显示</option>
          </select>
        </div>

        <div>
          <label className="mb-1 block text-xs font-medium text-fg">聊天显示模式</label>
          <select
            value={settings.chat_display_mode}
            onChange={(e) => updateField("chat_display_mode", e.target.value)}
            className="w-full rounded-lg border border-border bg-surface px-3 py-1.5 text-sm text-fg outline-none focus:border-primary"
          >
            <option value="quiet">简洁（推荐）</option>
            <option value="verbose">详细</option>
            <option value="debug">调试</option>
          </select>
        </div>

        {/* 外观预览 */}
        <div className="mt-4">
          <div className="text-sm font-semibold text-fg">外观预览</div>
          <p className="text-xs text-fg-tertiary">桌面端视觉风格。</p>
        </div>
        <div className="flex items-center gap-4 rounded-xl border border-border bg-surface p-4">
          <div className="flex h-14 w-14 items-center justify-center rounded-xl bg-warm-50">
            <BrandMark size={48} />
          </div>
          <div>
            <div className="text-sm font-medium text-fg">克制、干净、偏系统感</div>
            <p className="text-xs text-fg-tertiary">
              适合任务栏、设置页和安装包图标。
            </p>
          </div>
        </div>
      </div>
    );
  }
}

// ── 辅助函数 ─────────────────────────────────────────────────

function SettingsSaveToast({ notice }: { notice: SaveNotice }) {
  if (!notice) {
    return null;
  }

  const Icon = notice.tone === "success" ? CheckCircle2 : notice.tone === "warning" ? Info : AlertTriangle;
  const toneClass =
    notice.tone === "success"
      ? "border-success/35 bg-surface text-success"
      : notice.tone === "warning"
        ? "border-warning/35 bg-surface text-warning"
        : "border-danger/35 bg-surface text-danger";

  return (
    <div
      role="status"
      aria-live="polite"
      className={`fixed bottom-5 right-6 z-50 flex max-w-sm items-start gap-3 rounded-lg border px-4 py-3 shadow-lg ${toneClass}`}
    >
      <Icon className="mt-0.5 h-4 w-4 shrink-0" />
      <div className="min-w-0">
        <div className="text-sm font-semibold text-fg">{notice.title}</div>
        {notice.detail && (
          <div className="mt-0.5 break-words text-xs leading-5 text-fg-secondary">
            {notice.detail}
          </div>
        )}
      </div>
    </div>
  );
}

function getModelConfigWarnings(settings: SettingsState): string[] {
  if (settings.provider_type !== "openai_compatible") {
    return [];
  }

  const warnings: string[] = [];
  const endpoint = settings.cloud_endpoint.trim();
  const apiKeyEnv = settings.cloud_api_key_env.trim();

  if (/^https?:\/\/(localhost|127\.0\.0\.1):9876\/?$/i.test(endpoint)) {
    warnings.push("API 地址看起来是 Cozmio 工具服务地址，不是 OpenAI-compatible 模型服务地址。");
  }
  if (/^sk-[A-Za-z0-9_-]{12,}/.test(apiKeyEnv)) {
    warnings.push("API Key 环境变量里填的是密钥明文；远端服务请改填环境变量名，本地反代无鉴权时可留空。");
  }

  return warnings;
}

function settingsFromRuntimeConfig(
  rootConfig: Record<string, unknown> | null
): SettingsState {
  const config = rootConfig || {};
  const models = (config.models as Record<string, unknown>) || {};
  const providers = (models.providers as Record<string, Record<string, unknown>>) || {};
  const routes = (models.routes as Record<string, Record<string, unknown>>) || {};
  const screen = (config.screen as Record<string, unknown>) || {};
  const memory = (config.memory as Record<string, unknown>) || {};

  // 找到默认 route
  const defaultRouteKey = models.default_route as string || "local_vision";
  const defaultRoute = routes[defaultRouteKey] || {};
  const defaultProviderKey = defaultRoute.provider as string || "";
  const defaultProvider = providers[defaultProviderKey] || {};

  // 找 Ollama provider
  const ollamaProvider = Object.values(providers).find(
    (p) => p.provider_type === "ollama"
  ) || {};
  const ollamaRoute = Object.entries(routes).find(
    ([, route]) => providers[route.provider as string]?.provider_type === "ollama"
  )?.[1] || defaultRoute;

  // 找云端 provider
  const cloudProvider = Object.values(providers).find(
    (p) => p.provider_type === "openai_compatible"
  ) || {};
  const cloudRoute = Object.entries(routes).find(
    ([, route]) => providers[route.provider as string]?.provider_type === "openai_compatible"
  )?.[1] || {};

  return {
    provider_type: (defaultProvider.provider_type as string) || "ollama",
    ollama_url: (ollamaProvider.endpoint as string) || "http://127.0.0.1:11434",
    model_name: (ollamaRoute.model as string) || (defaultRoute.model as string) || "qwen3-vl:4b",
    model_timeout_secs: (ollamaRoute.timeout_secs as number) || (defaultRoute.timeout_secs as number) || 600,
    cloud_endpoint: (cloudProvider.endpoint as string) || "",
    cloud_api_key_env: (cloudProvider.api_key_env as string) || "",
    cloud_model: (cloudRoute.model as string) || "",
    text_model_timeout_secs: (cloudRoute.timeout_secs as number) || 60,
    poll_interval_secs: (screen.poll_interval_secs as number) || 3,
    memory_flywheel_enabled: memory.flywheel_enabled !== false,
    memory_maintenance_mode: (memory.maintenance_mode as string) || "local",
    consolidation_model_name: (memory.consolidation_model as string) || null,
    screenpipe_enabled: screen.enabled !== false,
    screenpipe_base_url: (screen.screenpipe_base_url as string) || "http://localhost:3030",
    screenpipe_content_type: (screen.screenpipe_content_type as string) || "all",
    screenpipe_import_limit: (screen.import_limit as number) || 20,
    update_channel: "stable",
    thinking_display_mode: localStorage.getItem("cozmio_thinking_display_mode") || "dim",
    chat_display_mode: localStorage.getItem("cozmio_chat_display_mode") || "quiet",
    desktop_pet: settingsFromDesktopPetConfig(config),
    last_check_at: null,
  };
}

function applySettingsToRuntimeConfig(
  rootConfig: Record<string, unknown>,
  settings: SettingsState
): Record<string, unknown> {
  const config = JSON.parse(JSON.stringify(rootConfig));
  const screen = { ...(config.screen as Record<string, unknown> || {}) };
  const memory = { ...(config.memory as Record<string, unknown> || {}) };
  const models = { ...(config.models as Record<string, unknown> || {}) };
  const providers = { ...(models.providers as Record<string, Record<string, unknown>> || {}) };
  const routes = { ...(models.routes as Record<string, Record<string, unknown>> || {}) };

  // 更新 Ollama provider
  const ollamaKey = Object.entries(providers).find(
    ([, p]) => p.provider_type === "ollama"
  )?.[0] || "local_ollama";
  providers[ollamaKey] = {
    ...(providers[ollamaKey] || {}),
    provider_type: "ollama",
    endpoint: settings.ollama_url || "http://127.0.0.1:11434",
    api_key_env: null,
  };

  routes.local_vision = {
    ...(routes.local_vision || {}),
    provider: ollamaKey,
    model: settings.model_name || "qwen3-vl:4b",
    timeout_secs: settings.model_timeout_secs || 600,
  };
  routes.local_text = {
    ...(routes.local_text || {}),
    provider: ollamaKey,
    model: settings.model_name || "qwen3-vl:4b",
    timeout_secs: settings.model_timeout_secs || 600,
  };

  if (settings.provider_type === "openai_compatible") {
    const cloudKey = Object.entries(providers).find(
      ([, p]) => p.provider_type === "openai_compatible"
    )?.[0] || "cloud";
    providers[cloudKey] = {
      ...(providers[cloudKey] || {}),
      provider_type: "openai_compatible",
      endpoint: settings.cloud_endpoint || "",
      api_key_env: settings.cloud_api_key_env.trim() || null,
    };
    routes.cloud_default = {
      ...(routes.cloud_default || {}),
      provider: cloudKey,
      model: settings.cloud_model || settings.model_name || "gpt-4o",
      timeout_secs: settings.text_model_timeout_secs || 600,
    };
    models.default_route = "cloud_default";
  } else {
    models.default_route = "local_vision";
  }

  screen.poll_interval_secs = settings.poll_interval_secs || 3;
  screen.enabled = settings.screenpipe_enabled !== false;
  screen.screenpipe_base_url = settings.screenpipe_base_url || "http://localhost:3030";
  screen.screenpipe_content_type = settings.screenpipe_content_type || "all";
  screen.import_limit = settings.screenpipe_import_limit || 20;

  memory.flywheel_enabled = settings.memory_flywheel_enabled !== false;
  memory.maintenance_mode = settings.memory_maintenance_mode || memory.maintenance_mode || "local";

  models.providers = providers;
  models.routes = routes;
  config.models = models;
  config.screen = screen;
  config.memory = memory;

  return applyDesktopPetToRuntimeConfig(config, settings.desktop_pet);
}

function describeUpdateState(updateState: unknown): {
  title: string;
  detail: string;
} {
  if (!updateState || updateState === "None") {
    return { title: "当前没有待处理更新", detail: "可以手动检查是否有新版本。" };
  }
  if (typeof updateState === "string") {
    if (updateState === "ReadyToRestart") {
      return { title: "已准备重启", detail: "更新包已就绪，重启即可完成。" };
    }
    return { title: "更新状态未知", detail: updateState };
  }
  const obj = updateState as Record<string, unknown>;
  if (obj.Pending) {
    return { title: `已安装 ${obj.Pending}`, detail: "等待重启后完成切换。" };
  }
  if (obj.ReadyToRestart) {
    return { title: "已准备重启", detail: "更新包已就绪，重启即可完成。" };
  }
  return { title: "更新状态未知", detail: "读取到了未识别的更新状态。" };
}

function renderRouteSnapshot(snapshot: Record<string, unknown>): {
  status: string;
  detail: string;
} {
  const status = snapshot.status || "red";
  const route = snapshot.route_key || "-";
  const statusText = `${routeStatusLabel(String(status))}: ${route}`;

  if (status === "green" || status === "amber") {
    const providerType = snapshot.provider_type || "-";
    const model = snapshot.model || "-";
    const timeout = snapshot.timeout_secs || "-";
    return {
      status: statusText,
      detail: `${providerType} · ${model} · ${timeout}s`,
    };
  }

  const firstDiagnostic = ((snapshot.diagnostics || []) as { message: string }[])[0];
  return {
    status: statusText,
    detail: firstDiagnostic?.message || "没有读取到可用路由",
  };
}

function routeStatusLabel(status: string): string {
  if (status === "green") {
    return "可用";
  }
  if (status === "amber") {
    return "可用但有回退";
  }
  if (status === "pending") {
    return "读取中";
  }
  return "不可用";
}
