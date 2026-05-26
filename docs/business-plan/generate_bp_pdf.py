# -*- coding: utf-8 -*-
"""Generate Cozmio AI Box PDF for competition submission."""

from reportlab.lib.pagesizes import A4
from reportlab.lib.units import mm
from reportlab.lib.styles import getSampleStyleSheet, ParagraphStyle
from reportlab.lib.colors import HexColor, black, white
from reportlab.platypus import (
    SimpleDocTemplate, Paragraph, Spacer, Table, TableStyle,
    PageBreak, HRFlowable, KeepTogether
)
from reportlab.lib.enums import TA_LEFT, TA_CENTER, TA_RIGHT
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
import os

# Try to register Chinese font
try:
    pdfmetrics.registerFont(TTFont('SimHei', 'C:/Windows/Fonts/simhei.ttf'))
    CHINESE_FONT = 'SimHei'
except:
    try:
        pdfmetrics.registerFont(TTFont('Microsoft YaHei', 'C:/Windows/Fonts/msyh.ttc'))
        CHINESE_FONT = 'Microsoft YaHei'
    except:
        CHINESE_FONT = 'Helvetica'

WIDTH, HEIGHT = A4
MARGIN = 20 * mm

# Colors
PRIMARY = HexColor('#1a1a2e')
ACCENT = HexColor('#16213e')
HIGHLIGHT = HexColor('#0f3460')
TEXT_GRAY = HexColor('#4a4a4a')
LIGHT_BG = HexColor('#f5f5f5')

def create_styles():
    styles = getSampleStyleSheet()

    styles.add(ParagraphStyle(
        name='DocTitle',
        fontName=CHINESE_FONT,
        fontSize=28,
        leading=34,
        textColor=white,
        alignment=TA_CENTER,
        spaceAfter=6,
    ))
    styles.add(ParagraphStyle(
        name='DocSubtitle',
        fontName=CHINESE_FONT,
        fontSize=14,
        leading=18,
        textColor=HexColor('#cccccc'),
        alignment=TA_CENTER,
        spaceAfter=4,
    ))
    styles.add(ParagraphStyle(
        name='SectionTitle',
        fontName=CHINESE_FONT,
        fontSize=16,
        leading=20,
        textColor=PRIMARY,
        spaceBefore=16,
        spaceAfter=8,
        borderPadding=(0, 0, 4, 0),
    ))
    styles.add(ParagraphStyle(
        name='SubTitle',
        fontName=CHINESE_FONT,
        fontSize=12,
        leading=16,
        textColor=HIGHLIGHT,
        spaceBefore=10,
        spaceAfter=6,
    ))
    styles.add(ParagraphStyle(
        name='MyBodyText',
        fontName=CHINESE_FONT,
        fontSize=10,
        leading=15,
        textColor=TEXT_GRAY,
        spaceBefore=4,
        spaceAfter=4,
    ))
    styles.add(ParagraphStyle(
        name='MyBulletText',
        fontName=CHINESE_FONT,
        fontSize=10,
        leading=14,
        textColor=TEXT_GRAY,
        spaceBefore=2,
        spaceAfter=2,
        leftIndent=12,
        bulletIndent=0,
    ))
    styles.add(ParagraphStyle(
        name='Caption',
        fontName=CHINESE_FONT,
        fontSize=9,
        leading=12,
        textColor=HexColor('#888888'),
        alignment=TA_CENTER,
        spaceAfter=8,
    ))
    styles.add(ParagraphStyle(
        name='Footer',
        fontName=CHINESE_FONT,
        fontSize=8,
        leading=10,
        textColor=HexColor('#999999'),
        alignment=TA_CENTER,
    ))
    return styles

def add_cover_page(story, styles):
    """Add cover page with dark background."""
    # Cover spacer
    story.append(Spacer(1, 50*mm))

    # Title block on colored background
    title_data = [[Paragraph('Cozmio AI Box', styles['DocTitle'])]]
    title_table = Table(title_data, colWidths=[WIDTH - 2*MARGIN])
    title_table.setStyle(TableStyle([
        ('BACKGROUND', (0, 0), (-1, -1), PRIMARY),
        ('TOPPADDING', (0, 0), (-1, -1), 20),
        ('BOTTOMPADDING', (0, 0), (-1, -1), 20),
        ('LEFTPADDING', (0, 0), (-1, -1), 20),
        ('RIGHTPADDING', (0, 0), (-1, -1), 20),
    ]))
    story.append(title_table)

    story.append(Spacer(1, 4*mm))

    subtitle_data = [[Paragraph('面向 Agent 时代的端侧持续上下文记忆引擎', styles['DocSubtitle'])]]
    subtitle_table = Table(subtitle_data, colWidths=[WIDTH - 2*MARGIN])
    subtitle_table.setStyle(TableStyle([
        ('BACKGROUND', (0, 0), (-1, -1), ACCENT),
        ('TOPPADDING', (0, 0), (-1, -1), 12),
        ('BOTTOMPADDING', (0, 0), (-1, -1), 12),
        ('LEFTPADDING', (0, 0), (-1, -1), 20),
        ('RIGHTPADDING', (0, 0), (-1, -1), 20),
    ]))
    story.append(subtitle_table)

    story.append(Spacer(1, 30*mm))

    # Tagline
    tagline = Paragraph('你工作，它观察。需要时主动出手，不需要时安静在桌边。', styles['MyBodyText'])
    tagline_data = [[tagline]]
    tagline_table = Table(tagline_data, colWidths=[WIDTH - 2*MARGIN])
    tagline_table.setStyle(TableStyle([
        ('ALIGN', (0, 0), (-1, -1), 'CENTER'),
    ]))
    story.append(tagline_table)

    story.append(Spacer(1, 40*mm))

    # Competition info
    info_text = Paragraph('WAIC OPC 独立先锋挑战赛 · 创业赛道', styles['Caption'])
    info_data = [[info_text]]
    info_table = Table(info_data, colWidths=[WIDTH - 2*MARGIN])
    info_table.setStyle(TableStyle([
        ('ALIGN', (0, 0), (-1, -1), 'CENTER'),
    ]))
    story.append(info_table)

    story.append(Spacer(1, 4*mm))

    date_text = Paragraph('2026 年 5 月', styles['Caption'])
    date_data = [[date_text]]
    date_table = Table(date_data, colWidths=[WIDTH - 2*MARGIN])
    date_table.setStyle(TableStyle([
        ('ALIGN', (0, 0), (-1, -1), 'CENTER'),
    ]))
    story.append(date_table)

    story.append(PageBreak())

def add_section_header(story, styles, title, number=None):
    """Add a section header with number."""
    if number:
        header_text = f'{number}. {title}'
    else:
        header_text = title

    data = [[Paragraph(header_text, styles['SectionTitle'])]]
    table = Table(data, colWidths=[WIDTH - 2*MARGIN])
    table.setStyle(TableStyle([
        ('LINEBELOW', (0, 0), (-1, -1), 1, HIGHLIGHT),
        ('TOPPADDING', (0, 0), (-1, -1), 8),
        ('BOTTOMPADDING', (0, 0), (-1, -1), 4),
    ]))
    story.append(table)

def create_bullet_list(items, styles):
    """Create a bulleted list."""
    result = []
    for item in items:
        result.append(Paragraph(f'• {item}', styles['MyBulletText']))
    return result

def create_simple_table(data, col_widths, styles):
    """Create a simple styled table."""
    table = Table(data, colWidths=col_widths)
    table.setStyle(TableStyle([
        ('BACKGROUND', (0, 0), (-1, 0), LIGHT_BG),
        ('TEXTCOLOR', (0, 0), (-1, 0), PRIMARY),
        ('FONTNAME', (0, 0), (-1, 0), CHINESE_FONT),
        ('FONTNAME', (0, 1), (-1, -1), CHINESE_FONT),
        ('FONTSIZE', (0, 0), (-1, -1), 9),
        ('ALIGN', (0, 0), (-1, -1), 'LEFT'),
        ('VALIGN', (0, 0), (-1, -1), 'MIDDLE'),
        ('GRID', (0, 0), (-1, -1), 0.5, HexColor('#dddddd')),
        ('TOPPADDING', (0, 0), (-1, -1), 6),
        ('BOTTOMPADDING', (0, 0), (-1, -1), 6),
        ('LEFTPADDING', (0, 0), (-1, -1), 8),
        ('RIGHTPADDING', (0, 0), (-1, -1), 8),
    ]))
    return table

def build_pdf():
    """Build the complete PDF."""
    output_path = os.path.join(os.path.dirname(__file__), 'BP-Cozmio-AI-Box-Competition.pdf')

    doc = SimpleDocTemplate(
        output_path,
        pagesize=A4,
        leftMargin=MARGIN,
        rightMargin=MARGIN,
        topMargin=MARGIN,
        bottomMargin=MARGIN,
    )

    styles = create_styles()
    story = []

    # Cover page
    add_cover_page(story, styles)

    # Section 1: One-liner
    add_section_header(story, styles, '项目一句话介绍', '01')
    story.append(Spacer(1, 4*mm))
    story.append(Paragraph(
        'Cozmio AI Box 是一个本地 AI 推理硬件。它持续理解用户的桌面工作现场，'
        '沉淀长期上下文记忆，并在用户确认后，把正确的上下文交给 Claude Code、Codex、'
        'OpenCode、OpenClaw、Hermes 等 Agent 执行任务。',
        styles['MyBodyText']
    ))
    story.append(Spacer(1, 3*mm))
    story.append(Paragraph('核心定位：Agent 负责执行，Cozmio 负责上下文。', styles['SubTitle']))

    story.append(Spacer(1, 8*mm))

    # Section 2: Problem
    add_section_header(story, styles, '解决什么问题', '02')
    story.append(Spacer(1, 4*mm))
    story.append(Paragraph('Agent 已经会干活，但上下文仍然靠用户手动整理。', styles['SubTitle']))
    story.append(Spacer(1, 3*mm))

    problem_bullets = [
        '每次任务都要重新解释背景——复制错误信息、指出相关文件、描述项目目标',
        '工作上下文分散在 IDE、浏览器、文档、表格、邮件、截图里，Agent 看不到',
        '所有交互都靠用户手动触发，Agent 无法主动理解用户当前工作现场',
        '云端调用成本高，不适合处理所有高频上下文判断',
        'Agent 缺少长期记忆，无法越用越懂用户',
    ]
    story.extend(create_bullet_list(problem_bullets, styles))

    story.append(Spacer(1, 8*mm))

    # Section 3: Solution
    add_section_header(story, styles, 'Cozmio 的解决方案', '03')
    story.append(Spacer(1, 4*mm))
    story.append(Paragraph(
        'Cozmio AI Box 由三层组成：本地推理硬件 + 持续上下文记忆 + Agent 执行入口。',
        styles['MyBodyText']
    ))
    story.append(Spacer(1, 4*mm))

    # Solution layers table
    layer_data = [
        ['第一层', '本地推理硬件', '承担高频上下文处理：窗口识别、轻量判断、敏感过滤、本地记忆'],
        ['第二层', '持续上下文记忆', '记住项目、任务、偏好、历史执行结果，越用越懂用户'],
        ['第三层', 'Agent 执行入口', 'Relay Engine 将任务派发给 Claude Code / Codex / OpenClaw 等'],
    ]
    layer_table = create_simple_table(layer_data,
                                       [30*mm, 35*mm, WIDTH - 2*MARGIN - 65*mm],
                                       styles)
    story.append(layer_table)

    story.append(Spacer(1, 8*mm))

    # Section 4: Workflow
    add_section_header(story, styles, '产品工作流', '04')
    story.append(Spacer(1, 4*mm))

    workflow_steps = [
        ('Window Monitor', '持续观察前台窗口、应用状态、截图和任务变化'),
        ('端侧模型', '本地判断当前任务意图、敏感信息和触发时机'),
        ('Context Memory', '调用历史项目、任务和用户偏好记忆'),
        ('Context Pack', '生成可交给 Agent 的任务包：目标、背景、文件、限制'),
        ('用户确认', '决定是否允许调用 Agent 及权限范围'),
        ('Relay Engine', '将任务派发给 Claude Code / Codex 等 Agent'),
        ('Agent 执行', '读文件、改代码、跑命令、执行自动化任务'),
        ('结果回传', '进度、日志、结果、失败原因回到 Cozmio'),
        ('记忆更新', '用户反馈写回长期记忆，下一次判断更准确'),
    ]

    for i, (title, desc) in enumerate(workflow_steps, 1):
        step_data = [[
            Paragraph(f'{i}', styles['Caption']),
            Paragraph(f'<b>{title}</b>', styles['MyBodyText']),
            Paragraph(desc, styles['MyBodyText']),
        ]]
        step_table = Table(step_data, colWidths=[10*mm, 45*mm, WIDTH - 2*MARGIN - 55*mm])
        step_table.setStyle(TableStyle([
            ('ALIGN', (0, 0), (0, 0), 'CENTER'),
            ('VALIGN', (0, 0), (-1, -1), 'MIDDLE'),
            ('TOPPADDING', (0, 0), (-1, -1), 4),
            ('BOTTOMPADDING', (0, 0), (-1, -1), 4),
            ('BACKGROUND', (0, 0), (0, 0), LIGHT_BG),
        ]))
        story.append(step_table)
        if i < len(workflow_steps):
            story.append(Spacer(1, 2*mm))

    story.append(PageBreak())

    # Section 5: Core Innovation
    add_section_header(story, styles, '核心创新：持续上下文记忆', '05')
    story.append(Spacer(1, 4*mm))

    innovations = [
        ('从瞬时到持续', '不是一次性 prompt，而是持续积累的工作现场——当前窗口、最近操作、项目历史、用户偏好、执行记录'),
        ('从知道到时机', 'Context Competition 在正确时机调用正确记忆，不是填鸭式塞入所有上下文'),
        ('从用到越用越好', '每次任务结果反馈写回记忆，下一次判断更准——形成越用越好用的飞轮'),
    ]

    for title, desc in innovations:
        story.append(Paragraph(f'<b>{title}</b>：{desc}', styles['MyBodyText']))
        story.append(Spacer(1, 4*mm))

    story.append(Spacer(1, 8*mm))

    # Section 6: Architecture
    add_section_header(story, styles, '技术架构', '06')
    story.append(Spacer(1, 4*mm))

    arch_data = [
        ['模块', '作用'],
        ['Window Monitor', '观察前台窗口、应用状态、截图和工作场景'],
        ['Local Model Runtime', '端侧完成任务识别、上下文压缩、敏感信息过滤'],
        ['Context Competition', '从当前状态和历史记忆中筛选最相关上下文'],
        ['Memory System', '保存项目、任务、偏好、执行记录和用户反馈'],
        ['Relay Engine', '将任务派发给不同 Agent，管理进度、中断和结果回传'],
        ['Permission Layer', '管理用户确认、文件访问、联网权限和敏感数据边界'],
    ]

    arch_table = create_simple_table(arch_data,
                                      [45*mm, WIDTH - 2*MARGIN - 45*mm],
                                      styles)
    story.append(arch_table)

    story.append(Spacer(1, 8*mm))

    # Section 7: Current Progress
    add_section_header(story, styles, '当前进展', '07')
    story.append(Spacer(1, 4*mm))
    story.append(Paragraph('6 周内已完成从桌面端 MVP 到边缘设备验证的核心链路：', styles['MyBodyText']))
    story.append(Spacer(1, 3*mm))

    progress_data = [
        ['已完成模块', '状态'],
        ['桌面端 MVP', '基于 Rust/Tauri，完成监控、判断、派发、确认基本链路'],
        ['Window Monitor', '已实现前台窗口监控与状态捕获'],
        ['Relay Engine V2-V8', '支持心跳检测、任务中断、流式进度、分片上传'],
        ['Context Competition + Memory', '已完成第一版上下文竞争与记忆系统'],
        ['通知与触发', '系统托盘、Toast 通知和 cozmio:// 协议'],
        ['ARM64 部署', 'Box Worker 已在树莓派环境验证通过'],
    ]

    progress_table = create_simple_table(progress_data,
                                          [50*mm, WIDTH - 2*MARGIN - 50*mm],
                                          styles)
    story.append(progress_table)

    story.append(Spacer(1, 8*mm))

    # Section 8: Why Hardware
    add_section_header(story, styles, '为什么需要端侧硬件', '08')
    story.append(Spacer(1, 4*mm))

    hw_reasons = [
        ('常驻能力', '上下文在用户持续工作中产生，需要独立设备长期运行，不抢占主力电脑资源'),
        ('成本控制', '高频上下文判断在本地先做初筛，云端调用留给真正有价值的任务'),
        ('安全隐私', '原始截图和文件优先留在本地，敏感信息先过滤，调用 Agent 前用户确认'),
        ('体验锚点', '桌面上有独立 AI Box，用户更容易理解这是本地工作节点而非云端账号'),
    ]

    for title, desc in hw_reasons:
        story.append(Paragraph(f'<b>{title}</b>：{desc}', styles['MyBodyText']))
        story.append(Spacer(1, 4*mm))

    story.append(PageBreak())

    # Section 9: Roadmap
    add_section_header(story, styles, '产品路线图', '09')
    story.append(Spacer(1, 4*mm))

    roadmap_data = [
        ['阶段', '时间', '重点任务'],
        ['演示版打磨', '2026 Q2', 'Window Monitor 稳定性、本地模型优化、Claude Code/Codex 接入'],
        ['开发者内测', '2026 Q3', '招募 Agent power users，验证持续上下文记忆价值'],
        ['小批量硬件', '2026 Q3-Q4', '入门版硬件选型、小批量交付开发者套件'],
        ['OS 与生态', '2026 Q4 以后', '多 Agent 路由、任务队列、插件 API、团队协作'],
    ]

    roadmap_table = create_simple_table(roadmap_data,
                                         [35*mm, 30*mm, WIDTH - 2*MARGIN - 65*mm],
                                         styles)
    story.append(roadmap_table)

    story.append(Spacer(1, 8*mm))

    # Section 10: Target Users
    add_section_header(story, styles, '目标用户', '10')
    story.append(Spacer(1, 4*mm))
    story.append(Paragraph(
        '面向 Agent power users——已经开始把工作交给 Agent，但仍然需要手动整理上下文、管理权限和追踪结果的用户。',
        styles['MyBodyText']
    ))
    story.append(Spacer(1, 4*mm))

    users = [
        '开发者与技术团队：已在用 coding agent，自动识别项目、错误现场、生成任务包',
        '高频知识工作者：产品经理、运营、分析师，持续理解复杂上下文',
        '内容创作者与运营：跨平台整理素材、分析竞品、生成发布内容',
        '小团队和一人公司：低门槛本地 Agent 节点，不需要搭建复杂基础设施',
    ]
    story.extend(create_bullet_list(users, styles))

    story.append(Spacer(1, 8*mm))

    # Section 11: Contact
    add_section_header(story, styles, '联系方式', '11')
    story.append(Spacer(1, 4*mm))

    contact_data = [
        ['项目主页', 'cozmio.net'],
        ['GitHub', 'github.com/your-org/cozmio'],
        ['联系邮箱', 'futuretech@worldaic.com.cn'],
    ]
    contact_table = create_simple_table(contact_data, [40*mm, WIDTH - 2*MARGIN - 40*mm], styles)
    story.append(contact_table)

    story.append(Spacer(1, 10*mm))

    # Footer
    footer = Paragraph(
        '本文档适用于 WAIC OPC 独立先锋挑战赛创业赛道项目介绍 | Cozmio 团队 2026 年 5 月',
        styles['Footer']
    )
    story.append(footer)

    # Build
    doc.build(story)
    print(f'PDF generated: {output_path}')
    return output_path

if __name__ == '__main__':
    build_pdf()