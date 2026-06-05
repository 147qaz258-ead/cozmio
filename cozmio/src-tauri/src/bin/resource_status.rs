//! RP-1: Runtime Resource Probe — collects system state into a JSON report.
//!
//! Runs as a standalone binary: `cargo run --bin resource-status`
//!
//! Collects physical facts about the running system:
//! - OCR daemon processes (PID, command line)
//! - OCR selected backend/device from daemon_owner.json
//! - Ollama loaded models (`ollama ps`)
//! - GPU state (`nvidia-smi`)
//! - Cozmio process PID
//!
//! Writes output to `verification/stage1/runtime_resource/latest.json`.
//!
//! Does NOT infer semantic state such as task, focus, intent, or user activity.

use std::path::PathBuf;
use std::process::Command as StdCommand;

use serde::Serialize;

#[derive(Debug, Serialize)]
struct ResourceStatus {
    created_at: String,
    cozmio_pid: u32,
    ocr_daemon_processes: Vec<OcrDaemonProcess>,
    ocr_selected_backend: Option<String>,
    ocr_selected_device: Option<String>,
    ocr_compiled_with_cuda: Option<bool>,
    ocr_gpu_probe_status: Option<String>,
    ocr_queue_length: Option<usize>,
    ocr_recent_predict_ms: Vec<f64>,
    ollama_ps_raw: String,
    nvidia_smi_raw: String,
}

#[derive(Debug, Serialize)]
struct OcrDaemonProcess {
    pid: u32,
    command_line: String,
}

fn main() {
    let report = collect_resource_status();
    let json = serde_json::to_string_pretty(&report).expect("serialize report");

    // Write to verification/stage1/runtime_resource/latest.json
    let out_dir = repo_root()
        .join("verification")
        .join("stage1")
        .join("runtime_resource");
    std::fs::create_dir_all(&out_dir).expect("create output dir");
    let out_path = out_dir.join("latest.json");
    std::fs::write(&out_path, &json).expect("write report");

    println!("Resource status written to: {}", out_path.display());
    println!("{}", json);
}

fn collect_resource_status() -> ResourceStatus {
    let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%.3f").to_string();
    let cozmio_pid = std::process::id();

    // OCR daemon processes
    let ocr_daemon_processes = find_ocr_daemon_processes();

    // OCR ownership record
    let (ocr_backend, ocr_device, ocr_gpu_status) = read_daemon_owner_info();

    // NVIDIA SMI
    let nvidia_smi_raw = run_command("nvidia-smi", &["--query-gpu=memory.used,memory.free,memory.total,utilization.gpu", "--format=csv,noheader,nounits"]);

    // Ollama PS
    let ollama_ps_raw = run_command("ollama", &["ps"]);

    ResourceStatus {
        created_at: now,
        cozmio_pid,
        ocr_daemon_processes,
        ocr_selected_backend: ocr_backend,
        ocr_selected_device: ocr_device,
        ocr_compiled_with_cuda: None, // Would require probing the daemon binary
        ocr_gpu_probe_status: ocr_gpu_status,
        ocr_queue_length: None, // Would require connecting to the running app
        ocr_recent_predict_ms: Vec::new(),
        ollama_ps_raw,
        nvidia_smi_raw,
    }
}

fn find_ocr_daemon_processes() -> Vec<OcrDaemonProcess> {
    let mut result = Vec::new();

    // Use `tasklist` on Windows to find paddle_ocr_daemon.py processes
    #[cfg(windows)]
    {
        if let Ok(output) = StdCommand::new("tasklist")
            .args(["/FI", "IMAGENAME eq python.exe", "/V", "/FO", "CSV"])
            .output()
        {
            let text = String::from_utf8_lossy(&output.stdout);
            for line in text.lines().skip(1) {
                // CSV format: "python.exe","PID","Session Name","Session#","Mem Usage","Status","User Name","CPU Time","Window Title"
                if line.contains("paddle_ocr_daemon") || line.contains("ocr_daemon") {
                    let fields: Vec<&str> = line.split("\",\"").collect();
                    if fields.len() >= 2 {
                        let pid_str = fields[1].trim_matches('"');
                        if let Ok(pid) = pid_str.parse::<u32>() {
                            result.push(OcrDaemonProcess {
                                pid,
                                command_line: line.to_string(),
                            });
                        }
                    }
                }
            }
        }
    }

    // Also try `wmic` for more detail
    #[cfg(windows)]
    {
        if result.is_empty() {
            if let Ok(output) = StdCommand::new("wmic")
                .args(["process", "where", "name='python.exe'", "get", "ProcessId,CommandLine", "/format:csv"])
                .output()
            {
                let text = String::from_utf8_lossy(&output.stdout);
                for line in text.lines() {
                    if line.contains("paddle_ocr_daemon") {
                        let parts: Vec<&str> = line.splitn(3, ',').collect();
                        if parts.len() >= 3 {
                            if let Ok(pid) = parts[1].trim().parse::<u32>() {
                                result.push(OcrDaemonProcess {
                                    pid,
                                    command_line: parts[2].to_string(),
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    #[cfg(not(windows))]
    {
        if let Ok(output) = StdCommand::new("ps")
            .args(["aux"])
            .output()
        {
            let text = String::from_utf8_lossy(&output.stdout);
            for line in text.lines() {
                if line.contains("paddle_ocr_daemon") {
                    let fields: Vec<&str> = line.split_whitespace().collect();
                    if fields.len() >= 2 {
                        if let Ok(pid) = fields[1].parse::<u32>() {
                            result.push(OcrDaemonProcess {
                                pid,
                                command_line: line.to_string(),
                            });
                        }
                    }
                }
            }
        }
    }

    result
}

fn read_daemon_owner_info() -> (Option<String>, Option<String>, Option<String>) {
    let path = dirs::data_local_dir()
        .map(|d| d.join("cozmio").join("ocr-runtime").join("daemon_owner.json"));

    let Some(path) = path else {
        return (None, None, None);
    };

    let Ok(data) = std::fs::read_to_string(&path) else {
        return (None, None, Some("no daemon_owner.json found".to_string()));
    };

    let Ok(record) = serde_json::from_str::<serde_json::Value>(&data) else {
        return (None, None, Some("daemon_owner.json parse error".to_string()));
    };

    let backend = record.get("backend_id").and_then(|v| v.as_str()).map(|s| s.to_string());
    let device = record.get("device").and_then(|v| v.as_str()).map(|s| s.to_string());

    (backend, device, Some("daemon_owner.json present".to_string()))
}

fn run_command(program: &str, args: &[&str]) -> String {
    match StdCommand::new(program).args(args).output() {
        Ok(output) => {
            let stdout = String::from_utf8_lossy(&output.stdout).to_string();
            let stderr = String::from_utf8_lossy(&output.stderr).to_string();
            if stdout.trim().is_empty() && !stderr.trim().is_empty() {
                format!("(stderr) {}", stderr.trim())
            } else if stdout.trim().is_empty() {
                format!("(no output from {})", program)
            } else {
                stdout.trim().to_string()
            }
        }
        Err(e) => format!("(failed to run {}: {})", program, e),
    }
}

fn repo_root() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir.parent().unwrap().parent().unwrap().to_path_buf()
}
