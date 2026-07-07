#!/bin/bash
# check-arch.sh — 架构合规机械检查
# Exit 0 = 通过, Exit 1 = 违规
# 用法: bash scripts/check-arch.sh [path...]
#   默认扫描所有 workspace crate 的 src/ 目录
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
COZMIO_DIR="$REPO_ROOT/cozmio"

# If no arguments, discover all workspace crate src/ directories.
if [ $# -eq 0 ]; then
    TARGETS=()
    while IFS= read -r -d '' cargo_toml; do
        crate_dir="$(dirname "$cargo_toml")"
        src_dir="$crate_dir/src"
        if [ -d "$src_dir" ]; then
            TARGETS+=("$src_dir")
        fi
    done < <(find "$COZMIO_DIR" -mindepth 2 -maxdepth 2 -name "Cargo.toml" -print0 2>/dev/null)
else
    TARGETS=("$@")
fi

TMP=$(mktemp)
trap 'rm -f $TMP' EXIT
VIOLATIONS=0

# === Load baseline of legacy oversized files ===
BASELINE_FILE="$REPO_ROOT/verification/scan_arch_file_size.baseline.txt"
declare -A BASELINE
if [ -f "$BASELINE_FILE" ]; then
    while IFS= read -r line; do
        [ -z "$line" ] && continue
        # Strip Windows CR and normalize backslashes to forward slashes.
        line="${line//$'\r'/}"
        norm="${line//\\//}"
        BASELINE["$norm"]=1
    done < "$BASELINE_FILE"
fi

function is_baseline_file() {
    local f="$1"
    # Strip repo root prefix to get repo-relative path, then normalize slashes.
    local rel="${f#$REPO_ROOT/}"
    rel="${rel//\\//}"
    [ -n "${BASELINE[$rel]+x}" ]
}

echo "=== 架构合规检查 ==="
echo "扫描目标: ${#TARGETS[@]} 个目录"
echo ""

# === Rule 1: 文件行数 ≤ 300 ===
echo "=== 文件行数 (≤ 300) ==="
for TARGET in "${TARGETS[@]}"; do
    while IFS= read -r f; do
        lines=$(wc -l < "$f" 2>/dev/null || echo 0)
        if [ "$lines" -gt 300 ]; then
            if is_baseline_file "$f"; then
                continue
            fi
            echo "  ❌ $f: $lines 行"
            echo "1" >> "$TMP"
        fi
    done < <(find "$TARGET" -name "*.rs" -type f 2>/dev/null)
done
if [ ! -s "$TMP" ]; then
    echo "  ✅ 全部通过"
fi

# === Rule 2: 禁止单文件嵌套目录 (mod.rs + 子目录结构) ===
echo ""
echo "=== 嵌套目录检查 ==="
RULE2_TMP=$(mktemp)
for TARGET in "${TARGETS[@]}"; do
    while IFS= read -r dir; do
        mod_path="$dir/mod.rs"
        if [ -f "$mod_path" ]; then
            rs_count=$(find "$dir" -maxdepth 1 -name "*.rs" -type f 2>/dev/null | wc -l)
            subdir_count=$(find "$dir" -maxdepth 1 -type d ! -path "$dir" 2>/dev/null | wc -l)
            if [ "$rs_count" -eq 1 ] && [ "$subdir_count" -gt 0 ]; then
                echo "  ❌ $dir: only mod.rs + 子目录 (crate shape, not module shape)"
                echo "1" >> "$RULE2_TMP"
            fi
        fi
    done < <(find "$TARGET" -type d 2>/dev/null)
done
if [ ! -s "$RULE2_TMP" ]; then
    echo "  ✅ 全部通过"
else
    cat "$RULE2_TMP" >> "$TMP"
fi
rm -f "$RULE2_TMP"

# === Rule 3: 禁止多目录拆单概念 (同前缀 sibling > 2 个目录) ===
echo ""
echo "=== 同前缀目录过多 ==="
RULE3_TMP=$(mktemp)
for TARGET in "${TARGETS[@]}"; do
    # 提取目录名，找相同前缀出现 ≥ 3 次的
    find "$TARGET" -maxdepth 1 -type d 2>/dev/null \
        | sed 's|.*/||' \
        | grep -o '^[a-z]*_' \
        | sort | uniq -c | sort -rn \
        | while IFS= read -r line; do
            count=$(echo "$line" | awk '{print $1}')
            prefix=$(echo "$line" | awk '{print $2}')
            if [ "$count" -ge 3 ]; then
                echo "  ❌ $TARGET 下有 $count 个 \"$prefix\" 前缀目录（应合并为一个模块）"
                find "$TARGET" -maxdepth 1 -type d -name "${prefix}*" 2>/dev/null | while IFS= read -r d; do
                    echo "       $(basename "$d")/"
                done
                echo "1" >> "$RULE3_TMP"
            fi
        done
done
if [ ! -s "$RULE3_TMP" ]; then
    echo "  ✅ 全部通过"
else
    cat "$RULE3_TMP" >> "$TMP"
fi
rm -f "$RULE3_TMP"

# === Rule 4: 强制业务模块插件化 (禁止在底层技术目录中暴露业务入口) ===
echo ""
echo "=== 业务模块插件化检查 ==="
# infra, services, utils, runtime 等基础技术分层中，绝不能包含业务入口 (commands)
# 如果包含，说明这是一个"业务功能"，必须作为独立插件平铺到 src/ 下！
RULE4_TMP=$(mktemp)
RESTRICTED_DIRS=("infra" "services" "utils" "runtime")
for TARGET in "${TARGETS[@]}"; do
    for rdir in "${RESTRICTED_DIRS[@]}"; do
        if [ -d "$TARGET/$rdir" ]; then
            # 查找名为 commands.rs 或 commands 的文件/目录
            cmd_files=$(find "$TARGET/$rdir" \( -name "commands.rs" -o -type d -name "commands" \) 2>/dev/null)
            if [ -n "$cmd_files" ]; then
                echo "  ❌ 架构违规: 纯底层技术目录 ($rdir) 中发现了业务入口 (commands)!"
                while IFS= read -r f; do
                    if [ -n "$f" ]; then
                        echo "       $f"
                    fi
                done <<< "$cmd_files"
                echo "     👉 修正要求: 请将包含 commands 的业务模块连根拔起，作为独立的 '功能插件' 平铺在 src/ 下！"
                echo "1" >> "$RULE4_TMP"
            fi
        fi
    done
done
if [ ! -s "$RULE4_TMP" ]; then
    echo "  ✅ 全部通过"
else
    cat "$RULE4_TMP" >> "$TMP"
fi
rm -f "$RULE4_TMP"

# === 结果 ===
echo ""
VIOLATIONS=$(wc -l < "$TMP" 2>/dev/null || echo 0)
if [ "$VIOLATIONS" -gt 0 ]; then
    echo "❌ $VIOLATIONS 个架构违规"
    exit 1
else
    echo "✅ 架构合规"
    echo "   ⚠ 语义层检查（反模式 AP-01/AP-03/AP-05）请用对应 skill"
    exit 0
fi
