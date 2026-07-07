use crate::{evidence, DiscoveryConfig, DiscoveryEvidence};
use std::io::Read;
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const EXCERPT_LIMIT: usize = 240;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeStatus {
    Found,
    NotFound,
    Failed,
    Timeout,
    Rejected,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeResult {
    pub status: ProbeStatus,
    pub evidence: Vec<DiscoveryEvidence>,
    pub error: Option<String>,
}

impl ProbeResult {
    pub fn found(evidence_items: Vec<DiscoveryEvidence>) -> Self {
        Self {
            status: ProbeStatus::Found,
            evidence: evidence_items,
            error: None,
        }
    }

    pub fn not_found(detail: &str) -> Self {
        Self {
            status: ProbeStatus::NotFound,
            evidence: vec![evidence("detail", detail)],
            error: None,
        }
    }

    pub fn failed(detail: impl Into<String>) -> Self {
        Self {
            status: ProbeStatus::Failed,
            evidence: Vec::new(),
            error: Some(detail.into()),
        }
    }
}

pub fn env_path_probe(config: &DiscoveryConfig, env_name: &str) -> ProbeResult {
    match config.env.get(env_name) {
        Some(value) if !value.trim().is_empty() => {
            let path = PathBuf::from(value);
            if path.exists() {
                ProbeResult::found(vec![
                    evidence("env", env_name),
                    evidence("resolved_path", path.display().to_string()),
                ])
            } else {
                ProbeResult::not_found("environment path is not present")
            }
        }
        _ => ProbeResult::not_found("environment variable is not set"),
    }
}

pub fn find_command(config: &DiscoveryConfig, command_name: &str) -> Option<PathBuf> {
    if let Some(path) = config.command_paths.get(command_name) {
        if path.exists() {
            return Some(path.clone());
        }
    }

    let candidates = executable_names(command_name);
    for dir in &config.path_dirs {
        for candidate in &candidates {
            let path = dir.join(candidate);
            if path.exists() {
                return Some(path);
            }
        }
    }
    None
}

pub fn path_probe(config: &DiscoveryConfig, command_name: &str) -> ProbeResult {
    find_command(config, command_name)
        .map(|path| ProbeResult::found(vec![evidence("resolved_path", path.display().to_string())]))
        .unwrap_or_else(|| ProbeResult::not_found("command was not found"))
}

pub fn version_command_probe(
    config: &DiscoveryConfig,
    command_name: &str,
    args: &[&str],
    expected_markers: &[&str],
) -> ProbeResult {
    let command_path = match find_command(config, command_name) {
        Some(path) => path,
        None => return ProbeResult::not_found("version command was not found"),
    };

    let output = match run_with_timeout(&command_path, args, config.timeout) {
        Ok(output) => output,
        Err(error) => return error,
    };
    let combined = format!("{} {}", output.stdout_excerpt, output.stderr_excerpt);
    let marker_ok = expected_markers.is_empty()
        || expected_markers
            .iter()
            .any(|marker| combined.to_ascii_lowercase().contains(marker));

    if !marker_ok {
        return ProbeResult {
            status: ProbeStatus::Rejected,
            evidence: output.evidence(command_path.as_path()),
            error: Some(String::from("version output did not match adapter markers")),
        };
    }

    let mut evidence_items = output.evidence(command_path.as_path());
    if let Some(version) = first_version_token(&combined) {
        evidence_items.push(evidence("version", version));
    }
    ProbeResult::found(evidence_items)
}

pub fn loopback_http_probe(endpoint: &str, timeout: Duration) -> ProbeResult {
    let parsed = match parse_loopback_endpoint(endpoint) {
        Ok(value) => value,
        Err(error) => {
            return ProbeResult {
                status: ProbeStatus::Rejected,
                evidence: vec![evidence("endpoint", endpoint)],
                error: Some(error),
            }
        }
    };

    let mut addrs = match parsed.to_socket_addrs() {
        Ok(value) => value,
        Err(error) => return ProbeResult::failed(error.to_string()),
    };
    let addr = match addrs.next() {
        Some(value) => value,
        None => return ProbeResult::not_found("endpoint address did not resolve"),
    };

    match TcpStream::connect_timeout(&addr, timeout) {
        Ok(mut stream) => {
            let request = format!(
                "GET {} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
                parsed.path, parsed.host_port
            );
            if let Err(error) = stream.set_read_timeout(Some(timeout)) {
                return ProbeResult::failed(error.to_string());
            }
            if let Err(error) = std::io::Write::write_all(&mut stream, request.as_bytes()) {
                return ProbeResult::failed(error.to_string());
            }
            let mut response = String::new();
            if let Err(error) = stream.read_to_string(&mut response) {
                return ProbeResult::failed(error.to_string());
            }
            ProbeResult::found(vec![
                evidence("endpoint", endpoint),
                evidence("stdout_excerpt", excerpt(&response)),
            ])
        }
        Err(_) => ProbeResult::not_found("loopback endpoint is not listening"),
    }
}

pub fn merge_evidence(results: &[ProbeResult]) -> Vec<DiscoveryEvidence> {
    results
        .iter()
        .flat_map(|result| result.evidence.clone())
        .collect()
}

struct CommandOutput {
    exit_code: Option<i32>,
    stdout_excerpt: String,
    stderr_excerpt: String,
}

impl CommandOutput {
    fn evidence(&self, command_path: &Path) -> Vec<DiscoveryEvidence> {
        vec![
            evidence("resolved_path", command_path.display().to_string()),
            evidence(
                "exit_code",
                self.exit_code
                    .map(|code| code.to_string())
                    .unwrap_or_else(|| String::from("unknown")),
            ),
            evidence("stdout_excerpt", self.stdout_excerpt.clone()),
            evidence("stderr_excerpt", self.stderr_excerpt.clone()),
        ]
    }
}

fn run_with_timeout(
    command_path: &Path,
    args: &[&str],
    timeout: Duration,
) -> Result<CommandOutput, ProbeResult> {
    let mut child = Command::new(command_path)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| ProbeResult::failed(error.to_string()))?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                let output = child
                    .wait_with_output()
                    .map_err(|error| ProbeResult::failed(error.to_string()))?;
                return Ok(CommandOutput {
                    exit_code: output.status.code(),
                    stdout_excerpt: excerpt(&String::from_utf8_lossy(&output.stdout)),
                    stderr_excerpt: excerpt(&String::from_utf8_lossy(&output.stderr)),
                });
            }
            Ok(None) if started.elapsed() >= timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(ProbeResult {
                    status: ProbeStatus::Timeout,
                    evidence: vec![evidence(
                        "resolved_path",
                        command_path.display().to_string(),
                    )],
                    error: Some(String::from("version command timed out")),
                });
            }
            Ok(None) => thread::sleep(Duration::from_millis(20)),
            Err(error) => return Err(ProbeResult::failed(error.to_string())),
        }
    }
}

fn executable_names(command_name: &str) -> Vec<String> {
    if cfg!(windows) {
        vec![
            command_name.to_string(),
            format!("{command_name}.exe"),
            format!("{command_name}.cmd"),
            format!("{command_name}.bat"),
        ]
    } else {
        vec![command_name.to_string()]
    }
}

fn excerpt(value: &str) -> String {
    value.chars().take(EXCERPT_LIMIT).collect()
}

fn first_version_token(value: &str) -> Option<String> {
    value
        .split_whitespace()
        .find(|part| part.chars().any(|ch| ch.is_ascii_digit()))
        .map(|part| {
            part.trim_matches(|ch: char| ch == ',' || ch == ';')
                .to_string()
        })
}

struct ParsedEndpoint {
    host_port: String,
    path: String,
}

impl ToSocketAddrs for ParsedEndpoint {
    type Iter = std::vec::IntoIter<std::net::SocketAddr>;

    fn to_socket_addrs(&self) -> std::io::Result<Self::Iter> {
        self.host_port.to_socket_addrs()
    }
}

fn parse_loopback_endpoint(endpoint: &str) -> Result<ParsedEndpoint, String> {
    let without_scheme = endpoint
        .strip_prefix("http://")
        .ok_or_else(|| String::from("only http loopback endpoints are supported"))?;
    let (host_port, path) = without_scheme
        .split_once('/')
        .map(|(host, rest)| (host, format!("/{rest}")))
        .unwrap_or((without_scheme, String::from("/")));
    let host = host_port.split(':').next().unwrap_or_default();
    if host != "127.0.0.1" && host != "localhost" {
        return Err(String::from("endpoint must be loopback"));
    }
    Ok(ParsedEndpoint {
        host_port: host_port.to_string(),
        path,
    })
}
