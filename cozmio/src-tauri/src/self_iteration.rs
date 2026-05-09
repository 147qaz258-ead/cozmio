use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceFact {
    pub source_ref: String,
    pub available: bool,
    pub content: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingSessionProposal {
    pub proposal_id: String,
    pub created_at: i64,
    pub user_goal: String,
    pub status: String,
    pub source_refs: Vec<SourceFact>,
    pub proposal_text: String,
}

pub fn create_self_iteration_session(user_goal: String) -> PendingSessionProposal {
    let workspace = workspace_root();
    let source_refs = vec![
        read_fact(&workspace, "claude-progress.txt", 6000),
        read_fact(&workspace, "feature_list.json", 6000),
        read_fact(&workspace, "verification/last_result.json", 5000),
        git_fact(&workspace, "git status --short", &["status", "--short"]),
        git_fact(
            &workspace,
            "git log --oneline -5",
            &["log", "--oneline", "-5"],
        ),
    ];

    let created_at = chrono::Utc::now().timestamp();
    let proposal_id = format!("self-iteration-{created_at}");
    let available_count = source_refs.iter().filter(|fact| fact.available).count();
    let proposal_text = format!(
        "待确认的自我迭代会话。\n\n用户目标:\n{}\n\n事实包: {} / {} 个来源可用。\n\n下一步: 用户检查事实来源后，再确认是否派发到执行端。",
        user_goal.trim(),
        available_count,
        source_refs.len()
    );

    crate::trace_ledger::append_factual_event(
        "self_iteration_proposal",
        Some(&proposal_id),
        None,
        "self_iteration",
        None,
        None,
        Some(&format!("source_count={}", source_refs.len())),
    );

    PendingSessionProposal {
        proposal_id,
        created_at,
        user_goal,
        status: String::from("pending"),
        source_refs,
        proposal_text,
    }
}

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn read_fact(workspace: &Path, relative_path: &str, max_chars: usize) -> SourceFact {
    let path = workspace.join(relative_path);
    match std::fs::read_to_string(&path) {
        Ok(content) => SourceFact {
            source_ref: relative_path.to_string(),
            available: true,
            content: clip(&content, max_chars),
            error: None,
        },
        Err(error) => SourceFact {
            source_ref: relative_path.to_string(),
            available: false,
            content: String::new(),
            error: Some(error.to_string()),
        },
    }
}

fn git_fact(workspace: &Path, source_ref: &str, args: &[&str]) -> SourceFact {
    match Command::new("git")
        .args(args)
        .current_dir(workspace)
        .output()
    {
        Ok(output) if output.status.success() => SourceFact {
            source_ref: source_ref.to_string(),
            available: true,
            content: clip(&String::from_utf8_lossy(&output.stdout), 4000),
            error: None,
        },
        Ok(output) => SourceFact {
            source_ref: source_ref.to_string(),
            available: false,
            content: clip(&String::from_utf8_lossy(&output.stdout), 1000),
            error: Some(clip(&String::from_utf8_lossy(&output.stderr), 1000)),
        },
        Err(error) => SourceFact {
            source_ref: source_ref.to_string(),
            available: false,
            content: String::new(),
            error: Some(error.to_string()),
        },
    }
}

fn clip(value: &str, max_chars: usize) -> String {
    let mut clipped = value.chars().take(max_chars).collect::<String>();
    if value.chars().count() > max_chars {
        clipped.push_str("\n...[truncated]");
    }
    clipped
}
