from __future__ import annotations

from dataclasses import dataclass, field
from datetime import datetime
from typing import Any

from .mechanical_state import NowState


@dataclass
class Activity:
    """
    活动状态——LLM 推断的语义层。
    不是 Event，不是 Window，是用户在做什么。
    """
    name: str = ""                       # "Coding", "Research", "Meeting", "Writing", "Browsing"
    confidence: float = 0.0
    since: datetime | None = None
    duration_ms: int = 0
    evidence_refs: list[str] = field(default_factory=list)
    related_files: list[str] = field(default_factory=list)
    related_urls: list[str] = field(default_factory=list)


@dataclass
class Goal:
    """
    目标状态——LLM 低频推断。
    比 Activity 更稳定，可能 2 小时内不变。
    """
    description: str = ""
    inferred_from: list[str] = field(default_factory=list)
    confidence: float = 0.0
    created_at: datetime | None = None
    updated_at: datetime | None = None
    status: str = "active"               # active | completed | abandoned | paused


@dataclass
class FocusItem:
    """一个注意力焦点。"""
    topic: str = ""
    evidence_refs: list[str] = field(default_factory=list)
    stability: float = 0.0
    energy: float = 0.0
    source_providers: list[str] = field(default_factory=list)


@dataclass
class Prediction:
    """场预测下一步。"""
    predicted_topic: str = ""
    confidence: float = 0.0
    source_refs: list[str] = field(default_factory=list)


@dataclass
class AttentionMap:
    """注意力分布——从 TerrainPacket 映射而来。"""
    primary_focus: FocusItem | None = None
    secondary_foci: list[FocusItem] = field(default_factory=list)
    background_patterns: list[Any] = field(default_factory=list)
    predicted_next: Prediction | None = None


@dataclass
class WorldModel:
    """
    WorldModel 是 Agent 消费的认知层状态。
    不是 Window，不是 OCR，是用户是谁、在做什么、想要什么。
    """
    # 当前机械状态（高频更新，代码提取）
    now: NowState = field(default_factory=NowState)

    # 当前活动（中频更新，LLM 推断）
    current_activity: Activity | None = None

    # 当前目标（低频更新，LLM 推断）
    current_goal: Goal | None = None

    # 注意力分布（从 TerrainPacket 映射）
    attention: AttentionMap = field(default_factory=AttentionMap)

    # 短期上下文（最近 5-10 分钟，只存 evidence_refs）
    short_context: list[str] = field(default_factory=list)

    # 长期上下文（从记忆系统同步，只存 evidence_refs）
    long_context: list[str] = field(default_factory=list)

    def summary_for_agent(self) -> dict[str, Any]:
        """为 LLM Agent 提供的精简摘要。"""
        return {
            "current_app": self.now.current_app,
            "current_window": self.now.current_window_title,
            "activity": self.current_activity.name if self.current_activity else None,
            "activity_confidence": self.current_activity.confidence if self.current_activity else None,
            "goal": self.current_goal.description if self.current_goal else None,
            "goal_confidence": self.current_goal.confidence if self.current_goal else None,
            "primary_focus": self.attention.primary_focus.topic if self.attention.primary_focus else None,
            "time_in_app_s": self.now.time_in_app_ms // 1000 if self.now.time_in_app_ms else 0,
            "provider_count": len(self.now.active_providers),
        }
