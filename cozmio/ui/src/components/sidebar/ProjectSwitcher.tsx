import type { ReactElement } from "react";
import { useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { useProjectStore } from "../../stores";
import { ChevronDown, FolderOpen, X, Folder } from "lucide-react";

export function ProjectSwitcher(): ReactElement {
  const activeProjectPath = useProjectStore((s) => s.activeProjectPath);
  const projects = useProjectStore((s) => s.projects);
  const createProject = useProjectStore((s) => s.createProject);
  const setActiveProject = useProjectStore((s) => s.setActiveProject);
  const [showList, setShowList] = useState(false);

  const activeProject = activeProjectPath ? projects.get(activeProjectPath) : null;
  const activeProjectName =
    activeProject?.name ??
    activeProjectPath?.split(/[\\/]/).filter(Boolean).pop() ??
    null;

  async function handleOpenProject() {
    const selected = await open({ directory: true, title: "选择项目目录" });
    if (selected && typeof selected === "string") {
      await createProject(selected);
      setShowList(false);
    }
  }

  function handleSelectProject(path: string) {
    setActiveProject(path);
    setShowList(false);
  }

  function handleFreeMode() {
    setActiveProject(null);
    setShowList(false);
  }

  // Sort projects by lastOpenedAt, take top 5
  const recentProjects = Array.from(projects.values())
    .sort((a, b) => b.lastOpenedAt - a.lastOpenedAt)
    .slice(0, 5);

  return (
    <div className="border-b border-border px-3 pb-2 pt-1">
      {activeProjectName && activeProjectPath ? (
        <div className="rounded-radius-sm bg-surface px-2 py-2">
          <div className="flex items-center gap-2">
            <Folder className="h-4 w-4 shrink-0 text-primary" />
            <button
              type="button"
              className="min-w-0 flex-1 text-left"
              onClick={() => setShowList(!showList)}
              title={activeProjectPath}
            >
              <div className="text-[10px] font-semibold uppercase text-fg-tertiary">
                当前项目
              </div>
              <div className="truncate text-sm font-medium text-fg">
                {activeProjectName}
              </div>
            </button>
            <ChevronDown className="h-3.5 w-3.5 shrink-0 text-fg-tertiary" />
            <button
              type="button"
              className="shrink-0 text-fg-tertiary hover:text-fg"
              onClick={handleFreeMode}
              title="切换到自由模式"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
          <div className="mt-1 truncate pl-6 text-[11px] text-fg-muted" title={activeProjectPath}>
            {activeProjectPath}
          </div>
        </div>
      ) : (
        <button
          type="button"
          className="flex w-full items-center gap-2 rounded-radius-sm px-2 py-1.5 text-sm text-fg-tertiary transition-colors hover:bg-warm-200 hover:text-fg"
          onClick={handleOpenProject}
        >
          <FolderOpen className="h-4 w-4" />
          <span>打开项目</span>
        </button>
      )}

      {(showList || (!activeProjectPath && recentProjects.length > 0)) && (
        <div className="mt-1 space-y-0.5">
          {recentProjects
            .filter((p) => p.path !== activeProjectPath)
            .map((project) => (
              <button
                key={project.path}
                type="button"
                className="flex w-full items-center gap-2 rounded-radius-sm px-2 py-1.5 text-left text-xs text-fg-secondary transition-colors hover:bg-warm-200 hover:text-fg"
                onClick={() => handleSelectProject(project.path)}
                title={project.path}
              >
                <Folder className="h-3.5 w-3.5 shrink-0" />
                <span className="truncate">{project.name}</span>
              </button>
            ))}
          <button
            type="button"
            className="flex w-full items-center gap-2 rounded-radius-sm px-2 py-1.5 text-xs text-fg-tertiary transition-colors hover:bg-warm-200 hover:text-fg"
            onClick={handleOpenProject}
          >
            <FolderOpen className="h-3.5 w-3.5" />
            <span>打开其他项目…</span>
          </button>
        </div>
      )}
    </div>
  );
}
