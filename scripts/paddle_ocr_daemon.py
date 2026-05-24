"""Long-running PaddleOCR helper. Owned by the Rust OcrRunner.

Protocol:
  stdin  - one JSON per line: {"frame_id": "...", "image_path": "..."}
  stdout - one JSON per line:
           {"frame_id": "...", "ok": bool,
            "hits": [{"text":..., "score":..., "poly":[[x,y]*4]}],
            "error": "..."?}
  stderr - diagnostic logs only (Rust side captures these as log::debug)

Lifecycle:
  - On startup: load PaddleOCR with enable_mkldnn=False (workaround for
    PaddlePaddle 3.3.1 + Py3.13 OneDNN bug). Print a single "READY" line
    to stdout once initialization completes.
  - Then loop: read line -> predict -> write line. EOF on stdin = clean exit.
  - Any exception during predict() must be caught and reported as
    {"frame_id": "...", "ok": false, "error": "<short str>"} so a single
    bad frame doesn't kill the daemon.
"""

import json
import os
import sys
import traceback
import argparse
import contextlib
import platform
import time
from importlib import metadata


DEFAULT_DET_MODEL = "PP-OCRv5_mobile_det"
DEFAULT_REC_MODEL = "PP-OCRv5_mobile_rec"
DEFAULT_DET_LIMIT_SIDE_LEN = 960


def log(msg):
    print(msg, file=sys.stderr, flush=True)


def parse_bool(value):
    if isinstance(value, bool):
        return value
    normalized = str(value).strip().lower()
    if normalized in ("1", "true", "yes", "y", "on"):
        return True
    if normalized in ("0", "false", "no", "n", "off"):
        return False
    raise argparse.ArgumentTypeError(f"expected true or false, got {value!r}")


def parse_device(value):
    normalized = str(value).strip().lower()
    if normalized in ("cpu", "gpu") or normalized.startswith("gpu:"):
        return normalized
    raise argparse.ArgumentTypeError("device must be cpu, gpu, or gpu:N")


def parse_args():
    parser = argparse.ArgumentParser(description="Cozmio PaddleOCR JSONL daemon")
    parser.add_argument("--probe", action="store_true", help="print runtime probe JSON and exit")
    parser.add_argument("--json", action="store_true", help="kept for probe caller compatibility")
    parser.add_argument(
        "--probe-init",
        type=parse_bool,
        default=True,
        help="when probing, also construct PaddleOCR so probe matches normal daemon startup",
    )
    parser.add_argument("--backend-id", default="paddle_cpu_safe")
    parser.add_argument("--device", type=parse_device, default="cpu")
    parser.add_argument("--enable-mkldnn", type=parse_bool, default=False)
    parser.add_argument("--cpu-threads", type=int, default=None)
    parser.add_argument("--enable-hpi", type=parse_bool, default=False)
    parser.add_argument("--det-limit-side-len", type=int, default=DEFAULT_DET_LIMIT_SIDE_LEN)
    parser.add_argument("--text-recognition-batch-size", type=int, default=None)
    return parser.parse_args()


def package_version(name):
    try:
        return metadata.version(name)
    except metadata.PackageNotFoundError:
        return None


def cuda_device_count(paddle):
    try:
        return int(paddle.device.cuda.device_count())
    except Exception:
        try:
            return int(paddle.device.get_device_count())
        except Exception:
            return 0


def runtime_diagnostics(
    args,
    paddle=None,
    paddleocr_version=None,
    stage=None,
    error=None,
    traceback_tail=None,
    paddleocr_import_ok=False,
    ocr_init_ok=False,
):
    compiled_with_cuda = None
    device_count = None
    paddle_version = package_version("paddlepaddle") or package_version("paddlepaddle-gpu")

    if paddle is not None:
        paddle_version = getattr(paddle, "__version__", paddle_version)
        try:
            compiled_with_cuda = bool(paddle.device.is_compiled_with_cuda())
        except Exception:
            compiled_with_cuda = None
        device_count = cuda_device_count(paddle)

    return {
        "ok": error is None,
        "stage": stage,
        "backend_id": args.backend_id,
        "python_executable": sys.executable,
        "python_version": platform.python_version(),
        "python_version_full": sys.version,
        "paddle_version": paddle_version,
        "paddleocr_version": paddleocr_version or package_version("paddleocr"),
        "compiled_with_cuda": compiled_with_cuda,
        "cuda_device_count": device_count,
        "selected_device": args.device,
        "device": args.device,
        "enable_mkldnn": args.enable_mkldnn,
        "cpu_threads": args.cpu_threads,
        "enable_hpi": args.enable_hpi,
        "model_names": {
            "text_detection": DEFAULT_DET_MODEL,
            "text_recognition": DEFAULT_REC_MODEL,
        },
        "det_limit_side_len": args.det_limit_side_len,
        "text_recognition_batch_size": args.text_recognition_batch_size,
        "paddleocr_import_ok": paddleocr_import_ok,
        "ocr_init_ok": ocr_init_ok,
        "probe_init": getattr(args, "probe_init", None),
        "error": error,
        "traceback_tail": traceback_tail,
    }


def import_runtime():
    import paddleocr
    from paddleocr import PaddleOCR
    import paddle

    paddleocr_version = getattr(paddleocr, "__version__", None) or package_version("paddleocr")
    return paddle, PaddleOCR, paddleocr_version


def import_paddle_runtime():
    import paddle

    return paddle


def build_ocr_kwargs(args):
    kwargs = {
        "text_detection_model_name": DEFAULT_DET_MODEL,
        "text_recognition_model_name": DEFAULT_REC_MODEL,
        "use_doc_orientation_classify": False,
        "use_doc_unwarping": False,
        "use_textline_orientation": False,
        "enable_mkldnn": args.enable_mkldnn,
        "enable_hpi": args.enable_hpi,
        "device": args.device,
        "text_det_limit_side_len": args.det_limit_side_len,
    }
    if args.cpu_threads is not None:
        kwargs["cpu_threads"] = args.cpu_threads
    if args.text_recognition_batch_size is not None:
        kwargs["text_recognition_batch_size"] = args.text_recognition_batch_size
    return kwargs


def emit_probe(args):
    paddle = None
    paddleocr_version = None
    paddleocr_import_ok = False
    ocr_init_ok = False
    stage = "import_paddle"
    error = None
    traceback_tail = None
    try:
        with contextlib.redirect_stdout(sys.stderr):
            paddle = import_paddle_runtime()
        stage = "import_paddleocr"
        with contextlib.redirect_stdout(sys.stderr):
            paddle, PaddleOCR, paddleocr_version = import_runtime()
        paddleocr_import_ok = True
        if args.probe_init:
            stage = "ocr_init"
            with contextlib.redirect_stdout(sys.stderr):
                PaddleOCR(**build_ocr_kwargs(args))
            ocr_init_ok = True
        stage = "ready"
        diagnostics = runtime_diagnostics(
            args,
            paddle=paddle,
            paddleocr_version=paddleocr_version,
            stage=stage,
            paddleocr_import_ok=paddleocr_import_ok,
            ocr_init_ok=ocr_init_ok if args.probe_init else None,
        )
        diagnostics["ok"] = bool(paddleocr_import_ok and (not args.probe_init or ocr_init_ok))
        exit_code = 0 if diagnostics["ok"] else 1
    except Exception as e:
        error = str(e)[:500]
        traceback_tail = traceback.format_exc()[-4000:]
        diagnostics = runtime_diagnostics(
            args,
            paddle=paddle,
            paddleocr_version=paddleocr_version or package_version("paddleocr"),
            stage=stage,
            error=error,
            traceback_tail=traceback_tail,
            paddleocr_import_ok=paddleocr_import_ok,
            ocr_init_ok=ocr_init_ok,
        )
        exit_code = 1
    print(json.dumps(diagnostics, ensure_ascii=False), flush=True)
    return exit_code


def parse_results(results):
    hits = []
    for res in results:
        j = res.json
        inner = j.get("res", {}) if isinstance(j, dict) else {}
        texts = inner.get("rec_texts", []) or []
        scores = inner.get("rec_scores", []) or []
        polys = inner.get("rec_polys", []) or []
        for t, s, p in zip(texts, scores, polys):
            try:
                poly = p.tolist() if hasattr(p, "tolist") else p
            except Exception:
                poly = list(p)
            hits.append({
                "text": t,
                "score": float(s),
                "poly": [
                    [int(round(x)), int(round(y))] for x, y in poly
                ],
            })
    return hits


def elapsed_ms(start):
    return round((time.perf_counter() - start) * 1000.0, 3)


def main():
    args = parse_args()
    if args.probe:
        return emit_probe(args)

    with contextlib.redirect_stdout(sys.stderr):
        paddle, PaddleOCR, paddleocr_version = import_runtime()
    diagnostics = runtime_diagnostics(
        args,
        paddle=paddle,
        paddleocr_version=paddleocr_version,
        paddleocr_import_ok=True,
        ocr_init_ok=False,
    )
    log("runtime_diagnostics " + json.dumps(diagnostics, ensure_ascii=False))
    log(
        "loading PaddleOCR "
        f"(backend_id={args.backend_id}, device={args.device}, "
        f"enable_mkldnn={args.enable_mkldnn}, cpu_threads={args.cpu_threads}, "
        f"enable_hpi={args.enable_hpi})"
    )
    with contextlib.redirect_stdout(sys.stderr):
        ocr = PaddleOCR(**build_ocr_kwargs(args))
    diagnostics["ocr_init_ok"] = True
    diagnostics["ok"] = True
    print("READY", flush=True)
    log("ready, waiting for requests on stdin")

    for line in sys.stdin:
        total_start = time.perf_counter()
        image_prepare_ms = 0.0
        predict_ms = 0.0
        parse_ms = 0.0
        line = line.strip()
        if not line:
            continue
        req = None
        try:
            image_prepare_start = time.perf_counter()
            req = json.loads(line)
            frame_id = req.get("frame_id", "")
            image_path = req.get("image_path", "")
            if not frame_id or not image_path:
                image_prepare_ms = elapsed_ms(image_prepare_start)
                resp = {
                    "frame_id": frame_id,
                    "ok": False,
                    "hits": [],
                    "error": "missing frame_id or image_path",
                }
            elif not os.path.exists(image_path):
                image_prepare_ms = elapsed_ms(image_prepare_start)
                resp = {
                    "frame_id": frame_id,
                    "ok": False,
                    "hits": [],
                    "error": f"image not found: {image_path}",
                }
            else:
                image_prepare_ms = elapsed_ms(image_prepare_start)
                predict_start = time.perf_counter()
                with contextlib.redirect_stdout(sys.stderr):
                    results = ocr.predict(input=image_path)
                predict_ms = elapsed_ms(predict_start)
                parse_start = time.perf_counter()
                hits = parse_results(results)
                parse_ms = elapsed_ms(parse_start)
                resp = {"frame_id": frame_id, "ok": True, "hits": hits}
        except Exception as e:
            fallback_id = req.get("frame_id", "") if isinstance(req, dict) else ""
            resp = {
                "frame_id": fallback_id,
                "ok": False,
                "hits": [],
                "error": str(e)[:200],
            }
            log(f"predict failed: {e}\n{traceback.format_exc()[:500]}")
        resp["timing"] = {
            "image_prepare_ms": image_prepare_ms,
            "predict_ms": predict_ms,
            "parse_ms": parse_ms,
            "total_ms": elapsed_ms(total_start),
        }
        print(json.dumps(resp, ensure_ascii=False), flush=True)
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except KeyboardInterrupt:
        pass
    except Exception as e:
        log(f"fatal: {e}\n{traceback.format_exc()}")
        sys.exit(1)
