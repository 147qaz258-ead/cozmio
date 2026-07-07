//! RP-1: Runtime Resource Probe — collects system state into a JSON report.
//!
//! Runs as a standalone binary: `cargo run --bin resource-status`
//!
//! Collects physical facts about the running system:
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
    ollama_ps_raw: String,
    nvidia_smi_raw: String,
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
    let now = chrono::Local::now()
        .format("%Y-%m-%dT%H:%M:%S%.3f")
        .to_string();
    let cozmio_pid = std::process::id();

    // NVIDIA SMI
    let nvidia_smi_raw = run_command(
        "nvidia-smi",
        &[
            "--query-gpu=memory.used,memory.free,memory.total,utilization.gpu",
            "--format=csv,noheader,nounits",
        ],
    );

    // Ollama PS
    let ollama_ps_raw = run_command("ollama", &["ps"]);

    ResourceStatus {
        created_at: now,
        cozmio_pid,
        ollama_ps_raw,
        nvidia_smi_raw,
    }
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
    manifest_dir
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}
