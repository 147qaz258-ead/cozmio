import { Smartphone, RefreshCw, Link2, Unlink, Shield, Battery, HardDrive, Wifi, Bluetooth, Settings, Cpu } from 'lucide-react';

export function DeviceView() {
  return (
    <div className="flex-1 flex min-h-0 bg-background overflow-hidden font-body">
      {/* Main Content */}
      <div className="flex-1 flex flex-col min-w-0">
        <div className="p-6 border-b border-border-soft bg-surface flex justify-between items-start shrink-0">
          <div>
            <h1 className="text-2xl font-semibold text-fg tracking-tight mb-2">设备控制台：Pebble D1</h1>
            <div className="flex items-center gap-2">
              <span className="w-2 h-2 rounded-full bg-[#B0AEA5]"></span>
              <span className="text-[13px] text-fg-secondary">离线 • 未连接</span>
            </div>
          </div>
          <div className="flex gap-2">
             <button className="px-3 py-1.5 text-[12px] font-medium text-fg-secondary bg-background border border-border rounded-md hover:bg-border-soft transition-colors shadow-sm">同步新数据</button>
             <button className="px-3 py-1.5 text-[12px] font-medium text-fg-secondary bg-background border border-border rounded-md hover:bg-border-soft transition-colors shadow-sm">刷新</button>
             <button className="flex items-center gap-1.5 px-3 py-1.5 text-[12px] font-medium text-background bg-fg border border-transparent rounded-md hover:bg-[#252523] transition-colors shadow-sm"><Link2 size={14} />连接</button>
             <button className="flex items-center gap-1.5 px-3 py-1.5 text-[12px] font-medium text-[#B53333] bg-background border border-border rounded-md hover:bg-border-soft transition-colors shadow-sm"><Unlink size={14} />断开</button>
          </div>
        </div>
        
        <div className="flex-1 overflow-y-auto p-8">
           <div className="grid grid-cols-4 gap-4 mb-8">
             <div className="col-span-1 row-span-2 bg-surface border border-border-soft rounded-2xl p-6 flex flex-col items-center justify-center relative overflow-hidden group">
               <div className="w-32 h-32 relative">
                  <div className="absolute inset-0 bg-[#141413] rounded-[24px] shadow-lg border-4 border-[#333] flex items-center justify-center">
                    <span className="text-[10px] text-fg-tertiary">no session</span>
                  </div>
               </div>
             </div>
             
             <div className="bg-surface border border-border-soft rounded-xl p-4 flex flex-col justify-between">
               <div className="flex items-center gap-2 text-fg-secondary mb-2"><Shield size={16} /> <span className="text-[12px] font-medium uppercase tracking-wider">音频隐私</span></div>
               <div className="text-[13px] text-[#D4A843] font-medium">PENDING</div>
             </div>
             <div className="bg-surface border border-border-soft rounded-xl p-4 flex flex-col justify-between">
               <div className="flex items-center gap-2 text-fg-secondary mb-2"><Battery size={16} /> <span className="text-[12px] font-medium uppercase tracking-wider">电池</span></div>
               <div className="text-[13px] text-fg-secondary">0% • Not charging</div>
             </div>
             <div className="bg-surface border border-border-soft rounded-xl p-4 flex flex-col justify-between">
               <div className="flex items-center gap-2 text-fg-secondary mb-2"><HardDrive size={16} /> <span className="text-[12px] font-medium uppercase tracking-wider">存储</span></div>
               <div className="text-[11px] text-[#B53333] italic line-clamp-2">error sending request for url (http://pebble.local/status)...</div>
             </div>
             <div className="bg-surface border border-border-soft rounded-xl p-4 flex flex-col justify-between">
               <div className="flex items-center gap-2 text-fg-secondary mb-2"><Wifi size={16} /> <span className="text-[12px] font-medium uppercase tracking-wider">Wi-Fi</span></div>
               <div className="text-[13px] text-fg-tertiary">not available</div>
             </div>
             <div className="bg-surface border border-border-soft rounded-xl p-4 flex flex-col justify-between">
               <div className="flex items-center gap-2 text-fg-secondary mb-2"><Bluetooth size={16} /> <span className="text-[12px] font-medium uppercase tracking-wider">BLE Demo</span></div>
               <div className="text-[13px] text-[#D4A843] font-medium">PENDING</div>
             </div>
             <div className="bg-surface border border-border-soft rounded-xl p-4 flex flex-col justify-between">
               <div className="flex items-center gap-2 text-fg-secondary mb-2"><Cpu size={16} /> <span className="text-[12px] font-medium uppercase tracking-wider">固件</span></div>
               <div className="text-[13px] text-fg-tertiary">not available</div>
             </div>
           </div>

           <div>
              <div className="flex items-center gap-6 border-b border-border-soft mb-4 px-2">
                <button className="pb-2 border-b-2 border-[#C96442] text-[13px] font-medium text-[#C96442]">实时设备流</button>
                <button className="pb-2 border-b-2 border-transparent text-[13px] font-medium text-fg-tertiary hover:text-fg-secondary">标记</button>
                <button className="pb-2 border-b-2 border-transparent text-[13px] font-medium text-fg-tertiary hover:text-fg-secondary">音频</button>
                <button className="pb-2 border-b-2 border-transparent text-[13px] font-medium text-fg-tertiary hover:text-fg-secondary">状态</button>
                <button className="pb-2 border-b-2 border-transparent text-[13px] font-medium text-fg-tertiary hover:text-fg-secondary">HID</button>
              </div>
              <div className="bg-surface border border-border-soft rounded-xl h-64 flex items-center justify-center">
                 <div className="text-[13px] text-fg-tertiary font-mono italic">等待设备连接 (device is offline)</div>
              </div>
           </div>
        </div>
      </div>

      {/* Right Sidebar */}
      <div className="w-[300px] bg-surface border-l border-border-soft flex flex-col shrink-0">
         <div className="p-6 border-b border-border-soft">
            <h3 className="text-[11px] font-bold text-fg-tertiary uppercase tracking-widest mb-1">当前 Session</h3>
            <div className="text-[13px] font-medium text-fg">No active session</div>
         </div>
         <div className="p-6">
            <h3 className="text-[11px] font-bold text-fg-tertiary uppercase tracking-widest mb-4">验证清单</h3>
            <div className="space-y-3">
              <label className="flex items-center gap-2 text-[12px] text-fg-secondary">
                <input type="checkbox" disabled className="rounded border-border accent-[#C96442]" /> 固件已更新
              </label>
              <label className="flex items-center gap-2 text-[12px] text-fg-secondary">
                <input type="checkbox" disabled className="rounded border-border accent-[#C96442]" /> Wi-Fi 已配置
              </label>
              <label className="flex items-center gap-2 text-[12px] text-fg-secondary">
                <input type="checkbox" disabled className="rounded border-border accent-[#C96442]" /> 录音测试通过
              </label>
              <label className="flex items-center gap-2 text-[12px] text-fg-secondary">
                <input type="checkbox" disabled className="rounded border-border accent-[#C96442]" /> 断网模式可用
              </label>
            </div>
         </div>
      </div>
    </div>
  );
}
