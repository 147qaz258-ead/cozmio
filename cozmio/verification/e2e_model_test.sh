#!/bin/bash
# E2E 模型行为验证脚本
# 核心原则：测试不跑模型就是耍流氓
# 本脚本直接调用本地 Ollama 模型，验证真实行为

set -e

OLLAMA_URL="${OLLAMA_URL:-http://127.0.0.1:11434}"
MODEL_NAME="${MODEL_NAME:-qwen3-vl:4b}"
PASS=0
FAIL=0
RESULTS=""

pass() {
    PASS=$((PASS + 1))
    RESULTS="${RESULTS}\n[PASS] $1"
    echo -e "\033[32m[PASS]\033[0m $1"
}

fail() {
    FAIL=$((FAIL + 1))
    RESULTS="${RESULTS}\n[FAIL] $1"
    echo -e "\033[31m[FAIL]\033[0m $1"
}

section() {
    echo -e "\n\033[36m=== $1 ===\033[0m"
}

# ============================================================
# Test 1: Ollama 服务是否可达
# ============================================================
section "1. Ollama 服务连通性"

if curl -s --connect-timeout 5 "${OLLAMA_URL}/api/tags" > /dev/null 2>&1; then
    pass "Ollama 服务可达 (${OLLAMA_URL})"
else
    fail "Ollama 服务不可达 (${OLLAMA_URL})"
    echo -e "\033[33m请先启动 Ollama: ollama serve\033[0m"
    exit 1
fi

# ============================================================
# Test 2: 模型是否存在
# ============================================================
section "2. 模型可用性"

AVAILABLE_MODELS=$(curl -s "${OLLAMA_URL}/api/tags" 2>/dev/null | grep -o '"name":"[^"]*"' | cut -d'"' -f4)
if echo "$AVAILABLE_MODELS" | grep -q "${MODEL_NAME}"; then
    pass "模型 '${MODEL_NAME}' 可用"
else
    fail "模型 '${MODEL_NAME}' 不可用。可用模型: ${AVAILABLE_MODELS}"
fi

# ============================================================
# Test 3: 真实模型调用 — 验证返回格式
# ============================================================
section "3. 模型调用返回格式"

PROMPT="你是 Cozmio 的桌面观察助手。请用自然语言描述你观察到的内容和建议。保持简短、具体、用户能直接读懂。

窗口标题: test-e2e-verification
进程名: e2e-test

【当前屏幕】
窗口标题: test-e2e-verification
进程名: e2e-test
当前停留: 5s

用户正在运行一个测试脚本。"

echo "调用模型中..."
RESPONSE=$(curl -s --max-time 180 "${OLLAMA_URL}/api/generate" \
    -d "{\"model\":\"${MODEL_NAME}\",\"prompt\":$(echo "$PROMPT" | jq -Rs .),\"stream\":false}" 2>/dev/null)

if [ $? -eq 0 ] && [ -n "$RESPONSE" ]; then
    MODEL_TEXT=$(echo "$RESPONSE" | jq -r '.response // empty' 2>/dev/null)
    if [ -n "$MODEL_TEXT" ]; then
        pass "模型调用成功，返回文本长度: ${#MODEL_TEXT} 字符"
        echo "  模型输出前200字: ${MODEL_TEXT:0:200}"

        # 检查是否包含四字段格式（不应该包含）
        if echo "$MODEL_TEXT" | grep -qE "^(看到什么|可能能帮什么|为什么现在不行动|如果要行动)"; then
            fail "模型输出仍包含四字段格式！"
        else
            pass "模型输出是自由文本（非四字段格式）"
        fi
    else
        fail "模型返回空 response 字段"
        echo "  完整响应: ${RESPONSE:0:500}"
    fi
else
    fail "模型调用超时或失败"
fi

# ============================================================
# Test 4: 502 错误处理 — 调用不存在的模型
# ============================================================
section "4. 502/404 错误处理"

FAKE_RESPONSE=$(curl -s -o /dev/null -w "%{http_code}" "${OLLAMA_URL}/api/generate" \
    -d '{"model":"nonexistent-model-xyz","prompt":"test","stream":false}' 2>/dev/null)

if [ "$FAKE_RESPONSE" = "404" ]; then
    pass "不存在的模型返回 404（预期行为）"
else
    fail "不存在的模型返回 ${FAKE_RESPONSE}（预期 404）"
fi

# ============================================================
# Test 5: 前端代码检查 — 四字段解析是否移除
# ============================================================
section "5. 前端四字段解析检查"

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
STATUS_PANEL="${SCRIPT_DIR}/../src-tauri/src/components/StatusPanel.js"

if [ -f "$STATUS_PANEL" ]; then
    # 检查 parseObservationSections 是否还被调用
    if grep -q "parseObservationSections(" "$STATUS_PANEL"; then
        # 排除函数定义本身，只看调用
        CALLS=$(grep -c "parseObservationSections(" "$STATUS_PANEL" | head -1)
        if [ "$CALLS" -gt 1 ]; then
            fail "StatusPanel.js 仍调用 parseObservationSections（四字段解析）"
        else
            pass "parseObservationSections 仅存在定义，未被调用"
        fi
    else
        pass "parseObservationSections 已完全移除"
    fi

    # 检查四字段标签是否还被渲染
    if grep -q "看到什么.*sections.observation" "$STATUS_PANEL"; then
        fail "StatusPanel.js 仍渲染四字段标签"
    else
        pass "StatusPanel.js 不再渲染四字段标签"
    fi

    # 检查是否有自由文本渲染
    if grep -q "modelText" "$STATUS_PANEL"; then
        pass "StatusPanel.js 渲染自由文本 (modelText)"
    else
        fail "StatusPanel.js 未找到 modelText 渲染"
    fi
else
    fail "StatusPanel.js 文件不存在: ${STATUS_PANEL}"
fi

# ============================================================
# Test 6: 后端 fallback 检查
# ============================================================
section "6. 后端 fallback 格式检查"

MAIN_LOOP="${SCRIPT_DIR}/../src-tauri/src/main_loop.rs"

if [ -f "$MAIN_LOOP" ]; then
    if grep -q "看到什么：模型没有返回" "$MAIN_LOOP"; then
        fail "main_loop.rs fallback 仍使用四字段格式"
    else
        pass "main_loop.rs fallback 不使用四字段格式"
    fi

    if grep -q "如果要行动，需要用户确认什么" "$MAIN_LOOP"; then
        fail "main_loop.rs confirmation 仍使用四字段标签"
    else
        pass "main_loop.rs confirmation 使用自由文本"
    fi
else
    fail "main_loop.rs 文件不存在"
fi

# ============================================================
# Test 7: 502 重试逻辑检查
# ============================================================
section "7. 502 重试逻辑检查"

MODEL_CLIENT="${SCRIPT_DIR}/../src-tauri/src/model_client.rs"

if [ -f "$MODEL_CLIENT" ]; then
    if grep -q "502.*503.*504" "$MODEL_CLIENT" || grep -q "matches!(status_code, 502" "$MODEL_CLIENT"; then
        pass "model_client.rs 包含 502/503/504 重试逻辑"
    else
        fail "model_client.rs 缺少 502/503/504 重试逻辑"
    fi

    if grep -q "Bad Gateway.*请检查" "$MODEL_CLIENT"; then
        pass "model_client.rs 包含用户友好的 502 错误信息"
    else
        fail "model_client.rs 缺少用户友好的 502 错误信息"
    fi
else
    fail "model_client.rs 文件不存在"
fi

# ============================================================
# Test 8: Prompt 来源标签检查
# ============================================================
section "8. Prompt 来源标签检查"

PROMPT_CONTEXT="${SCRIPT_DIR}/../src-tauri/src/prompt_context.rs"

if [ -f "$PROMPT_CONTEXT" ]; then
    if grep -q "【当前屏幕】" "$PROMPT_CONTEXT"; then
        pass "prompt_context.rs 包含【当前屏幕】标签"
    else
        fail "prompt_context.rs 缺少【当前屏幕】标签"
    fi

    if grep -q "【长期记忆】" "$PROMPT_CONTEXT"; then
        pass "prompt_context.rs 包含【长期记忆】标签"
    else
        fail "prompt_context.rs 缺少【长期记忆】标签"
    fi

    if grep -q "【记忆召回】" "$PROMPT_CONTEXT"; then
        pass "prompt_context.rs 包含【记忆召回】标签"
    else
        fail "prompt_context.rs 缺少【记忆召回】标签"
    fi
else
    fail "prompt_context.rs 文件不存在"
fi

# ============================================================
# 结果汇总
# ============================================================
section "测试结果汇总"
TOTAL=$((PASS + FAIL))
echo -e "通过: ${PASS}/${TOTAL}"
echo -e "失败: ${FAIL}/${TOTAL}"

if [ $FAIL -gt 0 ]; then
    echo -e "\n\033[31m失败项:\033[0m"
    echo -e "$RESULTS" | grep "\[FAIL\]"
    exit 1
else
    echo -e "\n\033[32m全部通过！\033[0m"
    exit 0
fi
