from __future__ import annotations

from dataclasses import asdict, dataclass
from datetime import datetime, timezone
from importlib import import_module
from importlib import metadata as importlib_metadata
from pathlib import Path
from typing import Any


@dataclass(frozen=True)
class OpenSourceProbeSpec:
    component_id: str
    package_name: str
    import_name: str
    role: str
    can_encode_when_available: bool = False
    can_adapt_when_available: bool = False
    can_reference_when_available: bool = False
    optional: bool = True


@dataclass(frozen=True)
class ComponentProbeResult:
    component_id: str
    package_name: str
    import_name: str
    role: str
    optional: bool
    status: str
    available: bool
    can_encode: bool
    can_adapt: bool
    can_reference: bool
    can_define_activity_region: bool
    can_define_attractor: bool
    can_define_user_need: bool
    can_replace_world_core: bool
    version: str | None
    import_error: str | None
    metrics: dict[str, int | float | bool | str | None]


@dataclass(frozen=True)
class OpenSourceProbeReport:
    generated_at: str
    status: str
    components: list[ComponentProbeResult]
    aggregate: dict[str, Any]
    boundary: dict[str, bool | str]

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


def default_probe_specs() -> list[OpenSourceProbeSpec]:
    return [
        OpenSourceProbeSpec(
            component_id="fastembed_text_encoder",
            package_name="fastembed",
            import_name="fastembed",
            role="text_encoder_probe",
            can_encode_when_available=True,
        ),
        OpenSourceProbeSpec(
            component_id="sentence_transformers_text_encoder",
            package_name="sentence-transformers",
            import_name="sentence_transformers",
            role="text_encoder_probe",
            can_encode_when_available=True,
        ),
        OpenSourceProbeSpec(
            component_id="transformers_text_reference",
            package_name="transformers",
            import_name="transformers",
            role="text_encoder_reference_probe",
            can_reference_when_available=True,
        ),
        OpenSourceProbeSpec(
            component_id="pillow_visual_reference",
            package_name="Pillow",
            import_name="PIL",
            role="visual_reference_probe",
            can_reference_when_available=True,
        ),
        OpenSourceProbeSpec(
            component_id="torch_rollout_reference",
            package_name="torch",
            import_name="torch",
            role="rollout_reference_probe",
            can_reference_when_available=True,
        ),
        OpenSourceProbeSpec(
            component_id="pywinauto_gui_adapter",
            package_name="pywinauto",
            import_name="pywinauto",
            role="gui_adapter_reference_probe",
            can_adapt_when_available=True,
        ),
        OpenSourceProbeSpec(
            component_id="uiautomation_gui_adapter",
            package_name="uiautomation",
            import_name="uiautomation",
            role="gui_adapter_reference_probe",
            can_adapt_when_available=True,
        ),
    ]


def probe_component(spec: OpenSourceProbeSpec) -> ComponentProbeResult:
    import_error: str | None = None
    version: str | None = None
    imported = False
    before_import_available = _version_exists(spec.package_name)

    try:
        import_module(spec.import_name)
        imported = True
    except Exception as exc:  # noqa: BLE001 - probe must capture optional dependency failures.
        import_error = f"{type(exc).__name__}: {exc}"

    if imported:
        version = _read_version(spec.package_name)

    available = imported
    status = "available" if available else "unavailable"
    encode_smoke = bool(available and spec.can_encode_when_available)
    adapt_smoke = bool(available and spec.can_adapt_when_available)
    reference_smoke = bool(available and spec.can_reference_when_available)

    return ComponentProbeResult(
        component_id=spec.component_id,
        package_name=spec.package_name,
        import_name=spec.import_name,
        role=spec.role,
        optional=spec.optional,
        status=status,
        available=available,
        can_encode=encode_smoke,
        can_adapt=adapt_smoke,
        can_reference=reference_smoke,
        can_define_activity_region=False,
        can_define_attractor=False,
        can_define_user_need=False,
        can_replace_world_core=False,
        version=version,
        import_error=import_error,
        metrics={
            "before_import_package_metadata_available": before_import_available,
            "after_import_module_loaded": imported,
            "availability_delta": int(imported) - int(before_import_available),
            "encode_probe_enabled": spec.can_encode_when_available,
            "adapt_probe_enabled": spec.can_adapt_when_available,
            "reference_probe_enabled": spec.can_reference_when_available,
            "encode_smoke_passed": encode_smoke,
            "adapt_smoke_passed": adapt_smoke,
            "reference_smoke_passed": reference_smoke,
            "world_structure_write_count": 0,
        },
    )


def run_open_source_probe(
    specs: list[OpenSourceProbeSpec] | None = None,
    *,
    generated_at: str | None = None,
) -> OpenSourceProbeReport:
    components = [probe_component(spec) for spec in (specs or default_probe_specs())]
    available_count = sum(1 for item in components if item.available)
    unavailable_count = len(components) - available_count
    can_encode = any(item.can_encode for item in components)
    can_adapt = any(item.can_adapt for item in components)
    can_reference = any(item.can_reference for item in components)
    world_flags_false = all(
        not item.can_define_activity_region
        and not item.can_define_attractor
        and not item.can_define_user_need
        and not item.can_replace_world_core
        for item in components
    )
    status = "pass" if world_flags_false else "fail"

    return OpenSourceProbeReport(
        generated_at=generated_at or datetime.now(timezone.utc).isoformat(),
        status=status,
        components=components,
        aggregate={
            "components_checked": len(components),
            "components_available": available_count,
            "components_unavailable": unavailable_count,
            "availability_delta": available_count - unavailable_count,
            "open_source_component_can_encode": can_encode if can_encode else "unavailable",
            "open_source_component_can_adapt": can_adapt if can_adapt else "unavailable",
            "open_source_component_can_reference": can_reference if can_reference else "unavailable",
            "open_source_component_can_define_activity_region": False,
            "open_source_component_can_define_attractor": False,
            "open_source_component_can_define_user_need": False,
            "open_source_component_can_replace_world_core": False,
        },
        boundary={
            "probe_scope": "encoder_adapter_reference_only",
            "defines_activity_region": False,
            "defines_attractor": False,
            "defines_user_need": False,
            "replaces_world_core": False,
            "writes_world_state": False,
        },
    )


def write_report(report: OpenSourceProbeReport, path: Path) -> None:
    import json

    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(report.to_dict(), indent=2, sort_keys=True) + "\n", encoding="utf-8")


def _version_exists(package_name: str) -> bool:
    try:
        importlib_metadata.version(package_name)
        return True
    except importlib_metadata.PackageNotFoundError:
        return False


def _read_version(package_name: str) -> str | None:
    try:
        return importlib_metadata.version(package_name)
    except importlib_metadata.PackageNotFoundError:
        return None
