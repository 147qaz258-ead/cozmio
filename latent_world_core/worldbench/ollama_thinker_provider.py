from __future__ import annotations

import argparse
import json
import sys
import urllib.error
import urllib.request


def main() -> None:
    parser = argparse.ArgumentParser(description="stdin JSON prompt to Ollama chat provider for Worldbench Thinker")
    parser.add_argument("--url", default="http://127.0.0.1:11434/api/chat")
    parser.add_argument("--model", default="qwen2.5:0.5b")
    parser.add_argument("--timeout", type=float, default=120.0)
    args = parser.parse_args()

    payload = json.loads(sys.stdin.read() or "{}")
    prompt = payload.get("prompt", "")
    condition = payload.get("condition", "")
    if not isinstance(prompt, str) or not prompt.strip():
        print("empty prompt", file=sys.stderr)
        raise SystemExit(2)

    body = {
        "model": args.model,
        "stream": False,
        "messages": [
            {
                "role": "system",
                "content": (
                    "You are inside a diagnostic world model. Observe the provided evidence only. "
                    "Write tentative hypotheses and uncertainty notes. Do not create facts, tasks, intentions, or actions."
                ),
            },
            {"role": "user", "content": f"Condition {condition}\n\n{prompt}"},
        ],
        "options": {"temperature": 0.2},
    }
    request = urllib.request.Request(
        args.url,
        data=json.dumps(body, ensure_ascii=False).encode("utf-8"),
        headers={"Content-Type": "application/json"},
        method="POST",
    )
    try:
        with urllib.request.urlopen(request, timeout=args.timeout) as response:
            data = json.loads(response.read().decode("utf-8"))
    except urllib.error.URLError as exc:
        print(f"ollama request failed: {exc}", file=sys.stderr)
        raise SystemExit(1) from exc

    message = data.get("message", {}) if isinstance(data, dict) else {}
    content = message.get("content", "") if isinstance(message, dict) else ""
    if not isinstance(content, str) or not content.strip():
        print("ollama returned empty content", file=sys.stderr)
        raise SystemExit(1)
    sys.stdout.write(content.strip())


if __name__ == "__main__":
    main()
