import { useEffect, useState } from 'react';

export function CommandPalette() {
  const [isOpen, setIsOpen] = useState(false);

  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key === 'k') {
        e.preventDefault();
        setIsOpen((prev) => !prev);
      }
      if (e.key === 'Escape') {
        setIsOpen(false);
      }
    };
    document.addEventListener('keydown', handleKeyDown);
    return () => document.removeEventListener('keydown', handleKeyDown);
  }, []);

  if (!isOpen) return null;

  return (
    <div
      className="command-palette-overlay"
      data-component="command-palette"
      role="dialog"
      aria-label="命令面板"
      style={{ display: 'flex', animation: 'fadeIn 0.15s ease-out' }}
      onClick={(e) => {
        if (e.target === e.currentTarget) setIsOpen(false);
      }}
    >
      <div className="command-palette">
        <div className="cmd-search">
          <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"><circle cx="11" cy="11" r="8"/><line x1="21" y1="21" x2="16.65" y2="16.65"/></svg>
          <input className="cmd-search-input" type="text" placeholder="搜索命令、对话或操作..." aria-label="搜索命令" autoFocus />
          <span className="cmd-search-kbd">ESC</span>
        </div>
        <div className="cmd-results">
          <div className="cmd-group-label">快速操作</div>
          <div className="cmd-item selected">
            <div className="cmd-item-icon">
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/><line x1="12" y1="8" x2="12" y2="14"/><line x1="9" y1="11" x2="15" y2="11"/></svg>
            </div>
            <div className="cmd-item-text">
              <div className="cmd-item-title">新建对话</div>
              <div className="cmd-item-desc">开始一个新的 Agent 对话</div>
            </div>
            <span className="cmd-item-shortcut">⌘N</span>
          </div>
          <div className="cmd-item">
            <div className="cmd-item-icon">
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"><polyline points="16 18 22 12 16 6"/><polyline points="8 6 2 12 8 18"/></svg>
            </div>
            <div className="cmd-item-text">
              <div className="cmd-item-title">粘贴代码片段</div>
              <div className="cmd-item-desc">从剪贴板导入代码并分析</div>
            </div>
            <span className="cmd-item-shortcut">⌘V</span>
          </div>
          <div className="cmd-item">
            <div className="cmd-item-icon">
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"><rect x="3" y="3" width="18" height="18" rx="2"/><line x1="9" y1="3" x2="9" y2="21"/></svg>
            </div>
            <div className="cmd-item-text">
              <div className="cmd-item-title">切换 Artifacts 面板</div>
              <div className="cmd-item-desc">显示或隐藏右侧预览面板</div>
            </div>
            <span className="cmd-item-shortcut">⌘.</span>
          </div>

          <div className="cmd-group-label">Agent 工具</div>
          <div className="cmd-item">
            <div className="cmd-item-icon">
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"><path d="M21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16z"/></svg>
            </div>
            <div className="cmd-item-text">
              <div className="cmd-item-title">运行终端命令</div>
              <div className="cmd-item-desc">在内置终端中执行 Shell 命令</div>
            </div>
            <span className="cmd-item-shortcut">⌘⇧T</span>
          </div>
          <div className="cmd-item">
            <div className="cmd-item-icon">
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"><circle cx="12" cy="12" r="3"/><path d="M12 1v2M12 21v2M4.22 4.22l1.42 1.42M18.36 18.36l1.42 1.42M1 12h2M21 12h2M4.22 19.78l1.42-1.42M18.36 5.64l1.42-1.42"/></svg>
            </div>
            <div className="cmd-item-text">
              <div className="cmd-item-title">切换模型</div>
              <div className="cmd-item-desc">在 Nexus-4、Nexus-4 Mini、Nexus-3.5 间切换</div>
            </div>
            <span className="cmd-item-shortcut">⌘⇧M</span>
          </div>
        </div>
        <div className="cmd-footer">
          <div className="cmd-footer-hints">
            <span className="cmd-footer-hint"><kbd>↑</kbd><kbd>↓</kbd> 导航</span>
            <span className="cmd-footer-hint"><kbd>↵</kbd> 选择</span>
            <span className="cmd-footer-hint"><kbd>ESC</kbd> 关闭</span>
          </div>
        </div>
      </div>
    </div>
  );
}
