import { Activity, TerminalSquare, Eye, Bot, Network } from 'lucide-react';

function StatCard({ label, main, sub }: { label: string; main: string; sub: string }) {
  return (
    <div className="bg-surface border border-border-soft rounded-xl p-4 flex flex-col hover:border-border transition-colors">
      <div className="text-2xl font-semibold text-fg tracking-tight mb-2">{main}</div>
      <div className="text-[11px] font-medium text-fg-secondary">{label}</div>
      <div className="text-[11px] text-fg-muted mt-1">{sub}</div>
    </div>
  );
}

function NodeCard({ title, subtitle, status, metrics, icon: Icon }: any) {
  const statusColor = status === 'running' ? 'bg-[#2D8A4E]' : status === 'available' ? 'bg-[#C96442]' : 'bg-[#B0AEA5]';

  return (
    <div className="bg-surface border border-border-soft rounded-xl p-5 relative overflow-hidden group hover:border-border transition-all hover:shadow-sm">
      <div className="absolute right-0 top-0 w-32 h-32 bg-border-soft/20 rounded-bl-full -z-0 pointer-events-none group-hover:scale-110 transition-transform duration-500"></div>
      <div className="flex justify-between items-start mb-4 relative z-10">
        <div className="w-10 h-10 rounded-lg bg-background border border-border flex items-center justify-center text-fg shadow-sm">
          <Icon size={20} strokeWidth={1.5} />
        </div>
        <div className="flex items-center gap-1.5 bg-background border border-border-soft px-2 py-1 rounded-md">
          <div className={`w-2 h-2 rounded-full ${statusColor}`}></div>
          <span className="text-[10px] font-medium text-fg-secondary">adapters</span>
        </div>
      </div>
      <div className="relative z-10">
        <h3 className="text-sm font-semibold text-fg mb-1">{title}</h3>
        <p className="text-[11px] text-fg-tertiary mb-3">{subtitle}</p>
        <div className="flex items-center gap-2 text-[11px] font-medium text-fg-secondary bg-background px-2 py-1.5 rounded w-fit border border-border-soft inline-flex">
          {metrics} 能力可用
        </div>
      </div>
    </div>
  );
}

export function OfficeView() {
  return (
    <div className="flex-1 flex min-h-0 bg-background overflow-hidden font-body">
      <div className="flex-1 flex flex-col p-8 overflow-y-auto min-w-0">
        <div className="flex justify-between items-start mb-8">
          <div>
            <div className="text-[11px] font-medium text-[#C96442] uppercase tracking-widest mb-2">LIVE AGENT FLOOR</div>
            <h1 className="text-2xl font-semibold text-fg mb-1 tracking-tight">办公室</h1>
            <p className="text-[13px] text-fg-secondary">后端注册实体 / 实时状态 / 控制边界</p>
          </div>
          <div className="flex gap-2">
            <button className="px-4 py-1.5 text-[12px] font-medium text-fg-secondary bg-surface border border-border rounded-md hover:bg-border-soft transition-colors shadow-sm">刷新状态</button>
            <button className="px-4 py-1.5 text-[12px] font-medium text-background bg-[#3E3E3A] border border-transparent rounded-md hover:bg-[#252523] transition-colors shadow-sm">查看会话</button>
          </div>
        </div>

        <div className="grid grid-cols-6 gap-4 mb-8">
          <StatCard main="5" label="真实工位" sub="" />
          <StatCard main="2" label="running" sub="" />
          <StatCard main="3" label="installed / available" sub="" />
          <StatCard main="3" label="catalog / queue" sub="" />
          <StatCard main="0" label="installing" sub="" />
          <StatCard main="1" label="failed" sub="" />
        </div>

        <div className="bg-[#FAF9F5]/70 border border-border-soft rounded-2xl p-6 relative">
          <div className="absolute inset-0 opacity-[0.03] pointer-events-none rounded-2xl" style={{ backgroundImage: 'radial-gradient(#141413 1px, transparent 1px)', backgroundSize: '16px 16px' }}></div>
          <div className="text-[12px] font-medium text-fg-tertiary mb-4 relative">后端注册工位</div>
          <div className="grid grid-cols-3 gap-6 relative">
            <NodeCard title="Relay" subtitle="执行调度工位" status="available" metrics="1/3" icon={Network} />
            <NodeCard title="Claude Code" subtitle="代码执行工位" status="running" metrics="2/3" icon={TerminalSquare} />
            <NodeCard title="Windows UIA" subtitle="观察工位" status="available" metrics="2/2" icon={Eye} />
            <NodeCard title="Playwright" subtitle="浏览工位" status="installed" metrics="1/2" icon={Activity} />
            <NodeCard title="Ollama" subtitle="模型工位" status="running" metrics="1/2" icon={Bot} />
          </div>
        </div>
      </div>

      <div className="w-[320px] bg-surface border-l border-border-soft p-6 overflow-y-auto shrink-0 flex flex-col">
        <div className="text-[10px] font-bold text-fg-tertiary uppercase tracking-widest mb-1">Live Station</div>
        <h2 className="text-xl font-semibold text-fg mb-1">Relay</h2>
        <p className="text-[12px] text-fg-secondary mb-8">Manual execution dispatcher</p>

        <div className="grid grid-cols-3 gap-3 mb-8">
          <div className="bg-background border border-border-soft rounded-lg p-3 text-center">
            <div className="text-lg font-semibold text-fg">5</div>
            <div className="text-[10px] text-fg-tertiary mt-1">真实工位</div>
          </div>
          <div className="bg-background border border-border-soft rounded-lg p-3 text-center">
            <div className="text-lg font-semibold text-fg">3</div>
            <div className="text-[10px] text-fg-tertiary mt-1">依赖导出</div>
          </div>
          <div className="bg-background border border-border-soft rounded-lg p-3 text-center">
            <div className="text-lg font-semibold text-fg">3</div>
            <div className="text-[10px] text-fg-tertiary mt-1">环境 jobs</div>
          </div>
        </div>

        <div className="mb-6">
          <div className="text-[12px] font-semibold text-fg mb-3">Registry Snapshot</div>
          <div className="space-y-2 text-[12px]">
            <div className="flex justify-between border-b border-border/50 pb-2"><span className="text-fg-tertiary">source</span><span className="text-fg">adapters</span></div>
            <div className="flex justify-between border-b border-border/50 pb-2"><span className="text-fg-tertiary">kind</span><span className="text-fg">调度层</span></div>
            <div className="flex justify-between border-b border-border/50 pb-2"><span className="text-fg-tertiary">status</span><span className="text-[#2D8A4E] font-medium">可用</span></div>
            <div className="flex justify-between border-b border-border/50 pb-2"><span className="text-fg-tertiary">session</span><span className="text-fg-muted italic">无活跃原生会话</span></div>
          </div>
        </div>

        <div className="mb-6">
          <div className="text-[12px] font-semibold text-fg mb-3">Discovery Evidence</div>
          <div className="bg-background border border-border-soft rounded-md p-3 text-[12px] text-fg-tertiary italic">后端没有返回 discovery evidence.</div>
        </div>

        <div>
          <div className="text-[12px] font-semibold text-fg mb-3">能力</div>
          <div className="flex flex-wrap gap-2">
             <span className="px-2 py-1 bg-[#2D8A4E]/10 text-[#2D8A4E] text-[11px] rounded-md font-medium border border-[#2D8A4E]/20">跃迁会话</span>
             <span className="px-2 py-1 bg-[#B53333]/10 text-[#B53333] text-[11px] rounded-md font-medium border border-[#B53333]/20">中断会话</span>
             <span className="px-2 py-1 bg-border text-fg-secondary text-[11px] rounded-md font-medium border border-border">进度流</span>
          </div>
        </div>
      </div>
    </div>
  );
}
