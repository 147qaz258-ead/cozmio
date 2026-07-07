import { useEffect, useRef } from 'react';
import { Paperclip, Code, Bot, ChevronDown, Send, User, Sparkles, Copy, RefreshCw, ThumbsUp } from 'lucide-react';

export function ChatPanel() {
  const textareaRef = useRef<HTMLTextAreaElement>(null);

  useEffect(() => {
    const textarea = textareaRef.current;
    if (textarea) {
      const handleInput = () => {
        textarea.style.height = 'auto';
        textarea.style.height = Math.min(textarea.scrollHeight, 132) + 'px';
      };
      textarea.addEventListener('input', handleInput);
      return () => textarea.removeEventListener('input', handleInput);
    }
  }, []);

  return (
    <section className="flex-1 flex flex-col min-w-0 bg-background relative font-body">
      <div className="flex-1 overflow-y-auto p-6 flex flex-col gap-6 w-full max-w-3xl mx-auto pb-32">
        <h1 className="text-xl font-semibold text-fg tracking-tight mb-4">组件重构讨论</h1>

        {/* User Message 1 */}
        <div className="flex flex-col items-end gap-2 w-full pl-12 pr-2">
          <div className="flex items-center gap-2 mb-1 self-end text-fg-secondary">
             <span className="text-[12px] font-medium">你</span>
             <span className="text-[10px] text-fg-tertiary">14:32</span>
          </div>
          <div className="bg-surface border border-border-soft px-4 py-3 rounded-2xl rounded-tr-sm text-[14px] text-fg leading-relaxed max-w-[85%] shadow-sm">
            帮我重构这个 Dashboard 组件，主要目标是提升可读性和维护性。现在的代码里 inline style 太多了，而且数据获取逻辑和 UI 渲染混在一起。
          </div>
        </div>

        {/* AI Message 1 */}
        <div className="flex flex-col items-start gap-2 w-full pr-12 pl-2">
          <div className="flex items-center gap-2 mb-1 self-start text-fg-secondary">
            <div className="w-5 h-5 rounded-md bg-fg text-background flex items-center justify-center">
              <Sparkles size={12} />
            </div>
            <span className="text-[12px] font-medium text-fg">Nexus</span>
            <span className="text-[10px] text-fg-tertiary">14:32</span>
          </div>
          <div className="max-w-[90%] space-y-3">
             <div className="text-[14px] text-fg-secondary leading-relaxed">
               <p className="mb-2">分析了你的组件结构，我发现三个主要的改进方向：</p>
               <p className="mb-2"><strong>关注点分离</strong> — 将数据获取逻辑抽取到自定义 Hook 中，UI 组件只负责渲染。<strong>样式统一</strong> — 用 CSS Modules 替代 inline style，确保设计 Token 的一致性。<strong>类型安全</strong> — 为 Props 和数据添加严格的 TypeScript 类型定义。</p>
               <p>重构后的代码已经在右侧 Artifacts 面板中展示。主要改动包括：</p>
             </div>
             
             {/* Code Block snippet */}
             <div className="border border-border-soft rounded-lg overflow-hidden my-3">
                <div className="bg-surface px-3 py-2 flex items-center justify-between border-b border-border-soft">
                  <span className="text-[11px] font-medium text-fg-secondary font-mono">useMetrics.ts</span>
                  <button className="flex items-center gap-1.5 text-[11px] text-fg-tertiary hover:text-fg transition-colors">
                    <Copy size={12} /> 复制
                  </button>
                </div>
                <div className="p-4 bg-background overflow-x-auto text-[13px] font-mono leading-[1.6]">
<span className="text-[#C96442]">export function</span> <span className="text-[#3898EC]">useMetrics</span>(<span className="text-fg">period</span>: <span className="text-[#2D8A4E]">TimePeriod</span>) {'{'}
  <br/>&nbsp;&nbsp;<span className="text-[#C96442]">const</span> [<span className="text-fg">data</span>, <span className="text-[#3898EC]">setData</span>] = <span className="text-[#3898EC]">useState</span>&lt;<span className="text-[#2D8A4E]">Metric</span>[]&gt;([]);
  <br/>&nbsp;&nbsp;<span className="text-[#C96442]">const</span> [<span className="text-fg">loading</span>, <span className="text-[#3898EC]">setLoading</span>] = <span className="text-[#3898EC]">useState</span>(<span className="text-[#B53333]">true</span>);
  <br/>
  <br/>&nbsp;&nbsp;<span className="text-[#3898EC]">useEffect</span>(() =&gt; {'{'}
  <br/>&nbsp;&nbsp;&nbsp;&nbsp;<span className="text-[#3898EC]">fetchMetrics</span>(<span className="text-fg">period</span>).<span className="text-[#3898EC]">then</span>(<span className="text-fg">res</span> =&gt; {'{'}
  <br/>&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;<span className="text-[#3898EC]">setData</span>(<span className="text-fg">res</span>.<span className="text-fg">metrics</span>);
  <br/>&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;<span className="text-[#3898EC]">setLoading</span>(<span className="text-[#B53333]">false</span>);
  <br/>&nbsp;&nbsp;&nbsp;&nbsp;{'}'});
  <br/>&nbsp;&nbsp;{'}'}, [<span className="text-fg">period</span>]);
  <br/>
  <br/>&nbsp;&nbsp;<span className="text-[#C96442]">return</span> {'{'} <span className="text-fg">data</span>, <span className="text-fg">loading</span> {'}'};
<br/>{'}'}
                </div>
             </div>

             <div className="flex items-center gap-2 mt-2">
                <button className="w-7 h-7 rounded bg-surface border border-border-soft flex items-center justify-center text-fg-tertiary hover:text-fg hover:bg-border-soft transition-colors" title="复制">
                  <Copy size={13} />
                </button>
                <button className="w-7 h-7 rounded bg-surface border border-border-soft flex items-center justify-center text-fg-tertiary hover:text-fg hover:bg-border-soft transition-colors" title="重新生成">
                  <RefreshCw size={13} />
                </button>
                <button className="w-7 h-7 rounded bg-surface border border-border-soft flex items-center justify-center text-fg-tertiary hover:text-fg hover:bg-border-soft transition-colors" title="点赞">
                  <ThumbsUp size={13} />
                </button>
             </div>
          </div>
        </div>

        {/* User Message 2 */}
         <div className="flex flex-col items-end gap-2 w-full pl-12 pr-2">
          <div className="flex items-center gap-2 mb-1 self-end text-fg-secondary">
             <span className="text-[12px] font-medium">你</span>
             <span className="text-[10px] text-fg-tertiary">14:35</span>
          </div>
          <div className="bg-surface border border-border-soft px-4 py-3 rounded-2xl rounded-tr-sm text-[14px] text-fg leading-relaxed max-w-[85%] shadow-sm">
            很好，能加上错误处理和加载骨架屏吗？另外性能指标的图表组件也想一起优化。
          </div>
        </div>

        {/* AI Message 2 (thinking) */}
        <div className="flex flex-col items-start gap-2 w-full pr-12 pl-2">
          <div className="flex items-center gap-2 mb-1 self-start text-fg-secondary">
            <div className="w-5 h-5 rounded-md bg-fg text-background flex items-center justify-center animate-pulse">
              <Sparkles size={12} />
            </div>
             <span className="text-[12px] font-medium text-fg">Nexus</span>
             <span className="text-[10px] text-fg-tertiary">14:35</span>
          </div>
          <div className="max-w-[90%] space-y-3">
             <div className="text-[14px] text-fg-secondary leading-relaxed">
               <p>正在分析组件的依赖关系和数据流模式。我会添加三个关键改进：ErrorBoundary 包裹、Suspense 骨架屏、以及 useMemo 优化图表渲染性能。</p>
             </div>
             
             <div className="flex items-center gap-3 bg-surface border border-border-soft px-3 py-2 rounded-lg w-fit mt-2">
               <div className="flex items-center gap-1">
                 <div className="w-1.5 h-1.5 rounded-full bg-[#C96442] animate-bounce" style={{ animationDelay: '0ms' }}></div>
                 <div className="w-1.5 h-1.5 rounded-full bg-[#C96442] animate-bounce" style={{ animationDelay: '150ms' }}></div>
                 <div className="w-1.5 h-1.5 rounded-full bg-[#C96442] animate-bounce" style={{ animationDelay: '300ms' }}></div>
               </div>
               <span className="text-[12px] font-medium text-[#C96442]">正在生成 Artifacts 预览...</span>
             </div>
          </div>
        </div>

      </div>

      {/* Input Composer */}
      <div className="absolute bottom-6 p-4 w-full max-w-3xl left-1/2 -translate-x-1/2">
         <div className="bg-surface border border-border shadow-sm rounded-2xl p-3 flex flex-col gap-2 focus-within:border-[#C96442]/50 focus-within:ring-2 focus-within:ring-[#C96442]/10 transition-all">
            <textarea
              ref={textareaRef}
              className="w-full bg-transparent border-none resize-none px-2 py-1 text-[14px] text-fg min-h-[32px] max-h-[160px] focus:outline-none placeholder:text-fg-muted"
              rows={1}
              placeholder="输入消息，或粘贴代码让 Agent 分析..."
            />
            <div className="flex items-center justify-between mt-1">
               <div className="flex items-center gap-1">
                  <button className="flex items-center gap-1.5 px-2.5 py-1.5 text-[12px] font-medium text-fg-tertiary hover:bg-black/5 hover:text-fg rounded-lg transition-colors">
                    <Paperclip size={14} /> <span className="hidden sm:inline">附件</span>
                  </button>
                  <button className="flex items-center gap-1.5 px-2.5 py-1.5 text-[12px] font-medium text-fg-tertiary hover:bg-black/5 hover:text-fg rounded-lg transition-colors">
                    <Code size={14} /> <span className="hidden sm:inline">代码</span>
                  </button>
                  <button className="flex items-center gap-1.5 px-2.5 py-1.5 text-[12px] font-medium bg-[#C96442]/10 text-[#C96442] rounded-lg transition-colors">
                    <Bot size={14} /> <span className="hidden sm:inline">Agent</span>
                  </button>
                  <button className="flex items-center gap-1.5 px-2.5 py-1.5 text-[12px] font-medium text-fg-tertiary hover:bg-black/5 hover:text-fg rounded-lg transition-colors">
                    Nexus-4 <ChevronDown size={14} />
                  </button>
               </div>
               
               <button className="bg-fg text-background hover:bg-fg/90 flex items-center justify-center w-8 h-8 rounded-lg shadow-sm transition-colors">
                  <Send size={14} />
               </button>
            </div>
         </div>
         <div className="text-center mt-3 text-[11px] text-fg-tertiary">
            <span className="mx-1 px-1 py-0.5 bg-black/5 rounded text-fg border border-black/5">Enter</span> 发送<span className="mx-2 opacity-30">·</span>
            <span className="mx-1 px-1 py-0.5 bg-black/5 rounded text-fg border border-black/5">Shift</span> + <span className="mx-1 px-1 py-0.5 bg-black/5 rounded text-fg border border-black/5">Enter</span> 换行<span className="mx-2 opacity-30">·</span>
            <span className="mx-1 px-1 py-0.5 bg-black/5 rounded text-fg border border-black/5">⌘</span> + <span className="mx-1 px-1 py-0.5 bg-black/5 rounded text-fg border border-black/5">K</span> 命令面板
         </div>
      </div>
    </section>
  );
}

