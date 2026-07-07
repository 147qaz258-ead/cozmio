#!/usr/bin/env bash
# evaluation_fresh_run_check.sh — Verify the most recent run produced fresh evidence.
#
# Checks:
#   1. Today's bus jsonl exists
#   2. Records within the last N minutes (default: 10)
#   3. Records contain valid perceptionSnapshot with non-empty focusedWindow
#   4. At least one record has a judgment (intervene or hold)
#   5. If there are interventions, at least one record has userAction != "null"
#
# Usage:
#   bash scripts/evaluation_fresh_run_check.sh [--data-dir DIR] [--minutes N]
#
# Exit codes:
#   0 = PASS   1 = FAIL

set -euo pipefail

# ---------------------------------------------------------------------------
# Defaults
# ---------------------------------------------------------------------------
MINUTES=10
DATA_DIR=""

# ---------------------------------------------------------------------------
# Parse arguments
# ---------------------------------------------------------------------------
while [[ $# -gt 0 ]]; do
    case "$1" in
        --data-dir)
            DATA_DIR="$2"
            shift 2
            ;;
        --minutes)
            MINUTES="$2"
            shift 2
            ;;
        *)
            echo "[FAIL] unknown argument: $1" >&2
            exit 1
            ;;
    esac
done

# ---------------------------------------------------------------------------
# Resolve data directory
# ---------------------------------------------------------------------------
if [[ -z "$DATA_DIR" ]]; then
    if [[ -n "${LOCALAPPDATA:-}" ]]; then
        # Windows (Git Bash / MSYS2) — normalize backslashes.
        DATA_DIR=$(echo "${LOCALAPPDATA}/cozmio" | sed 's|\\|/|g')
    elif [[ -n "${XDG_DATA_HOME:-}" ]]; then
        DATA_DIR="${XDG_DATA_HOME}/cozmio"
    else
        DATA_DIR="${HOME}/.local/share/cozmio"
    fi
fi

BUS_DIR="${DATA_DIR}/output/bus"

# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------

# Detect whether jq is available.
if command -v jq &>/dev/null; then
    HAS_JQ=1
else
    HAS_JQ=0
fi

# Get today's date string (YYYY-MM-DD).
TODAY=$(date +%Y-%m-%d)

# Compute the cutoff ISO timestamp (MINUTES ago, UTC).
# date -d is GNU; on macOS use date -v.
compute_cutoff() {
    local minutes_ago="$1"
    if date -d "@0" &>/dev/null 2>&1; then
        # GNU date
        date -u -d "${minutes_ago} minutes ago" +%Y-%m-%dT%H:%M:%S
    else
        # BSD/macOS date
        date -u -v-"${minutes_ago}"M +%Y-%m-%dT%H:%M:%S
    fi
}

CUTOFF=$(compute_cutoff "$MINUTES")

# ---------------------------------------------------------------------------
# Step 1: Find today's bus jsonl files
# ---------------------------------------------------------------------------
if [[ ! -d "$BUS_DIR" ]]; then
    echo "[FAIL] bus directory does not exist: ${BUS_DIR}"
    echo "  - no fresh perception record (bus dir missing)"
    exit 1
fi

# Collect today's bus files (bus_YYYY-MM-DD.jsonl and bus_YYYY-MM-DD_NNN.jsonl).
mapfile -t BUS_FILES < <(find "$BUS_DIR" -maxdepth 1 -name "bus_${TODAY}*.jsonl" -type f 2>/dev/null | sort)

if [[ ${#BUS_FILES[@]} -eq 0 ]] || [[ -z "${BUS_FILES[0]:-}" ]]; then
    echo "[FAIL] no bus jsonl files found for today (${TODAY}) in: ${BUS_DIR}"
    echo "  - no fresh perception record (no bus file)"
    exit 1
fi

echo "[INFO] found ${#BUS_FILES[@]} bus file(s) for ${TODAY}"

# ---------------------------------------------------------------------------
# Step 2-5: Check records using jq or grep fallback
# ---------------------------------------------------------------------------

FRESH_PERCEPTION_COUNT=0
JUDGMENT_COUNT=0
INTERVENE_COUNT=0
FEEDBACK_COUNT=0
TOTAL_RECORDS=0

if [[ "$HAS_JQ" -eq 1 ]]; then
    # --- jq path (preferred) ---

    for f in "${BUS_FILES[@]}"; do
        while IFS= read -r line; do
            [[ -z "$line" ]] && continue
            TOTAL_RECORDS=$((TOTAL_RECORDS + 1))

            # Check timestamp freshness.
            ts=$(echo "$line" | jq -r '.data.ts // empty' 2>/dev/null || true)
            if [[ -z "$ts" ]]; then
                continue
            fi

            # Normalize: trim to seconds for comparison.
            ts_norm=$(echo "$ts" | sed -E 's/\.[0-9]+Z$/Z/' | sed 's/Z$//' | sed 's/+00:00$//')
            cutoff_norm=$(echo "$CUTOFF" | sed 's/Z$//')

            # Compare ISO-8601 strings lexicographically (works for UTC).
            if [[ "$ts_norm" < "$cutoff_norm" ]]; then
                continue
            fi

            # Step 3: Check perceptionSnapshot.
            focused_window=$(echo "$line" | jq -r '.data.perceptionSnapshot.focusedWindow // empty' 2>/dev/null || true)
            if [[ -n "$focused_window" ]]; then
                FRESH_PERCEPTION_COUNT=$((FRESH_PERCEPTION_COUNT + 1))
            fi

            # Step 4: Check judgment.
            judgment=$(echo "$line" | jq -r '.data.judgment // empty' 2>/dev/null || true)
            if [[ "$judgment" == "intervene" || "$judgment" == "hold" ]]; then
                JUDGMENT_COUNT=$((JUDGMENT_COUNT + 1))
            fi

            # Track interventions for step 5.
            if [[ "$judgment" == "intervene" ]]; then
                INTERVENE_COUNT=$((INTERVENE_COUNT + 1))
            fi

            # Step 5: Check userAction on intervention records.
            user_action=$(echo "$line" | jq -r '.data.userAction // empty' 2>/dev/null || true)
            if [[ -n "$user_action" && "$user_action" != "null" ]]; then
                FEEDBACK_COUNT=$((FEEDBACK_COUNT + 1))
            fi

        done < "$f"
    done

else
    # --- grep fallback (no jq) ---
    echo "[WARN] jq not found, using grep fallback (limited checks)" >&2

    # Grep fallback: we can only check field presence, not parse timestamps
    # accurately. We approximate freshness by checking if today's bus files
    # have recent modification times.

    for f in "${BUS_FILES[@]}"; do
        while IFS= read -r line; do
            [[ -z "$line" ]] && continue
            TOTAL_RECORDS=$((TOTAL_RECORDS + 1))

            # Approximate freshness: check file modification time.
            # (Done once per file below; every line counts as fresh here.)
            FRESH_PERCEPTION_COUNT=$((FRESH_PERCEPTION_COUNT + 1))

            # Check judgment presence.
            if echo "$line" | grep -q '"judgment"'; then
                if echo "$line" | grep -qE '"judgment"\s*:\s*"(intervene|hold)"'; then
                    JUDGMENT_COUNT=$((JUDGMENT_COUNT + 1))
                fi
                if echo "$line" | grep -qE '"judgment"\s*:\s*"intervene"'; then
                    INTERVENE_COUNT=$((INTERVENE_COUNT + 1))
                fi
            fi

            # Check userAction presence.
            if echo "$line" | grep -qE '"userAction"\s*:\s*"(accept|reject|skip)"'; then
                FEEDBACK_COUNT=$((FEEDBACK_COUNT + 1))
            fi

        done < "$f"
    done

    # For grep fallback, approximate freshness from file mtime.
    if [[ "$FRESH_PERCEPTION_COUNT" -gt 0 ]]; then
        # Check the most recently modified bus file.
        newest=$(ls -t "${BUS_FILES[@]}" | head -1)
        if [[ -n "$newest" ]]; then
            # Check if file was modified within the window.
            mtime_str=$(stat -c %Y "$newest" 2>/dev/null || stat -f %m "$newest" 2>/dev/null || echo "")
            if [[ -n "$mtime_str" ]]; then
                mtime=$(date -d "@${mtime_str}" +%s 2>/dev/null || echo "")
                if [[ -n "$mtime" ]]; then
                    now=$(date +%s)
                    age=$(( now - mtime ))
                    window=$(( MINUTES * 60 ))
                    if [[ $age -gt $window ]]; then
                        echo "[WARN] newest bus file modified ${age}s ago (window: ${window}s)" >&2
                        FRESH_PERCEPTION_COUNT=0
                    fi
                fi
            fi
        fi
    fi
fi

# ---------------------------------------------------------------------------
# Verdict
# ---------------------------------------------------------------------------

FAIL_REASONS=()

echo "---"
echo "Bus directory : ${BUS_DIR}"
echo "Today's files : ${#BUS_FILES[@]}"
echo "Total records : ${TOTAL_RECORDS}"
echo "Cutoff (UTC)  : ${CUTOFF}Z  (last ${MINUTES} min)"
echo "Fresh perception records : ${FRESH_PERCEPTION_COUNT}"
echo "Judgment records         : ${JUDGMENT_COUNT}"
echo "Interventions            : ${INTERVENE_COUNT}"
echo "User-action feedback     : ${FEEDBACK_COUNT}"
echo "---"

# Check 1: Fresh perception records.
if [[ "$FRESH_PERCEPTION_COUNT" -lt 1 ]]; then
    FAIL_REASONS+=("no fresh perception record within last ${MINUTES} minutes")
fi

# Check 2: At least one judgment.
if [[ "$JUDGMENT_COUNT" -lt 1 ]]; then
    FAIL_REASONS+=("no judgment found (expected at least one 'intervene' or 'hold')")
fi

# Check 3: If interventions exist, there should be feedback.
if [[ "$INTERVENE_COUNT" -ge 1 ]] && [[ "$FEEDBACK_COUNT" -lt 1 ]]; then
    FAIL_REASONS+=("intervention records exist but no user_action feedback found")
fi

# Final verdict.
if [[ ${#FAIL_REASONS[@]} -eq 0 ]]; then
    echo "[PASS] fresh run evidence OK"
    exit 0
else
    echo "[FAIL] fresh run evidence check failed:"
    for reason in "${FAIL_REASONS[@]}"; do
        echo "  - ${reason}"
    done
    exit 1
fi
