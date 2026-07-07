from pptx import Presentation
from pptx.util import Inches, Pt
from pptx.dml.color import RGBColor
from pptx.enum.text import PP_ALIGN, MSO_ANCHOR
from pptx.enum.shapes import MSO_SHAPE
import os

# Create presentation
prs = Presentation()
prs.slide_width = Inches(13.333)
prs.slide_height = Inches(7.5)

# Colors
DARK_BG = RGBColor(0x0A, 0x0A, 0x12)
ACCENT_BLUE = RGBColor(0x00, 0x88, 0xFF)
ACCENT_CYAN = RGBColor(0x00, 0xDD, 0xCC)
WHITE = RGBColor(0xFF, 0xFF, 0xFF)
GRAY_LIGHT = RGBColor(0xCC, 0xCC, 0xCC)
GRAY_MID = RGBColor(0x88, 0x88, 0x99)


def add_bg(slide, color=DARK_BG):
    background = slide.background
    fill = background.fill
    fill.solid()
    fill.fore_color.rgb = color


def add_text_box(slide, left, top, width, height, text, font_size=18, bold=False, color=WHITE, align=PP_ALIGN.LEFT, font_name='Microsoft YaHei'):
    txBox = slide.shapes.add_textbox(Inches(left), Inches(top), Inches(width), Inches(height))
    tf = txBox.text_frame
    tf.word_wrap = True
    p = tf.paragraphs[0]
    p.text = text
    p.font.size = Pt(font_size)
    p.font.bold = bold
    p.font.color.rgb = color
    p.font.name = font_name
    p.alignment = align
    return txBox


def add_bullet_list(slide, left, top, width, height, items, font_size=16, color=WHITE, bullet_color=ACCENT_BLUE, font_name='Microsoft YaHei'):
    txBox = slide.shapes.add_textbox(Inches(left), Inches(top), Inches(width), Inches(height))
    tf = txBox.text_frame
    tf.word_wrap = True
    for i, item in enumerate(items):
        if i == 0:
            p = tf.paragraphs[0]
        else:
            p = tf.add_paragraph()
        p.text = "▸  " + item
        p.font.size = Pt(font_size)
        p.font.color.rgb = color
        p.font.name = font_name
        p.space_after = Pt(12)
    return txBox


def add_accent_line(slide, left, top, width, color=ACCENT_BLUE):
    line = slide.shapes.add_shape(MSO_SHAPE.RECTANGLE, Inches(left), Inches(top), Inches(width), Inches(0.015))
    line.fill.solid()
    line.fill.fore_color.rgb = color
    line.line.fill.background()


def add_card(slide, left, top, width, height, title, body, title_color=ACCENT_BLUE):
    shape = slide.shapes.add_shape(MSO_SHAPE.ROUNDED_RECTANGLE, Inches(left), Inches(top), Inches(width), Inches(height))
    shape.fill.solid()
    shape.fill.fore_color.rgb = RGBColor(0x14, 0x14, 0x22)
    shape.line.color.rgb = RGBColor(0x22, 0x22, 0x35)
    shape.line.width = Pt(1)
    
    # Title
    add_text_box(slide, left + 0.2, top + 0.15, width - 0.4, 0.4, title, font_size=14, bold=True, color=title_color)
    # Body
    add_text_box(slide, left + 0.2, top + 0.5, width - 0.4, height - 0.6, body, font_size=12, color=GRAY_LIGHT)


# ===== SLIDE 1: Cover =====
slide = prs.slides.add_slide(prs.slide_layouts[6])  # blank
add_bg(slide)
add_text_box(slide, 0.8, 2.0, 11.7, 1.0, "Cozmio × Injective", font_size=54, bold=True, color=WHITE)
add_text_box(slide, 0.8, 3.0, 11.7, 0.6, "让 AI Agent 拥有链上记忆与金融感知", font_size=28, color=ACCENT_CYAN)
add_accent_line(slide, 0.8, 3.6, 2.5)
add_text_box(slide, 0.8, 4.0, 11.7, 0.6, "Injective 新星计划 · 2026", font_size=18, color=GRAY_MID)
add_text_box(slide, 0.8, 5.0, 11.7, 0.6, "本地优先 · 隐私保障 · 主动式智能 · 插件级链上集成", font_size=16, color=GRAY_MID)

# ===== SLIDE 2: 团队介绍 =====
slide = prs.slides.add_slide(prs.slide_layouts[6])
add_bg(slide)
add_text_box(slide, 0.8, 0.5, 11.7, 0.6, "团队介绍", font_size=36, bold=True, color=WHITE)
add_accent_line(slide, 0.8, 1.05, 1.5)

add_text_box(slide, 0.8, 1.4, 5.5, 0.5, "吴金鸿 (Claudian)", font_size=24, bold=True, color=ACCENT_BLUE)
add_text_box(slide, 0.8, 1.9, 5.5, 0.4, "创始人 & 全栈工程师", font_size=16, color=GRAY_LIGHT)
add_bullet_list(slide, 0.8, 2.4, 5.5, 3.5, [
    "珠海城市职业技术学院 · 电气自动化 · 2027届",
    "3年独立完成 17+ 项目，覆盖嵌入式到 Agent OS",
    "15K+ 行 Rust 代码，55 个子模块",
    "公众号 Claudian 主理人，30+ 篇深度技术文章",
    "WAIC 华南第13名 / 央视《赢在AI+》入围 / 抖音 AI创变者三等奖",
    "技术栈：Rust · Tauri · React · Next.js · ESP32 · MCP 协议"
], font_size=14, color=GRAY_LIGHT)

add_text_box(slide, 6.8, 1.4, 5.5, 0.5, "核心项目矩阵", font_size=20, bold=True, color=ACCENT_CYAN)
add_bullet_list(slide, 6.8, 1.9, 5.5, 3.5, [
    "Cozmio AI Box — 本地优先桌面 Agent OS",
    "ClawSense — AI 接触硬件的 MCP 桥梁",
    "OpenClaw — Rust+WinUI3 桌面客户端",
    "AEP — Agent Experience Protocol",
    "Neuro — 实时语音 AI 数字人",
    "Turbo Editor Next — 50+ 语言代码编辑器",
    "PPTGen SaaS — AI 演示文稿生成",
    "AcuBot — Next.js+Three.js 针灸机器人官网"
], font_size=13, color=GRAY_LIGHT)

# ===== SLIDE 3: 项目简介 =====
slide = prs.slides.add_slide(prs.slide_layouts[6])
add_bg(slide)
add_text_box(slide, 0.8, 0.5, 11.7, 0.6, "项目简介：Cozmio 是什么", font_size=36, bold=True, color=WHITE)
add_accent_line(slide, 0.8, 1.05, 1.5)
add_text_box(slide, 0.8, 1.3, 11.7, 0.5, "不是聊天机器人，是 Agent OS —— 本地优先、隐私保障的主动式桌面 AI 操作系统", font_size=20, color=ACCENT_CYAN)

add_card(slide, 0.8, 2.0, 2.7, 2.2, "Screen Memory", "1Hz 屏幕 OCR + 视频帧捕获\n本地 PaddleOCR 离线推理\n数据 100% 留在本地 SQLite\n焦点窗口追踪 + 滚动缓冲区")
add_card(slide, 3.7, 2.0, 2.7, 2.2, "Recall Agent", "ReAct 框架查证引擎\n4 工具（grep/read/glob/write）\n在 World 与 Memory 中高精度检索\n基于事实引用回答")
add_card(slide, 6.6, 2.0, 2.7, 2.2, "Memory Curator", "Sleep-Dream 飞轮整理\n自动提炼 lessons & procedures\n对抗长上下文过载\n三触发：轮次/会话/空闲调度")
add_card(slide, 9.5, 2.0, 2.7, 2.2, "Pebble D1", "ESP32-S3 可穿戴硬件\n离线音频 + SD 卡持久化\nWiFi 自动同步到桌面\n感知边界从数字到物理")

add_text_box(slide, 0.8, 4.5, 11.7, 0.4, "Bronze → Silver → Gold 三层数据流：语义解释权永远归 AI，不归硬编码规则", font_size=16, color=GRAY_LIGHT, align=PP_ALIGN.CENTER)
add_text_box(slide, 0.8, 5.0, 11.7, 0.4, "Bronze (原始世界)  →  Silver (机械派生)  →  Gold (模型消费)", font_size=18, bold=True, color=ACCENT_BLUE, align=PP_ALIGN.CENTER)

# ===== SLIDE 4: 痛点与解决方案 =====
slide = prs.slides.add_slide(prs.slide_layouts[6])
add_bg(slide)
add_text_box(slide, 0.8, 0.5, 11.7, 0.6, "痛点与解决方案", font_size=36, bold=True, color=WHITE)
add_accent_line(slide, 0.8, 1.05, 1.5)

add_text_box(slide, 0.8, 1.3, 5.5, 0.4, "痛点 1：AI 是「被动问答机」", font_size=20, bold=True, color=RGBColor(0xFF, 0x55, 0x55))
add_text_box(slide, 0.8, 1.75, 5.5, 1.0, "ChatGPT / Claude 每次对话从零开始，不知道你当前打开了什么窗口、在编辑哪个文件。每天 ~30 分钟浪费在重述上下文。", font_size=14, color=GRAY_LIGHT)

add_text_box(slide, 6.8, 1.3, 5.5, 0.4, "解决方案 1：主动式 Screen Memory", font_size=20, bold=True, color=ACCENT_CYAN)
add_text_box(slide, 6.8, 1.75, 5.5, 1.0, "Cozmio 以 1Hz 频率持续观察屏幕，在本地构建「世界模型」。当你需要帮助时，它已经知道你在做什么——主动伸出援手。", font_size=14, color=GRAY_LIGHT)

add_text_box(slide, 0.8, 3.0, 5.5, 0.4, "痛点 2：Injective Agent 缺「认知层」", font_size=20, bold=True, color=RGBColor(0xFF, 0x55, 0x55))
add_text_box(slide, 0.8, 3.45, 5.5, 1.0, "Injective 的 Agent 基础设施已就绪（ERC-8004 + MCP + 费用路由），但 Registry 实际为空。Agent 有身份、能交易，却没有记忆、没有自我进化、没有物理世界的锚点。", font_size=14, color=GRAY_LIGHT)

add_text_box(slide, 6.8, 3.0, 5.5, 0.4, "解决方案 2：Injective Space", font_size=20, bold=True, color=ACCENT_CYAN)
add_text_box(slide, 6.8, 3.45, 5.5, 1.0, "Cozmio 给 Injective Agent 带来三层能力：记忆（LatentWorld 信号管道）、进化（fee_ledger 反馈闭环）、硬件（Pebble D1 物理显示）。让 Agent 从「交易工具」进化为「认知实体」。", font_size=14, color=GRAY_LIGHT)

add_text_box(slide, 0.8, 4.8, 11.7, 0.4, "一句话定位：Cozmio 是 Injective 生态第一个「非金融 Agent」—— 我们不做交易机器人，我们做 Agent 的认知基础设施。", font_size=18, bold=True, color=ACCENT_BLUE, align=PP_ALIGN.CENTER)

# ===== SLIDE 5: 产品与解决方案 =====
slide = prs.slides.add_slide(prs.slide_layouts[6])
add_bg(slide)
add_text_box(slide, 0.8, 0.5, 11.7, 0.6, "产品与解决方案：Injective Space", font_size=36, bold=True, color=WHITE)
add_accent_line(slide, 0.8, 1.05, 1.5)
add_text_box(slide, 0.8, 1.2, 11.7, 0.4, "可激活的领域空间 —— 插件级集成，不改一行现有代码，装上去生效、拔下来消失", font_size=18, color=ACCENT_CYAN)

add_card(slide, 0.8, 1.8, 3.7, 2.3, "World Territory UI", "主窗口显示 Agent 世界地图\nInjective 作为「可解锁领域」出现\n激活后：主题灰→蓝、Agent 变大、信号流出现\n退出后：完整回到通用状态")
add_card(slide, 4.7, 1.8, 3.7, 2.3, "ERC-8004 链上身份", "Node.js sidecar 一次性注册\n铸造 NFT 作为 Agent 链上护照\nRecall Agent 注册为 data 类型\n30 秒完成，8004scan.io 可审计")
add_card(slide, 8.6, 1.8, 3.7, 2.3, "MCP + Trading Skills", "Injective MCP Server 30+ 工具\n官方 Trading Skills 4 模块\n自定义 Skill 编排领域行为\n市场数据 / 账户 / 代币 / 链分析")

add_card(slide, 0.8, 4.3, 3.7, 2.0, "市场信号管道", "每 30s 轮询 Injective LCD API\n市场价格走 Bronze→Silver→Gold\n与屏幕信号同一条管道\nAgent 回答：「NVDA 跌 3.4%，你昨天看时还在 135.2」")
add_card(slide, 4.7, 4.3, 3.7, 2.0, "经济进化闭环", "费用路由 → fee_ledger.jsonl\nSkill 读取收入趋势 → 进化引擎\n收入下降 → 改进服务质量\n收入上升 → 保持当前配置")
add_card(slide, 8.6, 4.3, 3.7, 2.0, "Pebble D1 硬件锚点", "物理屏幕显示 Agent 状态\nNVDA 价格 + 24h 变动 + 链上收入\n物理按钮触发市场查询\n感知边界从数字延伸到物理")

# ===== SLIDE 6: 技术亮点 =====
slide = prs.slides.add_slide(prs.slide_layouts[6])
add_bg(slide)
add_text_box(slide, 0.8, 0.5, 11.7, 0.6, "技术亮点", font_size=36, bold=True, color=WHITE)
add_accent_line(slide, 0.8, 1.05, 1.5)

add_text_box(slide, 0.8, 1.3, 11.7, 0.4, "插件级集成 —— 零侵入现有架构，全部通过已有扩展点接入", font_size=18, color=ACCENT_CYAN)

add_bullet_list(slide, 0.8, 1.8, 5.5, 2.8, [
    "不改 cozmio_world 代码：source_type 用字符串而非新枚举",
    "不改 cozmio_skills 代码：fee_ledger 通过 Skill 文件传递",
    "不改 cozmio_mcp 代码：仅添加配置条目",
    "不改主循环提示词：领域行为由 Skill 编排",
    "新增独立 crate：cozmio_injective，Package by Feature"
], font_size=14, color=GRAY_LIGHT)

add_text_box(slide, 6.8, 1.3, 5.5, 0.4, "LatentWorld 信号管道 —— 市场数据与屏幕数据同一条 Bronze→Silver→Gold 管线", font_size=16, bold=True, color=ACCENT_BLUE)
add_bullet_list(slide, 6.8, 1.8, 5.5, 2.8, [
    "write_signal() 公共 API 注入，Python daemon 无需认识「市场信号」",
    "Gold 层注意力包自然包含「市场+屏幕」交叉模式",
    "Agent 回答关联用户行为与市场行情",
    "纯算法做词频，Embedding 做聚类，原始内容直通 LLM"
], font_size=14, color=GRAY_LIGHT)

add_text_box(slide, 0.8, 4.5, 11.7, 0.4, "核心架构：激活层 → 输入层 → 消化层 → 输出层，四层闭环", font_size=16, color=GRAY_LIGHT, align=PP_ALIGN.CENTER)
add_text_box(slide, 0.8, 5.0, 11.7, 0.4, "World Territory UI  →  Skill + MCP + SDK  →  Bronze→Silver→Gold  →  Recall + Curator + Evolution", font_size=16, bold=True, color=ACCENT_BLUE, align=PP_ALIGN.CENTER)

# ===== SLIDE 7: 市场与竞争分析 =====
slide = prs.slides.add_slide(prs.slide_layouts[6])
add_bg(slide)
add_text_box(slide, 0.8, 0.5, 11.7, 0.6, "市场与竞争分析", font_size=36, bold=True, color=WHITE)
add_accent_line(slide, 0.8, 1.05, 1.5)

add_text_box(slide, 0.8, 1.3, 5.5, 0.4, "Agent OS 市场", font_size=20, bold=True, color=ACCENT_BLUE)
add_bullet_list(slide, 0.8, 1.75, 5.5, 2.5, [
    "TAM：全球 AI Agent/助手市场 $50B+ (2030)",
    "SAM：桌面 Agent + 本地优先细分 $5B+",
    "SOM：初期可触达 $100M+（中国开发者 200万 + 全球隐私优先 50万）",
    "隐私法规收紧 + 本地推理成本下降 = 增速超全局 AI 市场 2x"
], font_size=14, color=GRAY_LIGHT)

add_text_box(slide, 6.8, 1.3, 5.5, 0.4, "Injective 生态空白", font_size=20, bold=True, color=ACCENT_BLUE)
add_bullet_list(slide, 6.8, 1.75, 5.5, 2.5, [
    "Agent Registry 实际为空 — 基础设施就绪，应用几乎空白",
    "没有游戏类 dApp、没有社交类 dApp",
    "NFT 生态薄弱（仅 Talis 一个市场）",
    "没有 AI × 现实世界（IoT/硬件）项目",
    "没有面向非交易用户的 AI 产品"
], font_size=14, color=GRAY_LIGHT)

add_text_box(slide, 0.8, 4.3, 11.7, 0.4, "竞品对比：我们不做另一个 AI 助手，我们是全新品类", font_size=18, bold=True, color=ACCENT_CYAN, align=PP_ALIGN.CENTER)

add_text_box(slide, 0.8, 4.8, 11.7, 1.5, 
"ChatGPT/Claude  —  云端被动问答，无屏幕感知，无本地记忆，无链上身份\n"
"Copilot/Gemini  —  IDE 内嵌，无主动观察，无隐私保障，无 Agent 进化\n"
"本地 LLM 工具   —  命令行聊天，无结构化记忆，无算力协调，无硬件生态\n"
"Cozmio          —  Agent OS：1Hz 屏幕感知 + 三层记忆 + 主动交互 + 软硬一体 + 链上身份",
font_size=14, color=GRAY_LIGHT)

# ===== SLIDE 8: 未来路线图 =====
slide = prs.slides.add_slide(prs.slide_layouts[6])
add_bg(slide)
add_text_box(slide, 0.8, 0.5, 11.7, 0.6, "未来路线图", font_size=36, bold=True, color=WHITE)
add_accent_line(slide, 0.8, 1.05, 1.5)

add_text_box(slide, 0.8, 1.3, 3.5, 0.4, "Phase 1：参赛 MVP（2026.06-07）", font_size=18, bold=True, color=ACCENT_BLUE)
add_bullet_list(slide, 0.8, 1.75, 3.5, 2.0, [
    "注册 1 个 ERC-8004 Agent（testnet）",
    "MCP Server 连接 + 1 笔 testnet 交易",
    "市场信号注入 + World Territory UI",
    "Pebble D1 硬件状态显示"
], font_size=13, color=GRAY_LIGHT)

add_text_box(slide, 4.5, 1.3, 3.5, 0.4, "Phase 2：生态深化（2026.08-10）", font_size=18, bold=True, color=ACCENT_CYAN)
add_bullet_list(slide, 4.5, 1.75, 3.5, 2.0, [
    "注册 Curator / Observer / Evolution 多 Agent",
    "A2A Commerce 技能出售数据馈送",
    "主网费用路由验证 + 真实收入",
    "Builder Codes 集成，从所有交易者赚取费用"
], font_size=13, color=GRAY_LIGHT)

add_text_box(slide, 8.2, 1.3, 3.5, 0.4, "Phase 3：商业化（2026.11-2027）", font_size=18, bold=True, color=RGBColor(0x88, 0xFF, 0x88))
add_bullet_list(slide, 8.2, 1.75, 3.5, 2.0, [
    "Pro 订阅：高级 Injective 策略 + 多模型路由",
    "Enterprise：私有部署 + 合规审计 + SLA",
    "Pebble D1 小批量量产 + 品牌溢价",
    "1000 付费用户 or 10 家企业 POC"
], font_size=13, color=GRAY_LIGHT)

add_text_box(slide, 0.8, 4.0, 11.7, 0.4, "长期愿景：Cozmio Protocol 成为本地 Agent 互操作标准，Injective 成为 Agent 金融层首选链", font_size=16, bold=True, color=WHITE, align=PP_ALIGN.CENTER)
add_text_box(slide, 0.8, 4.5, 11.7, 0.4, "2031 目标：全球 100 万+ 月活 · 10 万+ 付费 · 年营收 ¥50M+ · 3+ 硬件厂商采纳 Cozmio Protocol", font_size=14, color=GRAY_MID, align=PP_ALIGN.CENTER)

# ===== SLIDE 9: 结束页 =====
slide = prs.slides.add_slide(prs.slide_layouts[6])
add_bg(slide)
add_text_box(slide, 0.8, 2.5, 11.7, 1.0, "Cozmio × Injective", font_size=54, bold=True, color=WHITE, align=PP_ALIGN.CENTER)
add_text_box(slide, 0.8, 3.5, 11.7, 0.6, "让 AI Agent 从「交易工具」进化为「认知实体」", font_size=24, color=ACCENT_CYAN, align=PP_ALIGN.CENTER)
add_accent_line(slide, 5.4, 4.2, 2.5)
add_text_box(slide, 0.8, 4.5, 11.7, 0.6, "Injective 生态第一个非金融 Agent — 记忆 · 进化 · 硬件 · 链上", font_size=18, color=GRAY_MID, align=PP_ALIGN.CENTER)
add_text_box(slide, 0.8, 5.3, 11.7, 0.6, "吴金鸿 (Claudian)  |  公众号：Claudian  |  GitHub: github.com/cozmio-agent", font_size=14, color=GRAY_MID, align=PP_ALIGN.CENTER)

# Save
output_path = r"D:\C_Projects\Agent\cozmio\docs\Injective_新星计划_路演简报.pptx"
prs.save(output_path)
print(f"PPT saved to: {output_path}")
