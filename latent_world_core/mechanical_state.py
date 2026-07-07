from __future__ import annotations

from dataclasses import dataclass, field
from datetime import datetime, timezone
from typing import Any

from .observation import Observation


@dataclass
class NowState:
    """
    机械状态——代码每秒更新的客观事实。
    不包含任何语义推断，只做机械提取。
    """
    current_app: str = ""
    current_window_title: str = ""
    current_url: str | None = None
    current_file: str | None = None
    time_in_app_ms: int = 0
    time_since_last_input_ms: int | None = None
    active_providers: list[str] = field(default_factory=list)
    recent_observations: list[Observation] = field(default_factory=list)
    updated_at: datetime = field(default_factory=lambda: datetime.now(timezone.utc))


@dataclass
class MechanicalState:
    """
    MechanicalState 是代码层对 Observation 的机械聚合。
    输出给 CognitiveStateExtractor，不做语义推断。
    """
    now: NowState = field(default_factory=NowState)
    observation_count: int = 0
    provider_coverage: dict[str, int] = field(default_factory=dict)
    first_observation_at: datetime | None = None
    last_observation_at: datetime | None = None


class MechanicalStateExtractor:
    """
    从 Observation 列表提取 MechanicalState。
    纯代码，无 LLM，每 tick 或每秒调用。
    """

    def __init__(self) -> None:
        self._app_start_time: datetime | None = None
        self._last_app: str = ""
        self._last_input_time: datetime | None = None

    def extract(self, observations: list[Observation]) -> MechanicalState:
        if not observations:
            return MechanicalState()

        # 按时间排序
        sorted_obs = sorted(observations, key=lambda o: o.timestamp)

        # 当前应用：取最新一条有 app_name 的 Observation
        latest_app_obs = None
        for obs in reversed(sorted_obs):
            if obs.app_name:
                latest_app_obs = obs
                break

        current_app = latest_app_obs.app_name if latest_app_obs else ""
        current_window = latest_app_obs.window_title if latest_app_obs else ""

        # URL 和文件路径：从 metadata 或 text 中提取（简单正则）
        current_url = self._extract_url(sorted_obs)
        current_file = self._extract_file_path(sorted_obs)

        # 在应用中的持续时间
        time_in_app_ms = self._compute_time_in_app(current_app, sorted_obs[-1].timestamp)

        # Provider 覆盖统计
        provider_coverage: dict[str, int] = {}
        for obs in sorted_obs:
            provider_coverage[obs.source_type] = provider_coverage.get(obs.source_type, 0) + 1

        now_state = NowState(
            current_app=current_app,
            current_window_title=current_window,
            current_url=current_url,
            current_file=current_file,
            time_in_app_ms=time_in_app_ms,
            active_providers=list(provider_coverage.keys()),
            recent_observations=sorted_obs[-20:],  # 最近 20 条
        )

        return MechanicalState(
            now=now_state,
            observation_count=len(sorted_obs),
            provider_coverage=provider_coverage,
            first_observation_at=datetime.fromisoformat(sorted_obs[0].timestamp.replace("Z", "+00:00")) if sorted_obs[0].timestamp else None,
            last_observation_at=datetime.fromisoformat(sorted_obs[-1].timestamp.replace("Z", "+00:00")) if sorted_obs[-1].timestamp else None,
        )

    def _extract_url(self, observations: list[Observation]) -> str | None:
        # TODO: 接入更 robust 的 URL 提取
        for obs in reversed(observations):
            if obs.metadata and "url" in obs.metadata:
                return str(obs.metadata["url"])
            if "http://" in obs.text or "https://" in obs.text:
                # 简单提取第一个 URL
                words = obs.text.split()
                for w in words:
                    if w.startswith("http://") or w.startswith("https://"):
                        return w
        return None

    def _extract_file_path(self, observations: list[Observation]) -> str | None:
        for obs in reversed(observations):
            if obs.metadata and "file_path" in obs.metadata:
                return str(obs.metadata["file_path"])
        return None

    def _compute_time_in_app(self, current_app: str, latest_timestamp_str: str) -> int:
        if current_app != self._last_app:
            self._app_start_time = datetime.now(timezone.utc)
            self._last_app = current_app
            return 0
        if self._app_start_time is None:
            self._app_start_time = datetime.now(timezone.utc)
            return 0
        elapsed = (datetime.now(timezone.utc) - self._app_start_time).total_seconds() * 1000
        return int(elapsed)
