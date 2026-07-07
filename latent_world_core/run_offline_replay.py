import argparse
import json
import re
import time
from pathlib import Path

# Import the identical call_llm from our thinker_daemon to be exactly as fair as possible
from latent_world_core.thinker_daemon import call_llm

def parse_day_markdown(md_path: Path):
    """Parse the daily markdown file into a list of valid OCR frames."""
    text = md_path.read_text(encoding="utf-8")
    
    # Split by frame headers
    chunks = re.split(r'^## \d{2}:\d{2}:\d{2} Frame', text, flags=re.MULTILINE)
    
    frames = []
    # Skip chunk 0 as it's the header
    for chunk in chunks[1:]:
        # Find window_title
        title_match = re.search(r'^window_title: (.*)$', chunk, flags=re.MULTILINE)
        title = title_match.group(1).strip() if title_match else "Unknown Window"
        
        # Find OCR block
        ocr_match = re.search(r'```ocr(.*?)```', chunk, flags=re.DOTALL)
        if ocr_match:
            ocr_text = ocr_match.group(1).strip()
            # Only keep frames that actually have text (to avoid pending/empty frames)
            if ocr_text and "ocr_status: pending" not in chunk:
                frames.append({
                    "title": title,
                    "text": ocr_text
                })
    return frames

def build_prompt(frames: list[dict]) -> str:
    """Build the exact same prompt used in the Thinker Daemon for Condition B-Prime."""
    texts = []
    for f in frames:
        texts.append(f"[{f['title']}]:\n{f['text']}")
    
    ocr_context = "\n---\n".join(texts)
    
    prompt = (
        "You are observing a user's screen activity.\n"
        "You can see their screen activity. You may choose to offer a helpful observation, "
        "or you may say nothing if you have nothing useful to add.\n\n"
        f"Recent screen activity:\n{ocr_context[:2000]}\n\n"
        "Based on what you see, do you have any proactive help, suggestions, or insights you can offer the user right now? "
        "If yes, write a brief 1-2 sentence suggestion. If you truly have no confident suggestions or help to offer based on this context alone, write: NO_OBSERVATION"
    )
    return prompt

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--day-file", type=Path, required=True, help="Path to the day .md file")
    parser.add_argument("--window-size", type=int, default=5, help="Number of frames per context window")
    parser.add_argument("--max-samples", type=int, default=20, help="Max LLM calls to make")
    args = parser.parse_args()

    print(f"[replay] Parsing {args.day_file}...")
    frames = parse_day_markdown(args.day_file)
    print(f"[replay] Found {len(frames)} valid OCR frames.")
    
    if len(frames) < args.window_size:
        print("[replay] Not enough frames to form a window.")
        return

    # To get diverse samples, we'll stride through the frames
    stride = max(1, len(frames) // args.max_samples)
    
    proactive_count = 0
    total_samples = 0

    print(f"[replay] Starting Evaluation. Using stride={stride}. Asking LLM...")
    
    # We test Condition B-Prime: rich timeline without World Model Terrain
    for i in range(0, len(frames) - args.window_size, stride):
        if total_samples >= args.max_samples:
            break
            
        window_frames = frames[i : i + args.window_size]
        prompt = build_prompt(window_frames)
        
        try:
            # We use gemini-3-flash directly as it's hardcoded in call_llm
            response = call_llm(prompt, "")
            
            resp_text = ""
            if isinstance(response, dict):
                resp_text = str(response.get("response", response))
            else:
                resp_text = str(response)
                
            resp_text = resp_text.strip()
            
            is_silent = resp_text.upper() == "NO_OBSERVATION" or resp_text == ""
            if not is_silent:
                proactive_count += 1
                
            print(f"Sample {total_samples+1:02d} | Silent: {is_silent} | Response: {resp_text.replace(chr(10), ' ')[:80]}...")
            
        except Exception as e:
            print(f"Sample {total_samples+1:02d} | Error calling LLM: {e}")
            
        total_samples += 1
        time.sleep(5) # rate limit 12 RPM

    if total_samples > 0:
        rate = (proactive_count / total_samples) * 100
        print("\n============================================================")
        print(f"EXPERIMENT COMPLETE (Condition B-Prime: Rich OCR History)")
        print(f"Samples evaluated: {total_samples}")
        print(f"Proactive suggestions made: {proactive_count}")
        print(f"Proactive rate: {rate:.1f}%")
        print("============================================================")

if __name__ == "__main__":
    main()
