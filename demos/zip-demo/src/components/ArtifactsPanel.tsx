import { FileCode2, ExternalLink, X, Copy, Check } from 'lucide-react';

export function ArtifactsPanel() {
  return (
    <aside className="w-[520px] bg-surface flex flex-col font-body border-l border-border shrink-0 z-10 shadow-xl">
      <div className="h-14 px-4 flex items-center justify-between border-b border-border-soft shrink-0">
        <div className="flex items-center gap-2 text-[14px] font-medium text-fg">
          <FileCode2 size={16} className="text-fg-tertiary" />
          Dashboard.tsx
        </div>
        <div className="flex items-center gap-1.5">
          <button className="p-1.5 text-fg-tertiary hover:text-fg hover:bg-black/5 rounded-md transition-colors" title="在新窗口打开">
            <ExternalLink size={15} />
          </button>
          <button className="p-1.5 text-fg-tertiary hover:text-fg hover:bg-black/5 rounded-md transition-colors" title="关闭面板">
            <X size={16} />
          </button>
        </div>
      </div>

      <div className="px-4 border-b border-border-soft flex gap-6 shrink-0 bg-background">
        <button className="py-3 text-[13px] font-medium text-fg-tertiary hover:text-fg transition-colors">Preview</button>
        <button className="py-3 text-[13px] font-medium text-fg border-b-2 border-[#C96442] relative">
           Code
           <span className="ml-2 px-1.5 py-0.5 bg-border text-fg-secondary text-[10px] rounded leading-none inline-block">3 diff</span>
        </button>
        <button className="py-3 text-[13px] font-medium text-fg-tertiary hover:text-fg transition-colors">Terminal</button>
      </div>

      <div className="flex-1 overflow-y-auto p-4 bg-[#F8F7F3]">
        <div className="bg-background border border-border rounded-xl overflow-hidden shadow-sm flex flex-col">
          <div className="h-10 px-3 bg-surface border-b border-border-soft flex items-center justify-between shrink-0">
            <span className="text-[11px] font-mono font-medium text-fg-secondary">src/components/Dashboard.tsx</span>
            <div className="flex items-center gap-2">
              <button className="flex items-center gap-1.5 px-2 py-1 text-[11px] font-medium text-fg-secondary bg-surface border border-border rounded hover:bg-border-soft transition-colors">
                <Copy size={12} /> 复制
              </button>
              <button className="flex items-center gap-1.5 px-2 py-1 text-[11px] font-medium text-background bg-[#C96442] rounded hover:bg-[#D97757] transition-colors shadow-sm">
                <Check size={12} /> Accept All
              </button>
            </div>
          </div>
          
          <div className="p-4 overflow-x-auto text-[13px] font-mono leading-[1.6] bg-background">
             <div className="flex"><span className="w-8 text-right pr-4 text-fg-tertiary select-none shrink-0">1</span><span className="text-fg"><span className="text-[#C96442]">import</span> {'{'} useMemo, Suspense {'}'} <span className="text-[#C96442]">from</span> <span className="text-[#2D8A4E]">'react'</span>;</span></div>
             <div className="flex"><span className="w-8 text-right pr-4 text-fg-tertiary select-none shrink-0">2</span><span className="text-fg"><span className="text-[#C96442]">import</span> {'{'} ErrorBoundary {'}'} <span className="text-[#C96442]">from</span> <span className="text-[#2D8A4E]">'./ErrorBoundary'</span>;</span></div>
             <div className="flex"><span className="w-8 text-right pr-4 text-fg-tertiary select-none shrink-0">3</span><span className="text-fg"><span className="text-[#C96442]">import</span> {'{'} useMetrics {'}'} <span className="text-[#C96442]">from</span> <span className="text-[#2D8A4E]">'./hooks/useMetrics'</span>;</span></div>
             <div className="flex"><span className="w-8 text-right pr-4 text-fg-tertiary select-none shrink-0">4</span><span className="text-fg"><span className="text-[#C96442]">import</span> {'{'} Skeleton, MetricCard, Chart {'}'} <span className="text-[#C96442]">from</span> <span className="text-[#2D8A4E]">'./ui'</span>;</span></div>
             <div className="flex"><span className="w-8 text-right pr-4 text-fg-tertiary select-none shrink-0">5</span><span></span></div>
             <div className="flex"><span className="w-8 text-right pr-4 text-fg-tertiary select-none shrink-0">6</span><span className="text-fg-tertiary italic">// 性能指标数据类型</span></div>
             <div className="flex"><span className="w-8 text-right pr-4 text-fg-tertiary select-none shrink-0">7</span><span className="text-fg"><span className="text-[#C96442]">interface</span> <span className="text-[#3898EC]">Metric</span> {'{'}</span></div>
             <div className="flex"><span className="w-8 text-right pr-4 text-fg-tertiary select-none shrink-0">8</span><span className="text-fg">  id: <span className="text-[#3898EC]">string</span>;</span></div>
             <div className="flex"><span className="w-8 text-right pr-4 text-fg-tertiary select-none shrink-0">9</span><span className="text-fg">  label: <span className="text-[#3898EC]">string</span>;</span></div>
             <div className="flex"><span className="w-8 text-right pr-4 text-fg-tertiary select-none shrink-0">10</span><span className="text-fg">  value: <span className="text-[#3898EC]">number</span>;</span></div>
             <div className="flex"><span className="w-8 text-right pr-4 text-fg-tertiary select-none shrink-0">11</span><span className="text-fg">  trend: <span className="text-[#2D8A4E]">'up'</span> | <span className="text-[#2D8A4E]">'down'</span> | <span className="text-[#2D8A4E]">'flat'</span>;</span></div>
             <div className="flex"><span className="w-8 text-right pr-4 text-fg-tertiary select-none shrink-0">12</span><span className="text-fg">  delta: <span className="text-[#3898EC]">number</span>;</span></div>
             <div className="flex"><span className="w-8 text-right pr-4 text-fg-tertiary select-none shrink-0">13</span><span className="text-fg">{'}'}</span></div>
             <div className="flex"><span className="w-8 text-right pr-4 text-fg-tertiary select-none shrink-0">14</span><span></span></div>
             
             {/* Diff lines */}
             <div className="flex bg-[#B53333]/5 w-[calc(100%+32px)] -ml-4 pl-4 pr-4 border-l-2 border-[#B53333]"><span className="w-8 text-right pr-4 text-fg-tertiary select-none shrink-0">15</span><span className="text-[#B53333]"><span className="italic">// - 旧：inline style + 混合逻辑</span></span></div>
             <div className="flex bg-[#B53333]/5 w-[calc(100%+32px)] -ml-4 pl-4 pr-4 border-l-2 border-[#B53333]"><span className="w-8 text-right pr-4 text-fg-tertiary select-none shrink-0">16</span><span className="text-[#B53333]"><span className="text-[#B53333] opacity-80">export function</span> Dashboard() {'{'}</span></div>
             <div className="flex bg-[#B53333]/5 w-[calc(100%+32px)] -ml-4 pl-4 pr-4 border-l-2 border-[#B53333]"><span className="w-8 text-right pr-4 text-fg-tertiary select-none shrink-0">17</span><span className="text-[#B53333]">  <span className="text-[#B53333] opacity-80">const</span> [data, setData] = useState([]);</span></div>
             <div className="flex bg-[#B53333]/5 w-[calc(100%+32px)] -ml-4 pl-4 pr-4 border-l-2 border-[#B53333]"><span className="w-8 text-right pr-4 text-fg-tertiary select-none shrink-0">18</span><span className="text-[#B53333]">  <span className="text-[#B53333] opacity-80">const</span> [loading, setLoading] = useState(true);</span></div>
             
             <div className="flex bg-[#2D8A4E]/5 w-[calc(100%+32px)] -ml-4 pl-4 pr-4 border-l-2 border-[#2D8A4E]"><span className="w-8 text-right pr-4 text-[#2D8A4E] select-none shrink-0">15</span><span className="text-[#2D8A4E]"><span className="italic">// + 新：关注点分离 + 骨架屏</span></span></div>
             <div className="flex bg-[#2D8A4E]/5 w-[calc(100%+32px)] -ml-4 pl-4 pr-4 border-l-2 border-[#2D8A4E]"><span className="w-8 text-right pr-4 text-[#2D8A4E] select-none shrink-0">16</span><span className="text-[#2D8A4E]"><span className="text-[#2D8A4E] font-medium">export function</span> Dashboard({'{'} period {'}'}: Props) {'{'}</span></div>
             <div className="flex bg-[#2D8A4E]/5 w-[calc(100%+32px)] -ml-4 pl-4 pr-4 border-l-2 border-[#2D8A4E]"><span className="w-8 text-right pr-4 text-[#2D8A4E] select-none shrink-0">17</span><span className="text-[#2D8A4E]">  <span className="text-[#2D8A4E] font-medium">const</span> {'{'} data, loading {'}'} = useMetrics(period);</span></div>
             
             <div className="flex"><span className="w-8 text-right pr-4 text-fg-tertiary select-none shrink-0">18</span><span></span></div>
             <div className="flex bg-[#2D8A4E]/5 w-[calc(100%+32px)] -ml-4 pl-4 pr-4 border-l-2 border-[#2D8A4E]"><span className="w-8 text-right pr-4 text-[#2D8A4E] select-none shrink-0">19</span><span className="text-[#2D8A4E]">  <span className="text-[#2D8A4E] font-medium">const</span> sorted = useMemo(</span></div>
             <div className="flex bg-[#2D8A4E]/5 w-[calc(100%+32px)] -ml-4 pl-4 pr-4 border-l-2 border-[#2D8A4E]"><span className="w-8 text-right pr-4 text-[#2D8A4E] select-none shrink-0">20</span><span className="text-[#2D8A4E]">    () =&gt; data.sort((a, b) =&gt; b.value - a.value),</span></div>
             <div className="flex bg-[#2D8A4E]/5 w-[calc(100%+32px)] -ml-4 pl-4 pr-4 border-l-2 border-[#2D8A4E]"><span className="w-8 text-right pr-4 text-[#2D8A4E] select-none shrink-0">21</span><span className="text-[#2D8A4E]">    [data]</span></div>
             <div className="flex bg-[#2D8A4E]/5 w-[calc(100%+32px)] -ml-4 pl-4 pr-4 border-l-2 border-[#2D8A4E]"><span className="w-8 text-right pr-4 text-[#2D8A4E] select-none shrink-0">22</span><span className="text-[#2D8A4E]">  );</span></div>
             
             <div className="flex"><span className="w-8 text-right pr-4 text-fg-tertiary select-none shrink-0">23</span><span></span></div>
             <div className="flex"><span className="w-8 text-right pr-4 text-fg-tertiary select-none shrink-0">24</span><span className="text-fg">  <span className="text-[#C96442]">return</span> (</span></div>
             <div className="flex"><span className="w-8 text-right pr-4 text-fg-tertiary select-none shrink-0">25</span><span className="text-fg">    &lt;<span className="text-[#3898EC]">ErrorBoundary</span> fallback={'{'}&lt;<span className="text-[#3898EC]">ErrorFallback</span> /&gt;{'}'}&gt;</span></div>
             <div className="flex"><span className="w-8 text-right pr-4 text-fg-tertiary select-none shrink-0">26</span><span className="text-fg">      &lt;<span className="text-[#3898EC]">Suspense</span> fallback={'{'}&lt;<span className="text-[#3898EC]">Skeleton</span> /&gt;{'}'}&gt;</span></div>
             <div className="flex"><span className="w-8 text-right pr-4 text-fg-tertiary select-none shrink-0">27</span><span className="text-fg">        &lt;<span className="text-[#C96442]">div</span> className=<span className="text-[#2D8A4E]">"grid"</span>&gt;</span></div>
             <div className="flex"><span className="w-8 text-right pr-4 text-fg-tertiary select-none shrink-0">28</span><span className="text-fg">          {'{'}sorted.map((m) =&gt; (</span></div>
             <div className="flex"><span className="w-8 text-right pr-4 text-fg-tertiary select-none shrink-0">29</span><span className="text-fg">            &lt;<span className="text-[#3898EC]">MetricCard</span> key={'{'}m.id{'}'} {'{'}...m{'}'} /&gt;</span></div>
             <div className="flex"><span className="w-8 text-right pr-4 text-fg-tertiary select-none shrink-0">30</span><span className="text-fg">          )){'}'}</span></div>
             <div className="flex"><span className="w-8 text-right pr-4 text-fg-tertiary select-none shrink-0">31</span><span className="text-fg">          &lt;<span className="text-[#3898EC]">Chart</span> data={'{'}sorted{'}'} type=<span className="text-[#2D8A4E]">"area"</span> /&gt;</span></div>
             <div className="flex"><span className="w-8 text-right pr-4 text-fg-tertiary select-none shrink-0">32</span><span className="text-fg">        &lt;/<span className="text-[#C96442]">div</span>&gt;</span></div>
             <div className="flex"><span className="w-8 text-right pr-4 text-fg-tertiary select-none shrink-0">33</span><span className="text-fg">      &lt;/<span className="text-[#3898EC]">Suspense</span>&gt;</span></div>
             <div className="flex"><span className="w-8 text-right pr-4 text-fg-tertiary select-none shrink-0">34</span><span className="text-fg">    &lt;/<span className="text-[#3898EC]">ErrorBoundary</span>&gt;</span></div>
             <div className="flex"><span className="w-8 text-right pr-4 text-fg-tertiary select-none shrink-0">35</span><span className="text-fg">  );</span></div>
             <div className="flex"><span className="w-8 text-right pr-4 text-fg-tertiary select-none shrink-0">36</span><span className="text-fg">{'}'}</span></div>
          </div>
        </div>
      </div>

      <div className="p-3 border-t border-border-soft bg-surface flex items-center justify-between text-[11px] font-medium shrink-0">
        <div className="flex items-center gap-4 text-fg-secondary">
          <span className="flex items-center gap-1.5"><div className="w-1.5 h-1.5 rounded-full bg-[#3898EC]"></div>TypeScript</span>
          <span>36 行</span>
          <span>3 处变更</span>
        </div>
        <span className="text-fg-tertiary">v2 — 重构版本</span>
      </div>
    </aside>
  );
}
