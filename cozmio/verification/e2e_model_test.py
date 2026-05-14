#!/usr/bin/env python3
"""
E2E 模型行为验证脚本
核心原则：测试不跑模型就是耍流氓
本脚本直接调用本地 Ollama 模型，验证真实行为
"""

import json
import sys
import time
import urllib.request
import urllib.error
import os

OLLAMA_URL = os.environ.get("OLLAMA_URL", "http://127.0.0.1:11434")
MODEL_NAME = os.environ.get("MODEL_NAME", "qwen3-vl:4b")
PASS = 0
FAIL = 0
FAILURES = []

def log_pass(msg):
    global PASS
    PASS += 1
    print(f"  \033[32m[PASS]\033[0m {msg}")

def log_fail(msg):
    global FAIL
    FAIL += 1
    FAILURES.append(msg)
    print(f"  \033[31m[FAIL]\033[0m {msg}")

def section(title):
    print(f"\n\033[36m=== {title} ===\033[0m")

def ollama_request(endpoint, data=None, timeout=180):
    url = f"{OLLAMA_URL}{endpoint}"
    if data:
        req = urllib.request.Request(url, data=json.dumps(data).encode(), headers={"Content-Type": "application/json"})
    else:
        req = urllib.request.Request(url)
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            return json.loads(resp.read().decode())
    except urllib.error.HTTPError as e:
        return {"error": str(e), "code": e.code}
    except Exception as e:
        return {"error": str(e)}

# ============================================================
# Test 1: Ollama 服务是否可达
# ============================================================
section("1. Ollama 服务连通性")
try:
    result = ollama_request("/api/tags", timeout=5)
    if "error" not in result:
        log_pass(f"Ollama 服务可达 ({OLLAMA_URL})")
    else:
        log_fail(f"Ollama 服务不可达: {result['error']}")
        print("请先启动 Ollama: ollama serve")
        sys.exit(1)
except Exception as e:
    log_fail(f"Ollama 连接失败: {e}")
    sys.exit(1)

# ============================================================
# Test 2: 模型是否存在
# ============================================================
section("2. 模型可用性")
tags = ollama_request("/api/tags")
available = [m.get("name", "") for m in tags.get("models", [])]
if MODEL_NAME in available:
    log_pass(f"模型 '{MODEL_NAME}' 可用")
else:
    log_fail(f"模型 '{MODEL_NAME}' 不可用。可用: {available}")

# ============================================================
# Test 3: 真实模型调用 — 验证返回格式
# ============================================================
section("3. 模型调用返回格式")

prompt = """你是 Cozmio 的桌面观察助手。请用自然语言描述你观察到的内容和建议。保持简短、具体、用户能直接读懂。

窗口标题: test-e2e-verification
进程名: e2e-test

【当前屏幕】
窗口标题: test-e2e-verification
进程名: e2e-test
当前停留: 5s

用户正在运行一个测试脚本。"""

print("  调用模型中（可能需要 30-120 秒）...")
start = time.time()
response = ollama_request("/api/generate", {"model": MODEL_NAME, "prompt": prompt, "stream": False}, timeout=300)
elapsed = time.time() - start

if "error" in response:
    log_fail(f"模型调用失败: {response['error']} (耗时 {elapsed:.1f}s)")
else:
    model_text = response.get("response", "")
    if model_text:
        log_pass(f"模型调用成功，返回 {len(model_text)} 字符，耗时 {elapsed:.1f}s")
        print(f"  模型输出前200字: {model_text[:200]}")

        # 检查是否包含四字段格式
        has_field = False
        for field in ["看到什么：", "可能能帮什么：", "为什么现在不行动：", "如果要行动"]:
            if field in model_text:
                has_field = True
                break
        if has_field:
            log_fail("模型输出包含四字段格式！prompt 仍约束模型输出格式")
        else:
            log_pass("模型输出是自由文本（非四字段格式）")
    else:
        log_fail(f"模型返回空 response。完整: {json.dumps(response)[:500]}")

# ============================================================
# Test 4: 502/404 错误处理
# ============================================================
section("4. 502/404 错误处理")
err_resp = ollama_request("/api/generate", {"model": "nonexistent-model-xyz", "prompt": "test", "stream": False}, timeout=30)
code = err_resp.get("code", 0)
if code == 404:
    log_pass("不存在的模型返回 404（预期行为）")
else:
    log_fail(f"不存在的模型返回 {code}（预期 404）")

# ============================================================
# Test 5: 前端代码检查 — 四字段解析是否移除
# ============================================================
section("5. 前端四字段解析检查")

script_dir = os.path.dirname(os.path.abspath(__file__))
status_panel = os.path.join(script_dir, "..", "src-tauri", "src", "components", "StatusPanel.js")

if os.path.exists(status_panel):
    with open(status_panel, "r", encoding="utf-8") as f:
        content = f.read()

    # 检查 parseObservationSections 是否还被调用（排除定义）
    lines = content.split("\n")
    call_count = 0
    for line in lines:
        if "parseObservationSections(" in line and "function parseObservationSections" not in line:
            call_count += 1

    if call_count > 0:
        log_fail(f"StatusPanel.js 仍调用 parseObservationSections {call_count} 次")
    else:
        log_pass("parseObservationSections 未被调用（已移除或仅定义）")

    # 检查四字段标签是否还被渲染
    if "看到什么" in content and "sections.observation" in content:
        log_fail("StatusPanel.js 仍渲染四字段标签")
    else:
        log_pass("StatusPanel.js 不再渲染四字段标签")

    # 检查是否有自由文本渲染
    if "modelText" in content:
        log_pass("StatusPanel.js 渲染自由文本 (modelText)")
    else:
        log_fail("StatusPanel.js 未找到 modelText 渲染")
else:
    log_fail(f"StatusPanel.js 不存在: {status_panel}")

# ============================================================
# Test 6: 后端 fallback 检查
# ============================================================
section("6. 后端 fallback 格式检查")

main_loop = os.path.join(script_dir, "..", "src-tauri", "src", "main_loop.rs")
if os.path.exists(main_loop):
    with open(main_loop, "r", encoding="utf-8") as f:
        ml_content = f.read()

    if "看到什么：模型没有返回" in ml_content:
        log_fail("main_loop.rs fallback 仍使用四字段格式")
    else:
        log_pass("main_loop.rs fallback 不使用四字段格式")

    if "如果要行动，需要用户确认什么" in ml_content:
        log_fail("main_loop.rs confirmation 仍使用四字段标签")
    else:
        log_pass("main_loop.rs confirmation 使用自由文本")
else:
    log_fail("main_loop.rs 不存在")

# ============================================================
# Test 7: 502 重试逻辑检查
# ============================================================
section("7. 502 重试逻辑检查")

model_client = os.path.join(script_dir, "..", "src-tauri", "src", "model_client.rs")
if os.path.exists(model_client):
    with open(model_client, "r", encoding="utf-8") as f:
        mc_content = f.read()

    if "502" in mc_content and ("continue" in mc_content or "retry" in mc_content.lower()):
        log_pass("model_client.rs 包含 502 重试逻辑")
    else:
        log_fail("model_client.rs 缺少 502 重试逻辑")

    if "Bad Gateway" in mc_content and "请检查" in mc_content:
        log_pass("model_client.rs 包含用户友好的 502 错误信息")
    else:
        log_fail("model_client.rs 缺少用户友好的 502 错误信息")
else:
    log_fail("model_client.rs 不存在")

# ============================================================
# Test 8: Prompt 来源标签检查
# ============================================================
section("8. Prompt 来源标签检查")

prompt_context = os.path.join(script_dir, "..", "src-tauri", "src", "prompt_context.rs")
if os.path.exists(prompt_context):
    with open(prompt_context, "r", encoding="utf-8") as f:
        pc_content = f.read()

    for label in ["【当前屏幕】", "【长期记忆】", "【记忆召回】", "【系统日志】"]:
        if label in pc_content:
            log_pass(f"prompt_context.rs 包含 {label} 标签")
        else:
            log_fail(f"prompt_context.rs 缺少 {label} 标签")
else:
    log_fail("prompt_context.rs 不存在")

# ============================================================
# 结果汇总
# ============================================================
section("测试结果汇总")
total = PASS + FAIL
print(f"\n  通过: {PASS}/{total}")
print(f"  失败: {FAIL}/{total}")

if FAIL > 0:
    print(f"\n\033[31m失败项:\033[0m")
    for f_msg in FAILURES:
        print(f"  - {f_msg}")
    sys.exit(1)
else:
    print(f"\n\033[32m全部通过！\033[0m")
    sys.exit(0)
