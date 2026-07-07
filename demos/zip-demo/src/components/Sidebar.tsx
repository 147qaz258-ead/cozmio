import { Plus, Home, Sparkles, Briefcase, Store, Cpu, ChevronDown, MessageSquare } from 'lucide-react';

interface SidebarProps {
  activePage: string;
  onChangePage: (id: string) => void;
}

export function Sidebar({ activePage, onChangePage }: SidebarProps) {
  const history = [
    { id: '1', title: '我想要为一个agent toag...' },
    { id: '2', title: '这是目前项目的进度【第一...' },
    { id: '3', title: '这是我目前的内容，请帮我...' },
    { id: '4', title: '我需要为今天的发布一个...' },
    { id: '5', title: '接着' },
    { id: '6', title: '我现在想要为我们项目...' },
    { id: '7', title: '请使用设计skill，我现...' },
  ];

  const files = [
    { id: 'f1', title: 'docs/superpowers/2026-...' },
    { id: 'f2', title: '/D:/C_Projects/Agen...' },
  ];

  return (
    <aside className="w-[260px] flex-shrink-0 bg-surface flex flex-col h-full font-body border-r border-border-soft text-fg select-none">
      <div className="flex items-center gap-3 px-5 py-4 shrink-0">
        <div className="w-7 h-7 rounded-[6px] bg-[#141413] flex items-center justify-center text-[#F5F4ED] font-bold text-[14px]">
          W
        </div>
        <div className="flex-1">
          <span className="font-semibold text-[15px] tracking-tight block">WorkBuddy</span>
          <span className="text-[10px] text-fg-tertiary block">v5.0.3</span>
        </div>
      </div>

      <div className="px-3 pt-2 pb-4 space-y-1 border-b border-border-soft">
        <button className="w-full flex items-center gap-3 px-3 py-2 rounded-lg transition-colors hover:bg-black/5">
          <Plus size={16} className="text-fg-secondary" />
          <span className="text-[14px] font-medium">新建任务</span>
        </button>
      </div>

      <div className="px-3 py-4 space-y-1 border-b border-border-soft">
         <button onClick={() => onChangePage('home')} className={`w-full flex items-center justify-between px-3 py-2 rounded-lg transition-colors ${activePage === 'home' ? 'bg-black/5 font-medium' : 'hover:bg-black/5'} group`}>
            <div className="flex items-center gap-3"><Home size={16} className="text-fg-secondary"/> <span className="text-[13px]">主页</span></div>
         </button>
         <button onClick={() => onChangePage('chat')} className={`w-full flex items-center justify-between px-3 py-2 rounded-lg transition-colors ${activePage === 'chat' ? 'bg-black/5 font-medium' : 'hover:bg-black/5'}`}>
            <div className="flex items-center gap-3"><Sparkles size={16} className="text-fg-secondary"/> <span className="text-[13px]">助理</span></div>
            <span className="text-[11px] text-fg-tertiary">Claw</span>
         </button>
         <button onClick={() => onChangePage('office')} className={`w-full flex items-center justify-between px-3 py-2 rounded-lg transition-colors ${activePage === 'office' ? 'bg-black/5 font-medium' : 'hover:bg-black/5'}`}>
            <div className="flex items-center gap-3"><Briefcase size={16} className="text-fg-secondary"/> <span className="text-[13px]">办公室</span></div>
            <span className="text-[11px] text-fg-tertiary">团队协作</span>
         </button>
         <button onClick={() => onChangePage('market')} className={`w-full flex items-center justify-between px-3 py-2 rounded-lg transition-colors ${activePage === 'market' ? 'bg-black/5 font-medium' : 'hover:bg-black/5'}`}>
            <div className="flex items-center gap-3"><Store size={16} className="text-fg-secondary"/> <span className="text-[13px]">专家</span></div>
            <span className="text-[11px] text-fg-tertiary">技能/连接器</span>
         </button>
         <button onClick={() => onChangePage('device')} className={`w-full flex items-center justify-between px-3 py-2 rounded-lg transition-colors ${activePage === 'device' ? 'bg-black/5 font-medium' : 'hover:bg-black/5'}`}>
            <div className="flex items-center gap-3"><Cpu size={16} className="text-fg-secondary"/> <span className="text-[13px]">硬件</span></div>
            <span className="text-[11px] text-fg-tertiary">设备资源</span>
         </button>
      </div>

      <div className="flex-1 overflow-y-auto px-3 py-4">
        <div className="mb-2 px-2 flex items-center text-[12px] font-medium text-fg-tertiary gap-1 cursor-pointer hover:text-fg transition-colors">
          任务 (4) <ChevronDown size={14} />
        </div>
        <div className="space-y-[2px] mb-6">
           {history.map(chat => (
             <button key={chat.id} onClick={() => onChangePage('chat')} className="w-full flex items-center justify-between px-3 py-1.5 rounded-lg transition-colors hover:bg-black/5 group text-left">
               <span className="text-[13px] text-fg-secondary group-hover:text-fg truncate max-w-[180px]">{chat.title}</span>
               <div className={`w-1.5 h-1.5 rounded-full ${chat.id === '1' || chat.id === '6' ? 'bg-emerald-500' : chat.id === '2' ? 'bg-red-500' : 'bg-transparent'} opacity-80 shrink-0`}></div>
             </button>
           ))}
        </div>

        <div className="mb-2 px-2 flex items-center text-[12px] font-medium text-fg-tertiary gap-1 cursor-pointer hover:text-fg transition-colors">
          空间 (3) <ChevronDown size={14} />
        </div>
        <div className="space-y-[2px]">
           {files.map(f => (
             <button key={f.id} className="w-full flex items-center gap-2 px-3 py-1.5 rounded-lg transition-colors hover:bg-black/5 group text-left">
               <MessageSquare size={13} className="text-fg-tertiary shrink-0" />
               <span className="text-[13px] text-fg-secondary group-hover:text-fg truncate max-w-[180px]">{f.title}</span>
             </button>
           ))}
        </div>
      </div>
    </aside>
  );
}
