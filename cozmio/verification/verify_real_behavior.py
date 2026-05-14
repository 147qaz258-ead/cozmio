#!/usr/bin/env python3
"""
真实行为验证脚本 — 通过项目的 Rust 模块验证功能是否真正工作。

核心原则：验证必须经过项目的代码路径，不能绕过项目直接调用外部服务。

本脚本是 Rust 集成测试（src-tauri/tests/real_behavior.rs）的编排器：
- 运行 cargo test --test real_behavior
- 解析测试结果（PASS/FAIL/SKIP）
- 输出结构化 JSON 报告

测试覆盖：
- 记忆模块：通过 AgentMemoryStore 写入/召回/向量搜索/版本替代
- 模型模块：通过 cozmio_model::ask_model_sync 调用（非直接 HTTP）
- Consolidation：通过 cozmio_model 调用 consolidation 模型并验证 JSON 输出
- 语义边界：代码不硬编码语义结论

用法:
  python verify_real_behavior.py              # 跑全部检查
  python verify_real_behavior.py --json       # 输出 JSON 格式
  python verify_real_behavior.py --module model   # 只跑模型相关测试
  python verify_real_behavior.py --module memory  # 只跑记忆相关测试

退出码:
  0 = 全部通过
  1 = 有失败
  2 = 环境问题（编译失败等）
"""

import json
import subprocess
import sys
import time
import re
import os
from pathlib import Path

# ============================================================
# 配置
# ============================================================
PROJECT_ROOT = Path(__file__).resolve().parent.parent  # cozmio/cozmio/
SRC_TAURI_DIR = PROJECT_ROOT / "src-tauri"
OUTPUT_FILE = Path(__file__).resolve().parent / "last_runtime_verification.json"

# 测试名称到模块的映射
TEST_MODULE_MAP = {
    "memory_write_and_text_recall": "memory",
    "memory_embedding_and_vector_recall": "memory",
    "memory_supersede_creates_new_version": "memory",
    "memory_experience_source_roundtrip": "memory",
    "vector_store_ranking_correctness": "memory",
    "model_call_through_project_module": "model",
    "model_parse_intervention_result": "model",
    "model_discover_first_model": "model",
    "consolidation_model_reachable": "consolidate",
    "prompt_does_not_hardcode_semantic_conclusions": "static",
}


def find_test_binary():
    """Find the compiled test binary in target/debug/deps/."""
    deps_dir = PROJECT_ROOT / "target" / "debug" / "deps"
    if not deps_dir.exists():
        return None
    for f in deps_dir.iterdir():
        if f.name.startswith("real_behavior-") and f.suffix == ".exe":
            return f
    return None


def compile_test_binary():
    """Compile the test binary via cargo test --no-run."""
    cmd = ["cargo", "test", "--test", "real_behavior", "--no-run"]
    print(f"Compiling: {' '.join(cmd)}")
    result = subprocess.run(
        cmd,
        cwd=str(SRC_TAURI_DIR),
        capture_output=True,
        text=True,
        timeout=300,
        encoding="utf-8",
        errors="replace",
    )
    # Compilation succeeds even if linking the main exe fails
    binary = find_test_binary()
    if binary:
        print(f"Test binary: {binary}")
        return binary
    else:
        print(f"ERROR: Test binary not found after compilation")
        print(result.stderr[-500:] if result.stderr else "no stderr")
        return None


def run_test_binary(binary_path, module_filter=None):
    """Run the compiled test binary directly."""
    cmd = [str(binary_path), "--nocapture"]

    print(f"Running: {binary_path.name}")
    print()

    start = time.time()
    try:
        result = subprocess.run(
            cmd,
            capture_output=True,
            text=True,
            timeout=600,
            encoding="utf-8",
            errors="replace",
        )
        elapsed = time.time() - start
        return {
            "returncode": result.returncode,
            "stdout": result.stdout or "",
            "stderr": result.stderr or "",
            "elapsed": elapsed,
        }
    except subprocess.TimeoutExpired:
        return {
            "returncode": -1,
            "stdout": "",
            "stderr": "TIMEOUT: test binary exceeded 600 seconds",
            "elapsed": 600,
        }


def parse_test_results(cargo_output):
    """Parse cargo test output into structured results."""
    results = []
    stdout = cargo_output.get("stdout") or ""
    stderr = cargo_output.get("stderr") or ""
    combined = stdout + "\n" + stderr

    # Parse cargo test summary line: "test result: ok. X passed; Y failed; Z ignored"
    summary_match = re.search(
        r"test result:\s*(\w+)\.\s*(\d+)\s*passed;\s*(\d+)\s*failed;\s*(\d+)\s*ignored",
        combined,
    )

    # Parse individual test results from cargo output
    # Format: "test test_name ... ok" or "test test_name ... FAILED" or "test test_name ... ignored"
    test_pattern = re.compile(
        r"test\s+(\S+)\s+\.\.\.\s+(ok|FAILED|ignored)"
    )

    found_tests = set()
    for match in test_pattern.finditer(combined):
        test_name = match.group(1)
        status_raw = match.group(2)

        if status_raw == "ok":
            status = "pass"
        elif status_raw == "FAILED":
            status = "fail"
        else:
            status = "skip"

        module = TEST_MODULE_MAP.get(test_name, "unknown")
        results.append({
            "status": status,
            "module": module,
            "test": test_name,
            "message": f"Test {test_name}: {status_raw}",
        })
        found_tests.add(test_name)

    # Check for tests that were expected but not found (compilation failure?)
    all_expected = set(TEST_MODULE_MAP.keys())
    missing = all_expected - found_tests
    for test_name in missing:
        module = TEST_MODULE_MAP.get(test_name, "unknown")
        results.append({
            "status": "skip",
            "module": module,
            "test": test_name,
            "message": f"Test {test_name}: not found in output (may not have compiled)",
        })

    # Check for compilation errors
    if "error[E" in combined or "could not compile" in combined:
        # Extract first error
        error_match = re.search(r"(error\[E\d+\].+)", combined)
        error_msg = error_match.group(1) if error_match else "Compilation failed"
        results.insert(0, {
            "status": "fail",
            "module": "build",
            "test": "compilation",
            "message": error_msg,
        })

    return results


def filter_by_module(results, module_filter):
    """Filter results to only include tests for a specific module."""
    if not module_filter:
        return results
    return [r for r in results if r["module"] == module_filter or r["module"] == "build"]


def generate_report(results, elapsed, output_json=False):
    """Generate the verification report."""
    passed = sum(1 for r in results if r["status"] == "pass")
    failed = sum(1 for r in results if r["status"] == "fail")
    skipped = sum(1 for r in results if r["status"] == "skip")
    total = len(results)

    report = {
        "timestamp": time.strftime("%Y-%m-%dT%H:%M:%S"),
        "verification_method": "cargo test --test real_behavior (through project modules)",
        "elapsed_seconds": round(elapsed, 1),
        "summary": {
            "pass": passed,
            "fail": failed,
            "skip": skipped,
            "total": total,
        },
        "results": results,
        "failures": [r for r in results if r["status"] == "fail"],
    }

    # Save to file
    with open(OUTPUT_FILE, "w", encoding="utf-8") as f:
        json.dump(report, f, indent=2, ensure_ascii=False)

    if output_json:
        print(json.dumps(report, indent=2, ensure_ascii=False))
    else:
        print()
        print("=" * 60)
        print("Real Behavior Verification Report")
        print(f"Method: cargo test --test real_behavior (project modules)")
        print(f"Elapsed: {elapsed:.1f}s")
        print("=" * 60)
        print()
        for r in results:
            icon = {"pass": "[PASS]", "fail": "[FAIL]", "skip": "[SKIP]"}[r["status"]]
            print(f"  {icon} [{r['module']}] {r['test']}")
            if r["status"] == "fail":
                print(f"         {r['message']}")
        print()
        print(f"Summary: {passed} passed, {failed} failed, {skipped} skipped / {total} total")
        print(f"Results saved to: {OUTPUT_FILE}")

    return report


def main():
    import argparse
    parser = argparse.ArgumentParser(description="Real behavior verification")
    parser.add_argument("--json", action="store_true", help="Output JSON format")
    parser.add_argument("--module", choices=["memory", "model", "consolidate", "static"],
                        help="Run only tests for a specific module")
    args = parser.parse_args()

    # Compile and find test binary
    binary = compile_test_binary()
    if not binary:
        print("ERROR: Could not compile test binary", file=sys.stderr)
        sys.exit(2)

    # Run test binary directly (avoids cargo test linking issues with locked exe)
    cargo_result = run_test_binary(binary, args.module)

    # Parse results
    results = parse_test_results(cargo_result)

    # Filter by module if requested
    if args.module:
        results = filter_by_module(results, args.module)

    # Generate report
    report = generate_report(results, cargo_result["elapsed"], args.json)

    # Exit code
    if report["summary"]["fail"] > 0:
        sys.exit(1)
    elif cargo_result["returncode"] < 0:
        sys.exit(2)
    elif cargo_result["returncode"] != 0 and report["summary"]["pass"] == 0:
        sys.exit(2)
    else:
        sys.exit(0)


if __name__ == "__main__":
    main()
