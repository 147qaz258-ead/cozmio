from __future__ import annotations

from dataclasses import dataclass, field
from typing import Protocol, runtime_checkable

from .observation import Observation


@runtime_checkable
class Provider(Protocol):
    """Environment Provider 接口。所有信息来源（OCR、Git、Window等）必须实现此接口。"""

    @property
    def name(self) -> str: ...

    def collect(self) -> list[Observation]: ...

    def is_available(self) -> bool: ...


@dataclass
class Environment:
    """
    Environment 是 Provider 的统一注册表和调度器。

    不是 Screen，不是 OCR，是所有信息来源的集合。
    新增 Provider 不影响后续架构。
    """
    providers: dict[str, Provider] = field(default_factory=dict)
    _last_observations: list[Observation] = field(default_factory=list, repr=False)

    def register(self, name: str, provider: Provider) -> None:
        """注册一个 Provider。同名覆盖。"""
        self.providers[name] = provider

    def deregister(self, name: str) -> None:
        """移除 Provider。"""
        self.providers.pop(name, None)

    def observe(self) -> list[Observation]:
        """从所有可用的 Provider 收集 Observation，按时间戳排序。"""
        collected: list[Observation] = []
        for provider in self.providers.values():
            if provider.is_available():
                try:
                    obs = provider.collect()
                    collected.extend(obs)
                except Exception:
                    # Provider 异常不应影响其他 Provider
                    continue
        collected.sort(key=lambda o: o.timestamp)
        self._last_observations = collected
        return collected

    def active_providers(self) -> list[str]:
        """返回当前可用的 Provider 名称列表。"""
        return [name for name, p in self.providers.items() if p.is_available()]

    def last_observations(self) -> list[Observation]:
        """返回最近一次 observe() 的结果。"""
        return list(self._last_observations)
