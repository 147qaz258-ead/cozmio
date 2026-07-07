from __future__ import annotations

from typing import TYPE_CHECKING

from .mechanical_state import MechanicalState
from .world_model import Activity, Goal, WorldModel, AttentionMap, FocusItem

if TYPE_CHECKING:
    from .terrain import TerrainPacketV2


class CognitiveStateExtractor:
    """
    认知状态提取器——从 MechanicalState + TerrainPacket 推断 Activity/Goal。

    目前为骨架实现，LLM 调用尚未接入。
    调用频率：每 30-60 秒一次（不是每 tick）。
    """

    def __init__(self, model_endpoint: str | None = None) -> None:
        self.model_endpoint = model_endpoint
        self._last_activity: Activity | None = None
        self._last_goal: Goal | None = None

    def extract(
        self,
        mechanical_state: MechanicalState,
        terrain_packet: "TerrainPacketV2 | None" = None,
    ) -> WorldModel:
        """
        从 MechanicalState 和 TerrainPacket 提取 WorldModel。
        TODO: 接入 LLM 推断 Activity/Goal。
        """
        now = mechanical_state.now

        # 骨架：先返回基础 WorldModel，只包含 NowState
        # 后续接入 LLM 后，这里会推断 Activity/Goal/Attention
        activity = self._infer_activity_stub(now)
        goal = self._infer_goal_stub(now, activity)

        # AttentionMap 从 TerrainPacket 映射（骨架阶段留空）
        attention = AttentionMap()
        if terrain_packet is not None:
            attention = self._map_terrain_stub(terrain_packet)

        # short_context: 取最近 Observation 的 source_ref
        short_refs = [
            obs.source_ref for obs in now.recent_observations if obs.source_ref
        ]

        return WorldModel(
            now=now,
            current_activity=activity,
            current_goal=goal,
            attention=attention,
            short_context=short_refs,
            long_context=[],  # 骨架阶段从记忆系统同步留空
        )

    def _infer_activity_stub(self, now: Any) -> Activity | None:
        """骨架：基于简单规则推断 Activity。TODO: 替换为 LLM。"""
        app = now.current_app.lower()
        if "code" in app or "vscode" in app or "intellij" in app:
            return Activity(name="Coding", confidence=0.6)
        if "chrome" in app or "edge" in app or "firefox" in app:
            if now.current_url and any(k in now.current_url for k in ("github.com", "docs.", "stackoverflow.com")):
                return Activity(name="Research", confidence=0.5)
            return Activity(name="Browsing", confidence=0.5)
        if "mail" in app or "outlook" in app or "thunderbird" in app:
            return Activity(name="Email", confidence=0.6)
        if "meet" in app or "zoom" in app or "teams" in app:
            return Activity(name="Meeting", confidence=0.7)
        return None

    def _infer_goal_stub(self, now: Any, activity: Activity | None) -> Goal | None:
        """骨架：基于 Activity 推断 Goal。TODO: 替换为 LLM。"""
        if activity is None:
            return None
        # 简单规则：Coding 活动默认 Goal 是开发
        if activity.name == "Coding":
            return Goal(description="进行软件开发工作", confidence=0.4)
        if activity.name == "Research":
            return Goal(description="查找技术资料或文档", confidence=0.4)
        return Goal(description=f"进行{activity.name}相关活动", confidence=0.3)

    def _map_terrain_stub(self, terrain_packet: Any) -> AttentionMap:
        """骨架：从 TerrainPacket 映射 AttentionMap。TODO: 接入实际映射。"""
        # 目前返回空，后续接入 TerrainBuilder 的输出
        return AttentionMap()
