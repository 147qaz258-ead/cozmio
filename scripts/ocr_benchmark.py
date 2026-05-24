#!/usr/bin/env python
# -*- coding: utf-8 -*-
"""Repeatable PaddleOCR runtime benchmark for Cozmio screen-memory OCR."""

from __future__ import annotations

import argparse
import contextlib
import json
import math
import os
from pathlib import Path
import platform
import subprocess
import sys
import time
import traceback
from typing import Any, Dict, Iterable, List, Optional, Tuple

try:
    import importlib.metadata as importlib_metadata
except Exception:  # pragma: no cover - Python 3.7 fallback only.
    import importlib_metadata  # type: ignore


IMAGE_EXTENSIONS = {".jpg", ".jpeg", ".png"}
DEFAULT_IMAGES_DIR = Path("verification/ocr_runtime/fixtures")
DEFAULT_OUT = Path("verification/ocr_runtime/bench_current_cpu.json")

DEFAULT_DET_LIMIT_SIDE_LEN = 960
MOBILE_MODELS = {
    "text_detection_model_name": "PP-OCRv5_mobile_det",
    "text_recognition_model_name": "PP-OCRv5_mobile_rec",
}


def backend_config(
    backend_id: str,
    *,
    device: str = "cpu",
    enable_mkldnn: bool = False,
    cpu_threads: Optional[int] = None,
    enable_hpi: bool = False,
    det_limit_side_len: int = DEFAULT_DET_LIMIT_SIDE_LEN,
    text_recognition_batch_size: Optional[int] = None,
) -> Dict[str, Any]:
    return {
        "backend_id": backend_id,
        "device": device,
        "enable_mkldnn": enable_mkldnn,
        "cpu_threads": cpu_threads,
        "enable_hpi": enable_hpi,
        "det_limit_side_len": det_limit_side_len,
        "text_recognition_batch_size": text_recognition_batch_size,
        "model_names": dict(MOBILE_MODELS),
        "use_doc_orientation_classify": False,
        "use_doc_unwarping": False,
        "use_textline_orientation": False,
    }


BACKENDS: Dict[str, Dict[str, Any]] = {
    "paddle_cpu_safe": backend_config("paddle_cpu_safe", enable_mkldnn=False),
    "cpu_mkldnn_8": backend_config("cpu_mkldnn_8", enable_mkldnn=True, cpu_threads=8),
    "cpu_mkldnn_12": backend_config("cpu_mkldnn_12", enable_mkldnn=True, cpu_threads=12),
    "cpu_mkldnn_16": backend_config("cpu_mkldnn_16", enable_mkldnn=True, cpu_threads=16),
    "cpu_hpi_8": backend_config("cpu_hpi_8", enable_mkldnn=True, cpu_threads=8, enable_hpi=True),
    "cpu_mkldnn_8_736": backend_config(
        "cpu_mkldnn_8_736",
        enable_mkldnn=True,
        cpu_threads=8,
        det_limit_side_len=736,
    ),
    "paddle_gpu": backend_config("paddle_gpu", device="gpu:0", enable_mkldnn=False),
    "paddle_gpu_736": backend_config(
        "paddle_gpu_736",
        device="gpu:0",
        enable_mkldnn=False,
        det_limit_side_len=736,
    ),
}

MATRICES: Dict[str, List[str]] = {
    "cpu": [
        "paddle_cpu_safe",
        "cpu_mkldnn_8",
        "cpu_mkldnn_12",
        "cpu_mkldnn_16",
        "cpu_hpi_8",
        "cpu_mkldnn_8_736",
    ],
    "gpu": ["paddle_gpu", "paddle_gpu_736"],
}

SYNTHETIC_LINES = [
    ("Cozmio OCR runtime benchmark", "屏幕记忆 OCR 基准测试"),
    ("Window: PowerShell - cargo test", "窗口：编辑器与终端"),
    ("Latency target p50 <= 1500 ms", "延迟目标：中位数小于 1.5 秒"),
    ("Frame ID 2026-05-24T03:30:00", "帧编号与时间戳"),
    ("PaddleOCR CPU safe backend", "当前 CPU 安全路径"),
    ("Status: capture supervisor active", "状态：截图主管运行中"),
    ("Text detection and recognition", "文字检测与识别"),
    ("Verification output JSON", "验证输出 JSON"),
    ("English numbers 1234567890", "中文数字 一二三四五"),
    ("Repeatable fixture sample", "可重复测试样本"),
]


def now_iso() -> str:
    return time.strftime("%Y-%m-%dT%H:%M:%S%z", time.localtime())


def monotonic_ms() -> float:
    return time.perf_counter() * 1000.0


def package_version(name: str) -> Optional[str]:
    try:
        return importlib_metadata.version(name)
    except Exception:
        return None


def short_error(exc: BaseException) -> str:
    return f"{type(exc).__name__}: {str(exc)[:500]}"


def find_images(images_dir: Path) -> List[Path]:
    if not images_dir.exists():
        return []
    images = [
        path
        for path in images_dir.iterdir()
        if path.is_file() and path.suffix.lower() in IMAGE_EXTENSIONS
    ]
    return sorted(images, key=lambda path: path.name.lower())


def load_font(size: int):
    from PIL import ImageFont

    font_candidates = [
        Path("C:/Windows/Fonts/msyh.ttc"),
        Path("C:/Windows/Fonts/simsun.ttc"),
        Path("C:/Windows/Fonts/arial.ttf"),
    ]
    for font_path in font_candidates:
        if font_path.exists():
            try:
                return ImageFont.truetype(str(font_path), size=size)
            except Exception:
                continue
    return ImageFont.load_default()


def draw_text_overlay(image, index: int) -> None:
    from PIL import ImageDraw

    draw = ImageDraw.Draw(image)
    width, height = image.size
    font = load_font(max(22, min(width, height) // 38))
    small_font = load_font(max(16, min(width, height) // 58))
    pad = max(14, min(width, height) // 80)
    box_height = max(120, min(210, height // 5))
    y0 = max(0, height - box_height - pad)
    draw.rectangle((pad, y0, width - pad, height - pad), fill=(255, 255, 255))
    draw.rectangle((pad, y0, width - pad, height - pad), outline=(40, 40, 40), width=2)

    english, chinese = SYNTHETIC_LINES[index % len(SYNTHETIC_LINES)]
    lines = [
        f"Fixture {index + 1:02d}: {english}",
        chinese,
        "Cozmio PaddleOCR CPU safe path - PP-OCRv5 mobile det/rec",
    ]
    y = y0 + pad
    for line_index, line in enumerate(lines):
        draw.text(
            (pad * 2, y),
            line,
            fill=(20, 20, 20),
            font=font if line_index < 2 else small_font,
        )
        y += int((font.size if hasattr(font, "size") else 24) * 1.45)


def try_capture_windows_screenshots(images_dir: Path, count: int) -> Tuple[List[Path], Optional[str]]:
    try:
        from PIL import ImageGrab
    except Exception as exc:
        return [], f"PIL.ImageGrab unavailable: {short_error(exc)}"

    captured: List[Path] = []
    try:
        for idx in range(count):
            try:
                image = ImageGrab.grab(all_screens=True)
            except TypeError:
                image = ImageGrab.grab()
            image = image.convert("RGB")
            draw_text_overlay(image, idx)
            out_path = images_dir / f"windows_screenshot_{idx + 1:02d}.png"
            image.save(out_path)
            captured.append(out_path)
            time.sleep(0.15)
    except Exception as exc:
        return captured, short_error(exc)
    return captured, None


def generate_pil_text_fixtures(images_dir: Path, count: int) -> List[Path]:
    from PIL import Image, ImageDraw

    created: List[Path] = []
    font = load_font(34)
    small_font = load_font(22)
    for idx in range(count):
        image = Image.new("RGB", (1280, 720), (246, 247, 249))
        draw = ImageDraw.Draw(image)
        draw.rectangle((46, 38, 1234, 682), fill=(255, 255, 255), outline=(60, 64, 70), width=2)
        draw.rectangle((46, 38, 1234, 96), fill=(232, 236, 241))
        draw.text((72, 55), "Cozmio Screen Memory", fill=(22, 24, 28), font=small_font)

        english, chinese = SYNTHETIC_LINES[idx % len(SYNTHETIC_LINES)]
        lines = [
            f"Sample {idx + 1:02d}: {english}",
            chinese,
            "Backend: paddle_cpu_safe",
            "Models: PP-OCRv5_mobile_det / PP-OCRv5_mobile_rec",
            "Fields: image_prepare_ms, predict_ms, parse_ms, total_ms",
            "可验证事实：时间戳、窗口标题、文件路径、耗时",
        ]
        y = 140
        for line in lines:
            draw.text((88, y), line, fill=(18, 22, 27), font=font)
            y += 70
        draw.rectangle((88, 585, 1192, 630), fill=(237, 245, 255), outline=(90, 130, 180), width=1)
        draw.text((108, 595), f"fixture_timestamp={now_iso()}", fill=(25, 54, 92), font=small_font)

        out_path = images_dir / f"pil_text_fixture_{idx + 1:02d}.png"
        image.save(out_path)
        created.append(out_path)
    return created


def ensure_fixtures(images_dir: Path, count: int = 10) -> Dict[str, Any]:
    images_dir.mkdir(parents=True, exist_ok=True)
    existing = find_images(images_dir)
    if existing:
        return {
            "fixture_source": "existing_images",
            "generated": False,
            "image_count": len(existing),
            "notes": [],
        }

    notes: List[str] = []
    captured, capture_error = try_capture_windows_screenshots(images_dir, count)
    if len(captured) >= count:
        return {
            "fixture_source": "windows_screenshot_with_text_overlay",
            "generated": True,
            "image_count": len(captured),
            "notes": notes,
        }

    if capture_error:
        notes.append(f"windows_screenshot_failed={capture_error}")
    elif captured:
        notes.append(f"windows_screenshot_partial_count={len(captured)}")

    created = generate_pil_text_fixtures(images_dir, count - len(captured))
    return {
        "fixture_source": "mixed_windows_screenshot_and_pil_generated"
        if captured
        else "pil_generated_text",
        "generated": True,
        "image_count": len(captured) + len(created),
        "notes": notes,
    }


def percentile(values: Iterable[float], q: float) -> Optional[float]:
    data = sorted(float(value) for value in values)
    if not data:
        return None
    if len(data) == 1:
        return data[0]
    rank = (len(data) - 1) * q
    lower = math.floor(rank)
    upper = math.ceil(rank)
    if lower == upper:
        return data[int(rank)]
    return data[lower] + (data[upper] - data[lower]) * (rank - lower)


def aggregate_timing(rounds: List[Dict[str, Any]]) -> Dict[str, Any]:
    aggregate: Dict[str, Any] = {}
    for key in ("image_prepare_ms", "predict_ms", "parse_ms", "total_ms"):
        values = [float(item[key]) for item in rounds if item.get("ok") and item.get(key) is not None]
        aggregate[key] = {
            "count": len(values),
            "p50": percentile(values, 0.50),
            "p95": percentile(values, 0.95),
            "min": min(values) if values else None,
            "max": max(values) if values else None,
        }
    return aggregate


def runtime_metadata(backend: Dict[str, Any]) -> Dict[str, Any]:
    metadata: Dict[str, Any] = {
        "python_path": sys.executable,
        "python_version": sys.version,
        "platform": platform.platform(),
        "paddle_version": package_version("paddlepaddle"),
        "paddleocr_version": package_version("paddleocr"),
        "backend_usable": False,
        "paddle_import_ok": False,
        "paddleocr_import_ok": False,
        "ocr_init_ok": False,
        "failed_stage": None,
        "compiled_with_cuda": None,
        "cuda_device_count": None,
        "device": backend["device"],
        "backend_id": backend["backend_id"],
        "model_names": backend["model_names"],
        "enable_mkldnn": backend["enable_mkldnn"],
        "cpu_threads": backend["cpu_threads"],
        "enable_hpi": backend["enable_hpi"],
        "det_limit_side_len": backend["det_limit_side_len"],
        "text_recognition_batch_size": backend["text_recognition_batch_size"],
    }

    try:
        import paddle

        metadata["paddle_import_ok"] = True
        metadata["paddle_version"] = getattr(paddle, "__version__", metadata["paddle_version"])
        metadata["compiled_with_cuda"] = bool(paddle.device.is_compiled_with_cuda())
        try:
            metadata["cuda_device_count"] = int(paddle.device.cuda.device_count())
        except Exception:
            metadata["cuda_device_count"] = 0
        try:
            paddle.set_device(str(backend["device"]))
            metadata["device"] = paddle.get_device()
        except Exception:
            metadata["device"] = backend["device"]
    except Exception as exc:
        metadata["paddle_import_error"] = short_error(exc)
        metadata["failed_stage"] = "import_paddle"
    return metadata


def build_ocr_kwargs(backend: Dict[str, Any]) -> Dict[str, Any]:
    kwargs = {
        "text_detection_model_name": backend["model_names"]["text_detection_model_name"],
        "text_recognition_model_name": backend["model_names"]["text_recognition_model_name"],
        "use_doc_orientation_classify": backend["use_doc_orientation_classify"],
        "use_doc_unwarping": backend["use_doc_unwarping"],
        "use_textline_orientation": backend["use_textline_orientation"],
        "enable_mkldnn": backend["enable_mkldnn"],
        "enable_hpi": backend["enable_hpi"],
        "device": backend["device"],
        "text_det_limit_side_len": backend["det_limit_side_len"],
    }
    if backend["cpu_threads"] is not None:
        kwargs["cpu_threads"] = backend["cpu_threads"]
    if backend["text_recognition_batch_size"] is not None:
        kwargs["text_recognition_batch_size"] = backend["text_recognition_batch_size"]
    return kwargs


def import_ocr_runtime():
    import paddleocr
    from paddleocr import PaddleOCR

    paddleocr_version = getattr(paddleocr, "__version__", None) or package_version("paddleocr")
    return PaddleOCR, paddleocr_version


def build_ocr(backend: Dict[str, Any], PaddleOCR: Any):
    return PaddleOCR(**build_ocr_kwargs(backend))


def prepare_image(image_path: Path) -> Dict[str, Any]:
    from PIL import Image

    with Image.open(image_path) as image:
        image.load()
        return {
            "width": int(image.width),
            "height": int(image.height),
            "mode": image.mode,
            "bytes": int(image_path.stat().st_size),
        }


def parse_results(results: Any) -> Dict[str, Any]:
    hit_count = 0
    result_count = 0
    for res in results or []:
        result_count += 1
        j = getattr(res, "json", None)
        inner = j.get("res", {}) if isinstance(j, dict) else {}
        texts = inner.get("rec_texts", []) or []
        scores = inner.get("rec_scores", []) or []
        polys = inner.get("rec_polys", []) or []
        hit_count += min(len(texts), len(scores), len(polys))
    return {"result_count": result_count, "hit_count": hit_count}


def timed_predict(ocr: Any, image_path: Path) -> Dict[str, Any]:
    total_start = monotonic_ms()

    prepare_start = monotonic_ms()
    image_info = prepare_image(image_path)
    prepare_end = monotonic_ms()

    predict_start = monotonic_ms()
    results = ocr.predict(input=str(image_path))
    predict_end = monotonic_ms()

    parse_start = monotonic_ms()
    parsed = parse_results(results)
    parse_end = monotonic_ms()

    total_end = monotonic_ms()
    return {
        "ok": True,
        "image_prepare_ms": prepare_end - prepare_start,
        "predict_ms": predict_end - predict_start,
        "parse_ms": parse_end - parse_start,
        "total_ms": total_end - total_start,
        "image_info": image_info,
        **parsed,
    }


def write_report(out_path: Path, report: Dict[str, Any]) -> None:
    out_path.parent.mkdir(parents=True, exist_ok=True)
    with out_path.open("w", encoding="utf-8") as handle:
        json.dump(report, handle, ensure_ascii=False, indent=2)
        handle.write("\n")


def summarize_backend_report(report: Dict[str, Any], exit_code: int) -> Dict[str, Any]:
    runtime = report.get("runtime", {})
    aggregate = report.get("aggregate", {}) or {}
    predict_ms = aggregate.get("predict_ms", {}) if isinstance(aggregate, dict) else {}
    total_ms = aggregate.get("total_ms", {}) if isinstance(aggregate, dict) else {}
    errors = report.get("errors", [])
    failed_stage = runtime.get("failed_stage")
    if not failed_stage and errors:
        failed_stage = errors[0].get("stage")
    return {
        "backend_id": report.get("backend_id"),
        "exit_code": exit_code,
        "usable": bool(runtime.get("backend_usable")),
        "paddle_import_ok": bool(runtime.get("paddle_import_ok")),
        "paddleocr_import_ok": bool(runtime.get("paddleocr_import_ok")),
        "ocr_init_ok": bool(runtime.get("ocr_init_ok")),
        "failed_stage": failed_stage,
        "error_count": len(errors),
        "first_error": errors[0] if errors else None,
        "image_count": len(report.get("images", [])),
        "predict_ms_p50": predict_ms.get("p50"),
        "total_ms_p95": total_ms.get("p95"),
    }


def run_benchmark(args: argparse.Namespace, *, write_output: bool = True) -> Tuple[int, Dict[str, Any]]:
    backend = BACKENDS[args.backend]
    images_dir = Path(args.images)
    out_path = Path(args.out)
    fixture_info = ensure_fixtures(images_dir)
    images = find_images(images_dir)
    if args.limit is not None:
        images = images[: max(0, args.limit)]

    metadata = runtime_metadata(backend)
    report: Dict[str, Any] = {
        "schema_version": 1,
        "created_at": now_iso(),
        "backend_id": backend["backend_id"],
        "images_dir": str(images_dir),
        "fixture_source": fixture_info["fixture_source"],
        "fixture": fixture_info,
        "runtime": metadata,
        "config": {
            "runs": args.runs,
            "warmup": args.warmup,
            "limit": args.limit,
            "backend": args.backend,
        },
        "warmup": [],
        "images": [],
        "aggregate": {},
        "errors": [],
    }

    if not images:
        metadata["failed_stage"] = "fixtures"
        report["errors"].append({"stage": "fixtures", "error": "no images available"})
        if write_output:
            write_report(out_path, report)
        return 2, report

    try:
        with contextlib.redirect_stdout(sys.stderr):
            PaddleOCR, paddleocr_version = import_ocr_runtime()
        metadata["paddleocr_import_ok"] = True
        metadata["paddleocr_version"] = paddleocr_version
    except Exception as exc:
        metadata["failed_stage"] = "import_paddleocr"
        report["errors"].append(
            {
                "stage": "import_paddleocr",
                "error": short_error(exc),
                "traceback_tail": traceback.format_exc()[-4000:],
            }
        )
        if write_output:
            write_report(out_path, report)
        return 3, report

    try:
        with contextlib.redirect_stdout(sys.stderr):
            ocr = build_ocr(backend, PaddleOCR)
        metadata["ocr_init_ok"] = True
        metadata["backend_usable"] = True
        params = getattr(ocr, "_params", None)
        if isinstance(params, dict):
            metadata["det_limit_side_len"] = params.get("text_det_limit_side_len")
    except Exception as exc:
        metadata["failed_stage"] = "ocr_init"
        report["errors"].append(
            {
                "stage": "ocr_init",
                "error": short_error(exc),
                "traceback_tail": traceback.format_exc()[-4000:],
            }
        )
        if write_output:
            write_report(out_path, report)
        return 4, report

    for warmup_index in range(args.warmup):
        warmup_image = images[warmup_index % len(images)]
        try:
            timing = timed_predict(ocr, warmup_image)
            timing["image"] = str(warmup_image)
            timing["warmup_index"] = warmup_index
            report["warmup"].append(timing)
        except Exception as exc:
            report["warmup"].append(
                {
                    "ok": False,
                    "image": str(warmup_image),
                    "warmup_index": warmup_index,
                    "error": short_error(exc),
                }
            )

    all_rounds: List[Dict[str, Any]] = []
    for image_index, image_path in enumerate(images):
        image_entry: Dict[str, Any] = {
            "image": str(image_path),
            "image_index": image_index,
            "rounds": [],
            "aggregate": {},
        }
        for run_index in range(args.runs):
            try:
                timing = timed_predict(ocr, image_path)
                timing["run_index"] = run_index
            except Exception as exc:
                timing = {
                    "ok": False,
                    "run_index": run_index,
                    "error": short_error(exc),
                }
            image_entry["rounds"].append(timing)
            if timing.get("ok"):
                all_rounds.append(timing)
        image_entry["aggregate"] = aggregate_timing(image_entry["rounds"])
        report["images"].append(image_entry)

    report["aggregate"] = aggregate_timing(all_rounds)
    if not all_rounds:
        metadata["backend_usable"] = False
        metadata["failed_stage"] = "predict"
    if write_output:
        write_report(out_path, report)
    return 0 if all_rounds else 5, report


def run_matrix(args: argparse.Namespace) -> Tuple[int, Dict[str, Any]]:
    matrix_id = args.matrix
    backend_ids = MATRICES[matrix_id]
    out_path = Path(args.out)
    results: List[Dict[str, Any]] = []
    summaries: List[Dict[str, Any]] = []

    for backend_id in backend_ids:
        child_out = out_path.with_name(f".{out_path.stem}.{backend_id}.tmp.json")
        child_cmd = [
            sys.executable,
            str(Path(__file__).resolve()),
            "--images",
            str(args.images),
            "--backend",
            backend_id,
            "--out",
            str(child_out),
            "--runs",
            str(args.runs),
            "--warmup",
            str(args.warmup),
        ]
        if args.limit is not None:
            child_cmd.extend(["--limit", str(args.limit)])

        completed = subprocess.run(
            child_cmd,
            cwd=str(Path.cwd()),
            text=True,
            capture_output=True,
        )
        exit_code = int(completed.returncode)
        if child_out.exists():
            with child_out.open("r", encoding="utf-8") as handle:
                backend_report = json.load(handle)
            child_out.unlink()
        else:
            backend_report = {
                "schema_version": 1,
                "created_at": now_iso(),
                "backend_id": backend_id,
                "images_dir": str(Path(args.images)),
                "runtime": {
                    "backend_id": backend_id,
                    "backend_usable": False,
                    "paddle_import_ok": False,
                    "paddleocr_import_ok": False,
                    "ocr_init_ok": False,
                    "failed_stage": "benchmark_process",
                },
                "warmup": [],
                "images": [],
                "aggregate": {},
                "errors": [
                    {
                        "stage": "benchmark_process",
                        "error": f"benchmark child exited {exit_code} without writing report",
                    }
                ],
            }
        summary = summarize_backend_report(backend_report, exit_code)
        summaries.append(summary)
        results.append(
            {
                "backend_id": backend_id,
                "exit_code": exit_code,
                "child_stdout": completed.stdout[-4000:],
                "child_stderr": completed.stderr[-4000:],
                "summary": summary,
                "report": backend_report,
            }
        )

    usable_count = sum(1 for summary in summaries if summary["usable"])
    failed_count = len(summaries) - usable_count
    matrix_report: Dict[str, Any] = {
        "schema_version": 1,
        "created_at": now_iso(),
        "matrix": matrix_id,
        "backend_ids": backend_ids,
        "images_dir": str(Path(args.images)),
        "config": {
            "runs": args.runs,
            "warmup": args.warmup,
            "limit": args.limit,
        },
        "summary": {
            "backend_count": len(backend_ids),
            "usable_count": usable_count,
            "failed_count": failed_count,
        },
        "backends": summaries,
        "results": results,
    }
    write_report(out_path, matrix_report)
    return 0, matrix_report


def parse_args(argv: Optional[List[str]] = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Benchmark Cozmio PaddleOCR runtime.")
    parser.add_argument("--images", default=str(DEFAULT_IMAGES_DIR), help="Directory of .jpg/.png OCR fixtures.")
    parser.add_argument("--backend", default="paddle_cpu_safe", choices=sorted(BACKENDS), help="OCR backend to benchmark.")
    parser.add_argument("--matrix", choices=sorted(MATRICES), help="Run a backend matrix. Currently supports cpu.")
    parser.add_argument("--out", default=str(DEFAULT_OUT), help="Output JSON path.")
    parser.add_argument("--runs", type=int, default=3, help="Measured runs per image. Default satisfies RP-1.")
    parser.add_argument("--warmup", type=int, default=1, help="Warmup predictions before measured runs.")
    parser.add_argument("--limit", type=int, default=None, help="Optional image limit for smoke tests.")
    args = parser.parse_args(argv)
    if args.runs < 1:
        parser.error("--runs must be >= 1")
    if args.warmup < 1:
        parser.error("--warmup must be >= 1")
    if args.limit is not None and args.limit < 1:
        parser.error("--limit must be >= 1 when provided")
    return args


def main(argv: Optional[List[str]] = None) -> int:
    args = parse_args(argv)
    if args.matrix:
        exit_code, report = run_matrix(args)
        summary = report.get("summary", {})
        print(
            json.dumps(
                {
                    "out": str(Path(args.out)),
                    "exit_code": exit_code,
                    "matrix": args.matrix,
                    "backend_count": summary.get("backend_count"),
                    "usable_count": summary.get("usable_count"),
                    "failed_count": summary.get("failed_count"),
                },
                ensure_ascii=False,
            )
        )
        return exit_code

    exit_code, report = run_benchmark(args)
    out_path = Path(args.out)
    aggregate = report.get("aggregate", {})
    predict_p50 = aggregate.get("predict_ms", {}).get("p50") if aggregate else None
    total_p95 = aggregate.get("total_ms", {}).get("p95") if aggregate else None
    runtime = report.get("runtime", {})
    print(
        json.dumps(
            {
                "out": str(out_path),
                "exit_code": exit_code,
                "backend_id": args.backend,
                "usable": bool(runtime.get("backend_usable")),
                "failed_stage": runtime.get("failed_stage"),
                "image_count": len(report.get("images", [])),
                "predict_ms_p50": predict_p50,
                "total_ms_p95": total_p95,
                "error_count": len(report.get("errors", [])),
            },
            ensure_ascii=False,
        )
    )
    return exit_code


if __name__ == "__main__":
    raise SystemExit(main())
