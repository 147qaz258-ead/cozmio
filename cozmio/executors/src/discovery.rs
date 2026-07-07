use super::types::{
    ExecutorProbe, ExecutorProbeEvidence, ExecutorProbeResult, ExecutorProbeStatus,
};
use std::io;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const EXCERPT_LIMIT: usize = 512;

#[derive(Debug, Clone, Default)]
pub struct DiscoveryEngine;

impl DiscoveryEngine {
    pub fn new() -> Self {
        Self
    }

    pub fn run_all(&self, probes: &[ExecutorProbe]) -> Vec<ExecutorProbeResult> {
        probes.iter().map(|probe| self.run_probe(probe)).collect()
    }

    pub fn run_probe(&self, probe: &ExecutorProbe) -> ExecutorProbeResult {
        let started = Instant::now();
        let checked_at_ms = now_ms();
        let (status, evidence, error) = match probe {
            ExecutorProbe::Path {
                path, require_file, ..
            } => run_path_probe(path, *require_file),
            ExecutorProbe::Env {
                var_name,
                require_path_exists,
                ..
            } => run_env_probe(var_name, *require_path_exists),
            ExecutorProbe::Process { process_name, .. } => run_process_probe(process_name),
            ExecutorProbe::VersionCommand {
                command,
                args,
                timeout_ms,
                ..
            } => run_version_command_probe(command, args, *timeout_ms),
            ExecutorProbe::Port {
                host,
                port,
                timeout_ms,
                ..
            } => run_port_probe(host, *port, *timeout_ms),
        };
        ExecutorProbeResult {
            probe_id: probe.probe_id().to_string(),
            probe_kind: probe.probe_kind().to_string(),
            status,
            evidence,
            error,
            checked_at_ms,
            duration_ms: started.elapsed().as_millis().try_into().unwrap_or(u64::MAX),
        }
    }
}

fn run_path_probe(
    path: &str,
    require_file: bool,
) -> (ExecutorProbeStatus, ExecutorProbeEvidence, Option<String>) {
    let path_buf = PathBuf::from(path);
    let exists = if require_file {
        path_buf.is_file()
    } else {
        path_buf.exists()
    };
    let evidence = ExecutorProbeEvidence {
        resolved_path: Some(path_buf.to_string_lossy().into_owned()),
        ..ExecutorProbeEvidence::default()
    };
    if exists {
        (ExecutorProbeStatus::Found, evidence, None)
    } else {
        (ExecutorProbeStatus::Missing, evidence, None)
    }
}

fn run_env_probe(
    var_name: &str,
    require_path_exists: bool,
) -> (ExecutorProbeStatus, ExecutorProbeEvidence, Option<String>) {
    match std::env::var(var_name) {
        Ok(value) => {
            let path_exists = !require_path_exists || PathBuf::from(&value).exists();
            let evidence = ExecutorProbeEvidence {
                env_var: Some(var_name.to_string()),
                resolved_path: Some(value),
                ..ExecutorProbeEvidence::default()
            };
            if path_exists {
                (ExecutorProbeStatus::Found, evidence, None)
            } else {
                (ExecutorProbeStatus::Missing, evidence, None)
            }
        }
        Err(_) => (
            ExecutorProbeStatus::Missing,
            ExecutorProbeEvidence {
                env_var: Some(var_name.to_string()),
                ..ExecutorProbeEvidence::default()
            },
            None,
        ),
    }
}

fn run_process_probe(
    process_name: &str,
) -> (ExecutorProbeStatus, ExecutorProbeEvidence, Option<String>) {
    let evidence = ExecutorProbeEvidence {
        process_name: Some(process_name.to_string()),
        ..ExecutorProbeEvidence::default()
    };
    match Command::new("tasklist")
        .args([
            "/FI",
            &format!("IMAGENAME eq {process_name}"),
            "/FO",
            "CSV",
            "/NH",
        ])
        .stdin(Stdio::null())
        .output()
    {
        Ok(output) => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            if output.status.success()
                && stdout
                    .to_ascii_lowercase()
                    .contains(&process_name.to_ascii_lowercase())
            {
                (ExecutorProbeStatus::Found, evidence, None)
            } else {
                (ExecutorProbeStatus::Missing, evidence, None)
            }
        }
        Err(error) => (
            ExecutorProbeStatus::Failed,
            evidence,
            Some(format!("process probe failed: {error}")),
        ),
    }
}

fn run_version_command_probe(
    command: &str,
    args: &[String],
    timeout_ms: u64,
) -> (ExecutorProbeStatus, ExecutorProbeEvidence, Option<String>) {
    let command_value = command.to_string();
    let args_value = args.to_vec();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let output = Command::new(command_value)
            .args(args_value)
            .stdin(Stdio::null())
            .output();
        let _ = tx.send(output);
    });

    match rx.recv_timeout(Duration::from_millis(timeout_ms)) {
        Ok(Ok(output)) => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            let mut evidence = ExecutorProbeEvidence {
                exit_code: output.status.code(),
                stdout_excerpt: non_empty_excerpt(&stdout),
                stderr_excerpt: non_empty_excerpt(&stderr),
                ..ExecutorProbeEvidence::default()
            };
            evidence.version = evidence
                .stdout_excerpt
                .clone()
                .or_else(|| evidence.stderr_excerpt.clone());
            if output.status.success() {
                (ExecutorProbeStatus::Found, evidence, None)
            } else {
                (
                    ExecutorProbeStatus::Failed,
                    evidence,
                    Some(String::from("version command exited with non-zero status")),
                )
            }
        }
        Ok(Err(error)) => (
            ExecutorProbeStatus::Failed,
            ExecutorProbeEvidence::default(),
            Some(format_command_error(error)),
        ),
        Err(mpsc::RecvTimeoutError::Timeout) => (
            ExecutorProbeStatus::Timeout,
            ExecutorProbeEvidence::default(),
            Some(format!("version command timed out after {timeout_ms} ms")),
        ),
        Err(mpsc::RecvTimeoutError::Disconnected) => (
            ExecutorProbeStatus::Failed,
            ExecutorProbeEvidence::default(),
            Some(String::from("version command worker disconnected")),
        ),
    }
}

fn run_port_probe(
    host: &str,
    port: u16,
    timeout_ms: u64,
) -> (ExecutorProbeStatus, ExecutorProbeEvidence, Option<String>) {
    let endpoint = format!("{host}:{port}");
    let evidence = ExecutorProbeEvidence {
        endpoint: Some(endpoint.clone()),
        ..ExecutorProbeEvidence::default()
    };
    let address = match endpoint.to_socket_addrs() {
        Ok(mut addresses) => addresses.next(),
        Err(error) => {
            return (
                ExecutorProbeStatus::Failed,
                evidence,
                Some(format!("endpoint resolution failed: {error}")),
            )
        }
    };
    match address {
        Some(socket_addr) => connect_socket(socket_addr, timeout_ms, evidence),
        None => (
            ExecutorProbeStatus::Failed,
            evidence,
            Some(String::from("endpoint resolution returned no addresses")),
        ),
    }
}

fn connect_socket(
    socket_addr: SocketAddr,
    timeout_ms: u64,
    evidence: ExecutorProbeEvidence,
) -> (ExecutorProbeStatus, ExecutorProbeEvidence, Option<String>) {
    match TcpStream::connect_timeout(&socket_addr, Duration::from_millis(timeout_ms)) {
        Ok(_) => (ExecutorProbeStatus::Found, evidence, None),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::ConnectionRefused | io::ErrorKind::TimedOut
            ) =>
        {
            (
                ExecutorProbeStatus::Missing,
                evidence,
                Some(error.to_string()),
            )
        }
        Err(error) => (
            ExecutorProbeStatus::Failed,
            evidence,
            Some(format!("port probe failed: {error}")),
        ),
    }
}

fn non_empty_excerpt(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trim_to_boundary(trimmed, EXCERPT_LIMIT))
    }
}

fn trim_to_boundary(value: &str, max_bytes: usize) -> String {
    if value.len() <= max_bytes {
        return value.to_string();
    }
    let mut end = max_bytes;
    while !value.is_char_boundary(end) && end > 0 {
        end -= 1;
    }
    value[..end].to_string()
}

fn format_command_error(error: io::Error) -> String {
    format!("version command failed: {error}")
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_probe_reports_found_for_existing_file() {
        let file = tempfile::NamedTempFile::new().expect("temp file");
        let engine = DiscoveryEngine::new();
        let result = engine.run_probe(&ExecutorProbe::Path {
            probe_id: String::from("path"),
            path: file.path().to_string_lossy().into_owned(),
            require_file: true,
        });
        assert_eq!(result.status, ExecutorProbeStatus::Found);
    }

    #[test]
    fn path_probe_reports_missing_for_absent_file() {
        let root = tempfile::tempdir().expect("temp dir");
        let engine = DiscoveryEngine::new();
        let result = engine.run_probe(&ExecutorProbe::Path {
            probe_id: String::from("path"),
            path: root
                .path()
                .join("missing.exe")
                .to_string_lossy()
                .into_owned(),
            require_file: true,
        });
        assert_eq!(result.status, ExecutorProbeStatus::Missing);
    }

    #[test]
    fn version_command_probe_reports_success_and_bounded_stdout() {
        let engine = DiscoveryEngine::new();
        let result = engine.run_probe(&ExecutorProbe::VersionCommand {
            probe_id: String::from("version"),
            command: String::from("cmd"),
            args: vec![String::from("/C"), format!("echo {}", "v".repeat(800))],
            timeout_ms: 5_000,
        });
        assert_eq!(result.status, ExecutorProbeStatus::Found);
        let excerpt = result.evidence.stdout_excerpt.expect("stdout excerpt");
        assert!(excerpt.len() <= EXCERPT_LIMIT);
    }

    #[test]
    fn version_command_probe_reports_timeout() {
        let engine = DiscoveryEngine::new();
        let result = engine.run_probe(&ExecutorProbe::VersionCommand {
            probe_id: String::from("version"),
            command: String::from("powershell"),
            args: vec![
                String::from("-NoProfile"),
                String::from("-Command"),
                String::from("Start-Sleep -Milliseconds 500"),
            ],
            timeout_ms: 10,
        });
        assert_eq!(result.status, ExecutorProbeStatus::Timeout);
    }

    #[test]
    fn port_probe_reports_found_for_listening_socket() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().expect("local addr").port();
        let engine = DiscoveryEngine::new();
        let result = engine.run_probe(&ExecutorProbe::Port {
            probe_id: String::from("port"),
            host: String::from("127.0.0.1"),
            port,
            timeout_ms: 500,
        });
        assert_eq!(result.status, ExecutorProbeStatus::Found);
    }
}
