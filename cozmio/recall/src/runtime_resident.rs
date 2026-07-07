use sha2::Digest;

use super::*;

const RESIDENT_INLINE_CHAR_LIMIT: usize = 4000;

struct ResidentMemorySection {
    body: String,
    omitted_over_inline_limit: bool,
    source_token_estimate: usize,
}

fn sha256_hex(content: &str) -> String {
    let mut hasher = sha2::Sha256::new();
    hasher.update(content.as_bytes());
    format!("{:x}", hasher.finalize())
}

fn build_memory_file_section(
    path: &Path,
    display_path: &str,
    default_body: Option<&str>,
    read: bool,
    write: bool,
) -> ResidentMemorySection {
    let disk_body = std::fs::read_to_string(path).ok();
    let body = match disk_body {
        Some(body) if !body.trim().is_empty() => body,
        _ => default_body.unwrap_or("").to_string(),
    };
    let char_count = body.chars().count();
    let omitted_over_inline_limit = char_count > RESIDENT_INLINE_CHAR_LIMIT;
    let mut lines = vec![
        format!("source_path: {}", display_path),
        format!("read: {}", read),
        format!("write: {}", write),
        format!("content_chars: {}", char_count),
        format!("content_hash: sha256:{}", sha256_hex(&body)),
    ];

    if char_count == 0 {
        lines.push("content_status: empty".to_string());
    } else if omitted_over_inline_limit {
        lines.push(format!(
            "content_status: omitted_over_inline_limit({})",
            RESIDENT_INLINE_CHAR_LIMIT
        ));
        lines.push(format!("full_content_path: {}", display_path));
    } else {
        lines.push("content_status: inline".to_string());
        lines.push("content:".to_string());
        lines.push(body.clone());
    }

    ResidentMemorySection {
        body: lines.join("\n"),
        omitted_over_inline_limit,
        source_token_estimate: estimate_tokens(&body),
    }
}

pub fn build_resident_content(data_dir: &Path, user_message: Option<&str>) -> ResidentContext {
    let memory_root = data_dir.join("memory");

    // 1. Identity
    let identity_path = memory_root.join("identity.md");
    let identity_section = build_memory_file_section(
        &identity_path,
        "memory/identity.md",
        Some(DEFAULT_IDENTITY),
        true,
        true,
    );

    // 2. Working memory
    let working_path = memory_root.join("working.md");
    let working_section =
        build_memory_file_section(&working_path, "memory/working.md", None, true, true);

    // RP-3-3: Open the screen database for current/today perceive() calls.
    // Historical memory is supplied through read-only facades when requested,
    // not opened by resident context.
    let screen_db = open_screen_db(data_dir);

    // RP-5-2: Use build_tiered_perception for hot/warm tier management.
    // Hot tier (CurrentScreen, < 2KB) is always injected.
    // Warm tier (Today, < 50KB) is conditional on task switch or today keyword.
    // Token budget is managed by build_tiered_perception (2000 local / 50000 remote).
    let tiered: TieredPerception = match &screen_db {
        Some(sdb) => build_tiered_perception(
            data_dir,
            sdb,
            user_message,
            true, // is_local_model: default to local (2000 token budget)
        ),
        None => TieredPerception::empty(),
    };

    // Hot tier: current screen activity (always injected, already budgeted)
    let current_screen_body = tiered
        .hot
        .as_ref()
        .map(|r| r.content.clone())
        .unwrap_or_default();

    // Warm tier: today evidence (conditional: task switch or today keyword)
    let today_body = tiered
        .warm
        .as_ref()
        .map(|r| r.content.clone())
        .unwrap_or_default();

    // 4. Assemble contents
    let mut contents = Vec::new();
    contents.push(ResidentContent {
        section_tag: "identity".to_string(),
        body: identity_section.body,
    });
    contents.push(ResidentContent {
        section_tag: "working-memory".to_string(),
        body: working_section.body,
    });
    if !current_screen_body.is_empty() {
        contents.push(ResidentContent {
            section_tag: "current-screen".to_string(),
            body: current_screen_body,
        });
    }
    if !today_body.is_empty() {
        contents.push(ResidentContent {
            section_tag: "today-evidence".to_string(),
            body: today_body,
        });
    }

    // 5. Enforce RESIDENT_TOKEN_BUDGET hard cap (PRD 搂6.7)
    //    Identity + working-memory are structural (not budget-controlled).
    //    If total exceeds budget, trim evidence sections proportionally.
    let structural_tokens: usize = contents
        .iter()
        .filter(|c| c.section_tag == "identity" || c.section_tag == "working-memory")
        .map(|c| estimate_tokens(&c.body))
        .sum();
    let evidence_budget = RESIDENT_TOKEN_BUDGET.saturating_sub(structural_tokens);

    let total_evidence_tokens: usize = contents
        .iter()
        .filter(|c| c.section_tag != "identity" && c.section_tag != "working-memory")
        .map(|c| estimate_tokens(&c.body))
        .sum();

    if total_evidence_tokens > evidence_budget && evidence_budget > 0 {
        // Proportional truncation: each evidence section gets a share
        // proportional to its current size.
        for content in contents.iter_mut() {
            if content.section_tag == "identity" || content.section_tag == "working-memory" {
                continue;
            }
            let section_tokens = estimate_tokens(&content.body);
            if section_tokens == 0 {
                continue;
            }
            let share = (section_tokens as f64 / total_evidence_tokens as f64
                * evidence_budget as f64)
                .floor() as usize;
            let (truncated, _) = truncate_to_token_budget(&content.body, share.max(50));
            content.body = truncated;
        }
    }

    // 6. Compute runtime state
    let combined_text: String = contents
        .iter()
        .map(|c| c.body.as_str())
        .collect::<Vec<&str>>()
        .join("\n");
    let working_token_estimate = estimate_tokens(&combined_text);
    let evidence_line_count = combined_text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .count();
    let now_rfc3339 = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);

    // 7. Maintenance guide (conditional)
    let maintenance_guide = if working_token_estimate > MAINTENANCE_TOKEN_THRESHOLD
        || working_section.omitted_over_inline_limit
        || working_section.source_token_estimate > MAINTENANCE_TOKEN_THRESHOLD
    {
        Some(format!(
            "Resident context is ~{} tokens (threshold {}). If self-maintained memory needs compaction, read memory/working.md or memory/identity.md first, then use write replace/patch with the hash from read.",
            working_token_estimate, MAINTENANCE_TOKEN_THRESHOLD
        ))
    } else {
        None
    };

    ResidentContext {
        contents,
        runtime_state: RuntimeState {
            now_rfc3339,
            working_token_estimate,
            evidence_line_count,
        },
        maintenance_guide,
    }
}
