import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type MouseEvent as ReactMouseEvent,
  type PointerEvent as ReactPointerEvent,
} from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { EyeOff, Home, RefreshCw, RotateCcw, X } from "lucide-react";
import { clampPetMenuPoint, type PetMenuAction, type PetMenuPoint } from "./petMenu";
import {
  cozmioPixelBotAssets,
  getPetAssetFrame,
  normalizePetState,
  normalizePetSnapshot,
  offlinePetSnapshot,
  snapshotFromStateUpdate,
  type DesktopPetRuntimeConfig,
  type DesktopPetStateSnapshot,
  type RuntimeStateUpdate,
} from "./petAssets";

const DEFAULT_RUNTIME_CONFIG: DesktopPetRuntimeConfig = {
  opacity: 1,
  bubble_enabled: true,
  bubble_duration_ms: 2600,
  dock_enabled: true,
  dock_threshold_px: 24,
};

function warnDev(message: string, error: unknown): void {
  if (import.meta.env.DEV) {
    console.warn(message, error);
  }
}

export function usePetWindowRuntime() {
  const [snapshot, setSnapshot] = useState<DesktopPetStateSnapshot>(offlinePetSnapshot);
  const [bubble, setBubble] = useState<string | null>(
    offlinePetSnapshot.bubble ?? null,
  );
  const [menuPoint, setMenuPoint] = useState<PetMenuPoint | null>(null);
  const [dragging, setDragging] = useState(false);
  const [spriteReady, setSpriteReady] = useState(true);
  const [runtimeConfig, setRuntimeConfig] = useState<DesktopPetRuntimeConfig>(
    offlinePetSnapshot.config ?? DEFAULT_RUNTIME_CONFIG,
  );
  const bubbleTimerRef = useRef<ReturnType<typeof window.setTimeout> | null>(null);
  const persistTimerRef = useRef<ReturnType<typeof window.setTimeout> | null>(null);
  const lastBubbleKeyRef = useRef("");
  const runtimeConfigRef = useRef(runtimeConfig);

  const visualState = normalizePetState(snapshot.state);
  const frame = getPetAssetFrame(visualState);
  const statusLabel = snapshot.label || frame.label;
  const shellStyle = useMemo(
    () =>
      ({
        "--pet-status-color": frame.accent,
        "--pet-frame-duration": `${frame.durationMs}ms`,
        "--pet-window-opacity": runtimeConfig.opacity,
        "--pet-bubble-x": `${
          (cozmioPixelBotAssets.bubbleAnchor.x / cozmioPixelBotAssets.canvas.width) * 100
        }%`,
        "--pet-bubble-y": `${
          (cozmioPixelBotAssets.bubbleAnchor.y / cozmioPixelBotAssets.canvas.height) * 100
        }%`,
      }) as CSSProperties,
    [frame.accent, frame.durationMs, runtimeConfig.opacity],
  );

  const applySnapshot = useCallback((nextSnapshot: DesktopPetStateSnapshot) => {
    const normalized = normalizePetSnapshot(nextSnapshot);
    const activeConfig = normalized.config
      ? { ...runtimeConfigRef.current, ...normalized.config }
      : runtimeConfigRef.current;
    if (normalized.config) {
      runtimeConfigRef.current = activeConfig;
      setRuntimeConfig(activeConfig);
    }

    setSnapshot(normalized);

    const nextBubble = normalized.bubble?.trim() || null;
    const bubbleKey = `${normalized.state}:${nextBubble ?? ""}:${normalized.updated_at_ms ?? ""}`;
    if (!activeConfig.bubble_enabled || !nextBubble || bubbleKey === lastBubbleKeyRef.current) {
      if (!activeConfig.bubble_enabled) {
        setBubble(null);
      }
      return;
    }

    lastBubbleKeyRef.current = bubbleKey;
    setBubble(nextBubble);

    if (bubbleTimerRef.current) {
      window.clearTimeout(bubbleTimerRef.current);
    }
    bubbleTimerRef.current = window.setTimeout(() => {
      setBubble(null);
    }, activeConfig.bubble_duration_ms);
  }, []);

  const refreshPetState = useCallback(async () => {
    try {
      const nextSnapshot = await invoke<DesktopPetStateSnapshot>(
        "desktop_pet_get_state",
      );
      applySnapshot(nextSnapshot);
    } catch (error) {
      applySnapshot(offlinePetSnapshot);
      warnDev("[PetWindow] desktop_pet_get_state failed:", error);
    }
  }, [applySnapshot]);

  const persistPosition = useCallback((x: number, y: number) => {
    if (persistTimerRef.current) {
      window.clearTimeout(persistTimerRef.current);
    }

    persistTimerRef.current = window.setTimeout(() => {
      invoke("desktop_pet_persist_position", {
        x: Math.round(x),
        y: Math.round(y),
        dock: null,
      }).catch((error: unknown) => {
        warnDev("[PetWindow] desktop_pet_persist_position failed:", error);
      });
    }, 360);
  }, []);

  const persistCurrentPosition = useCallback(async () => {
    try {
      await invoke("desktop_pet_snap_position");
    } catch (error) {
      warnDev("[PetWindow] desktop_pet_snap_position failed:", error);
      try {
        const position = await getCurrentWindow().outerPosition();
        persistPosition(position.x, position.y);
      } catch (positionError) {
        warnDev("[PetWindow] outerPosition failed:", positionError);
      }
    }
  }, [persistPosition]);

  const openMainWindow = useCallback(async () => {
    try {
      await invoke("show_main_window");
      setMenuPoint(null);
    } catch (error) {
      warnDev("[PetWindow] show_main_window failed:", error);
    }
  }, []);

  const resetPosition = useCallback(async () => {
    try {
      await invoke("desktop_pet_reset_position");
      setMenuPoint(null);
    } catch (error) {
      warnDev("[PetWindow] desktop_pet_reset_position failed:", error);
    }
  }, []);

  const hidePet = useCallback(async () => {
    try {
      await invoke("desktop_pet_hide");
      setMenuPoint(null);
    } catch (error) {
      warnDev("[PetWindow] desktop_pet_hide failed:", error);
    }
  }, []);

  const menuActions = useMemo<PetMenuAction[]>(
    () => [
      { id: "open", label: "打开 Cozmio", icon: Home, run: openMainWindow },
      { id: "refresh", label: "刷新状态", icon: RefreshCw, run: refreshPetState },
      { id: "reset", label: "重置位置", icon: RotateCcw, run: resetPosition },
      { id: "hide", label: "隐藏桌宠", icon: EyeOff, run: hidePet },
      { id: "close", label: "关闭菜单", icon: X, run: () => setMenuPoint(null) },
    ],
    [hidePet, openMainWindow, refreshPetState, resetPosition],
  );

  const handleContextMenu = useCallback(
    (event: ReactMouseEvent<HTMLElement>) => {
      event.preventDefault();
      event.stopPropagation();
      setMenuPoint(clampPetMenuPoint(event.clientX, event.clientY));
    },
    [],
  );

  const handleDragStart = useCallback(
    async (event: ReactPointerEvent<HTMLElement>) => {
      if (event.button !== 0 || event.detail > 1) {
        return;
      }

      event.preventDefault();
      setMenuPoint(null);
      setDragging(true);

      try {
        await getCurrentWindow().startDragging();
      } catch (error) {
        warnDev("[PetWindow] startDragging failed:", error);
      } finally {
        window.setTimeout(() => {
          setDragging(false);
          void persistCurrentPosition();
        }, 160);
      }
    },
    [persistCurrentPosition],
  );

  useEffect(() => {
    document.documentElement.classList.add("cozmio-pet-window-surface");
    document.body.classList.add("cozmio-pet-window-surface");

    return () => {
      document.documentElement.classList.remove("cozmio-pet-window-surface");
      document.body.classList.remove("cozmio-pet-window-surface");
    };
  }, []);

  useEffect(() => {
    void refreshPetState();
    const intervalId = window.setInterval(() => {
      void refreshPetState();
    }, 4000);

    return () => {
      window.clearInterval(intervalId);
    };
  }, [refreshPetState]);

  useEffect(() => {
    let unlisten: UnlistenFn | undefined;
    let disposed = false;

    listen<RuntimeStateUpdate>("state-update", (event) => {
      applySnapshot(snapshotFromStateUpdate(event.payload));
    })
      .then((nextUnlisten) => {
        if (disposed) {
          nextUnlisten();
        } else {
          unlisten = nextUnlisten;
        }
      })
      .catch((error: unknown) => {
        warnDev("[PetWindow] state-update subscription failed:", error);
      });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [applySnapshot]);

  useEffect(() => {
    let unlisten: UnlistenFn | undefined;
    let disposed = false;

    getCurrentWindow()
      .onMoved((event) => {
        persistPosition(event.payload.x, event.payload.y);
      })
      .then((nextUnlisten) => {
        if (disposed) {
          nextUnlisten();
        } else {
          unlisten = nextUnlisten;
        }
      })
      .catch((error: unknown) => {
        warnDev("[PetWindow] onMoved subscription failed:", error);
      });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [persistPosition]);

  useEffect(() => {
    setSpriteReady(true);
  }, [frame.src]);

  useEffect(() => {
    function handleKeyDown(event: KeyboardEvent): void {
      if (event.key === "Escape") {
        setMenuPoint(null);
      }
    }

    window.addEventListener("keydown", handleKeyDown);
    return () => {
      window.removeEventListener("keydown", handleKeyDown);
      if (bubbleTimerRef.current) {
        window.clearTimeout(bubbleTimerRef.current);
      }
      if (persistTimerRef.current) {
        window.clearTimeout(persistTimerRef.current);
      }
    };
  }, []);

  return {
    bubble,
    dragging,
    frame,
    handleContextMenu,
    handleDragStart,
    menuActions,
    menuPoint,
    openMainWindow,
    setMenuPoint,
    setSpriteReady,
    shellStyle,
    spriteReady,
    statusLabel,
    visualState,
  };
}
