"""Audit script for %LOCALAPPDATA%/cozmio.

Outputs a comprehensive report:
- Every directory with file count, total size
- Every file with size
- Classification: core_data / log / legacy / config / media / tmp
- Mapping to source module
"""

import os
import json
from collections import defaultdict
from pathlib import Path

ROOT = Path(os.environ.get("LOCALAPPDATA", "")) / "cozmio"
if not ROOT.exists():
    ROOT = Path(r"C:\Users\29913\AppData\Local\cozmio")

# Classification rules: path prefix → (category, module, purpose)
RULES = [
    # Core data
    ("memory/MEMORY.md", "core_data", "memory_runtime", "记忆索引"),
    ("memory/USER.md", "core_data", "memory_runtime", "用户画像"),
    ("memory/profile.md", "core_data", "memory_runtime", "用户 profile"),
    ("memory/spine.md", "core_data", "memory_runtime", "记忆主干"),
    ("memory/cozmio.db", "core_data", "memory_runtime", "记忆数据库"),
    ("memory/memory.db", "core_data", "memory_runtime", "旧记忆数据库(legacy)"),
    ("memory/vector/index.sqlite", "core_data", "memory_runtime", "向量索引"),
    ("memory/vector/model_status.json", "core_data", "memory_runtime", "向量模型状态"),
    ("memory/packet_cursor.json", "core_data", "memory_runtime", "packet 处理游标"),
    ("memory/runtime_audit.json", "core_data", "memory_runtime", "记忆系统健康审计"),
    ("memory/latest_runtime_recall_admission.json", "core_data", "memory_runtime", "recall admission 快照"),
    ("memory/branches/", "core_data", "memory_runtime", "记忆分支(空)"),
    ("memory/chunks/", "core_data", "memory_runtime", "记忆最小单元(空)"),
    ("memory/lessons/", "core_data", "memory_curator", "经验教训(空)"),
    ("memory/procedures/", "core_data", "memory_curator", "操作流程(空)"),
    ("memory/preferences/", "core_data", "memory_curator", "用户偏好(空)"),
    ("memory/dreams/", "core_data", "memory_runtime", "梦境叙事(空)"),
    ("memory/facts/", "core_data", "memory_curator", "持久化事实(空)"),
    ("memory/decisions/", "core_data", "memory_curator", "决策记录(空)"),
    ("memory/skills/", "core_data", "memory_runtime", "技能文件(空)"),
    ("memory/skill_candidates/", "core_data", "memory_runtime", "技能候选(空)"),
    ("memory/open_questions/", "core_data", "memory_curator", "待解决问题(空)"),
    ("memory/write_audit/", "core_data", "agent_query_api", "写操作审计(空)"),
    ("memory/sleep_runs/", "core_data", "memory_runtime", "睡眠循环记录(空)"),

    # Core data: world
    ("world/current.md", "core_data", "world_projector", "当前世界投影(滑动30min)"),
    ("world/days/", "core_data", "world_projector", "每日世界投影"),
    ("world/time_index/", "core_data", "world_projector", "时间索引"),
    ("world/sessions/", "core_data", "world_projector", "会话投影"),
    ("world/projector_health.json", "core_data", "world_projector", "投影仪健康状态"),

    # Core data: screen_memory
    ("screen_memory/screen_memory.db", "core_data", "screen_memory", "屏幕记忆数据库"),
    ("screen_memory/screen_memory.db-shm", "core_data", "screen_memory", "SQLite WAL 共享内存"),
    ("screen_memory/screen_memory.db-wal", "core_data", "screen_memory", "SQLite WAL 日志"),

    # Core data: recall_agent
    ("recall_agent/traces/", "core_data", "recall_agent", "Recall Agent 会话 trace"),
    ("recall_agent/cache/", "core_data", "recall_agent", "Recall Agent 缓存(空)"),

    # Core data: verification
    ("verification/", "core_data", "verification", "Stage 1 验证结果"),

    # Core data: capabilities
    ("capabilities/roots.json", "config", "memory_runtime", "Agent 目录权限声明"),

    # Config
    ("cozmio/api_endpoint", "config", "agent_query_api", "API 监听地址"),
    ("cozmio/api_token", "config", "agent_query_api", "API 认证 token"),
    ("cache/ocr/daemon_owner.json", "config", "screen_memory", "OCR daemon 进程所有权"),
    ("runtime_state.json", "config", "main", "运行时状态"),

    # Logs: trace/audit
    ("traces/model_runs/", "log", "model_call_coordinator", "模型调用 trace"),
    ("trace-ledger/trace-events.jsonl", "log", "experience_recorder", "前台窗口观察事件"),
    ("memory/recall_traces/", "log", "recall_agent", "Recall Agent 运行时 trace"),
    ("memory/curator_runs/", "log", "memory_curator", "Curator 运行摘要"),
    ("memory/runs/", "log", "memory_runtime", "消化作业+模型预热记录"),

    # Logs: memory pipeline
    ("memory_curator/consumption.jsonl", "log", "memory_curator", "Curator 消费记录"),
    ("memory_curator/world_cursor.json", "log", "memory_curator", "Curator world 游标"),
    ("memory_compaction/", "log", "memory_runtime", "记忆压缩运行状态(legacy)"),
    ("memory_protocol/", "log", "memory_runtime", "记忆协议状态机+checkpoint"),
    ("memory/packets/", "log", "memory_runtime", "消化管道 packet 存储"),

    # Logs: system
    ("cozmio.log", "log", "main", "主运行日志"),
    ("event-log/", "log", "legacy_ledger", "旧版事件日志(legacy)"),
    ("recovery/recovery-records.jsonl", "log", "legacy_decision_layer", "故障恢复记录(legacy)"),
    ("decisions/", "log", "legacy_decision_layer", "决策队列(legacy,已清)"),
    ("shadow-mode/", "log", "legacy_decision_layer", "Shadow 提案(legacy)"),
    ("claude-code-events/", "log", "claude_code_observer", "Claude Code hook 事件"),

    # Media
    ("fact_stream/", "media", "fact_stream", "截图+窗口元数据"),
    ("screen_memory/videos/", "media", "screen_memory", "屏幕录制视频"),

    # Tmp
    ("fact_stream/", "tmp", "fact_stream", ".tmp 截图残留"),
    ("screen_memory/videos/", "tmp", "screen_memory", ".tmp 视频残留"),
    ("world/days/", "tmp", "world_projector", ".tmp 写入中断残留"),
    ("world/sessions/", "tmp", "world_projector", ".tmp 写入中断残留"),

    # Legacy
    ("docs/context/", "legacy", "legacy_context", "旧版 human_context(已 quarantine)"),
]


def human_size(nbytes):
    for unit in ("B", "KB", "MB", "GB"):
        if nbytes < 1024:
            return f"{nbytes:.0f}{unit}" if unit == "B" else f"{nbytes:.1f}{unit}"
        nbytes /= 1024
    return f"{nbytes:.1f}TB"


def classify_file(rel_path: str, size: int) -> tuple:
    """Return (category, module, purpose) for a file."""
    # .tmp files
    if rel_path.endswith(".tmp"):
        return ("tmp", "unknown", ".tmp 残留文件")

    # Match rules (longest prefix first)
    best = None
    best_len = 0
    for prefix, cat, mod, purpose in RULES:
        if rel_path.startswith(prefix) and len(prefix) > best_len:
            best = (cat, mod, purpose)
            best_len = len(prefix)

    if best:
        return best

    # Fallback by extension
    ext = os.path.splitext(rel_path)[1].lower()
    if ext in (".db", ".sqlite", ".sqlite3"):
        return ("core_data", "unknown", "数据库文件")
    if ext in (".md",):
        return ("core_data", "unknown", "Markdown 文件")
    if ext in (".json",):
        return ("config", "unknown", "JSON 配置/数据")
    if ext in (".jsonl",):
        return ("log", "unknown", "JSONL 日志")
    if ext in (".mp4", ".png", ".jpg", ".jpeg"):
        return ("media", "unknown", "媒体文件")

    return ("unknown", "unknown", "未分类")


def scan_all():
    """Scan all files under ROOT."""
    dirs = defaultdict(lambda: {"files": 0, "bytes": 0, "categories": defaultdict(lambda: {"files": 0, "bytes": 0})})
    files_list = []

    for dirpath, dirnames, filenames in os.walk(ROOT):
        # Skip .git
        if ".git" in dirnames:
            dirnames.remove(".git")

        rel_dir = os.path.relpath(dirpath, ROOT).replace("\\", "/")
        if rel_dir == ".":
            rel_dir = ""

        for fname in filenames:
            fpath = os.path.join(dirpath, fname)
            try:
                size = os.path.getsize(fpath)
            except OSError:
                size = 0

            rel_path = os.path.relpath(fpath, ROOT).replace("\\", "/")
            cat, mod, purpose = classify_file(rel_path, size)

            files_list.append({
                "path": rel_path,
                "size": size,
                "category": cat,
                "module": mod,
                "purpose": purpose,
            })

            # Accumulate per directory
            d = dirs[rel_dir]
            d["files"] += 1
            d["bytes"] += size
            d["categories"][cat]["files"] += 1
            d["categories"][cat]["bytes"] += size

    return dirs, files_list


def print_report(dirs, files_list):
    """Print comprehensive report."""
    print("=" * 80)
    print(f"  Cozmio %LOCALAPPDATA% 完整审计报告")
    print(f"  路径: {ROOT}")
    print("=" * 80)

    # ── Summary by category ──
    cat_totals = defaultdict(lambda: {"files": 0, "bytes": 0})
    for f in files_list:
        cat_totals[f["category"]]["files"] += 1
        cat_totals[f["category"]]["bytes"] += f["size"]

    total_files = sum(v["files"] for v in cat_totals.values())
    total_bytes = sum(v["bytes"] for v in cat_totals.values())

    print(f"\n## 总计: {total_files} 个文件, {human_size(total_bytes)}\n")
    print("### 按分类统计")
    print(f"{'分类':<15} {'文件数':>8} {'大小':>12} {'占比':>8}")
    print("-" * 50)
    for cat in ["core_data", "config", "log", "media", "tmp", "legacy", "unknown"]:
        if cat in cat_totals:
            v = cat_totals[cat]
            pct = v["bytes"] * 100 / total_bytes if total_bytes else 0
            print(f"{cat:<15} {v['files']:>8} {human_size(v['bytes']):>12} {pct:>7.1f}%")

    # ── Summary by module ──
    mod_totals = defaultdict(lambda: {"files": 0, "bytes": 0})
    for f in files_list:
        mod_totals[f["module"]]["files"] += 1
        mod_totals[f["module"]]["bytes"] += f["size"]

    print(f"\n### 按模块统计")
    print(f"{'模块':<30} {'文件数':>8} {'大小':>12}")
    print("-" * 55)
    for mod, v in sorted(mod_totals.items(), key=lambda x: -x[1]["bytes"]):
        print(f"{mod:<30} {v['files']:>8} {human_size(v['bytes']):>12}")

    # ── Per-directory breakdown ──
    print(f"\n### 每个目录详细统计")
    print(f"{'目录':<50} {'文件数':>6} {'大小':>10} {'分类明细'}")
    print("-" * 100)

    for d in sorted(dirs.keys()):
        v = dirs[d]
        cat_detail = ", ".join(
            f"{cat}:{info['files']}"
            for cat, info in sorted(v["categories"].items(), key=lambda x: -x[1]["bytes"])
        )
        print(f"{d or '(root)':<50} {v['files']:>6} {human_size(v['bytes']):>10} {cat_detail}")

    # ── Core data files detail ──
    print(f"\n### 核心数据文件 (core_data)")
    print(f"{'路径':<60} {'大小':>10} {'模块':<25} {'用途'}")
    print("-" * 120)
    for f in sorted(files_list, key=lambda x: -x["size"]):
        if f["category"] == "core_data":
            print(f"{f['path']:<60} {human_size(f['size']):>10} {f['module']:<25} {f['purpose']}")

    # ── Log files detail ──
    print(f"\n### 日志/trace 文件 (log)")
    print(f"{'路径':<60} {'大小':>10} {'模块':<25} {'用途'}")
    print("-" * 120)
    for f in sorted(files_list, key=lambda x: -x["size"]):
        if f["category"] == "log":
            print(f"{f['path']:<60} {human_size(f['size']):>10} {f['module']:<25} {f['purpose']}")

    # ── Media files summary ──
    media_files = [f for f in files_list if f["category"] == "media"]
    if media_files:
        print(f"\n### 媒体文件 (media)")
        media_by_dir = defaultdict(lambda: {"files": 0, "bytes": 0})
        for f in media_files:
            d = os.path.dirname(f["path"])
            media_by_dir[d]["files"] += 1
            media_by_dir[d]["bytes"] += f["size"]
        print(f"{'目录':<60} {'文件数':>6} {'大小':>10}")
        print("-" * 80)
        for d, v in sorted(media_by_dir.items(), key=lambda x: -x[1]["bytes"]):
            print(f"{d:<60} {v['files']:>6} {human_size(v['bytes']):>10}")

    # ── Tmp files ──
    tmp_files = [f for f in files_list if f["category"] == "tmp"]
    if tmp_files:
        print(f"\n### .tmp 残留文件")
        tmp_by_dir = defaultdict(lambda: {"files": 0, "bytes": 0})
        for f in tmp_files:
            d = os.path.dirname(f["path"])
            tmp_by_dir[d]["files"] += 1
            tmp_by_dir[d]["bytes"] += f["size"]
        print(f"{'目录':<60} {'文件数':>6} {'大小':>10}")
        print("-" * 80)
        for d, v in sorted(tmp_by_dir.items(), key=lambda x: -x[1]["bytes"]):
            print(f"{d:<60} {v['files']:>6} {human_size(v['bytes']):>10}")

    # ── Legacy files ──
    legacy_files = [f for f in files_list if f["category"] == "legacy"]
    if legacy_files:
        print(f"\n### Legacy 文件")
        for f in legacy_files:
            print(f"  {f['path']:<60} {human_size(f['size']):>10} {f['purpose']}")

    # ── Unknown files ──
    unknown_files = [f for f in files_list if f["category"] == "unknown"]
    if unknown_files:
        print(f"\n### 未分类文件")
        for f in unknown_files:
            print(f"  {f['path']:<60} {human_size(f['size']):>10}")

    # ── Empty directories ──
    print(f"\n### 空目录")
    for d in sorted(dirs.keys()):
        if dirs[d]["files"] == 0:
            print(f"  {d or '(root)'}")

    # ── Packets breakdown ──
    packet_files = [f for f in files_list if "packets/" in f["path"]]
    if packet_files:
        print(f"\n### packets/ 详细统计")
        pkt_by_sub = defaultdict(lambda: {"files": 0, "bytes": 0})
        for f in packet_files:
            parts = f["path"].split("packets/")
            if len(parts) > 1:
                sub = parts[1].split("/")[0]
            else:
                sub = "(root)"
            pkt_by_sub[sub]["files"] += 1
            pkt_by_sub[sub]["bytes"] += f["size"]
        print(f"{'子目录':<30} {'文件数':>6} {'大小':>10}")
        print("-" * 50)
        for sub, v in sorted(pkt_by_sub.items(), key=lambda x: -x[1]["files"]):
            print(f"{sub:<30} {v['files']:>6} {human_size(v['bytes']):>10}")


if __name__ == "__main__":
    dirs, files_list = scan_all()
    print_report(dirs, files_list)
