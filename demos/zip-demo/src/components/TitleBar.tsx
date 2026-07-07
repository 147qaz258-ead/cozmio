export function TitleBar() {
  return (
    <div className="h-12 flex items-center px-4 bg-background border-b border-border-soft shrink-0 select-none">
      <div className="flex items-center gap-2 mr-4">
        <div className="w-3 h-3 rounded-full bg-[#FF5F57] hover:opacity-80 transition-opacity"></div>
        <div className="w-3 h-3 rounded-full bg-[#FEBC2E] hover:opacity-80 transition-opacity"></div>
        <div className="w-3 h-3 rounded-full bg-[#28C840] hover:opacity-80 transition-opacity"></div>
      </div>
      <div className="flex-1 flex items-center justify-center gap-2">
        <span className="text-[13px] font-medium text-fg-secondary tracking-wide">
          Cozmio - 主动智能体
        </span>
      </div>
    </div>
  );
}
