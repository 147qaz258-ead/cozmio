export function HomeView() {
  return (
    <div className="flex-1 flex flex-col min-h-0 bg-background overflow-hidden font-body w-full">
      {/* Top Bar Extract from OfficeView */}
      <div className="flex justify-between items-start p-8 border-b border-border-soft bg-surface">
        <div>
          <div className="text-[11px] font-medium text-primary uppercase tracking-widest mb-2">LIVE RUNTIME</div>
          <h1 className="text-2xl font-semibold text-fg mb-1 tracking-tight">系统总览</h1>
          <p className="text-[13px] text-fg-secondary">后端注册实体 / 实时状态 / 控制边界</p>
        </div>
        <div className="flex gap-2">
          <button className="px-4 py-2 text-[12px] font-medium text-fg-secondary bg-surface border border-border rounded-lg hover:bg-border-soft transition-colors shadow-sm">刷新状态</button>
          <button className="px-4 py-2 text-[12px] font-medium text-background bg-[#3E3E3A] border border-transparent rounded-lg hover:bg-[#252523] transition-colors shadow-sm">查看详情</button>
        </div>
      </div>

      <div className="flex-1 flex items-center justify-center p-8 bg-background relative">
         <div className="text-center relative z-10">
            <div className="w-16 h-16 bg-border-soft rounded-full flex items-center justify-center mx-auto mb-4 relative shadow-sm border border-border-soft">
              <div className="w-3 h-3 rounded-full bg-success absolute top-1/2 left-1/2 transform -translate-x-1/2 -translate-y-1/2 shadow-[0_0_12px_rgba(45,138,78,0.6)]"></div>
            </div>
            <h2 className="text-lg font-medium text-fg mb-2">系统引擎在线</h2>
            <p className="text-[13px] text-fg-tertiary max-w-[280px] leading-relaxed mx-auto">
              各类状态运转常态化。请从左侧选择「AI 助理」或「新建会话」以开展工作。
            </p>
         </div>
         {/* Subtle background decoration */}
         <div className="absolute inset-0 opacity-[0.02] pointer-events-none" style={{ backgroundImage: 'radial-gradient(#141413 1px, transparent 1px)', backgroundSize: '24px 24px' }}></div>
      </div>
    </div>
  );
}
