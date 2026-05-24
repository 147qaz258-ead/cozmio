# RP-1: ollama GPU Enablement Diagnostic Report

Date: 2026-05-24
Machine: Windows 11, RTX 3060 Laptop GPU (6144 MiB)

## Completion Criteria

- [x] nvidia-smi Memory used > 2000 MiB during inference: **4638 MiB**
- [x] nvidia-smi GPU-Util > 30% during inference: **83%**
- [x] 5x short prompt inference average < 5s: **4.11s**
- [x] Diagnostic report written

## Step 1: ollama Process Status

ollama was running (PID 15088, started 14:37:23). API was responsive at `http://127.0.0.1:11434`.

## Step 2: GPU Detection

After loading qwen3-vl:4b, `/api/ps` returned:

```json
{
  "models": [{
    "name": "qwen3-vl:4b",
    "size_vram": 4960301952,
    "parameter_size": "4.4B",
    "quantization_level": "Q4_K_M",
    "context_length": 4096
  }]
}
```

`size_vram` = 4,960,301,952 bytes (~4.73 GiB) -- confirmed GPU offload active.

## Step 3: ollama Version

```
ollama version is 0.24.0
```

Installed on 2026-05-15. CUDA v12 and v13 DLLs present in `lib\ollama\cuda_v12\` and `lib\ollama\cuda_v13\`.

## Step 4: Environment Variables

| Variable | Value |
|---|---|
| OLLAMA_MODELS | `D:\ollamam\ollamaimagres` |
| OLLAMA_ORIGINS | `*` |
| OLLAMA_NUM_GPU | **not set** (good -- defaults to auto) |

No blocking env vars found.

## Step 5: ollama Startup Log (CUDA Detection)

Restarted ollama serve and captured stderr. Key lines:

```
level=INFO source=runner.go:67 msg="discovering available GPUs..."
level=INFO source=types.go:42 msg="inference compute" id=GPU-f6317460-b2da-024f-9c7f-fd6d4d2da43f \
  library=CUDA compute=8.6 name=CUDA0 \
  description="NVIDIA GeForce RTX 3060 Laptop GPU" \
  libdirs=ollama,cuda_v13 driver=13.1 pci_id=0000:01:00.0 \
  type=discrete total="6.0 GiB" available="5.0 GiB"
level=INFO source=routes.go:1914 msg="vram-based default context" total_vram="6.0 GiB" default_num_ctx=4096
```

ollama detected the GPU with `library=CUDA`, using `cuda_v13` libraries, driver 13.1.

## Step 6: Inference Benchmark

### nvidia-smi Readings

| Phase | Memory Used | GPU-Util |
|---|---|---|
| Before (idle) | 109 MiB | 0% |
| After model load | 4638 MiB | 0% |
| During inference | 4638 MiB | 83% |
| After inference | 4638 MiB | 83% (decaying) |

### 5x Inference Latency (prompt: "用一句话回答：1+1等于几", num_predict=50)

| Run | Wall Clock |
|---|---|
| 1 | 4.81s |
| 2 | 4.05s |
| 3 | 4.09s |
| 4 | 3.94s |
| 5 | 3.68s |
| **Average** | **4.11s** |

### Token Throughput

- eval_count: 50 tokens
- eval_duration: 3.18s
- **tokens/sec: 15.74**

## Diagnosis

ollama 0.24.0 with CUDA 13 libraries is properly offloading qwen3-vl:4b (Q4_K_M, 4.4B params) to the RTX 3060 Laptop GPU. The model occupies ~4.73 GiB of 6 GiB VRAM. Inference runs at ~16 tok/s with GPU-Util peaking at 83%.

The previous 240-480s latency was likely caused by:
1. Model not being loaded into VRAM (cold start with CPU fallback)
2. Or ollama serve not running at the time of testing

With GPU active, a 50-token inference completes in ~4 seconds -- a **60-120x improvement** over the previously reported 240-480s.

## Remaining Notes

- The qwen3-vl:4b model has built-in "thinking" (chain-of-thought) that consumes part of num_predict before producing the visible response. With num_predict=50, the response field may be empty because thinking tokens consume the budget. This is a model behavior, not a GPU issue.
- ollama 0.24.0 is not the absolute latest but supports CUDA 13 and works correctly.
- OLLAMA_NEW_ENGINE is false; the default engine handles CUDA properly.
