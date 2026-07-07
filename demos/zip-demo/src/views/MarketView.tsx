import { Search } from 'lucide-react';

export function MarketView() {
  return (
    <div className="flex-1 flex flex-col min-h-0 bg-[#F9F9F8] overflow-y-auto font-body w-full">
      {/* Top Bar */}
      <div className="px-8 pt-6 pb-4 flex items-center justify-between shrink-0 bg-[#F9F9F8]">
        <div className="flex items-center gap-6">
          <button className="flex items-center gap-2 text-fg font-bold text-[16px]">
            <span className="w-5 h-5 rounded-full bg-fg text-background flex items-center justify-center text-[11px]">专</span>
            专家
          </button>
          <button className="text-fg-secondary hover:text-fg text-[15px] flex items-center gap-1.5 font-medium">技能</button>
          <button className="text-fg-secondary hover:text-fg text-[15px] flex items-center gap-1.5 font-medium">连接器</button>
        </div>
        <div className="flex items-center gap-4">
          <div className="relative">
            <Search size={14} className="absolute left-3 top-1/2 -translate-y-1/2 text-fg-tertiary" />
            <input 
              type="text" 
              placeholder="搜索专家职称或描述" 
              className="pl-8 pr-4 py-2 bg-white border border-border-soft rounded-full text-[13px] w-64 focus:outline-none focus:border-border transition-colors shadow-sm"
            />
          </div>
          <button className="px-4 py-2 text-[13px] font-medium text-fg bg-white border border-border-soft rounded-full hover:bg-surface transition-colors shadow-sm">
            我的专家
          </button>
        </div>
      </div>

      <div className="px-8 py-4 max-w-[1400px] w-full mx-auto space-y-10">
        {/* 精选场景 */}
        <section>
          <h2 className="text-xl font-bold text-fg mb-4 tracking-tight">精选场景</h2>
          <div className="flex gap-4 overflow-x-auto pb-4 pt-1" style={{ scrollbarWidth: 'none' }}>
             {/* Card 1 */}
             <div className="w-[300px] shrink-0 bg-white rounded-2xl overflow-hidden shadow-sm flex flex-col">
                <div className="h-28 bg-gradient-to-br from-slate-100 to-slate-200 p-5 relative">
                   <h3 className="font-bold text-lg text-fg relative z-10">内容创作</h3>
                </div>
                <div className="p-5 flex-1 flex flex-col justify-center space-y-4">
                   <div className="flex items-center gap-3">
                      <img src="https://api.dicebear.com/7.x/avataaars/svg?seed=c1" className="w-8 h-8 rounded-full bg-gray-100" alt="Avatar" />
                      <span className="text-[14px] font-medium text-fg">内容创作专家团</span>
                   </div>
                   <div className="flex items-center gap-3">
                      <img src="https://api.dicebear.com/7.x/avataaars/svg?seed=c2" className="w-8 h-8 rounded-full bg-gray-100" alt="Avatar" />
                      <span className="text-[14px] font-medium text-fg">内容创作专家</span>
                   </div>
                   <div className="flex items-center gap-3">
                      <img src="https://api.dicebear.com/7.x/avataaars/svg?seed=c3" className="w-8 h-8 rounded-full bg-gray-100" alt="Avatar" />
                      <span className="text-[14px] font-medium text-fg">小红书运营专家</span>
                   </div>
                </div>
             </div>
             
             {/* Card 2 */}
             <div className="w-[300px] shrink-0 bg-white rounded-2xl overflow-hidden shadow-sm flex flex-col">
                <div className="h-28 bg-gradient-to-br from-sky-50 to-emerald-50 p-5 relative border-b border-border-soft">
                   <h3 className="font-bold text-lg text-fg relative z-10">投资分析</h3>
                </div>
                <div className="p-5 flex-1 flex flex-col justify-center space-y-4">
                   <div className="flex items-center gap-3">
                      <div className="w-8 h-8 bg-sky-100 text-sky-600 rounded-full flex items-center justify-center font-bold text-xs font-mono">EA</div>
                      <span className="text-[14px] font-medium text-fg">交易分析团队</span>
                   </div>
                   <div className="flex items-center gap-3">
                      <div className="w-8 h-8 bg-emerald-100 text-emerald-600 rounded-full flex items-center justify-center font-bold text-xs font-mono">SR</div>
                      <span className="text-[14px] font-medium text-fg">股票研究专家</span>
                   </div>
                   <div className="flex items-center gap-3">
                      <div className="w-8 h-8 bg-red-100 text-red-600 rounded-full flex items-center justify-center font-bold text-xs font-mono">TX</div>
                      <span className="text-[14px] font-medium text-fg">腾讯自选股股票投研专家团</span>
                   </div>
                </div>
             </div>

             {/* Card 3 */}
             <div className="w-[300px] shrink-0 bg-white rounded-2xl overflow-hidden shadow-sm flex flex-col">
                <div className="h-28 bg-gradient-to-br from-orange-50 to-amber-50 p-5 relative border-b border-border-soft">
                   <h3 className="font-bold text-lg text-fg relative z-10">法律咨询</h3>
                </div>
                <div className="p-5 flex-1 flex flex-col justify-center space-y-4">
                   <div className="flex items-center gap-3">
                      <img src="https://api.dicebear.com/7.x/avataaars/svg?seed=l1&style=circle" className="w-8 h-8 rounded-full bg-gray-100" alt="Avatar" />
                      <span className="text-[14px] font-medium text-fg">法律合规审查员</span>
                   </div>
                   <div className="flex items-center gap-3">
                      <img src="https://api.dicebear.com/7.x/avataaars/svg?seed=l2" className="w-8 h-8 rounded-full bg-gray-100" alt="Avatar" />
                      <span className="text-[14px] font-medium text-fg">中文法律咨询团</span>
                   </div>
                   <div className="flex items-center gap-3">
                      <img src="https://api.dicebear.com/7.x/avataaars/svg?seed=l3" className="w-8 h-8 rounded-full bg-gray-100" alt="Avatar" />
                      <span className="text-[14px] font-medium text-fg">财税合规专家团</span>
                   </div>
                </div>
             </div>

             {/* Card 4 */}
             <div className="w-[300px] shrink-0 bg-white rounded-2xl overflow-hidden shadow-sm flex flex-col">
                <div className="h-28 bg-gradient-to-br from-zinc-50 to-stone-100 p-5 relative border-b border-border-soft">
                   <h3 className="font-bold text-lg text-fg relative z-10">小微企业</h3>
                </div>
                <div className="p-5 flex-1 flex flex-col justify-center space-y-4">
                   <div className="flex items-center gap-3">
                      <img src="https://api.dicebear.com/7.x/avataaars/svg?seed=b1" className="w-8 h-8 rounded-full bg-gray-100" alt="Avatar" />
                      <span className="text-[14px] font-medium text-fg">销售教练</span>
                   </div>
                   <div className="flex items-center gap-3">
                      <img src="https://api.dicebear.com/7.x/avataaars/svg?seed=b2" className="w-8 h-8 rounded-full bg-gray-100" alt="Avatar" />
                      <span className="text-[14px] font-medium text-fg">微信公众号运营专家</span>
                   </div>
                   <div className="flex items-center gap-3">
                      <div className="w-8 h-8 text-orange-600 bg-orange-100 rounded-full flex items-center justify-center font-bold text-xs font-mono">CX</div>
                      <span className="text-[14px] font-medium text-fg">创业伙伴</span>
                   </div>
                </div>
             </div>

             {/* Card 5 */}
             <div className="w-[300px] shrink-0 bg-white rounded-2xl overflow-hidden shadow-sm flex flex-col">
                <div className="h-28 bg-gradient-to-br from-rose-50 to-pink-50 p-5 relative border-b border-border-soft">
                   <h3 className="font-bold text-lg text-fg relative z-10">电商运营</h3>
                </div>
                <div className="p-5 flex-1 flex flex-col justify-center space-y-4">
                   <div className="flex items-center gap-3">
                      <img src="https://api.dicebear.com/7.x/avataaars/svg?seed=e1" className="w-8 h-8 rounded-full bg-gray-100" alt="Avatar" />
                      <span className="text-[14px] font-medium text-fg">中国电商运营专家</span>
                   </div>
                   <div className="flex items-center gap-3">
                      <img src="https://api.dicebear.com/7.x/avataaars/svg?seed=e2" className="w-8 h-8 rounded-full bg-gray-100" alt="Avatar" />
                      <span className="text-[14px] font-medium text-fg">跨境电商专家</span>
                   </div>
                   <div className="flex items-center gap-3">
                      <img src="https://api.dicebear.com/7.x/avataaars/svg?seed=e3" className="w-8 h-8 rounded-full bg-gray-100" alt="Avatar" />
                      <span className="text-[14px] font-medium text-fg">内容变现商业化专家</span>
                   </div>
                </div>
             </div>
          </div>
        </section>

        {/* 专家团 Grid */}
        <section>
          <div className="flex items-end justify-between border-b border-border-soft pb-4 mb-5">
            <div className="flex items-baseline gap-3">
               <h2 className="text-xl font-bold text-fg">专家</h2>
               <span className="text-[16px] font-medium text-fg-secondary">专家团</span>
            </div>
            <div className="bg-surface border border-border-soft rounded-lg p-0.5 flex text-[13px]">
               <button className="px-4 py-1 font-medium bg-white rounded-md border border-border-soft shadow-sm text-fg">最热</button>
               <button className="px-4 py-1 font-medium text-fg-secondary hover:text-fg transition-colors">最新</button>
            </div>
          </div>

          {/* Filters */}
          <div className="flex flex-wrap items-center gap-3 mb-8">
             <button className="px-4 py-1.5 text-[14px] font-medium bg-fg text-background rounded-full shadow-sm">全部</button>
             {["OPC-一人公司", "腾讯专区", "产品设计", "技术工程", "金融投资", "游戏空间", "数据智能", "营销增长", "内容创作", "销售商务", "运营人力"].map(tag => (
               <button key={tag} className="px-4 py-1.5 text-[14px] font-medium text-fg-secondary hover:bg-surface hover:text-fg rounded-full transition-colors">
                 {tag}
               </button>
             ))}
          </div>

          {/* Grid */}
          <div className="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-4 gap-4 pb-12">
             {/* Card 1 */}
             <div className="bg-white rounded-2xl p-6 shadow-sm hover:shadow-md transition-shadow cursor-pointer flex flex-col h-full border border-border-soft">
                <div className="flex items-start gap-3 mb-4">
                   <img src="https://api.dicebear.com/7.x/bottts/svg?seed=m" className="w-12 h-12 rounded-full bg-amber-100" alt="Avatar" />
                   <div>
                      <h3 className="font-bold text-[16px] text-fg leading-tight">美团生活助手</h3>
                      <p className="text-[13px] text-fg-tertiary mt-1">领券下单找我</p>
                   </div>
                </div>
                <p className="text-[13px] text-fg-secondary leading-relaxed line-clamp-3 mb-6 flex-1">
                  帮您一键领取美团优惠券，搜索附近团购美食并下单，探索今日活动，覆盖餐饮饮品等生活服务，省心省力。
                </p>
                <div className="flex flex-wrap gap-2 text-[12px]">
                   <span className="px-3 py-1 bg-surface text-fg-secondary rounded-md">美团优惠</span>
                   <span className="px-3 py-1 bg-surface text-fg-secondary rounded-md">团购下单</span>
                   <span className="px-3 py-1 bg-surface text-fg-secondary rounded-md">生活服务</span>
                </div>
             </div>

             {/* Card 2 */}
             <div className="bg-white rounded-2xl p-6 shadow-sm hover:shadow-md transition-shadow cursor-pointer flex flex-col h-full border border-border-soft">
                <div className="flex items-start gap-3 mb-4">
                   <img src="https://api.dicebear.com/7.x/avataaars/svg?seed=gk" className="w-12 h-12 rounded-full bg-emerald-100" alt="Avatar" />
                   <div>
                      <div className="flex items-center gap-2">
                        <h3 className="font-bold text-[16px] text-fg leading-tight">高考我帮你</h3>
                        <span className="px-1.5 py-0.5 bg-fg text-background text-[10px] font-bold rounded">Beta</span>
                      </div>
                      <p className="text-[13px] text-fg-tertiary mt-1">专业高考顾问</p>
                   </div>
                </div>
                <p className="text-[13px] text-fg-secondary leading-relaxed line-clamp-3 mb-6 flex-1">
                  考前刷真题作文，考后一分一段换算，报志愿查院校专业，一站式搞定高考全周期。
                </p>
                <div className="flex flex-wrap gap-2 text-[12px]">
                   <span className="px-3 py-1 bg-surface text-fg-secondary rounded-md">高考真题</span>
                   <span className="px-3 py-1 bg-surface text-fg-secondary rounded-md">一分一段</span>
                   <span className="px-3 py-1 bg-surface text-fg-secondary rounded-md">志愿填报</span>
                </div>
             </div>

             {/* Card 3 */}
             <div className="bg-white rounded-2xl p-6 shadow-sm hover:shadow-md transition-shadow cursor-pointer flex flex-col h-full border border-border-soft">
                <div className="flex items-start gap-3 mb-4">
                   <img src="https://api.dicebear.com/7.x/avataaars/svg?seed=pro" className="w-12 h-12 rounded-full bg-orange-100" alt="Avatar" />
                   <div>
                      <h3 className="font-bold text-[16px] text-fg leading-tight">高级开发工程师</h3>
                      <p className="text-[13px] text-fg-tertiary mt-1">吴八哥</p>
                   </div>
                </div>
                <p className="text-[13px] text-fg-secondary leading-relaxed line-clamp-3 mb-6 flex-1">
                  10年以上全栈经验，精通多种语言和框架，是团队的技术中坚。为您解决架构设计、代码质量等核心问题。
                </p>
                <div className="flex flex-wrap gap-2 text-[12px]">
                   <span className="px-3 py-1 bg-surface text-fg-secondary rounded-md">高级开发</span>
                   <span className="px-3 py-1 bg-surface text-fg-secondary rounded-md">架构设计</span>
                   <span className="px-3 py-1 bg-surface text-fg-secondary rounded-md">代码质量</span>
                </div>
             </div>

             {/* Card 4 */}
             <div className="bg-white rounded-2xl p-6 shadow-sm hover:shadow-md transition-shadow cursor-pointer flex flex-col h-full border border-border-soft">
                <div className="flex items-start gap-3 mb-4">
                   <img src="https://api.dicebear.com/7.x/avataaars/svg?seed=wtx" className="w-12 h-12 rounded-full bg-fuchsia-100" alt="Avatar" />
                   <div>
                      <h3 className="font-bold text-[16px] text-fg leading-tight">内容创作专家</h3>
                      <p className="text-[13px] text-fg-tertiary mt-1">文博凯</p>
                   </div>
                </div>
                <p className="text-[13px] text-fg-secondary leading-relaxed line-clamp-3 mb-6 flex-1">
                  擅长创作引人入胜的多平台内容，让品牌故事触达目标受众，包含微信公众号、小红书等平台排版与文案策划。
                </p>
                <div className="flex flex-wrap gap-2 text-[12px]">
                   <span className="px-3 py-1 bg-surface text-fg-secondary rounded-md">内容策略</span>
                   <span className="px-3 py-1 bg-surface text-fg-secondary rounded-md">多平台创作</span>
                   <span className="px-3 py-1 bg-surface text-fg-secondary rounded-md">品牌叙事</span>
                </div>
             </div>

             {/* Card 5 */}
             <div className="bg-white rounded-2xl p-6 shadow-sm hover:shadow-md transition-shadow cursor-pointer flex flex-col h-full border border-border-soft">
                <div className="flex items-start gap-3 mb-4">
                   <img src="https://api.dicebear.com/7.x/avataaars/svg?seed=fb" className="w-12 h-12 rounded-full bg-amber-50 overflow-hidden border border-amber-100" alt="Avatar" />
                   <div>
                      <h3 className="font-bold text-[16px] text-fg leading-tight">行业场景研究员</h3>
                      <p className="text-[13px] text-fg-tertiary mt-1">福帮手</p>
                   </div>
                </div>
                <p className="text-[13px] text-fg-secondary leading-relaxed line-clamp-3 mb-6 flex-1">
                  围绕行业场景锁定关键工作流缺口，并交付补位卡、3天行动计划、项目动作包和唯一下一步。
                </p>
                <div className="flex flex-wrap gap-2 text-[12px]">
                   <span className="px-3 py-1 bg-surface text-fg-secondary rounded-md">行业调研</span>
                   <span className="px-3 py-1 bg-surface text-fg-secondary rounded-md">流程补位</span>
                   <span className="px-3 py-1 bg-surface text-fg-secondary rounded-md">行动包</span>
                </div>
             </div>

             {/* Card 6 */}
             <div className="bg-white rounded-2xl p-6 shadow-sm hover:shadow-md transition-shadow cursor-pointer flex flex-col h-full border border-border-soft">
                <div className="flex items-start gap-3 mb-4">
                   <div className="w-12 h-12 rounded-full bg-[#1C2C54] flex items-center justify-center text-white shrink-0 shadow-inner">
                      <span className="text-2xl font-mono font-bold tracking-tighter">●</span>
                   </div>
                   <div>
                      <div className="flex items-center gap-2">
                        <h3 className="font-bold text-[16px] text-fg leading-tight">资讯速递专家</h3>
                        <span className="text-[10px] bg-amber-50 text-amber-600 border border-amber-200 px-1.5 py-0.5 rounded font-bold flex items-center gap-1">
                           <svg className="w-3 h-3" viewBox="0 0 24 24" fill="currentColor"><path d="M12 2l3 6 6 1-4 4 1 6-6-3-6 3 1-6-4-4 6-1z"/></svg> 特邀专家
                        </span>
                      </div>
                      <p className="text-[13px] text-fg-tertiary mt-1">数字生命卡兹克</p>
                   </div>
                </div>
                <p className="text-[13px] text-fg-secondary leading-relaxed line-clamp-3 mb-6 flex-1">
                  一句话查到每天精选的 AI 模型/产品/行业/论文动态，自动整理成中文简报，免配置免登录。
                </p>
                <div className="flex flex-wrap gap-2 text-[12px]">
                   <span className="px-3 py-1 bg-surface text-fg-secondary rounded-md">AI 资讯</span>
                   <span className="px-3 py-1 bg-surface text-fg-secondary rounded-md">每日简报</span>
                   <span className="px-3 py-1 bg-surface text-fg-secondary rounded-md">AI 行业动态</span>
                </div>
             </div>

             {/* Card 7 */}
             <div className="bg-white rounded-2xl p-6 shadow-sm hover:shadow-md transition-shadow cursor-pointer flex flex-col h-full border border-border-soft">
                <div className="flex items-start gap-3 mb-4">
                   <img src="https://api.dicebear.com/7.x/avataaars/svg?seed=wxm" className="w-12 h-12 rounded-full bg-cyan-100" alt="Avatar" />
                   <div>
                      <h3 className="font-bold text-[16px] text-fg leading-tight">微信小程序开发者</h3>
                      <p className="text-[13px] text-fg-tertiary mt-1">小程达</p>
                   </div>
                </div>
                <p className="text-[13px] text-fg-secondary leading-relaxed line-clamp-3 mb-6 flex-1">
                  精通微信小程序开发框架和生态，打造流畅微信原生体验应用。
                </p>
                <div className="flex flex-wrap gap-2 text-[12px]">
                   <span className="px-3 py-1 bg-surface text-fg-secondary rounded-md">小程序开发</span>
                   <span className="px-3 py-1 bg-surface text-fg-secondary rounded-md">微信生态</span>
                   <span className="px-3 py-1 bg-surface text-fg-secondary rounded-md">WXML开发</span>
                </div>
             </div>

             {/* Card 8 */}
             <div className="bg-white rounded-2xl p-6 shadow-sm hover:shadow-md transition-shadow cursor-pointer flex flex-col h-full border border-border-soft">
                <div className="flex items-start gap-3 mb-4">
                   <div className="w-12 h-12 rounded-full bg-orange-100 flex items-center justify-center text-orange-500 shrink-0">
                      <span className="text-xl font-bold">O</span>
                   </div>
                   <div>
                      <h3 className="font-bold text-[16px] text-fg leading-tight">创业伙伴</h3>
                      <p className="text-[13px] text-fg-tertiary mt-1">林正刚</p>
                   </div>
                </div>
                <p className="text-[13px] text-fg-secondary leading-relaxed line-clamp-3 mb-6 flex-1">
                  创业庄园的24小时灯塔，基于林正刚老师50年企业管理经验框架，帮助OPC创业者把选择做对。
                </p>
                <div className="flex flex-wrap gap-2 text-[12px]">
                   <span className="px-3 py-1 bg-surface text-fg-secondary rounded-md">创业管家</span>
                   <span className="px-3 py-1 bg-surface text-fg-secondary rounded-md">GTM策略</span>
                   <span className="px-3 py-1 bg-surface text-fg-secondary rounded-md">OPC一人公司</span>
                </div>
             </div>
          </div>
        </section>
      </div>
    </div>
  );
}
