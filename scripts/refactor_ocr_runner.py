"""Refactor ocr_runner.rs: remove PaddleOCR daemon, wire UIA+WinOCR dispatch."""
import re

SRC = r"D:\C_Projects\Agent\cozmio\cozmio\src-tauri\src\screen_memory\capture\ocr_runner.rs"

with open(SRC, "r", encoding="utf-8") as f:
    content = f.read()

# ── 1. Replace imports ──
old_imports = """use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::screen_memory::storage::reader::ScreenMemoryReader;
use crate::screen_memory::storage::writer::WriteRequest;
use crate::screen_memory::types::{FrameFact, OcrHitFact};
use cozmio_core::{get_all_windows, work_area_for_rect, Rect};"""

new_imports = """use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::screen_memory::capture::uia_text;
use crate::screen_memory::capture::win_ocr;
use crate::screen_memory::storage::reader::ScreenMemoryReader;
use crate::screen_memory::storage::writer::WriteRequest;
use crate::screen_memory::types::{FrameFact, OcrHitFact};
use cozmio_core::{get_all_windows, work_area_for_rect, Rect};"""

content = content.replace(old_imports, new_imports)

# ── 2. Remove OcrBackendConfig, OcrBackendCandidate, ProbeOutcome, and all related functions ──
# Find the block from "struct OcrBackendConfig" to the end of Default impl
# Then all the daemon discovery/probe functions

# Remove from struct OcrBackendConfig through fn ocr_device_policy
start_marker = "#[derive(Debug, Clone)]\nstruct OcrBackendConfig {"
# Find the position
pos = content.find(start_marker)
if pos < 0:
    raise ValueError("Could not find OcrBackendConfig")

# Find the end of Default impl for OcrBackendConfig
end_marker = "impl Default for OcrBackendConfig {\n    fn default() -> Self {\n        Self::cpu_safe()\n    }\n}"
end_pos = content.find(end_marker, pos)
if end_pos < 0:
    raise ValueError("Could not find Default impl for OcrBackendConfig")
end_pos = content.find("\n", end_pos + len(end_marker)) + 1  # include trailing newline

# Also remove all the daemon-related functions from fn ocr_device_policy through fn run_probe_with_timeout
# and everything up to the OcrFrameTiming struct

# Find start of ocr_device_policy function
daemon_start = content.find("fn ocr_device_policy()", end_pos)
if daemon_start < 0:
    raise ValueError("Could not find ocr_device_policy")

# Find the OcrFrameTiming struct which comes after all daemon code
frame_timing_marker = "#[derive(Debug, Clone, Default)]\npub struct OcrFrameTiming"
frame_timing_pos = content.find(frame_timing_marker, daemon_start)
if frame_timing_pos < 0:
    raise ValueError("Could not find OcrFrameTiming")

# Delete from OcrBackendConfig through just before OcrFrameTiming
content = content[:pos] + content[frame_timing_pos:]

# ── 3. Remove DaemonHandle and its impl ──
daemon_handle_start = content.find("/// Live handle on the daemon child process. Owned by `OcrRunner`.\nstruct DaemonHandle {")
if daemon_handle_start >= 0:
    # Find end of DaemonHandle impl
    daemon_impl_end = content.find("}\n\n    /// Return the daemon process ID.\n    fn pid(&self) -> u32 {\n        self.child.id()\n    }\n}\n", daemon_handle_start)
    if daemon_impl_end < 0:
        # Try alternate pattern
        daemon_impl_end = content.find("}\n}\n\n#[derive(Debug, Clone, Default)]", daemon_handle_start)
    if daemon_impl_end >= 0:
        end = content.find("\n\n#[derive(Debug, Clone, Default)]", daemon_impl_end)
        if end >= 0:
            content = content[:daemon_handle_start] + content[end + 2:]  # +2 for the newlines

# ── 4. Simplify OcrRunnerStatus — remove daemon_pid and PaddleOCR fields ──
content = re.sub(
    r"    pub daemon_pid: Option<u32>,\n",
    "",
    content
)

# Remove backend_id, device, compiled_with_cuda, enable_mkldnn, cpu_threads from OcrRunnerStatus
content = re.sub(
    r"    pub backend_id: String,\n    pub device: String,\n    pub compiled_with_cuda: Option<bool>,\n    pub enable_mkldnn: bool,\n    pub cpu_threads: Option<u32>,\n",
    "    pub engine: String,\n",
    content
)

# Remove daemon_pid from Default impl
content = re.sub(
    r"            daemon_pid: None,\n",
    "",
    content
)

# Replace the from_backend_config fn with a simpler from_engine fn
content = re.sub(
    r"    fn from_backend_config\(_config: &OcrBackendConfig\) -> Self \{\n        Self::default\(\)\n    \}",
    "    fn from_engine(engine: &str) -> Self {\n        let mut s = Self::default();\n        s.engine = engine.to_string();\n        s\n    }",
    content
)

# Remove daemon_pid, backend_id, device, enable_mkldnn, cpu_threads from Default impl
content = re.sub(
    r"            backend_id: String::new\(\),\n            device: String::new\(\),\n            compiled_with_cuda: None,\n            enable_mkldnn: false,\n            cpu_threads: None,\n",
    "            engine: String::new(),\n",
    content
)

# ── 5. Simplify OcrWorkerCore — remove daemon, python_path, script_path, backend_config ──
content = re.sub(
    r"struct OcrWorkerCore \{\n    videos_dir: PathBuf,\n    db_path: PathBuf,\n    writer_tx: mpsc::Sender<WriteRequest>,\n    python_path: Option<PathBuf>,\n    script_path: Option<PathBuf>,\n    backend_config: OcrBackendConfig,\n    daemon: Option<DaemonHandle>,",
    "struct OcrWorkerCore {\n    videos_dir: PathBuf,\n    db_path: PathBuf,\n    writer_tx: mpsc::Sender<WriteRequest>,",
    content
)

# ── 6. Simplify OcrRunner — remove python_path, script_path, backend_config ──
content = re.sub(
    r"pub struct OcrRunner \{\n    videos_dir: PathBuf,\n    db_path: PathBuf,\n    writer_tx: mpsc::Sender<WriteRequest>,\n    /// Path to the Python interpreter to spawn the daemon with.\n    /// `None` => OCR is unavailable; all frames are marked failed.\n    python_path: Option<PathBuf>,\n    /// Path to `paddle_ocr_daemon.py`. `None` \(with `python_path = Some`\)\n    /// also disables OCR.\n    script_path: Option<PathBuf>,\n    backend_config: OcrBackendConfig,",
    "pub struct OcrRunner {\n    videos_dir: PathBuf,\n    db_path: PathBuf,\n    writer_tx: mpsc::Sender<WriteRequest>,",
    content
)

# ── 7. Replace OcrRunner::new_with_config with simplified constructor ──
# Find the new_with_config fn and replace it
new_fn_start = content.find("    /// Create a new OcrRunner, optionally overriding the OCR backend config\n    /// from the application's `OcrConfig`.")
if new_fn_start < 0:
    new_fn_start = content.find("    pub fn new_with_config(")
if new_fn_start < 0:
    raise ValueError("Could not find new_with_config")

# Find the end of the constructor (next pub fn or end of impl block)
# Look for the closing brace followed by whitespace and next method
next_fn = content.find("\n    /// Returns true if both the Python interpreter and the daemon script", new_fn_start + 100)
if next_fn < 0:
    next_fn = content.find("\n    pub fn is_available(", new_fn_start + 100)

# Find the exact end of the new_with_config function body
# It ends just before is_available
end_of_constructor = content.find("    /// Returns true if both the Python interpreter and the daemon script", new_fn_start)

new_constructor = """    pub fn new_with_config(
        videos_dir: PathBuf,
        writer_tx: mpsc::Sender<WriteRequest>,
        _ocr_config: Option<&crate::config::OcrConfig>,
    ) -> Self {
        let db_path = videos_dir
            .parent()
            .map(|p| p.join("screen_memory.db"))
            .unwrap_or_else(|| videos_dir.join("screen_memory.db"));
        let status = OcrRunnerStatus::from_engine("uia+winocr");
        Self {
            videos_dir,
            db_path,
            writer_tx,
            queue: Arc::new(OcrQueue::default()),
            status: Arc::new(Mutex::new(status)),
            worker: None,
            worker_done_rx: None,
        }
    }

"""

content = content[:new_fn_start] + new_constructor + content[end_of_constructor:]

# ── 8. Replace is_available — always true (WinOCR is built-in) ──
content = re.sub(
    r"    /// Returns true if both the Python interpreter and the daemon script\n    /// were located. Does not guarantee the daemon has started yet —\n    /// startup is lazy on the first frame.\n    pub fn is_available\(&self\) -> bool \{\n        self\.python_path\.is_some\(\) && self\.script_path\.is_some\(\)\n    \}",
    "    pub fn is_available(&self) -> bool {\n        true\n    }",
    content
)

# ── 9. Remove kill_orphan_daemons and replace with no-op ──
content = re.sub(
    r"    /// Start the background OCR worker. Calling this more than once is safe\.\n    /// Kill any orphaned paddle_ocr_daemon processes from previous runs\.\n    /// Should be called once at startup before `start_worker`\.\n    pub fn kill_orphan_daemons\(&self\) \{\n        kill_orphan_daemons_globally\(\);\n    \}",
    "    pub fn kill_orphan_daemons(&self) {\n        // No-op: daemon infrastructure removed. Kept for API compat.\n    }",
    content
)

# ── 10. Remove daemon_pid update from worker loop ──
content = re.sub(
    r"        // RP-3: Update daemon_pid in status after ensure_daemon runs inside run_ocr_on_image\.\n        // We peek at the daemon PID before the call so the health report reflects current state\.\n        if let Some\(ref daemon\) = core\.daemon \{\n            if let Ok\(mut s\) = status\.lock\(\) \{\n                s\.daemon_pid = Some\(daemon\.pid\(\)\);\n            \}\n        \}\n",
    "",
    content
)

# ── 11. Replace run_ocr_on_image with UIA+WinOCR dispatch ──
# First, replace the call site in the worker loop
content = re.sub(
    r"        match core\.run_ocr_on_image\(&frame, &source_region, shutdown_deadline\) \{",
    "        match core.extract_text(&frame, &source_region) {",
    content
)

# Now, replace the OcrWorkerCore method
# Find the run_ocr_on_image fn in OcrWorkerCore impl
old_run_ocr = """    /// Resolve the OCR source region for a frame and run PaddleOCR via the daemon.
    fn run_ocr_on_image(
        &mut self,
        frame: &FrameFact,
        source_region: &OcrSourceRegion,
        shutdown_deadline: Option<Instant>,
    ) -> Result<Vec<OcrHitFact>, String> {
        if let Some(deadline) = shutdown_deadline {
            if Instant::now() >= deadline {
                self.stop_daemon("shutdown deadline before OCR", DAEMON_ERROR_STOP_GRACE);
                return Err("ocr worker shutdown deadline reached".to_string());
            }
        }

        self.ensure_daemon()?;

        let req = serde_json::json!({
            "frame_id": frame.frame_id,
            "image_path": source_region.ocr_image_path.to_string_lossy(),
        });
        let line = format!(
            "{}\n",
            serde_json::to_string(&req)
                .map_err(|e| format!("failed to serialize OCR request: {e}"))?
        );

        // Borrow the daemon only for individual operations so shutdown can
        // take ownership immediately when the global shutdown deadline fires.
        let write_result = {
            let d = self
                .daemon
                .as_mut()
                .ok_or_else(|| "daemon unexpectedly missing".to_string())?;
            d.stdin
                .write_all(line.as_bytes())
                .and_then(|_| d.stdin.flush())
        };
        if let Err(e) = write_result {
            self.stop_daemon("daemon stdin write/flush failed", DAEMON_ERROR_STOP_GRACE);
            return Err(format!("write to daemon stdin failed: {e}"));
        }

        let response_start = Instant::now();
        let response_line = loop {
            if let Some(deadline) = shutdown_deadline {
                if Instant::now() >= deadline {
                    self.stop_daemon(
                        "shutdown deadline while waiting for OCR response",
                        DAEMON_ERROR_STOP_GRACE,
                    );
                    return Err("ocr worker shutdown deadline reached".to_string());
                }
            }

            if response_start.elapsed() >= DAEMON_RESPONSE_TIMEOUT {
                self.stop_daemon("daemon response timeout", DAEMON_ERROR_STOP_GRACE);
                return Err(format!(
                    "daemon response timed out after {}s",
                    DAEMON_RESPONSE_TIMEOUT.as_secs()
                ));
            }

            let recv_result = {
                let d = self
                    .daemon
                    .as_mut()
                    .ok_or_else(|| "daemon unexpectedly missing".to_string())?;
                d.rx.recv_timeout(DAEMON_RESPONSE_POLL_INTERVAL)
            };

            match recv_result {
                Ok(line) => break line,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    self.stop_daemon("daemon stdout disconnected", DAEMON_ERROR_STOP_GRACE);
                    return Err("daemon stdout closed".to_string());
                }
            }
        };

        match parse_daemon_response(&frame.frame_id, &response_line) {
            Ok(hits) => Ok(offset_hits_to_full_frame(
                hits,
                source_region.rect_x,
                source_region.rect_y,
            )),
            Err(e) if is_daemon_protocol_error(&e) => {
                self.stop_daemon("unexpected daemon protocol", DAEMON_ERROR_STOP_GRACE);
                Err(e)
            }
            Err(e) => Err(e),
        }
    }"""

new_extract_text = """    /// Extract text from a frame: try UIA first, fall back to WinOCR.
    fn extract_text(
        &self,
        frame: &FrameFact,
        source_region: &OcrSourceRegion,
    ) -> Result<Vec<OcrHitFact>, String> {
        // Try UIA if the frame is linked to a window event
        if let Some(ref event_id) = frame.window_event_id {
            if let Some(hwnd) = self.resolve_hwnd_from_window_event(event_id) {
                if let Some(uia_lines) = uia_text::extract_uia_text(hwnd) {
                    log::info!("[OcrRunner] UIA text extracted for frame {} ({} lines)", frame.frame_id, uia_lines.len());
                    let hits = uia_text::uia_lines_to_ocr_hits(&uia_lines, &frame.frame_id);
                    return Ok(offset_hits_to_full_frame(
                        hits,
                        source_region.rect_x,
                        source_region.rect_y,
                    ));
                }
                log::debug!("[OcrRunner] UIA unavailable for frame {}, fallback WinOCR", frame.frame_id);
            }
        }

        // Fall back to Windows OCR
        match win_ocr::win_ocr_recognize(&source_region.ocr_image_path, &frame.frame_id) {
            Ok(hits) => {
                log::info!("[OcrRunner] WinOCR extracted {} hits for frame {}", hits.len(), frame.frame_id);
                Ok(offset_hits_to_full_frame(
                    hits,
                    source_region.rect_x,
                    source_region.rect_y,
                ))
            }
            Err(e) => {
                log::warn!("[OcrRunner] WinOCR failed for frame {}: {e}", frame.frame_id);
                Err(e)
            }
        }
    }

    /// Resolve an hwnd from a window event ID by matching process_name + screen_rect
    /// against the currently visible windows.
    fn resolve_hwnd_from_window_event(&self, event_id: &str) -> Option<isize> {
        let reader = ScreenMemoryReader::new(&self.db_path);
        let (rect, process) = match reader.window_event_rect_and_process(event_id) {
            Ok(Some((rect, process))) => (rect, process),
            _ => return None,
        };
        let (ex, ey, ew, eh) = rect;
        let windows = get_all_windows().ok()?;
        windows.iter().find_map(|w| {
            if !w.is_visible { return None; }
            if let Some(ref pn) = process {
                if !w.process_name.eq_ignore_ascii_case(pn) { return None; }
            }
            let dx = (w.rect.x as i64 - ex as i64).unsigned_abs();
            let dy = (w.rect.y as i64 - ey as i64).unsigned_abs();
            let dw = (w.rect.width as i64 - ew as i64).unsigned_abs();
            let dh = (w.rect.height as i64 - eh as i64).unsigned_abs();
            if dx < 20 && dy < 20 && dw < 20 && dh < 20 {
                Some(w.hwnd as isize)
            } else {
                None
            }
        })
    }"""

content = content.replace(old_run_ocr, new_extract_text)

# ── 12. Remove ensure_daemon, stop_daemon, and all daemon management from OcrWorkerCore impl ──
# Remove the ensure_daemon fn
ensure_start = content.find("    pub(crate) fn ensure_daemon(")
if ensure_start >= 0:
    # Find the next fn after ensure_daemon
    next_fn = content.find("\n    fn stop_daemon(", ensure_start + 100)
    if next_fn < 0:
        next_fn = content.find("\n    fn resolve_ocr_source_region(", ensure_start + 100)
    if next_fn >= 0:
        content = content[:ensure_start] + content[next_fn + 1:]

# Remove stop_daemon fn
stop_start = content.find("    fn stop_daemon(")
if stop_start >= 0:
    next_fn = content.find("\n    /// Resolve the OCR source region", stop_start + 50)
    if next_fn >= 0:
        content = content[:stop_start] + content[next_fn + 1:]

# ── 13. Remove daemon field from OcrWorkerCore init in start_worker ──
content = re.sub(
    r"                python_path,\n                script_path,\n                backend_config,\n                daemon: None,\n",
    "",
    content
)

# ── 14. Remove daemon management from Drop ──
content = re.sub(
    r"impl Drop for OcrWorkerCore \{\n    fn drop\(&mut self\) \{\n        self\.stop_daemon\(\"worker core drop\", Duration::from_millis\(500\)\);\n    \}\n\}",
    "impl Drop for OcrWorkerCore {\n    fn drop(&mut self) {}\n}",
    content
)

# ── 15. Remove DAEMON_STOP_GRACE from flush_on_shutdown ──
content = re.sub(
    r"            let _ = self\.flush_on_shutdown\(DAEMON_STOP_GRACE\);",
    "            let _ = self.flush_on_shutdown(Duration::from_secs(2));",
    content
)

# ── 16. Remove python_path, script_path, backend_config from OcrRunner init ──
# In new_with_config, remove the daemon discovery block
# Find the block that starts with "let mut probe_results"
probe_start = content.find("        // RP-1: Probe all candidates")
if probe_start < 0:
    probe_start = content.find("        let mut probe_results")
if probe_start >= 0:
    # Find the end of that block (the Self { struct init)
    self_init = content.find("\n        Self {", probe_start)
    if self_init >= 0:
        content = content[:probe_start] + content[self_init:]

# Remove python_path, script_path, backend_config from Self init
content = re.sub(r"            python_path,\n            script_path,\n            backend_config,\n", "", content)

# ── 17. Remove daemon_pid from status update in worker loop ──
content = re.sub(
    r"                s\.daemon_pid = Some\(daemon\.pid\(\)\);\n",
    "",
    content
)

# Remove backend_id, device, enable_mkldnn, cpu_threads from status update in start_worker
content = re.sub(
    r"                status\.backend_id = self\.backend_config\.backend_id\.clone\(\);\n                status\.device = self\.backend_config\.device\.clone\(\);\n                status\.enable_mkldnn = self\.backend_config\.enable_mkldnn;\n                status\.cpu_threads = self\.backend_config\.cpu_threads;\n",
    "                status.engine = \"uia+winocr\".to_string();\n",
    content
)

# Also fix status update in start_worker thread
content = re.sub(
    r"                status\.backend_id = backend_config\.backend_id\.clone\(\);\n                status\.device = backend_config\.device\.clone\(\);\n                status\.enable_mkldnn = backend_config\.enable_mkldnn;\n                status\.cpu_threads = backend_config\.cpu_threads;\n",
    "                status.engine = \"uia+winocr\".to_string();\n",
    content
)

# ── 18. Remove parse_daemon_response and parse_paddleocr_cli_output ──
for fn_name in ["parse_daemon_response", "parse_paddleocr_cli_output"]:
    fn_start = content.find(f"fn {fn_name}(")
    while fn_start >= 0:
        # Find the next top-level fn
        next_fn_match = re.search(r"\nfn \w+|}\n#\[cfg\(test\)\]", content[fn_start + 10:])
        if next_fn_match:
            end = fn_start + 10 + next_fn_match.start()
        else:
            end = len(content)
        content = content[:fn_start] + content[end:]
        fn_start = content.find(f"fn {fn_name}(")

# ── 19. Remove is_daemon_protocol_error ──
content = re.sub(
    r"fn is_daemon_protocol_error\(error: &str\) -> bool \{\n    error\.starts_with\(\"daemon response not JSON\"\) \|\| error\.starts_with\(\"daemon protocol\"\)\n\}\n",
    "",
    content
)

# ── 20. Remove all daemon ownership functions ──
for fn_name in [
    "daemon_owner_path", "read_daemon_owner", "write_daemon_owner",
    "clear_daemon_owner", "is_process_alive", "terminate_process",
    "kill_orphan_daemons_globally", "check_and_clean_daemon_ownership",
]:
    fn_start = content.find(f"fn {fn_name}(")
    while fn_start >= 0:
        next_fn_match = re.search(r"\nfn \w+|}\n#\[cfg\(test\)\]", content[fn_start + 10:])
        if next_fn_match:
            end = fn_start + 10 + next_fn_match.start()
        else:
            end = len(content)
        content = content[:fn_start] + content[end:]
        fn_start = content.find(f"fn {fn_name}(")

# Also remove DaemonOwnerRecord struct
struct_start = content.find("struct DaemonOwnerRecord {")
if struct_start >= 0:
    next_fn_match = re.search(r"\nfn \w+|}\n#\[cfg\(test\)\]", content[struct_start + 10:])
    if next_fn_match:
        end = struct_start + 10 + next_fn_match.start()
    else:
        end = len(content)
    content = content[:struct_start] + content[end:]

# ── 21. Remove unused status fields that reference removed structs ──
# Clean up references to OcrBackendConfig in status()
content = re.sub(
    r"        if status\.backend_id\.is_empty\(\) \{\n            status\.backend_id = self\.backend_config\.backend_id\.clone\(\);\n        \}\n        if status\.device\.is_empty\(\) \{\n            status\.device = self\.backend_config\.device\.clone\(\);\n        \}\n        status\.enable_mkldnn = self\.backend_config\.enable_mkldnn;\n        status\.cpu_threads = self\.backend_config\.cpu_threads;\n",
    "        if status.engine.is_empty() {\n            status.engine = \"uia+winocr\".to_string();\n        }\n",
    content
)

# ── 22. Remove ocr_dependency_report writing from new_with_config ──
# Find and remove the dependency report block
dep_start = content.find("        // RP-1: Write dependency matrix report")
if dep_start < 0:
    dep_start = content.find("        let report = crate::screen_memory::health::OcrDependencyReport")
if dep_start >= 0:
    # Find end - look for the closing brace of the if block
    dep_end = content.find("\n        }\n", dep_start + 100)
    if dep_end >= 0:
        dep_end += len("\n        }\n")
        content = content[:dep_start] + content[dep_end:]

# ── 23. Remove python_path/script_path warnings ──
content = re.sub(
    r"        if python_path\.is_none\(\) \{\n            log::warn!\(\n                \"\\[OcrRunner\\] No usable OCR runtime found.*?\"\n            \);\n        \}\n",
    "",
    content,
    flags=re.DOTALL
)
content = re.sub(
    r"        if script_path\.is_none\(\) \{\n            log::warn!\(\n                \"\\[OcrRunner\\] .*?not found.*?\"\n            \);\n        \}\n",
    "",
    content,
    flags=re.DOTALL
)

# ── 24. Update OcrRunner::new to be simpler ──
content = re.sub(
    r"    pub fn new\(videos_dir: PathBuf, writer_tx: mpsc::Sender<WriteRequest>\) -> Self \{\n        Self::new_with_config\(videos_dir, writer_tx, None\)\n    \}",
    "    pub fn new(videos_dir: PathBuf, writer_tx: mpsc::Sender<WriteRequest>) -> Self {\n        Self::new_with_config(videos_dir, writer_tx, None)\n    }",
    content
)

# ── 25. Update test runner_for_test to not use python/script paths ──
content = re.sub(
    r"    fn runner_for_test\(\n        videos_dir: PathBuf,\n        writer_tx: mpsc::Sender<WriteRequest>,\n        available: bool,\n    \) -> OcrRunner \{\n        let db_path = videos_dir\n            \.parent\(\)\n            \.map\(\|p\| p\.join\(\"screen_memory\.db\"\)\)\n            \.unwrap_or_else\(\|\| videos_dir\.join\(\"screen_memory\.db\"\)\);\n        OcrRunner \{\n            videos_dir,\n            db_path,\n            writer_tx,\n            python_path: available\.then\(\|\| PathBuf::from\(\"/fake/python\"\)\),\n            script_path: available\.then\(\|\| PathBuf::from\(\"/fake/paddle_ocr_daemon\.py\"\)\),\n            backend_config: OcrBackendConfig::default\(\),\n            queue: Arc::new\(OcrQueue::default\(\)\),\n            status: Arc::new\(Mutex::new\(OcrRunnerStatus::from_backend_config\(\n                &OcrBackendConfig::default\(\),\n            \)\)\),\n            worker: None,\n            worker_done_rx: None,\n        \}\n    \}",
    "    fn runner_for_test(\n        videos_dir: PathBuf,\n        writer_tx: mpsc::Sender<WriteRequest>,\n        _available: bool,\n    ) -> OcrRunner {\n        let db_path = videos_dir\n            .parent()\n            .map(|p| p.join(\"screen_memory.db\"))\n            .unwrap_or_else(|| videos_dir.join(\"screen_memory.db\"));\n        OcrRunner {\n            videos_dir,\n            db_path,\n            writer_tx,\n            queue: Arc::new(OcrQueue::default()),\n            status: Arc::new(Mutex::new(OcrRunnerStatus::from_engine(\"uia+winocr\"))),\n            worker: None,\n            worker_done_rx: None,\n        }\n    }",
    content
)

# ── 26. Remove daemon-related tests ──
# Remove tests that reference daemon infrastructure
tests_to_remove = [
    "parse_daemon_response_ok_with_hits",
    "parse_daemon_response_ok_empty_hits",
    "parse_daemon_response_error_propagates",
    "daemon_shutdown_kills_and_reaps_long_running_child",
    "parse_daemon_response_rejects_mismatched_frame_id",
    "find_paddleocr_does_not_panic",
    "runtime_candidate_requires_python_and_daemon_script",
]
for test_name in tests_to_remove:
    # Find the test fn
    pattern = rf"\n    #\[test\]\n    fn {re.escape(test_name)}\(\)"
    match = re.search(pattern, content)
    if match:
        # Find the end of this test function by counting braces
        start = match.start()
        brace_count = 0
        pos = content.find("{", start)
        if pos >= 0:
            brace_count = 1
            i = pos + 1
            while i < len(content) and brace_count > 0:
                if content[i] == "{":
                    brace_count += 1
                elif content[i] == "}":
                    brace_count -= 1
                i += 1
            content = content[:start] + content[i:]

# ── 27. Remove unused imports after cleanup ──
# Remove BufRead, BufReader, Read, Write from std::io
content = re.sub(r"use std::io::\{BufRead, BufReader, Read, Write\};\n", "", content)
# Remove ChildStdin from std::process
content = re.sub(r", ChildStdin", "", content)
# Remove serde_json import if it's no longer needed
# Keep it since we might still need it

# ── 28. Add WinOCR initialization log to start_worker ──
content = content.replace(
    "            log::info!(\"[OcrRunner] worker thread started\");",
    "            log::info!(\"[OcrRunner] worker thread started (engine: UIA + WinOCR)\");",
    1  # only first occurrence
)

# ── 29. Remove duplicate "Content changed" comment in worker loop ──
content = content.replace(
    "        // ── Content changed (or first frame) — run OCR via daemon ──",
    "        // ── Content changed (or first frame) — extract text ──",
)

# ── 30. Clean up status() method ──
# Remove self.backend_id, self.device references
content = re.sub(
    r"        if status\.backend_id\.is_empty\(\) \{\n            status\.backend_id = self\.backend_id\.unwrap_or_default\(\);\n        \}\n        if status\.device\.is_empty\(\) \{\n            status\.device = self\.device\.unwrap_or_default\(\);\n        \}\n        status\.enable_mkldnn = self\.enable_mkldnn;\n        status\.cpu_threads = self\.cpu_threads;\n",
    "",
    content
)

# ── Write result ──
with open(SRC, "w", encoding="utf-8") as f:
    f.write(content)

print("Refactoring complete!")
print(f"Result: {len(content)} chars, {content.count(chr(10))} lines")
