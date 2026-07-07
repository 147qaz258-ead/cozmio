//! Detects potentially destructive PowerShell commands and returns a warning
//! string for display in the permission dialog. Purely informational -- does
//! not affect permission logic or auto-approval.

/// Checks if a PowerShell command matches known destructive patterns.
/// Returns a human-readable warning string, or None if no destructive pattern is detected.
pub fn get_destructive_command_warning(command: &str) -> Option<&'static str> {
    // Remove-Item with -Recurse and -Force
    if let Some(pos) = find_cmd_start(command) {
        let rest = &command[pos..];
        let lower = rest.to_lowercase();
        if is_remove_item_cmd(&lower) {
            if lower.contains("-recurse") && lower.contains("-force") {
                return Some("Note: may recursively force-remove files");
            }
            if lower.contains("-recurse") {
                return Some("Note: may recursively remove files");
            }
            if lower.contains("-force") {
                return Some("Note: may force-remove files");
            }
        }
    }

    let lower = command.to_lowercase();

    // Clear-Content on broad paths
    if lower.contains("clear-content") && lower.contains('*') {
        return Some("Note: may clear content of multiple files");
    }

    // Format-Volume and Clear-Disk
    if lower.contains("format-volume") {
        return Some("Note: may format a disk volume");
    }
    if lower.contains("clear-disk") {
        return Some("Note: may clear a disk");
    }

    // Git destructive operations
    if lower.contains("git reset --hard") {
        return Some("Note: may discard uncommitted changes");
    }
    if lower.contains("git push") && (lower.contains("--force") || lower.contains("--force-with-lease") || lower.contains(" -f")) {
        return Some("Note: may overwrite remote history");
    }
    if lower.contains("git clean") && lower.contains("-f") && !lower.contains("--dry-run") && !lower.contains("-n") {
        return Some("Note: may permanently delete untracked files");
    }
    if lower.contains("git stash drop") || lower.contains("git stash clear") {
        return Some("Note: may permanently remove stashed changes");
    }

    // Database operations
    if (lower.contains("drop ") || lower.contains("truncate ")) &&
        (lower.contains("table") || lower.contains("database") || lower.contains("schema"))
    {
        return Some("Note: may drop or truncate database objects");
    }

    // System operations
    if lower.contains("stop-computer") {
        return Some("Note: will shut down the computer");
    }
    if lower.contains("restart-computer") {
        return Some("Note: will restart the computer");
    }
    if lower.contains("clear-recyclebin") {
        return Some("Note: permanently deletes recycled files");
    }

    None
}

/// Find the start of a command after pipeline separators.
fn find_cmd_start(command: &str) -> Option<usize> {
    for (i, c) in command.char_indices() {
        if c == '|' || c == ';' || c == '&' || c == '{' || c == '(' || c == '\n' {
            // Skip whitespace after separator
            let rest = &command[i + 1..];
            let trimmed = rest.trim_start();
            if !trimmed.is_empty() {
                return Some(i + 1 + (rest.len() - trimmed.len()));
            }
        }
    }
    // No separator found; command starts at 0
    Some(0)
}

/// Check if the command starts with a Remove-Item variant.
fn is_remove_item_cmd(lower: &str) -> bool {
    lower.starts_with("remove-item")
        || lower.starts_with("rm ")
        || lower.starts_with("del ")
        || lower.starts_with("rd ")
        || lower.starts_with("rmdir ")
        || lower.starts_with("ri ")
}
